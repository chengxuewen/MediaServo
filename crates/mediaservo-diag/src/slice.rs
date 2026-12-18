//! mcap slice writer (B2-1, diag-blackbox §1.6.3 implementation design).
//!
//! Thin wrapper over `mcap::Writer` encoding the plan's rulings:
//! - LZ4-only compression (W2=A; zstd C-binding excluded at Cargo level)
//! - 256 KiB target chunk size (Z3: IO batching, not loss boundary)
//! - chunk CRCs on (Z3, mcap default — restated for intent)
//! - current slice lives as `<name>.mcap.tmp` while open (DDS Recorder
//!   semantics: unclosed slices are not readable); closing = finish() →
//!   fsync(file) → rename → fsync(dir)
//!
//! The flush/fsync thread split (W1=A) is *outside* this module: callers run
//! `Writer::flush()` from their ingest loop and fsync on their own schedule.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mcap::{Compression, WriteOptions};

use crate::foxglove_log::{
    FOXGLOVE_LOG_SCHEMA, FOXGLOVE_LOG_SCHEMA_ENCODING, FOXGLOVE_LOG_SCHEMA_NAME,
};

/// Target uncompressed chunk size (Z3 ruling: 256 KiB).
const CHUNK_TARGET_BYTES: u64 = 256 * 1024;

/// `fsync` a directory entry (persists create/rename across power loss).
pub(crate) fn fsync_directory(dir: &Path) -> std::io::Result<()> {
    let f = File::open(dir)?;
    f.sync_all()
}

/// Periodic-fsync interval from runtime seconds (`0` = disabled).
pub fn periodic_sync_interval(secs: u64) -> Option<Duration> {
    (secs > 0).then(|| Duration::from_secs(secs))
}

/// Whether a periodic sync is due at `now`.
pub fn periodic_sync_due(interval: Option<Duration>, last: Instant, now: Instant) -> bool {
    interval.is_some_and(|i| now.saturating_duration_since(last) >= i)
}

#[derive(Clone, Copy)]
struct SyncFns {
    data: fn(&File) -> std::io::Result<()>,
    all: fn(&File) -> std::io::Result<()>,
    dir: fn(&Path) -> std::io::Result<()>,
}

fn real_sync_data(file: &File) -> std::io::Result<()> {
    file.sync_data()
}
fn real_sync_all(file: &File) -> std::io::Result<()> {
    file.sync_all()
}
fn real_sync_dir(path: &Path) -> std::io::Result<()> {
    fsync_directory(path)
}

impl Default for SyncFns {
    fn default() -> Self {
        Self { data: real_sync_data, all: real_sync_all, dir: real_sync_dir }
    }
}

/// One mcap slice on disk: open (`.tmp`) or closed (readable).
pub struct SliceWriter {
    writer: Option<mcap::Writer<BufWriter<File>>>,
    /// Path WITHOUT the `.tmp` suffix — where the slice lands once closed.
    final_path: PathBuf,
    /// The `.tmp` path currently open.
    tmp_path: PathBuf,
    /// Handle to the same tmp file for periodic `sync_data()`.
    sync_file: File,
    sync: SyncFns,
}

/// Slice-level metadata context (O47 step ①): the metadata map and optional
/// single attachment snapshot written at slice creation.
#[derive(Debug, Clone, Default)]
pub struct SliceMeta {
    pub metadata: BTreeMap<String, String>,
    /// (name, media_type, data) — e.g. the redacted `host.yaml` snapshot.
    pub attachment: Option<(String, String, Vec<u8>)>,
}

impl SliceMeta {
    /// Write the metadata + attachment into an open slice; failures bubble up
    /// as observable `SliceError`s (callers log, never panic).
    pub fn write_into(&self, writer: &mut SliceWriter, log_time_ns: u64) -> Result<(), SliceError> {
        if !self.metadata.is_empty() {
            writer.write_metadata(crate::metadata::HOST_METADATA_NAME, &self.metadata)?;
        }
        if let Some((name, media_type, data)) = &self.attachment {
            writer.attach(name, media_type, data, log_time_ns, log_time_ns)?;
        }
        Ok(())
    }
}

/// Errors from slice writing. Kept as a plain enum: the diag process treats
/// these as observable degradation, not panics (capability-predicate rule).
#[derive(Debug, thiserror::Error)]
pub enum SliceError {
    #[error("mcap write failed: {0}")]
    Mcap(#[from] mcap::McapError),
    #[error("io failed on {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
}

impl SliceError {
    fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io { path: path.into(), source }
    }
}

impl SliceWriter {
    /// Open a new slice at `final_path` — writes go to `final_path.tmp`
    /// until [`Self::close`] renames it into place.
    pub fn create(final_path: &Path) -> Result<Self, SliceError> {
        Self::create_with_sync(final_path, SyncFns::default())
    }

    fn create_with_sync(final_path: &Path, sync: SyncFns) -> Result<Self, SliceError> {
        let mut tmp_path = final_path.as_os_str().to_owned();
        tmp_path.push(".tmp");
        let tmp_path = PathBuf::from(tmp_path);
        let parent =
            final_path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent).map_err(|e| SliceError::io(parent, e))?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_path)
            .map_err(|e| SliceError::io(&tmp_path, e))?;
        let sync_file = file.try_clone().map_err(|e| SliceError::io(&tmp_path, e))?;
        let writer = WriteOptions::new()
            .chunk_size(Some(CHUNK_TARGET_BYTES))
            .compression(Some(Compression::Lz4))
            .create(BufWriter::new(file))?;
        if let Err(e) = (sync.dir)(parent) {
            drop(writer);
            let _ = std::fs::remove_file(&tmp_path);
            return Err(SliceError::io(parent, e));
        }
        Ok(Self {
            writer: Some(writer),
            final_path: final_path.to_path_buf(),
            tmp_path,
            sync_file,
            sync,
        })
    }

    /// Register a channel (schemaless JSON payloads, no schema — ruling 5=A + §1.5).
    /// Foxglove expects message_encoding `json` with schema_id 0.
    pub fn add_channel(&mut self, topic: &str) -> Result<u16, SliceError> {
        let w = self.writer.as_mut().expect("slice closed twice");
        let id = w.add_channel(0, topic, "json", &Default::default())?;
        Ok(id)
    }

    /// Register a log channel (normally `/diag/log`) carrying `foxglove.Log` JSON.
    pub fn add_log_channel(&mut self, topic: &str) -> Result<u16, SliceError> {
        let w = self.writer.as_mut().expect("slice closed twice");
        let schema_id = w.add_schema(
            FOXGLOVE_LOG_SCHEMA_NAME,
            FOXGLOVE_LOG_SCHEMA_ENCODING,
            FOXGLOVE_LOG_SCHEMA.as_bytes(),
        )?;
        let id = w.add_channel(schema_id, topic, "json", &Default::default())?;
        Ok(id)
    }

    /// Write one JSON payload as a message on a known channel.
    pub fn write_message(
        &mut self,
        channel_id: u16,
        log_time_ns: u64,
        payload: &[u8],
    ) -> Result<(), SliceError> {
        let w = self.writer.as_mut().expect("slice closed twice");
        w.write_to_known_channel(
            &mcap::records::MessageHeader {
                channel_id,
                sequence: 0,
                log_time: log_time_ns,
                publish_time: log_time_ns,
            },
            payload,
        )?;
        Ok(())
    }

    /// Write one mcap Metadata record (O47 step ①).
    pub fn write_metadata(
        &mut self,
        name: &str,
        metadata: &BTreeMap<String, String>,
    ) -> Result<(), SliceError> {
        let w = self.writer.as_mut().expect("slice closed twice");
        w.write_metadata(&mcap::records::Metadata {
            name: name.to_string(),
            metadata: metadata.clone(),
        })?;
        Ok(())
    }

    /// Attach one blob (O47 step ① config snapshot / version manifest).
    pub fn attach(
        &mut self,
        name: &str,
        media_type: &str,
        data: &[u8],
        log_time_ns: u64,
        create_time_ns: u64,
    ) -> Result<(), SliceError> {
        let w = self.writer.as_mut().expect("slice closed twice");
        w.attach(&mcap::Attachment {
            log_time: log_time_ns,
            create_time: create_time_ns,
            name: name.to_string(),
            media_type: media_type.to_string(),
            data: std::borrow::Cow::Borrowed(data),
        })?;
        Ok(())
    }

    /// Close the slice: finish() → fsync(file) → rename → fsync(dir).
    /// After this the file at `final_path` is readable (Z2 hard gate:
    /// closed slices 100% readable).
    pub fn close(&mut self) -> Result<(), SliceError> {
        let mut writer = self.writer.take().expect("slice closed twice");
        writer.finish()?;
        // finish() consumes the mcap writer + its BufWriter; the cloned handle
        // persists the flushed bytes to the tail file before rename.
        drop(writer);
        (self.sync.all)(&self.sync_file).map_err(|e| SliceError::io(&self.tmp_path, e))?;

        std::fs::rename(&self.tmp_path, &self.final_path)
            .map_err(|e| SliceError::io(&self.final_path, e))?;
        // fsync the directory so the rename itself survives power loss
        // (ext4/f2fs both require this; plan §1.6.6).
        let parent = self
            .final_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        (self.sync.dir)(parent).map_err(|e| SliceError::io(&self.final_path, e))?;
        Ok(())
    }

    /// Periodically persist the current open slice (after `seal_chunk`).
    pub fn sync_data(&mut self) -> Result<(), SliceError> {
        if self.writer.is_none() {
            return Ok(());
        }
        (self.sync.data)(&self.sync_file).map_err(|e| SliceError::io(&self.tmp_path, e))
    }

    /// The closed-slice destination path.
    pub fn final_path(&self) -> &Path {
        &self.final_path
    }

    /// The open-slice temp path.
    pub fn tmp_path(&self) -> &Path {
        &self.tmp_path
    }

    /// Current on-disk size of the open slice, in bytes (ruling 22=A: the
    /// size half of "close by duration OR size, whichever first").
    ///
    /// One `stat` on a known path, not a directory scan — the §1.10
    /// performance gate forbids periodic directory walks, not this. Returns 0
    /// when the file is not there yet (harmless: duration still closes it).
    pub fn current_size_bytes(&self) -> u64 {
        std::fs::metadata(&self.tmp_path).map(|m| m.len()).unwrap_or(0)
    }

    /// Periodic chunk seal + kernel flush from the ingest loop (Z3: flush
    /// every 1s keeps process-crash loss bounded; mcap flush() closes the
    /// current chunk so readers can stream up to here).
    pub fn seal_chunk(&mut self) -> Result<(), SliceError> {
        let w = self.writer.as_mut().expect("slice closed twice");
        w.flush()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "diag-slice-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn closed_slice_is_readable_by_official_reader() {
        let dir = temp_dir();
        let path = dir.join("slice.mcap");
        let mut sw = SliceWriter::create(&path).unwrap();
        let ch = sw.add_channel("/diag/system").unwrap();
        for i in 0..100u64 {
            let payload = format!("{{\"n\":{i}}}");
            sw.write_message(ch, 1_700_000_000_000_000_000 + i * 1_000_000, payload.as_bytes())
                .unwrap();
        }
        sw.close().unwrap();

        // Z2 hard gate: closed slice 100% readable — read back with the
        // official MessageReader and count messages.
        let file = std::fs::File::open(&path).unwrap();
        let reader = mcap::io::MessageReader::new(std::io::BufReader::new(file));
        let count = reader.into_iter().filter(Result::is_ok).count();
        assert_eq!(count, 100);

        // Foxglove schemaless JSON contract: message_encoding `json`, schema_id 0.
        let bytes = std::fs::read(&path).unwrap();
        let summary = mcap::read::Summary::read(&bytes).unwrap().unwrap();
        let channel = summary.channels.values().next().unwrap();
        assert_eq!(channel.message_encoding, "json");
        assert!(channel.schema.is_none());
        assert!(summary.schemas.is_empty());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn log_channel_carries_foxglove_log_schema() {
        let dir = temp_dir();
        let path = dir.join("log.mcap");
        let mut sw = SliceWriter::create(&path).unwrap();
        let ch = sw.add_log_channel(crate::foxglove_log::FOXGLOVE_LOG_CHANNEL).unwrap();
        sw.write_message(
            ch,
            1_000,
            br#"{"timestamp":{"sec":1,"nsec":0},"level":2,"message":"hi","name":"agent","file":"","line":0}"#,
        )
        .unwrap();
        sw.close().unwrap();

        let bytes = std::fs::read(&path).unwrap();
        let summary = mcap::read::Summary::read(&bytes).unwrap().unwrap();
        assert_eq!(summary.schemas.len(), 1);
        let schema = summary.schemas.values().next().unwrap();
        assert_eq!(schema.name, "foxglove.Log");
        assert_eq!(schema.encoding, "jsonschema");
        let parsed: serde_json::Value = serde_json::from_slice(schema.data.as_ref()).unwrap();
        assert_eq!(parsed["title"], "foxglove.Log");
        let channel = summary.channels.values().next().unwrap();
        assert_eq!(channel.message_encoding, "json");
        let channel_schema = channel.schema.as_ref().expect("schema must be linked");
        assert_eq!(channel_schema.name, "foxglove.Log");
        assert_eq!(channel_schema.encoding, "jsonschema");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tmp_slice_not_at_final_path_until_close() {
        let dir = temp_dir();
        let path = dir.join("slice.mcap");
        let mut sw = SliceWriter::create(&path).unwrap();
        let ch = sw.add_channel("/diag/gpu").unwrap();
        sw.write_message(ch, 1_700_000_000_000_000_000, b"{}").unwrap();
        // While open: payload sits under .tmp, final path absent.
        assert!(!path.exists());
        assert!(sw.tmp_path().exists());
        sw.seal_chunk().unwrap();
        sw.close().unwrap();
        assert!(path.exists());
        assert!(!sw.tmp_path().exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn slice_carries_metadata_and_attachment() {
        let dir = temp_dir();
        let path = dir.join("slice-meta.mcap");
        let mut sw = SliceWriter::create(&path).unwrap();
        let mut fields = BTreeMap::new();
        fields.insert("io_semantics".to_string(), "block_layer_excl_page_cache".to_string());
        let meta = SliceMeta {
            metadata: fields,
            attachment: Some((
                crate::metadata::CONFIG_ATTACHMENT_NAME.to_string(),
                crate::metadata::CONFIG_ATTACHMENT_MEDIA_TYPE.to_string(),
                b"sources: []\n".to_vec(),
            )),
        };
        meta.write_into(&mut sw, 123).unwrap();
        sw.close().unwrap();

        let bytes = std::fs::read(&path).unwrap();
        let summary = mcap::read::Summary::read(&bytes).unwrap().unwrap();
        assert_eq!(summary.metadata_indexes.len(), 1);
        assert_eq!(summary.attachment_indexes.len(), 1);
        let md = mcap::read::metadata(&bytes, &summary.metadata_indexes[0]).unwrap();
        assert_eq!(md.name, crate::metadata::HOST_METADATA_NAME);
        assert_eq!(
            md.metadata.get("io_semantics").map(String::as_str),
            Some("block_layer_excl_page_cache")
        );
        let att = mcap::read::attachment(&bytes, &summary.attachment_indexes[0]).unwrap();
        assert_eq!(att.name, crate::metadata::CONFIG_ATTACHMENT_NAME);
        assert_eq!(att.data.as_ref(), b"sources: []\n");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn create_dir_fsync_failure_returns_error_without_open_writer() {
        fn fail_dir(_: &Path) -> std::io::Result<()> {
            Err(std::io::Error::other("simulated dir fsync failure"))
        }
        let dir = temp_dir();
        let path = dir.join("slice.mcap");
        let sync = SyncFns { dir: fail_dir, ..SyncFns::default() };
        let err = SliceWriter::create_with_sync(&path, sync).err().expect("must fail");
        assert!(matches!(err, SliceError::Io { .. }), "{err:?}");
        assert!(!path.exists());
        assert!(!path.with_extension("mcap.tmp").exists(), "half-open tmp must be removed");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn periodic_sync_seam_and_disabled_interval() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static DATA_CALLS: AtomicUsize = AtomicUsize::new(0);
        static ALL_CALLS: AtomicUsize = AtomicUsize::new(0);
        fn count_data(_: &File) -> std::io::Result<()> {
            DATA_CALLS.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn count_all(_: &File) -> std::io::Result<()> {
            ALL_CALLS.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        DATA_CALLS.store(0, Ordering::SeqCst);
        ALL_CALLS.store(0, Ordering::SeqCst);
        let dir = temp_dir();
        let path = dir.join("sync.mcap");
        let sync = SyncFns { data: count_data, all: count_all, ..SyncFns::default() };
        let mut sw = SliceWriter::create_with_sync(&path, sync).unwrap();
        let ch = sw.add_channel("/diag/system").unwrap();
        sw.write_message(ch, 1, b"{}").unwrap();
        sw.seal_chunk().unwrap();
        sw.sync_data().unwrap();
        sw.sync_data().unwrap();
        assert_eq!(DATA_CALLS.load(Ordering::SeqCst), 2);
        sw.close().unwrap();
        assert_eq!(ALL_CALLS.load(Ordering::SeqCst), 1, "close uses sync_all once");
        assert_eq!(DATA_CALLS.load(Ordering::SeqCst), 2, "close does not double-sync data");

        let now = Instant::now();
        let last = now - Duration::from_secs(2);
        assert!(periodic_sync_due(periodic_sync_interval(1), last, now));
        assert!(!periodic_sync_due(periodic_sync_interval(5), last, now));
        assert!(!periodic_sync_due(periodic_sync_interval(0), last, now), "0 disables");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn seal_chunk_keeps_slice_appendable() {
        let dir = temp_dir();
        let path = dir.join("slice.mcap");
        let mut sw = SliceWriter::create(&path).unwrap();
        let ch = sw.add_channel("/diag/system").unwrap();
        sw.write_message(ch, 1, b"{}").unwrap();
        sw.seal_chunk().unwrap();
        // After a seal the writer must still accept writes (new chunk).
        sw.write_message(ch, 2, b"{}").unwrap();
        sw.close().unwrap();
        let file = std::fs::File::open(&path).unwrap();
        let reader = mcap::io::MessageReader::new(std::io::BufReader::new(file));
        assert_eq!(reader.into_iter().filter(Result::is_ok).count(), 2);
        std::fs::remove_dir_all(&dir).ok();
    }
}
