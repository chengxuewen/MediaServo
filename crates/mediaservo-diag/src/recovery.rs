//! Crash recovery for stale `.mcap.tmp` slices (diag-slice-crash-resilience).
//!
//! Startup recovery reads each owned regular `*.mcap.tmp` in `out_dir`:
//! - messages are read through the official Rust `mcap` streaming reader with
//!   `prevalidate_chunk_crcs` + a record-size cap (no unbounded allocation);
//! - top-level metadata/attachment records are collected by a bounded scanner;
//! - recoverable content is rebuilt into a fresh `.mcap` via the standard
//!   writer (finish → fsync → rename → fsync(dir));
//! - unrecoverable files are moved to `out_dir/quarantine/` (0700, original
//!   bytes and name preserved, never auto-deleted).

use std::borrow::Cow;
use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use mcap::io::MessageReader;
use mcap::records::Metadata;
use mcap::records::op;
use mcap::sans_io::linear_reader::LinearReaderOptions;
use mcap::{Attachment, Compression, WriteOptions};

use crate::artifacts::{is_owned_dir, is_owned_regular_file};
use crate::slice::fsync_directory;

/// Whole-file in-memory official-reader path limit; larger files use the
/// bounded streaming reader path instead (no whole-file read/allocation).
pub const RECOVERY_OFFICIAL_READER_MAX_BYTES: u64 = 64 * 1024 * 1024;
/// Hard cap on a single record/chunk accepted by recovery (bounds memory).
pub const RECOVERY_MAX_RECORD_BYTES: usize = 16 * 1024 * 1024;
const RECOVERY_MAX_METADATA_RECORDS: usize = 256;
const RECOVERY_MAX_METADATA_BYTES: usize = 16 * 1024 * 1024;
const RECOVERY_MAX_ATTACHMENT_BYTES: usize = 16 * 1024 * 1024;
/// Quarantine subdirectory name under `out_dir`.
pub const QUARANTINE_DIR_NAME: &str = "quarantine";
const TMP_SUFFIX: &str = ".mcap.tmp";
const RECOVERING_TMP_SUFFIX: &str = ".mcap.recovering.tmp";
const MCAP_SUFFIX: &str = ".mcap";
const CHUNK_TARGET_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveredSlice {
    pub source: PathBuf,
    pub output: PathBuf,
    pub messages: u64,
    pub metadata: u64,
    pub attachments: u64,
    /// True when the source was truncated/corrupt and some trailing data was lost.
    pub lossy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantinedSlice {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryFailure {
    pub source: PathBuf,
    pub error: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RecoveryReport {
    pub recovered: Vec<RecoveredSlice>,
    pub quarantined: Vec<QuarantinedSlice>,
    pub failed: Vec<RecoveryFailure>,
}

impl RecoveryReport {
    pub fn recovered_count(&self) -> usize {
        self.recovered.len()
    }
    pub fn quarantined_count(&self) -> usize {
        self.quarantined.len()
    }
    pub fn failed_count(&self) -> usize {
        self.failed.len()
    }
    pub fn quarantined_bytes(&self) -> u64 {
        self.quarantined.iter().map(|q| q.bytes).sum()
    }

    /// Emit the startup recovery summary and per-file INFO/WARN/ERROR events.
    pub fn log_startup(&self, component: &str) {
        for r in &self.recovered {
            tracing::info!(
                "{component}: recovered {} -> {} (messages={}, metadata={}, attachments={}, lossy={})",
                r.source.display(),
                r.output.display(),
                r.messages,
                r.metadata,
                r.attachments,
                r.lossy
            );
        }
        for q in &self.quarantined {
            tracing::warn!(
                "{component}: quarantined {} -> {} ({} bytes)",
                q.source.display(),
                q.destination.display(),
                q.bytes
            );
        }
        for f in &self.failed {
            tracing::error!("{component}: recovery failed {}: {}", f.source.display(), f.error);
        }
        tracing::info!(
            "{component}: startup recovery recovered={} quarantined={} failed={} quarantined_bytes={}",
            self.recovered_count(),
            self.quarantined_count(),
            self.failed_count(),
            self.quarantined_bytes()
        );
    }
}

struct RecoveredMeta {
    metadata: Vec<Metadata>,
    metadata_bytes: usize,
    attachments: Vec<RecoveredAttachment>,
    scan_lossy: bool,
    saw_data_end: bool,
}

struct RecoveredAttachment {
    header: mcap::records::AttachmentHeader,
    data: Vec<u8>,
}

fn reader_options() -> LinearReaderOptions {
    LinearReaderOptions::default()
        .with_skip_end_magic(true)
        .with_validate_chunk_crcs(true)
        .with_prevalidate_chunk_crcs(true)
        .with_record_length_limit(RECOVERY_MAX_RECORD_BYTES)
}

fn parse_metadata_or_attachment(opcode: u8, body: &[u8], meta: &mut RecoveredMeta) -> bool {
    match mcap::parse_record(opcode, body) {
        Ok(mcap::records::Record::Metadata(md)) => {
            if meta.metadata.len() >= RECOVERY_MAX_METADATA_RECORDS
                || meta.metadata_bytes.saturating_add(body.len()) > RECOVERY_MAX_METADATA_BYTES
            {
                meta.scan_lossy = true;
                return false;
            }
            meta.metadata_bytes = meta.metadata_bytes.saturating_add(body.len());
            meta.metadata.push(md);
            true
        }
        Ok(mcap::records::Record::Attachment { header, data, .. }) => {
            let current: usize = meta.attachments.iter().map(|a| a.data.len()).sum();
            if current.saturating_add(data.len()) > RECOVERY_MAX_ATTACHMENT_BYTES {
                meta.scan_lossy = true;
                return false;
            }
            meta.attachments.push(RecoveredAttachment { header, data: data.into_owned() });
            true
        }
        _ => {
            meta.scan_lossy = true;
            false
        }
    }
}

/// Bounded top-level record scan for Metadata / Attachment records; stops at
/// DataEnd or the first malformed/truncated record. Works over both an
/// in-memory `Cursor` (small files) and a `File` (streaming path).
fn scan_top_level<R: Read + Seek>(reader: &mut R) -> RecoveredMeta {
    let mut meta = RecoveredMeta {
        metadata: Vec::new(),
        metadata_bytes: 0,
        attachments: Vec::new(),
        scan_lossy: false,
        saw_data_end: false,
    };
    let mut magic = [0u8; 8];
    if reader.read_exact(&mut magic).is_err() || magic != mcap::MAGIC {
        meta.scan_lossy = true;
        return meta;
    }
    loop {
        let mut hdr = [0u8; 9];
        let mut got = 0usize;
        while got < hdr.len() {
            match reader.read(&mut hdr[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    meta.scan_lossy = true;
                    return meta;
                }
            }
        }
        if got == 0 {
            break;
        }
        if got < hdr.len() {
            meta.scan_lossy = true;
            break;
        }
        let opcode = hdr[0];
        let len = u64::from_le_bytes(hdr[1..9].try_into().unwrap_or([0; 8]));
        if opcode == op::DATA_END {
            meta.saw_data_end = true;
            break;
        }
        let Ok(len_usize) = usize::try_from(len) else {
            meta.scan_lossy = true;
            break;
        };
        if len_usize > RECOVERY_MAX_RECORD_BYTES {
            meta.scan_lossy = true;
            break;
        }
        if matches!(opcode, op::METADATA | op::ATTACHMENT) {
            let mut body = vec![0u8; len_usize];
            if reader.read_exact(&mut body).is_err() {
                meta.scan_lossy = true;
                break;
            }
            if !parse_metadata_or_attachment(opcode, &body, &mut meta) {
                break;
            }
        } else if reader.seek(SeekFrom::Current(len as i64)).is_err() {
            meta.scan_lossy = true;
            break;
        }
    }
    meta
}

fn ensure_quarantine_dir(out_dir: &Path) -> Result<PathBuf, String> {
    let qdir = out_dir.join(QUARANTINE_DIR_NAME);
    match std::fs::symlink_metadata(&qdir) {
        Ok(_) => {
            if !is_owned_dir(&qdir) {
                return Err(format!(
                    "quarantine dir {} is not an owned directory/symlink rejected",
                    qdir.display()
                ));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                let mut builder = std::fs::DirBuilder::new();
                builder.mode(0o700);
                builder.create(&qdir).map_err(|e| format!("create {}: {e}", qdir.display()))?;
            }
            #[cfg(not(unix))]
            std::fs::create_dir(&qdir).map_err(|e| format!("create {}: {e}", qdir.display()))?;
        }
        Err(e) => return Err(format!("stat {}: {e}", qdir.display())),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&qdir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("chmod {}: {e}", qdir.display()))?;
    }
    Ok(qdir)
}

fn quarantine_file(out_dir: &Path, source: &Path) -> Result<PathBuf, String> {
    let qdir = ensure_quarantine_dir(out_dir)?;
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| "source has no file name".to_string())?;
    let mut dest = qdir.join(&name);
    let mut n = 1u64;
    while dest.exists() {
        dest = qdir.join(format!("{name}.{n}"));
        n += 1;
    }
    std::fs::rename(source, &dest).map_err(|e| format!("move to {}: {e}", dest.display()))?;
    let _ = fsync_directory(&qdir);
    Ok(dest)
}

fn recovered_final_path(source: &Path) -> Result<PathBuf, String> {
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| "source has no file name".to_string())?;
    let stem = name
        .strip_suffix(TMP_SUFFIX)
        .or_else(|| name.strip_suffix(".tmp"))
        .ok_or_else(|| format!("source name {name} does not end with .mcap.tmp"))?;
    let base = source.with_file_name(format!("{stem}{MCAP_SUFFIX}"));
    if !base.exists() {
        return Ok(base);
    }
    let mut n = 1u64;
    loop {
        let candidate = source.with_file_name(format!("{stem}.recovered.{n}{MCAP_SUFFIX}"));
        if !candidate.exists() {
            return Ok(candidate);
        }
        n += 1;
    }
}

struct OutputWriter {
    writer: Option<mcap::Writer<BufWriter<File>>>,
    sync_file: File,
    tmp_path: PathBuf,
    final_path: PathBuf,
}

impl OutputWriter {
    fn create(final_path: &Path) -> Result<Self, String> {
        let parent =
            final_path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
        let tmp_path = final_path.with_extension("mcap.recovering.tmp");
        let _ = std::fs::remove_file(&tmp_path);
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_path)
            .map_err(|e| format!("open {}: {e}", tmp_path.display()))?;
        let sync_file =
            file.try_clone().map_err(|e| format!("clone {}: {e}", tmp_path.display()))?;
        let writer = WriteOptions::new()
            .chunk_size(Some(CHUNK_TARGET_BYTES))
            .compression(Some(Compression::Lz4))
            .create(BufWriter::new(file))
            .map_err(|e| format!("mcap writer {}: {e}", tmp_path.display()))?;
        Ok(Self { writer: Some(writer), sync_file, tmp_path, final_path: final_path.to_path_buf() })
    }

    fn finish(&mut self) -> Result<(), String> {
        let mut writer = self.writer.take().ok_or_else(|| "writer already finished".to_string())?;
        writer.finish().map_err(|e| format!("finish {}: {e}", self.tmp_path.display()))?;
        drop(writer);
        self.sync_file.sync_all().map_err(|e| format!("fsync {}: {e}", self.tmp_path.display()))?;
        std::fs::rename(&self.tmp_path, &self.final_path)
            .map_err(|e| format!("rename {}: {e}", self.final_path.display()))?;
        let parent = self
            .final_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fsync_directory(parent).map_err(|e| format!("fsync dir {}: {e}", parent.display()))?;
        Ok(())
    }
}

impl Drop for OutputWriter {
    fn drop(&mut self) {
        self.writer.take();
        // Always clean the recovering temp; after a successful finish+rename
        // this is a harmless NotFound.
        let _ = std::fs::remove_file(&self.tmp_path);
    }
}

fn write_meta_attachments(writer: &mut OutputWriter, meta: &RecoveredMeta) -> Result<(), String> {
    let w = writer.writer.as_mut().ok_or_else(|| "writer missing".to_string())?;
    for md in &meta.metadata {
        w.write_metadata(md).map_err(|e| format!("write metadata: {e}"))?;
    }
    for att in &meta.attachments {
        w.attach(&Attachment {
            log_time: att.header.log_time,
            create_time: att.header.create_time,
            name: att.header.name.clone(),
            media_type: att.header.media_type.clone(),
            data: Cow::Borrowed(&att.data),
        })
        .map_err(|e| format!("write attachment: {e}"))?;
    }
    Ok(())
}

fn recover_to_writer<R: Read>(
    source: &Path,
    reader: R,
    meta: &RecoveredMeta,
) -> Result<RecoveredSlice, String> {
    let final_path = recovered_final_path(source)?;
    let mut output = OutputWriter::create(&final_path)?;
    write_meta_attachments(&mut output, meta)?;
    let mut messages = 0u64;
    let mut messages_lossy = false;
    for item in MessageReader::new_with_options(reader, reader_options()) {
        match item {
            Ok(msg) => {
                let w = output.writer.as_mut().ok_or_else(|| "writer missing".to_string())?;
                w.write(&msg).map_err(|e| format!("write message: {e}"))?;
                messages += 1;
            }
            Err(_) => {
                messages_lossy = true;
                break;
            }
        }
    }
    let metadata = meta.metadata.len() as u64;
    let attachments = meta.attachments.len() as u64;
    if messages + metadata + attachments == 0 {
        return Err("no recoverable content".into());
    }
    output.finish()?;
    Ok(RecoveredSlice {
        source: source.to_path_buf(),
        output: final_path,
        messages,
        metadata,
        attachments,
        lossy: meta.scan_lossy || !meta.saw_data_end || messages_lossy,
    })
}

fn recover_streaming(source: &Path) -> Result<RecoveredSlice, String> {
    let mut file = File::open(source).map_err(|e| format!("open {}: {e}", source.display()))?;
    let meta = scan_top_level(&mut file);
    file.seek(SeekFrom::Start(0)).map_err(|e| format!("seek {}: {e}", source.display()))?;
    recover_to_writer(source, BufReader::new(file), &meta)
}

fn recover_source(source: &Path) -> Result<RecoveredSlice, String> {
    let meta = std::fs::metadata(source).map_err(|e| format!("stat {}: {e}", source.display()))?;
    if meta.len() == 0 {
        return Err("empty temp slice".into());
    }
    if meta.len() <= RECOVERY_OFFICIAL_READER_MAX_BYTES {
        let bytes = std::fs::read(source).map_err(|e| format!("read {}: {e}", source.display()))?;
        if bytes.len() as u64 <= RECOVERY_OFFICIAL_READER_MAX_BYTES {
            let mut cursor = Cursor::new(bytes.as_slice());
            let scan = scan_top_level(&mut cursor);
            return recover_to_writer(source, Cursor::new(bytes), &scan);
        }
    }
    recover_streaming(source)
}

/// Count owned regular `.mcap.tmp` entries in `out_dir` (same scope as startup
/// recovery; symlinks/foreign files are not diagnosable slice artifacts).
pub fn stale_slice_temp_count(out_dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(out_dir) else { return 0 };
    rd.flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().map(|n| n.to_string_lossy().ends_with(TMP_SUFFIX)).unwrap_or(false)
        })
        .filter(|p| is_owned_regular_file(p))
        .count()
}

/// Recover/quarantine every owned regular `*.mcap.tmp` in `out_dir`.
/// Must run before new slices are created (single-instance startup window).
pub fn recover_stale_slice_temps(out_dir: &Path) -> RecoveryReport {
    let mut report = RecoveryReport::default();
    let Ok(rd) = std::fs::read_dir(out_dir) else { return report };
    let mut sources: Vec<PathBuf> = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(RECOVERING_TMP_SUFFIX) {
            // A killed recovery leaves only this derived partial copy; the source
            // .mcap.tmp is still present and will be recovered fresh below.
            if is_owned_regular_file(&path) {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }
        if name.ends_with(TMP_SUFFIX) && is_owned_regular_file(&path) {
            sources.push(path);
        }
    }
    sources.sort();
    for source in sources {
        let bytes = std::fs::metadata(&source).map(|m| m.len()).unwrap_or(0);
        match recover_source(&source) {
            Ok(recovered) => {
                let _ = std::fs::remove_file(&source);
                let _ = fsync_directory(out_dir);
                report.recovered.push(recovered);
            }
            Err(_reason) => match quarantine_file(out_dir, &source) {
                Ok(destination) => {
                    report.quarantined.push(QuarantinedSlice { source, destination, bytes })
                }
                Err(error) => report.failed.push(RecoveryFailure { source, error }),
            },
        }
    }
    report
}

#[cfg(test)]
mod tests;
