//! Crash-safe file replacement and bounded reads with backup fallback.
//!
//! Writes stage a temporary file in the destination directory, sync it, keep
//! the previous destination as `<name>.previous`, then rename into place and
//! sync the parent directory (Unix). Unchanged content is not rewritten.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use serde::Serialize;

use crate::error::PlatformError;

/// Prefix reserved for our temporary files. Cleanup only touches this prefix.
pub const TEMP_PREFIX: &str = ".chess-tmp-";
const MAX_CLEANUP_ENTRIES: usize = 10_000;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteOutcome {
    Written,
    /// Destination already contained exactly these bytes; nothing was touched.
    Unchanged,
}

/// Sidecar copy of the previous regular file version.
pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".previous");
    PathBuf::from(name)
}

fn parent_dir(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

struct StagedFile {
    path: PathBuf,
    file: Option<File>,
    armed: bool,
}

impl StagedFile {
    fn create(
        parent: &Path,
        purpose: &str,
        private: bool,
    ) -> Result<Self, PlatformError> {
        fs::create_dir_all(parent).map_err(|e| PlatformError::io(parent, e))?;
        for _ in 0..64 {
            let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let name = format!("{TEMP_PREFIX}{}-{seq}-{purpose}", std::process::id());
            let path = parent.join(name);
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            // Token-bearing files are created private from the very first byte.
            #[cfg(unix)]
            if private {
                options.mode(0o600);
            }
            #[cfg(not(unix))]
            let _ = private;
            match options.open(&path) {
                Ok(file) => {
                    return Ok(Self {
                        path,
                        file: Some(file),
                        armed: true,
                    })
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(PlatformError::io(&path, e)),
            }
        }
        Err(PlatformError::io(
            parent,
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "could not allocate a unique temporary file",
            ),
        ))
    }

    fn file_mut(&mut self) -> &mut File {
        self.file.as_mut().expect("staged file is open")
    }

    fn persist(mut self, destination: &Path) -> Result<(), PlatformError> {
        drop(self.file.take());
        fs::rename(&self.path, destination)
            .map_err(|e| PlatformError::io(destination, e))?;
        self.armed = false;
        Ok(())
    }
}

impl Drop for StagedFile {
    fn drop(&mut self) {
        drop(self.file.take());
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn sync_parent(parent: &Path) -> Result<(), PlatformError> {
    #[cfg(unix)]
    {
        let dir = File::open(parent).map_err(|e| PlatformError::io(parent, e))?;
        dir.sync_all().map_err(|e| PlatformError::io(parent, e))?;
    }
    #[cfg(not(unix))]
    {
        let _ = parent;
    }
    Ok(())
}

fn file_equals(path: &Path, bytes: &[u8]) -> Result<bool, PlatformError> {
    let meta = fs::metadata(path).map_err(|e| PlatformError::io(path, e))?;
    if meta.len() != bytes.len() as u64 {
        return Ok(false);
    }
    let mut file = File::open(path).map_err(|e| PlatformError::io(path, e))?;
    let mut buffer = [0u8; 64 * 1024];
    let mut offset = 0usize;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| PlatformError::io(path, e))?;
        if read == 0 {
            return Ok(offset == bytes.len());
        }
        if offset + read > bytes.len() || bytes[offset..offset + read] != buffer[..read] {
            return Ok(false);
        }
        offset += read;
    }
}

fn backup_existing(
    source: &Path,
    destination: &Path,
    forced_mode: Option<u32>,
) -> Result<(), PlatformError> {
    if destination.exists() {
        let meta = fs::metadata(destination).map_err(|e| PlatformError::io(destination, e))?;
        if !meta.is_file() {
            return Err(PlatformError::io(
                destination,
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "backup path exists and is not a regular file",
                ),
            ));
        }
    }
    let parent = parent_dir(destination);
    let mut staged = StagedFile::create(parent, "backup", forced_mode.is_some())?;
    {
        let temp_path = staged.path.clone();
        let mut input = File::open(source).map_err(|e| PlatformError::io(source, e))?;
        let output = staged.file_mut();
        io::copy(&mut input, output).map_err(|e| PlatformError::io(source, e))?;
        output.sync_all().map_err(|e| PlatformError::io(&temp_path, e))?;
    }
    #[cfg(unix)]
    if let Some(mode) = forced_mode {
        fs::set_permissions(&staged.path, fs::Permissions::from_mode(mode))
            .map_err(|e| PlatformError::io(&staged.path, e))?;
    } else if let Ok(meta) = fs::metadata(source) {
        let _ = fs::set_permissions(&staged.path, meta.permissions());
    }
    #[cfg(not(unix))]
    {
        let _ = forced_mode;
        if let Ok(meta) = fs::metadata(source) {
            let _ = fs::set_permissions(&staged.path, meta.permissions());
        }
    }
    staged.persist(destination)?;
    Ok(())
}

/// Atomically replaces `path` with `bytes`.
///
/// Does nothing when the destination already contains the same bytes. On
/// success the previous destination is retained at [`backup_path`]. On failure
/// the destination is unchanged and temporary files are removed.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<WriteOutcome, PlatformError> {
    atomic_write_with_mode(path, bytes, None)
}

/// Atomically writes `bytes`, optionally forcing a Unix permission mode on the
/// destination and its `.previous` backup (for example `0o600` for settings
/// containing account tokens). On other platforms `mode` is ignored.
pub fn atomic_write_with_mode(
    path: &Path,
    bytes: &[u8],
    mode: Option<u32>,
) -> Result<WriteOutcome, PlatformError> {
    let parent = parent_dir(path);
    fs::create_dir_all(parent).map_err(|e| PlatformError::io(parent, e))?;

    let existing_permissions = match fs::symlink_metadata(path) {
        Ok(meta) => {
            if !meta.file_type().is_file() {
                return Err(PlatformError::io(
                    path,
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "destination exists and is not a regular file",
                    ),
                ));
            }
            if file_equals(path, bytes)? {
                return Ok(WriteOutcome::Unchanged);
            }
            Some(meta.permissions())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(PlatformError::io(path, e)),
    };

    let mut staged = StagedFile::create(parent, "write", mode.is_some())?;
    {
        let temp_path = staged.path.clone();
        let file = staged.file_mut();
        file.write_all(bytes)
            .map_err(|e| PlatformError::io(&temp_path, e))?;
        file.sync_all()
            .map_err(|e| PlatformError::io(&temp_path, e))?;
    }
    #[cfg(unix)]
    if let Some(mode) = mode {
        fs::set_permissions(&staged.path, fs::Permissions::from_mode(mode))
            .map_err(|e| PlatformError::io(&staged.path, e))?;
    } else if let Some(permissions) = existing_permissions {
        fs::set_permissions(&staged.path, permissions)
            .map_err(|e| PlatformError::io(&staged.path, e))?;
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
        if let Some(permissions) = existing_permissions {
            fs::set_permissions(&staged.path, permissions)
                .map_err(|e| PlatformError::io(&staged.path, e))?;
        }
    }

    if path.is_file() {
        backup_existing(path, &backup_path(path), mode)?;
    }
    staged.persist(path)?;
    sync_parent(parent)?;
    Ok(WriteOutcome::Written)
}

fn files_equal(source: &Path, destination: &Path) -> Result<bool, PlatformError> {
    let source_len = fs::metadata(source)
        .map_err(|e| PlatformError::io(source, e))?
        .len();
    let dest_len = fs::metadata(destination)
        .map_err(|e| PlatformError::io(destination, e))?
        .len();
    if source_len != dest_len {
        return Ok(false);
    }
    let mut source_file = File::open(source).map_err(|e| PlatformError::io(source, e))?;
    let mut dest_file = File::open(destination).map_err(|e| PlatformError::io(destination, e))?;
    let mut source_buf = [0u8; 64 * 1024];
    let mut dest_buf = [0u8; 64 * 1024];
    loop {
        let source_read = read_filled(&mut source_file, &mut source_buf)
            .map_err(|e| PlatformError::io(source, e))?;
        let dest_read = read_filled(&mut dest_file, &mut dest_buf)
            .map_err(|e| PlatformError::io(destination, e))?;
        if source_read != dest_read
            || source_buf[..source_read] != dest_buf[..dest_read]
        {
            return Ok(false);
        }
        if source_read == 0 {
            return Ok(true);
        }
    }
}

fn read_filled(file: &mut File, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0usize;
    while filled < buffer.len() {
        let read = file.read(&mut buffer[filled..])?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    Ok(filled)
}

/// Atomically replaces `destination` with a streaming copy of `source`,
/// retaining the previous destination at [`backup_path`]. Used for large update
/// artifacts/AppImages so they are never loaded into memory. If the bytes are
/// unchanged, a forced Unix permission mode is still applied without rotating
/// the backup.
pub fn atomic_copy_file(
    source: &Path,
    destination: &Path,
    mode: Option<u32>,
) -> Result<WriteOutcome, PlatformError> {
    let parent = parent_dir(destination);
    fs::create_dir_all(parent).map_err(|e| PlatformError::io(parent, e))?;
    let existing_permissions = match fs::symlink_metadata(destination) {
        Ok(meta) => {
            if !meta.file_type().is_file() {
                return Err(PlatformError::io(
                    destination,
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "destination exists and is not a regular file",
                    ),
                ));
            }
            if files_equal(source, destination)? {
                #[cfg(unix)]
                if let Some(mode) = mode {
                    fs::set_permissions(destination, fs::Permissions::from_mode(mode))
                        .map_err(|e| PlatformError::io(destination, e))?;
                }
                #[cfg(not(unix))]
                let _ = mode;
                return Ok(WriteOutcome::Unchanged);
            }
            Some(meta.permissions())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(PlatformError::io(destination, e)),
    };

    let mut staged = StagedFile::create(parent, "copy", mode.is_some())?;
    {
        let temp_path = staged.path.clone();
        let mut input = File::open(source).map_err(|e| PlatformError::io(source, e))?;
        let output = staged.file_mut();
        io::copy(&mut input, output).map_err(|e| PlatformError::io(source, e))?;
        output
            .sync_all()
            .map_err(|e| PlatformError::io(&temp_path, e))?;
    }
    #[cfg(unix)]
    if let Some(mode) = mode {
        fs::set_permissions(&staged.path, fs::Permissions::from_mode(mode))
            .map_err(|e| PlatformError::io(&staged.path, e))?;
    } else if let Some(permissions) = existing_permissions {
        fs::set_permissions(&staged.path, permissions)
            .map_err(|e| PlatformError::io(&staged.path, e))?;
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
        if let Some(permissions) = existing_permissions {
            fs::set_permissions(&staged.path, permissions)
                .map_err(|e| PlatformError::io(&staged.path, e))?;
        }
    }
    if destination.is_file() {
        backup_existing(destination, &backup_path(destination), mode)?;
    }
    staged.persist(destination)?;
    sync_parent(parent)?;
    Ok(WriteOutcome::Written)
}

/// Serializes `value` as pretty JSON and writes it atomically.
pub fn atomic_write_json<T: Serialize>(
    path: &Path,
    value: &T,
) -> Result<WriteOutcome, PlatformError> {
    atomic_write_json_with_mode(path, value, None)
}

/// Pretty JSON variant with an optional forced Unix permission mode.
pub fn atomic_write_json_with_mode<T: Serialize>(
    path: &Path,
    value: &T,
    mode: Option<u32>,
) -> Result<WriteOutcome, PlatformError> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    atomic_write_with_mode(path, &bytes, mode)
}

/// Reads at most `max_bytes`; larger files fail before allocating their size.
pub fn read_bounded(path: &Path, max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
    let meta = fs::metadata(path).map_err(|e| PlatformError::io(path, e))?;
    if meta.len() > max_bytes as u64 {
        return Err(PlatformError::TooLarge {
            path: path.to_path_buf(),
            limit: max_bytes,
        });
    }
    let file = File::open(path).map_err(|e| PlatformError::io(path, e))?;
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    let mut limited = file.take(max_bytes as u64 + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|e| PlatformError::io(path, e))?;
    if bytes.len() > max_bytes {
        return Err(PlatformError::TooLarge {
            path: path.to_path_buf(),
            limit: max_bytes,
        });
    }
    Ok(bytes)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadResult {
    pub bytes: Vec<u8>,
    /// True when the primary file was missing/invalid and the `.previous`
    /// backup was used.
    pub from_backup: bool,
}

/// Reads `path`, validating it with `validate`. If missing, unreadable,
/// oversized or invalid, falls back to [`backup_path`] with the same limit and
/// validator. Never loads more than `max_bytes`.
pub fn read_with_backup(
    path: &Path,
    max_bytes: usize,
    validate: impl Fn(&[u8]) -> bool,
) -> Result<ReadResult, PlatformError> {
    let mut primary_error: Option<PlatformError> = None;
    match read_bounded(path, max_bytes) {
        Ok(bytes) => {
            if validate(&bytes) {
                return Ok(ReadResult {
                    bytes,
                    from_backup: false,
                });
            }
        }
        Err(error) => primary_error = Some(error),
    }

    let backup = backup_path(path);
    match read_bounded(&backup, max_bytes) {
        Ok(bytes) if validate(&bytes) => Ok(ReadResult {
            bytes,
            from_backup: true,
        }),
        Ok(_) => Err(PlatformError::NoValidCopy {
            path: path.to_path_buf(),
        }),
        Err(error) => {
            if let Some(primary) = primary_error {
                Err(primary)
            } else {
                let _ = error;
                Err(PlatformError::NoValidCopy {
                    path: path.to_path_buf(),
                })
            }
        }
    }
}

/// Removes our stale temporary files in `dir` older than `older_than`.
/// Scan is capped at [`MAX_CLEANUP_ENTRIES`] entries; unrelated files are
/// never touched.
pub fn cleanup_stale_temps(dir: &Path, older_than: Duration) -> Result<usize, PlatformError> {
    let entries = fs::read_dir(dir).map_err(|e| PlatformError::io(dir, e))?;
    let now = SystemTime::now();
    let mut removed = 0usize;
    for (index, entry) in entries.enumerate() {
        if index >= MAX_CLEANUP_ENTRIES {
            break;
        }
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with(TEMP_PREFIX) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let Ok(modified) = meta.modified() else {
            continue;
        };
        let age = now.duration_since(modified).unwrap_or(Duration::ZERO);
        if age >= older_than && fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_names(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| name.starts_with(TEMP_PREFIX))
            .collect()
    }

    #[test]
    fn replacement_preserves_previous_and_unchanged_is_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert_eq!(atomic_write(&path, b"first").unwrap(), WriteOutcome::Written);
        assert_eq!(
            atomic_write(&path, b"second").unwrap(),
            WriteOutcome::Written
        );
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!(fs::read(backup_path(&path)).unwrap(), b"first");

        // Writing the same bytes must not replace the file or rotate the backup.
        assert_eq!(
            atomic_write(&path, b"second").unwrap(),
            WriteOutcome::Unchanged
        );
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!(fs::read(backup_path(&path)).unwrap(), b"first");
        assert!(temp_names(dir.path()).is_empty());
    }

    #[test]
    fn json_writes_include_trailing_newline_and_are_stable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let value = serde_json::json!({"b": 2, "a": 1});
        assert_eq!(
            atomic_write_json(&path, &value).unwrap(),
            WriteOutcome::Written
        );
        let written = fs::read_to_string(&path).unwrap();
        assert!(written.ends_with("}\n"));
        assert_eq!(
            atomic_write_json(&path, &value).unwrap(),
            WriteOutcome::Unchanged
        );
    }

    #[test]
    fn failure_during_backup_leaves_destination_and_cleans_temp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("engines.json");
        atomic_write(&path, b"original").unwrap();
        // A directory at the backup path makes preserving the previous copy
        // fail after the staged file has already been written.
        fs::create_dir(backup_path(&path)).unwrap();

        let error = atomic_write(&path, b"new").unwrap_err();
        assert!(matches!(error, PlatformError::Io { .. }));
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert!(temp_names(dir.path()).is_empty());
    }

    #[test]
    fn destination_that_is_a_directory_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("as-dir");
        fs::create_dir(&path).unwrap();
        assert!(atomic_write(&path, b"data").is_err());
        assert!(temp_names(dir.path()).is_empty());
    }

    #[test]
    fn corrupt_primary_falls_back_to_previous_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        atomic_write(&path, b"{\"version\":1}").unwrap();
        atomic_write(&path, b"{\"version\":2}").unwrap();
        fs::write(&path, b"{truncated").unwrap();

        let result = read_with_backup(&path, 1024, |bytes| {
            serde_json::from_slice::<serde_json::Value>(bytes).is_ok()
        })
        .unwrap();
        assert!(result.from_backup);
        assert_eq!(result.bytes, b"{\"version\":1}");
    }

    #[test]
    fn missing_primary_reads_backup_and_bad_backup_reports_no_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(backup_path(&path), b"{\"ok\":true}").unwrap();
        let result = read_with_backup(&path, 1024, |bytes| {
            serde_json::from_slice::<serde_json::Value>(bytes).is_ok()
        })
        .unwrap();
        assert!(result.from_backup);
        assert_eq!(result.bytes, b"{\"ok\":true}");

        fs::write(backup_path(&path), b"not json").unwrap();
        let error = read_with_backup(&path, 1024, |bytes| {
            serde_json::from_slice::<serde_json::Value>(bytes).is_ok()
        })
        .unwrap_err();
        assert!(matches!(error, PlatformError::NoValidCopy { .. }));
    }

    #[test]
    fn bounded_reads_reject_oversized_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.bin");
        fs::write(&path, vec![0u8; 64]).unwrap();
        let error = read_bounded(&path, 32).unwrap_err();
        assert!(matches!(error, PlatformError::TooLarge { limit: 32, .. }));
        assert_eq!(read_bounded(&path, 64).unwrap().len(), 64);
    }

    #[test]
    fn streaming_copy_replaces_with_backup_and_skips_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("new.bin");
        let dest = dir.path().join("app.bin");
        fs::write(&source, b"v1").unwrap();
        assert_eq!(atomic_copy_file(&source, &dest, None).unwrap(), WriteOutcome::Written);
        assert_eq!(fs::read(&dest).unwrap(), b"v1");
        assert_eq!(atomic_copy_file(&source, &dest, None).unwrap(), WriteOutcome::Unchanged);
        fs::write(&source, b"v2").unwrap();
        assert_eq!(atomic_copy_file(&source, &dest, None).unwrap(), WriteOutcome::Written);
        assert_eq!(fs::read(&dest).unwrap(), b"v2");
        assert_eq!(fs::read(backup_path(&dest)).unwrap(), b"v1");
    }

    #[cfg(unix)]
    #[test]
    fn forced_mode_keeps_token_files_private_primary_and_backup() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            atomic_write_with_mode(&path, b"new", Some(0o600)).unwrap(),
            WriteOutcome::Written
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(backup_path(&path))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }

    #[test]
    fn stale_temp_cleanup_only_touches_our_prefix_and_threshold() {
        let dir = tempfile::tempdir().unwrap();
        let ours = dir.path().join(format!("{TEMP_PREFIX}100-0-write"));
        let foreign = dir.path().join("other.tmp");
        fs::write(&ours, b"x").unwrap();
        fs::write(&foreign, b"x").unwrap();

        // Fresh temp file is retained by a one-hour threshold.
        assert_eq!(
            cleanup_stale_temps(dir.path(), Duration::from_secs(3600)).unwrap(),
            0
        );
        assert!(ours.exists());

        assert_eq!(cleanup_stale_temps(dir.path(), Duration::ZERO).unwrap(), 1);
        assert!(!ours.exists());
        assert!(foreign.exists());
    }
}
