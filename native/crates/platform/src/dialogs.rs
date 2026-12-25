//! Platform-neutral file dialog and opener abstractions.
//!
//! The native app (GPUI) provides concrete dialog implementations; this module
//! defines the types and a small [`SystemOpener`] that uses the OS shell
//! opener (`xdg-open` / `open` / `explorer`) for paths and URLs.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::PlatformError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFilter {
    pub name: String,
    pub extensions: Vec<String>,
}

impl FileFilter {
    pub fn new(name: impl Into<String>, extensions: Vec<String>) -> Self {
        Self {
            name: name.into(),
            extensions,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenDialogOptions {
    pub title: Option<String>,
    pub directory: Option<PathBuf>,
    pub filters: Vec<FileFilter>,
    pub multiple: bool,
    pub pick_directory: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveDialogOptions {
    pub title: Option<String>,
    pub directory: Option<PathBuf>,
    pub default_name: Option<String>,
    pub filters: Vec<FileFilter>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogSelection {
    None,
    File(PathBuf),
    Files(Vec<PathBuf>),
    Directory(PathBuf),
}

impl DialogSelection {
    pub fn into_path(self) -> Option<PathBuf> {
        match self {
            Self::File(p) => Some(p),
            Self::Directory(p) => Some(p),
            Self::Files(mut v) if !v.is_empty() => Some(v.remove(0)),
            _ => None,
        }
    }

    pub fn into_paths(self) -> Vec<PathBuf> {
        match self {
            Self::File(p) => vec![p],
            Self::Directory(p) => vec![p],
            Self::Files(v) => v,
            Self::None => Vec::new(),
        }
    }
}

/// File picker abstraction. Implemented by the UI layer (GPUI/native dialogs).
pub trait FileDialog: Send + Sync {
    fn open(&self, options: OpenDialogOptions) -> Result<DialogSelection, PlatformError>;
    fn save(&self, options: SaveDialogOptions) -> Result<DialogSelection, PlatformError>;
}

/// Opens paths/URLs with the system default handler or reveals them in the
/// file manager.
pub trait Opener: Send + Sync {
    fn open_path(&self, path: &Path) -> Result<(), PlatformError>;
    fn open_url(&self, url: &str) -> Result<(), PlatformError>;
    fn reveal(&self, path: &Path) -> Result<(), PlatformError>;
}

/// Real OS opener using platform shell commands.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemOpener;

impl SystemOpener {
    pub fn new() -> Self {
        Self
    }
}

impl Opener for SystemOpener {
    fn open_path(&self, path: &Path) -> Result<(), PlatformError> {
        open_with_system(path.as_os_str())
    }

    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        // Basic scheme allowlist to avoid surprising command execution.
        let lower = url.to_ascii_lowercase();
        if !(lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("mailto:")
            || lower.starts_with("file://"))
        {
            return Err(PlatformError::InvalidSettings(format!(
                "refusing to open URL with unsupported scheme: {url}"
            )));
        }
        open_with_system(std::ffi::OsStr::new(url))
    }

    fn reveal(&self, path: &Path) -> Result<(), PlatformError> {
        reveal_with_system(path)
    }
}

fn open_with_system(target: &std::ffi::OsStr) -> Result<(), PlatformError> {
    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(target).status();

    #[cfg(target_os = "windows")]
    let status = {
        // `explorer`/`start` handle both paths and URLs; use cmd /C start with
        // an empty title to avoid quoting pitfalls.
        Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(target)
            .status()
    };

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let status = Command::new("xdg-open").arg(target).status();

    let status = status.map_err(|e| PlatformError::io(PathBuf::from(target.to_string_lossy().into_owned()), e))?;
    if status.success() {
        Ok(())
    } else {
        Err(PlatformError::InvalidSettings(format!(
            "system opener exited with status {status} for {}",
            target.to_string_lossy()
        )))
    }
}

fn reveal_with_system(path: &Path) -> Result<(), PlatformError> {
    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg("-R").arg(path).status();

    #[cfg(target_os = "windows")]
    let status = Command::new("explorer")
        .arg(format!("/select,{}", path.display()))
        .status();

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let status = {
        // No standard "select file" across Linux file managers; open parent dir.
        let dir = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent().unwrap_or(path).to_path_buf()
        };
        Command::new("xdg-open").arg(dir).status()
    };

    let status = status.map_err(|e| PlatformError::io(path, e))?;
    if status.success() {
        Ok(())
    } else {
        Err(PlatformError::InvalidSettings(format!(
            "reveal exited with status {status} for {}",
            path.display()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_selection_helpers() {
        let s = DialogSelection::File(PathBuf::from("/a.pgn"));
        assert_eq!(s.into_path(), Some(PathBuf::from("/a.pgn")));
        let s = DialogSelection::Files(vec![PathBuf::from("/a"), PathBuf::from("/b")]);
        assert_eq!(s.into_paths().len(), 2);
        assert_eq!(DialogSelection::None.into_path(), None);
    }

    #[test]
    fn system_opener_rejects_unknown_scheme() {
        let opener = SystemOpener::new();
        let err = opener.open_url("javascript:alert(1)").unwrap_err();
        assert!(matches!(err, PlatformError::InvalidSettings(_)));
    }
}
