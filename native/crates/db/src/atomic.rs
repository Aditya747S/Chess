//! Crash-safety helpers for publishing database files.
//!
//! Conventions match `platform::atomic`: stage a file in the destination
//! directory, sync it, keep the previous regular file as `<name>.previous`,
//! rename into place and sync the parent directory on Unix. This crate has no
//! dependency on `platform` so the database layer stays independently usable.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use crate::{DbError, Result};

/// Sidecar copy of the previous regular file version (`<name>.previous`).
pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".previous");
    PathBuf::from(name)
}

pub(crate) fn parent_dir(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

#[cfg_attr(not(feature = "duckdb"), allow(dead_code))]
pub(crate) fn sync_file(path: &Path) -> Result<()> {
    OpenOptions::new()
        .write(true)
        .open(path)
        .and_then(|file| file.sync_all())
        .map_err(DbError::Io)
}

pub(crate) fn sync_parent(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        let dir = File::open(dir)?;
        dir.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
    Ok(())
}

/// Publish a complete temporary file only when the destination does not exist.
#[cfg_attr(not(feature = "duckdb"), allow(dead_code))]
pub(crate) fn publish_new_file(working: &Path, destination: &Path) -> Result<()> {
    sync_file(working)?;
    tempfile::TempPath::from_path(working.to_path_buf())
        .persist_noclobber(destination)
        .map_err(|error| DbError::Io(error.error))?;
    sync_parent(parent_dir(destination))
}

/// Copy `source` into a synced temporary file and atomically replace `backup`.
pub(crate) fn write_backup_copy(source: &Path, backup: &Path) -> Result<()> {
    let directory = parent_dir(backup);
    fs::create_dir_all(directory)?;
    let mut staged = tempfile::NamedTempFile::new_in(directory)?;
    {
        let mut input = File::open(source)?;
        io::copy(&mut input, staged.as_file_mut())?;
        staged.as_file_mut().sync_all()?;
    }
    if let Ok(meta) = fs::metadata(source) {
        let _ = fs::set_permissions(staged.path(), meta.permissions());
    }
    staged
        .persist(backup)
        .map_err(|error| DbError::Io(error.error))?;
    sync_parent(directory)
}

/// Keep `<destination>.previous` and atomically replace `destination` with
/// `working`. Only used for explicit user operations such as compaction.
#[cfg_attr(not(feature = "duckdb"), allow(dead_code))]
pub(crate) fn replace_with_backup(working: &Path, destination: &Path) -> Result<PathBuf> {
    let backup = backup_path(destination);
    if destination.is_file() {
        write_backup_copy(destination, &backup)?;
    }
    sync_file(working)?;
    tempfile::TempPath::from_path(working.to_path_buf())
        .persist(destination)
        .map_err(|error| DbError::Io(error.error))?;
    sync_parent(parent_dir(destination))?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_copy_and_noclobber_publish_keep_sources() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.bin");
        let backup = backup_path(&source);
        std::fs::write(&source, b"old").unwrap();
        write_backup_copy(&source, &backup).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), b"old");
        assert_eq!(std::fs::read(&backup).unwrap(), b"old");

        let staged = dir.path().join("staged.bin");
        let destination = dir.path().join("new.bin");
        std::fs::write(&staged, b"new").unwrap();
        publish_new_file(&staged, &destination).unwrap();
        assert_eq!(std::fs::read(&destination).unwrap(), b"new");
        assert!(!staged.exists());

        let second = dir.path().join("second.bin");
        std::fs::write(&second, b"again").unwrap();
        assert!(publish_new_file(&second, &destination).is_err());
        assert_eq!(std::fs::read(&destination).unwrap(), b"new");
    }
}
