use super::*;
use std::collections::BTreeMap;
use std::time::Duration;

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "diag-recover-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn abandon_writer(mut w: mcap::Writer<BufWriter<File>>) {
    use std::io::Write as _;
    w.flush().unwrap();
    let mut inner = w.into_inner();
    inner.flush().unwrap();
}

fn write_crashed_tmp(path: &Path, meta: bool, messages: &[(u64, u32, u64, &[u8])]) {
    let file = OpenOptions::new().write(true).create(true).truncate(true).open(path).unwrap();
    let mut w = WriteOptions::new()
        .chunk_size(Some(4096))
        .compression(Some(Compression::Lz4))
        .create(BufWriter::new(file))
        .unwrap();
    let ch = w.add_channel(0, "/diag/system", "application/json", &BTreeMap::new()).unwrap();
    if meta {
        let mut map = BTreeMap::new();
        map.insert("version".to_string(), "test".to_string());
        w.write_metadata(&Metadata { name: "diag.host".into(), metadata: map }).unwrap();
        w.attach(&Attachment {
            log_time: 10,
            create_time: 20,
            name: "host.yaml.snapshot".into(),
            media_type: "application/yaml".into(),
            data: Cow::Borrowed(b"sources: []\n"),
        })
        .unwrap();
    }
    for (log_time, seq, publish_time, payload) in messages {
        w.write_to_known_channel(
            &mcap::records::MessageHeader {
                channel_id: ch,
                sequence: *seq,
                log_time: *log_time,
                publish_time: *publish_time,
            },
            payload,
        )
        .unwrap();
    }
    abandon_writer(w);
}

#[test]
fn recovers_messages_and_preserves_metadata_attachment_and_headers() {
    let dir = temp_dir("ok");
    let src = dir.join("20261217-000001-000001.mcap.tmp");
    write_crashed_tmp(
        &src,
        true,
        &[(100, 7, 110, b"{\"n\":1}"), (200, 8, 210, b"{\"n\":2}"), (300, 9, 310, b"{\"n\":3}")],
    );
    let report = recover_stale_slice_temps(&dir);
    assert_eq!(report.recovered_count(), 1, "{report:?}");
    let rec = &report.recovered[0];
    assert!(rec.lossy, "truncated tmp must report lossy");
    assert_eq!(rec.messages, 3);
    assert_eq!(rec.metadata, 1);
    assert_eq!(rec.attachments, 1);
    assert!(!src.exists(), "source .tmp must be removed after recovery");
    assert_eq!(rec.output, dir.join("20261217-000001-000001.mcap"));

    let file = File::open(&rec.output).unwrap();
    let mut seen = Vec::new();
    for msg in MessageReader::new(BufReader::new(file)) {
        let msg = msg.expect("recovered message must read through official reader");
        seen.push((
            msg.channel.topic.clone(),
            msg.sequence,
            msg.log_time,
            msg.publish_time,
            msg.data.to_vec(),
        ));
    }
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0].0, "/diag/system");
    assert_eq!(seen[0].1, 7);
    assert_eq!(seen[0].2, 100);
    assert_eq!(seen[0].3, 110);
    assert_eq!(seen[0].4, b"{\"n\":1}");
    assert_eq!(seen[2].2, 300);

    let bytes = std::fs::read(&rec.output).unwrap();
    let summary = mcap::read::Summary::read(&bytes).unwrap().unwrap();
    assert_eq!(summary.metadata_indexes.len(), 1);
    assert_eq!(summary.attachment_indexes.len(), 1);
    let md = mcap::read::metadata(&bytes, &summary.metadata_indexes[0]).unwrap();
    assert_eq!(md.metadata.get("version").map(String::as_str), Some("test"));
    let att = mcap::read::attachment(&bytes, &summary.attachment_indexes[0]).unwrap();
    assert_eq!(att.data.as_ref(), b"sources: []\n");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn truncated_tail_keeps_prefix_and_marks_lossy() {
    let dir = temp_dir("trunc");
    let src = dir.join("slice.mcap.tmp");
    write_crashed_tmp(&src, false, &[(1, 1, 1, b"a"), (2, 2, 2, b"b")]);
    let mut f = OpenOptions::new().append(true).open(&src).unwrap();
    use std::io::Write as _;
    f.write_all(&[0xde, 0xad, 0xbe, 0xef, 0x01]).unwrap();
    drop(f);
    let report = recover_stale_slice_temps(&dir);
    assert_eq!(report.recovered_count(), 1, "{report:?}");
    let rec = &report.recovered[0];
    assert!(rec.lossy);
    assert_eq!(rec.messages, 2);
    let msgs = read_messages(&rec.output);
    assert_eq!(msgs, vec![b"a".to_vec(), b"b".to_vec()]);
    std::fs::remove_dir_all(&dir).ok();
}

fn read_messages(path: &Path) -> Vec<Vec<u8>> {
    let file = File::open(path).unwrap();
    MessageReader::new(BufReader::new(file))
        .map(|m| m.expect("readable message").data.to_vec())
        .collect()
}

#[test]
fn corrupt_chunk_crc_is_not_recovered_but_earlier_chunks_survive() {
    let dir = temp_dir("crc");
    let src = dir.join("slice.mcap.tmp");
    let file = OpenOptions::new().write(true).create(true).truncate(true).open(&src).unwrap();
    let mut w = WriteOptions::new()
        .chunk_size(Some(1024))
        .compression(Some(Compression::Lz4))
        .create(BufWriter::new(file))
        .unwrap();
    let ch = w.add_channel(0, "/diag/system", "application/json", &BTreeMap::new()).unwrap();
    w.write_to_known_channel(
        &mcap::records::MessageHeader { channel_id: ch, sequence: 1, log_time: 1, publish_time: 1 },
        b"first",
    )
    .unwrap();
    w.flush().unwrap();
    w.write_to_known_channel(
        &mcap::records::MessageHeader { channel_id: ch, sequence: 2, log_time: 2, publish_time: 2 },
        b"second",
    )
    .unwrap();
    abandon_writer(w);

    // Find the second top-level chunk and corrupt its uncompressed CRC
    // field (body offset 24..28); prevalidation must drop that whole chunk
    // while keeping the first chunk's message.
    let mut bytes = std::fs::read(&src).unwrap();
    let mut pos = mcap::MAGIC.len();
    let mut chunk_bodies = Vec::new();
    while pos + 9 <= bytes.len() {
        let opcode = bytes[pos];
        let len = u64::from_le_bytes(bytes[pos + 1..pos + 9].try_into().unwrap()) as usize;
        let body = pos + 9;
        if opcode == op::CHUNK {
            chunk_bodies.push(body);
        }
        pos = body + len;
    }
    assert_eq!(chunk_bodies.len(), 2, "fixture must have two flushed chunks");
    let second_crc = chunk_bodies[1] + 24;
    bytes[second_crc] ^= 0xff;
    std::fs::write(&src, &bytes).unwrap();

    let report = recover_stale_slice_temps(&dir);
    assert_eq!(report.recovered_count(), 1, "{report:?}");
    let rec = &report.recovered[0];
    assert!(rec.lossy, "corrupt trailing chunk must be lossy");
    assert_eq!(rec.messages, 1, "corrupt chunk must not be emitted");
    assert_eq!(read_messages(&rec.output), vec![b"first".to_vec()]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn empty_header_only_and_malformed_length_go_to_quarantine() {
    let dir = temp_dir("bad");
    // empty
    std::fs::write(dir.join("empty.mcap.tmp"), b"").unwrap();
    // magic + header only
    let head = dir.join("head.mcap.tmp");
    {
        let file = OpenOptions::new().write(true).create(true).truncate(true).open(&head).unwrap();
        let mut w = WriteOptions::new()
            .compression(Some(Compression::Lz4))
            .create(BufWriter::new(file))
            .unwrap();
        w.add_channel(0, "/x", "application/json", &BTreeMap::new()).unwrap();
        abandon_writer(w);
    }
    // malformed huge length
    let malformed = dir.join("malformed.mcap.tmp");
    let mut bytes = mcap::MAGIC.to_vec();
    bytes.push(op::MESSAGE);
    bytes.extend_from_slice(&u64::MAX.to_le_bytes());
    bytes.extend_from_slice(b"abc");
    let malformed_len = bytes.len() as u64;
    let head_len = std::fs::metadata(&head).unwrap().len();
    std::fs::write(&malformed, bytes).unwrap();

    let report = recover_stale_slice_temps(&dir);
    assert_eq!(report.recovered_count(), 0, "{report:?}");
    assert_eq!(report.quarantined_count(), 3, "{report:?}");
    assert_eq!(report.quarantined_bytes(), head_len + malformed_len);
    for name in ["empty.mcap.tmp", "head.mcap.tmp", "malformed.mcap.tmp"] {
        assert!(!dir.join(name).exists());
        assert!(dir.join(QUARANTINE_DIR_NAME).join(name).exists());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.join(QUARANTINE_DIR_NAME)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "quarantine dir must be 0700");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn over_limit_file_uses_bounded_streaming_path_without_whole_read_failure() {
    let dir = temp_dir("large");
    let src = dir.join("big.mcap.tmp");
    write_crashed_tmp(&src, false, &[(1, 1, 1, b"keep-me")]);
    // Append a malformed record length (errors immediately on the streaming
    // parser), then extend the file sparsely above the 64 MiB limit.
    let mut f = OpenOptions::new().append(true).open(&src).unwrap();
    use std::io::Write as _;
    f.write_all(&[op::MESSAGE]).unwrap();
    f.write_all(&u64::MAX.to_le_bytes()).unwrap();
    drop(f);
    let f = OpenOptions::new().write(true).open(&src).unwrap();
    f.set_len(RECOVERY_OFFICIAL_READER_MAX_BYTES + 4096).unwrap();
    drop(f);

    let start = std::time::Instant::now();
    let report = recover_stale_slice_temps(&dir);
    assert!(start.elapsed() < Duration::from_secs(5), "bounded path must stay fast");
    assert_eq!(report.recovered_count(), 1, "{report:?}");
    let rec = &report.recovered[0];
    assert!(rec.lossy);
    assert_eq!(rec.messages, 1);
    assert_eq!(read_messages(&rec.output), vec![b"keep-me".to_vec()]);
    std::fs::remove_dir_all(&dir).ok();
}

fn metadata_body(value_len: usize) -> Vec<u8> {
    let mut b = Vec::with_capacity(value_len + 64);
    let name = b"diag.host";
    b.extend_from_slice(&(name.len() as u32).to_le_bytes());
    b.extend_from_slice(name);
    let key = b"k";
    let map_len = (4 + key.len() + 4 + value_len) as u32;
    b.extend_from_slice(&map_len.to_le_bytes());
    b.extend_from_slice(&(key.len() as u32).to_le_bytes());
    b.extend_from_slice(key);
    b.extend_from_slice(&(value_len as u32).to_le_bytes());
    b.resize(b.len() + value_len, b'x');
    b
}

#[test]
fn metadata_aggregate_bytes_cap_stops_scan_with_lossy() {
    let mut meta = RecoveredMeta {
        metadata: Vec::new(),
        metadata_bytes: 0,
        attachments: Vec::new(),
        scan_lossy: false,
        saw_data_end: false,
    };
    let first = metadata_body(9 * 1024 * 1024);
    assert!(parse_metadata_or_attachment(op::METADATA, &first, &mut meta));
    assert_eq!(meta.metadata.len(), 1);
    let second = metadata_body(9 * 1024 * 1024);
    assert!(!parse_metadata_or_attachment(op::METADATA, &second, &mut meta));
    assert_eq!(meta.metadata.len(), 1, "over-cap metadata must not accumulate");
    assert!(meta.scan_lossy);
    assert!(meta.metadata_bytes <= RECOVERY_MAX_METADATA_BYTES);
}

#[test]
fn stale_count_uses_owned_regular_scope() {
    let dir = temp_dir("count");
    std::fs::write(dir.join("owned.mcap.tmp"), b"x").unwrap();
    std::fs::write(dir.join("unrelated.tmp"), b"y").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let outside = dir.parent().unwrap().join(format!("count-outside-{}", std::process::id()));
        std::fs::write(&outside, b"outside").unwrap();
        symlink(&outside, dir.join("link.mcap.tmp")).unwrap();
        assert_eq!(stale_slice_temp_count(&dir), 1);
        let _ = std::fs::remove_file(&outside);
    }
    assert_eq!(stale_slice_temp_count(&dir), 1);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn stale_recovering_temp_cleaned_but_symlink_untouched() {
    let dir = temp_dir("recovering");
    let owned = dir.join("slice.mcap.recovering.tmp");
    std::fs::write(&owned, b"partial").unwrap();
    #[cfg(unix)]
    let (link, outside) = {
        use std::os::unix::fs::symlink;
        let outside = dir.parent().unwrap().join(format!("rec-outside-{}", std::process::id()));
        std::fs::write(&outside, b"outside").unwrap();
        let link = dir.join("link.mcap.recovering.tmp");
        symlink(&outside, &link).unwrap();
        (Some(link), Some(outside))
    };
    let report = recover_stale_slice_temps(&dir);
    assert!(
        report.recovered.is_empty() && report.quarantined.is_empty() && report.failed.is_empty()
    );
    assert!(!owned.exists(), "stale owned recovering temp must be removed");
    #[cfg(unix)]
    if let (Some(link), Some(outside)) = (link, outside) {
        assert!(link.exists(), "symlink itself untouched");
        assert_eq!(std::fs::read(&outside).unwrap(), b"outside");
        let _ = std::fs::remove_file(outside);
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn symlink_ignored_and_existing_target_not_overwritten() {
    let dir = temp_dir("safe");
    let existing = dir.join("slice.mcap");
    std::fs::write(&existing, b"sentinel").unwrap();
    let src = dir.join("slice.mcap.tmp");
    write_crashed_tmp(&src, false, &[(1, 1, 1, b"x")]);
    let outside = dir.parent().unwrap().join(format!("outside-{}.tmp", std::process::id()));
    std::fs::write(&outside, b"outside").unwrap();
    #[cfg(unix)]
    let link = {
        use std::os::unix::fs::symlink;
        let l = dir.join("link.mcap.tmp");
        symlink(&outside, &l).unwrap();
        l
    };
    let report = recover_stale_slice_temps(&dir);
    assert_eq!(report.recovered_count(), 1, "{report:?}");
    assert_eq!(report.quarantined_count(), 0);
    assert_eq!(std::fs::read(&existing).unwrap(), b"sentinel", "existing target untouched");
    let rec = &report.recovered[0];
    assert_eq!(rec.output, dir.join("slice.recovered.1.mcap"));
    assert_eq!(read_messages(&rec.output), vec![b"x".to_vec()]);
    assert_eq!(std::fs::read(&outside).unwrap(), b"outside");
    #[cfg(unix)]
    {
        assert!(link.exists(), "symlink target untouched");
    }
    let _ = std::fs::remove_file(&outside);
    std::fs::remove_dir_all(&dir).ok();
}

// Keep the sync-flag helper imported/used so this module compiles cleanly
// even if feature combinations drop a test.
