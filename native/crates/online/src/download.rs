//! Download pipeline ported from v0.3.3 `src-tauri/src/fs.rs` (`download_file`,
//! `save_downloaded_file`, zip/tar/tar.gz extraction) with streaming writes,
//! bounded sizes, cancellation and progress callbacks.

use std::fs::{self, File, OpenOptions};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::read::GzDecoder;

use crate::error::OnlineError;
use crate::http::{CancelToken, DownloadRequest, DownloadSummary, HttpTransport};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    Tar,
    TarGz,
}

/// Archive detection from the URL path, ignoring query/fragment (`fs.rs`).
pub fn archive_kind(url: &str) -> Option<ArchiveKind> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    if path.ends_with(".tar.gz") {
        Some(ArchiveKind::TarGz)
    } else if path.ends_with(".zip") {
        Some(ArchiveKind::Zip)
    } else if path.ends_with(".tar") {
        Some(ArchiveKind::Tar)
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
    /// 0-100, present only when a total size is known (matches `fs.rs`).
    pub percent: Option<f32>,
}

impl DownloadProgress {
    pub fn new(downloaded: u64, total: Option<u64>) -> Self {
        let percent = total.map(|total| {
            if total == 0 {
                100.0
            } else {
                ((downloaded as f32 / total as f32) * 100.0).min(100.0)
            }
        });
        Self {
            downloaded,
            total,
            percent,
        }
    }
}

pub type ProgressCallback<'a> = &'a mut (dyn FnMut(DownloadProgress) + Send);

/// Downloads a plain file by streaming chunks into a temp file in the target
/// directory, then atomically replaces the destination (keeping the previous
/// copy as `<name>.previous`, matching platform persistence safety). Archives
/// are collected up to the configured bound and extracted into `path`.
pub async fn download_file(
    transport: &dyn HttpTransport,
    request: DownloadRequest,
    path: &Path,
    progress: ProgressCallback<'_>,
) -> Result<DownloadSummary, OnlineError> {
    if let Some(kind) = archive_kind(&request.url) {
        let mut bytes = Vec::new();
        let total_hint = request.total_size_hint;
        let summary = {
            let mut sink = |chunk: &[u8]| -> Result<(), OnlineError> {
                bytes.extend_from_slice(chunk);
                if let Some(percent) = DownloadProgress::new(bytes.len() as u64, total_hint).percent {
                    progress(DownloadProgress::new(bytes.len() as u64, total_hint));
                    let _ = percent;
                }
                Ok(())
            };
            transport.download(request, &mut sink).await?
        };
        extract_archive(kind, &bytes, path)?;
        Ok(summary)
    } else {
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
        if let Some(parent) = parent {
            fs::create_dir_all(parent)
                .map_err(|error| OnlineError::Io {
                    path: Some(parent.to_path_buf()),
                    message: error.to_string(),
                })?;
        }
        let temp_path = unique_temp_path(path);
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp_path)
            .map_err(|error| OnlineError::Io {
                path: Some(temp_path.clone()),
                message: error.to_string(),
            })?;
        let total_hint = request.total_size_hint;
        let mut downloaded = 0u64;
        let result: Result<DownloadSummary, OnlineError> = {
            let mut sink = |chunk: &[u8]| -> Result<(), OnlineError> {
                file.write_all(chunk).map_err(|error| OnlineError::Io {
                    path: Some(temp_path.clone()),
                    message: error.to_string(),
                })?;
                downloaded += chunk.len() as u64;
                if total_hint.is_some() {
                    progress(DownloadProgress::new(downloaded, total_hint));
                }
                Ok(())
            };
            transport.download(request, &mut sink).await
        };
        match result {
            Ok(summary) => {
                file.sync_all().map_err(|error| OnlineError::Io {
                    path: Some(temp_path.clone()),
                    message: error.to_string(),
                })?;
                drop(file);
                replace_with_backup(&temp_path, path)?;
                Ok(summary)
            }
            Err(error) => {
                drop(file);
                let _ = fs::remove_file(&temp_path);
                Err(error)
            }
        }
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_temp_path(path: &Path) -> PathBuf {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("download");
    loop {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(
            ".chess-tmp-{}-{seq}-{name}",
            std::process::id()
        ));
        if !candidate.exists() {
            return candidate;
        }
    }
}

fn replace_with_backup(temp: &Path, destination: &Path) -> Result<(), OnlineError> {
    if let Some(parent) = destination.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|error| OnlineError::Io {
            path: Some(parent.to_path_buf()),
            message: error.to_string(),
        })?;
    }
    if destination.is_file() {
        let mut backup_name = destination.as_os_str().to_os_string();
        backup_name.push(".previous");
        let backup = PathBuf::from(backup_name);
        let _ = fs::remove_file(&backup);
        fs::rename(destination, &backup).map_err(|error| OnlineError::Io {
            path: Some(destination.to_path_buf()),
            message: error.to_string(),
        })?;
    }
    fs::rename(temp, destination).map_err(|error| OnlineError::Io {
        path: Some(destination.to_path_buf()),
        message: error.to_string(),
    })
}

/// Downloads a full response body into memory (bounded by the request limit or
/// `MAX_API_RESPONSE_BYTES` style default when the caller set one).
pub async fn download_bytes(
    transport: &dyn HttpTransport,
    request: DownloadRequest,
) -> Result<(Vec<u8>, DownloadSummary), OnlineError> {
    let mut bytes = Vec::new();
    let summary = {
        let mut sink = |chunk: &[u8]| -> Result<(), OnlineError> {
            bytes.extend_from_slice(chunk);
            Ok(())
        };
        transport.download(request, &mut sink).await?
    };
    Ok((bytes, summary))
}

pub async fn download_text(
    transport: &dyn HttpTransport,
    request: DownloadRequest,
) -> Result<(String, DownloadSummary), OnlineError> {
    let (bytes, summary) = download_bytes(transport, request).await?;
    Ok((String::from_utf8_lossy(&bytes).into_owned(), summary))
}

/// Synchronous save helper matching `save_downloaded_file` in `fs.rs` (used
/// after a complete body is available, e.g. tiny updates or tests).
pub fn save_downloaded_file(
    url: &str,
    path: &Path,
    file: Vec<u8>,
) -> Result<(), OnlineError> {
    match archive_kind(url) {
        Some(kind) => extract_archive(kind, &file, path),
        None => {
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent).map_err(|error| OnlineError::Io {
                    path: Some(parent.to_path_buf()),
                    message: error.to_string(),
                })?;
            }
            fs::write(path, file).map_err(|error| OnlineError::Io {
                path: Some(path.to_path_buf()),
                message: error.to_string(),
            })
        }
    }
}

pub fn extract_archive(
    kind: ArchiveKind,
    bytes: &[u8],
    path: &Path,
) -> Result<(), OnlineError> {
    fs::create_dir_all(path).map_err(|error| OnlineError::Io {
        path: Some(path.to_path_buf()),
        message: error.to_string(),
    })?;
    match kind {
        ArchiveKind::Zip => unzip_file(path, bytes),
        ArchiveKind::Tar => {
            let mut archive = tar::Archive::new(Cursor::new(bytes));
            archive.unpack(path).map_err(|error| OnlineError::Archive {
                message: error.to_string(),
            })
        }
        ArchiveKind::TarGz => {
            let decoder = GzDecoder::new(Cursor::new(bytes));
            let mut archive = tar::Archive::new(decoder);
            archive.unpack(path).map_err(|error| OnlineError::Archive {
                message: error.to_string(),
            })
        }
    }
}

fn unzip_file(path: &Path, bytes: &[u8]) -> Result<(), OnlineError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| {
        OnlineError::Archive {
            message: error.to_string(),
        }
    })?;
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).map_err(|error| OnlineError::Archive {
            message: error.to_string(),
        })?;
        let mangled = file.mangled_name().map_err(|error| OnlineError::Archive {
            message: error.to_string(),
        })?;
        let outpath = path.join(mangled);
        let name = file.name().map_err(|error| OnlineError::Archive {
            message: error.to_string(),
        })?;
        if name.ends_with('/') {
            fs::create_dir_all(&outpath).map_err(|error| OnlineError::Io {
                path: Some(outpath.clone()),
                message: error.to_string(),
            })?;
        } else {
            if let Some(parent) = outpath.parent() {
                if !parent.exists() {
                    fs::create_dir_all(parent).map_err(|error| OnlineError::Io {
                        path: Some(parent.to_path_buf()),
                        message: error.to_string(),
                    })?;
                }
            }
            let mut outfile = File::create(&outpath).map_err(|error| OnlineError::Io {
                path: Some(outpath.clone()),
                message: error.to_string(),
            })?;
            std::io::copy(&mut file, &mut outfile).map_err(|error| OnlineError::Io {
                path: Some(outpath.clone()),
                message: error.to_string(),
            })?;
        }
    }
    Ok(())
}

/// Cancellation-aware wrapper used by download-heavy callers.
pub fn cancelled_error(url: &str) -> OnlineError {
    OnlineError::DownloadCancelled {
        url: url.to_owned(),
    }
}

/// Marks a downloaded engine/binary executable (`fs.rs::set_file_as_executable`).
pub fn set_file_as_executable(path: &Path) -> Result<(), OnlineError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let metadata = fs::metadata(path).map_err(|error| OnlineError::Io {
            path: Some(path.to_path_buf()),
            message: error.to_string(),
        })?;
        let mut permissions = metadata.permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).map_err(|error| OnlineError::Io {
            path: Some(path.to_path_buf()),
            message: error.to_string(),
        })?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

pub fn file_exists(path: &Path) -> bool {
    path.exists()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileMetadata {
    pub last_modified: u32,
}

/// `get_file_metadata` from `src-tauri/src/fs.rs`.
pub fn get_file_metadata(path: &Path) -> Result<FileMetadata, OnlineError> {
    let metadata = fs::metadata(path).map_err(|error| OnlineError::Io {
        path: Some(path.to_path_buf()),
        message: error.to_string(),
    })?;
    let modified = metadata.modified().map_err(|error| OnlineError::Io {
        path: Some(path.to_path_buf()),
        message: error.to_string(),
    })?;
    let duration = modified
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map_err(|error| OnlineError::Io {
            path: Some(path.to_path_buf()),
            message: error.to_string(),
        })?;
    Ok(FileMetadata {
        last_modified: duration.as_secs() as u32,
    })
}

/// Optional URL space encoding helper matching `fs.rs` line 41.
pub fn encode_download_url(url: &str) -> String {
    url.replace(' ', "%20")
}

/// Simple checksum hook: current v0.3.3 catalogs and updater metadata do not
/// publish checksums (Tauri updater verifies minisign signatures instead), so
/// the default is a no-op. Callers with a catalog checksum can verify here.
pub fn verify_checksum(
    url: &str,
    bytes: &[u8],
    expected: Option<&str>,
    digest: impl FnOnce(&[u8]) -> String,
) -> Result<(), OnlineError> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let actual = digest(bytes);
    if !actual.eq_ignore_ascii_case(expected) {
        return Err(OnlineError::ChecksumMismatch {
            url: url.to_owned(),
            expected: expected.to_owned(),
            actual,
        });
    }
    Ok(())
}

pub fn cancel_token_is_cancelled(cancel: &CancelToken) -> bool {
    cancel.is_cancelled()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_archive_kinds_ignoring_query_and_fragment() {
        assert_eq!(archive_kind("https://x/file.zip?token=1"), Some(ArchiveKind::Zip));
        assert_eq!(archive_kind("https://x/file.tar.gz#frag"), Some(ArchiveKind::TarGz));
        assert_eq!(archive_kind("https://x/file.tar"), Some(ArchiveKind::Tar));
        assert_eq!(archive_kind("https://x/file.bin"), None);
    }

    #[test]
    fn saves_plain_file_creating_parent_directories() {
        let dir = std::env::temp_dir().join(format!("chess-online-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("nested/file.bin");
        save_downloaded_file("https://example.com/file.bin", &path, b"hello".to_vec()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"hello");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_percent_caps_at_100() {
        let progress = DownloadProgress::new(200, Some(100));
        assert_eq!(progress.percent, Some(100.0));
        let unknown = DownloadProgress::new(200, None);
        assert_eq!(unknown.percent, None);
    }

    #[test]
    fn encodes_url_spaces_like_fs_rs() {
        assert_eq!(
            encode_download_url("https://x/a b.zip"),
            "https://x/a%20b.zip"
        );
    }
}
