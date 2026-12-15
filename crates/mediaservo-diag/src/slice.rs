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

use mcap::{Compression, WriteOptions};

/// Target uncompressed chunk size (Z3 ruling: 256 KiB).
const CHUNK_TARGET_BYTES: u64 = 256 * 1024;

/// One mcap slice on disk: open (`.tmp`) or closed (readable).
pub struct SliceWriter {
    writer: Option<mcap::Writer<BufWriter<File>>>,
    /// Path WITHOUT the `.tmp` suffix — where the slice lands once closed.
    final_path: PathBuf,
    /// The `.tmp` path currently open.
    tmp_path: PathBuf,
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
        let mut tmp_path = final_path.as_os_str().to_owned();
        tmp_path.push(".tmp");
        let tmp_path = PathBuf::from(tmp_path);
        if let Some(parent) = final_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| SliceError::io(parent, e))?;
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_path)
            .map_err(|e| SliceError::io(&tmp_path, e))?;
        let writer = WriteOptions::new()
            .chunk_size(Some(CHUNK_TARGET_BYTES))
            .compression(Some(Compression::Lz4))
            .create(BufWriter::new(file))?;
        Ok(Self { writer: Some(writer), final_path: final_path.to_path_buf(), tmp_path })
    }

    /// Register a channel (JSON payloads, no schema — ruling 5=A + §1.5).
    pub fn add_channel(&mut self, topic: &str) -> Result<u16, SliceError> {
        let w = self.writer.as_mut().expect("slice closed twice");
        let id = w.add_channel(0, topic, "application/json", &Default::default())?;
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
        // finish() dropped the BufWriter into the File? No — finish consumes
        // the Writer<'_, BufWriter<File>> by value and flushes it; recover the
        // underlying File via the writer's target is not exposed. Instead we
        // reopen the tmp file for fsync + rename.
        drop(writer);

        // fsync the .tmp file before rename (must use a fresh handle; the
        // mcap writer's BufWriter went out with finish()).
        let f = File::open(&self.tmp_path).map_err(|e| SliceError::io(&self.tmp_path, e))?;
        f.sync_all().map_err(|e| SliceError::io(&self.tmp_path, e))?;
        drop(f);

        std::fs::rename(&self.tmp_path, &self.final_path)
            .map_err(|e| SliceError::io(&self.final_path, e))?;
        // fsync the directory so the rename itself survives power loss
        // (ext4/f2fs both require this; plan §1.6.6).
        let dir = File::open(self.final_path.parent().unwrap_or_else(|| Path::new(".")))
            .map_err(|e| SliceError::io(self.final_path.clone(), e))?;
        dir.sync_all().map_err(|e| SliceError::io(self.final_path.clone(), e))?;
        Ok(())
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
