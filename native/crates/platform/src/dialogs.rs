//! Platform-neutral file dialog and opener abstractions.
//!
//! The native app (GPUI) provides concrete dialog implementations; this module
//! defines the types and a small [`SystemOpener`] that uses the OS shell
//! opener (`xdg-open` / `open` / `explorer`) for paths and URLs.

use std::fs;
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

/// File picker abstraction. Implemented by the UI layer (GPUI/native dialogs);
/// v0.3.3 uses `@tauri-apps/plugin-dialog` open/save/ask/message and
/// `xdg-portal` on Linux.
pub trait FileDialog: Send + Sync {
    fn open(&self, options: OpenDialogOptions) -> Result<DialogSelection, PlatformError>;
    fn save(&self, options: SaveDialogOptions) -> Result<DialogSelection, PlatformError>;
}

/// Message/ask dialog kinds matching the dialog plugin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MessageDialogKind {
    #[default]
    Info,
    Warning,
    Error,
}

/// Buttons matching `tauri-plugin-dialog::MessageDialogButtons`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum MessageDialogButtons {
    #[default]
    Ok,
    OkCancel,
    YesNo,
    YesNoCancel,
    OkCustom(String),
    OkCancelCustom(String, String),
    YesNoCancelCustom(String, String, String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum MessageDialogResult {
    Yes,
    No,
    #[default]
    Ok,
    Cancel,
    Custom(String),
}

impl MessageDialogResult {
    pub fn is_yes(&self) -> bool {
        matches!(self, Self::Yes | Self::Ok)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageDialogRequest {
    pub title: Option<String>,
    pub message: String,
    pub kind: MessageDialogKind,
    pub buttons: MessageDialogButtons,
}

impl MessageDialogRequest {
    /// Informational message with a single OK button (`message()` in v0.3.3).
    pub fn message(message: impl Into<String>) -> Self {
        Self {
            title: None,
            message: message.into(),
            kind: MessageDialogKind::Info,
            buttons: MessageDialogButtons::Ok,
        }
    }

    /// Confirmation question with Yes/No buttons (`ask()` in v0.3.3).
    pub fn ask(message: impl Into<String>) -> Self {
        Self {
            title: None,
            message: message.into(),
            kind: MessageDialogKind::Info,
            buttons: MessageDialogButtons::YesNo,
        }
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_kind(mut self, kind: MessageDialogKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn with_buttons(mut self, buttons: MessageDialogButtons) -> Self {
        self.buttons = buttons;
        self
    }
}

/// Message/ask dialog abstraction implemented by the UI layer.
pub trait MessageDialog: Send + Sync {
    fn show(
        &self,
        request: MessageDialogRequest,
    ) -> Result<MessageDialogResult, PlatformError>;
}

/// Allowed schemes for `open_url`: the opener plugin default scope permits
/// web/mailto links; `file://` is kept for local help/asset links opened by the
/// app (v0.3.3 never calls `openUrl`, only `openPath`).
pub const ALLOWED_OPEN_URL_SCHEMES: &[&str] = &["http", "https", "mailto", "file"];

/// Validates a URL before handing it to the OS opener. Rejects control
/// characters/whitespace (shell/argument injection) and unknown schemes.
pub fn validate_opener_url(url: &str) -> Result<(), PlatformError> {
    if url.is_empty() || url.len() > 4096 {
        return Err(PlatformError::InvalidUrl(
            "opener URL is empty or too long".into(),
        ));
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(PlatformError::InvalidUrl(
            "opener URL contains whitespace or control characters".into(),
        ));
    }
    let Some(colon) = url.find(':') else {
        return Err(PlatformError::InvalidUrl(format!(
            "opener URL has no scheme: {url}"
        )));
    };
    let scheme = &url[..colon];
    if scheme.is_empty()
        || !scheme.chars().enumerate().all(|(index, c)| {
            if index == 0 {
                c.is_ascii_alphabetic()
            } else {
                c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')
            }
        })
    {
        return Err(PlatformError::InvalidUrl(format!(
            "opener URL has an invalid scheme: {url}"
        )));
    }
    let lower_scheme = scheme.to_ascii_lowercase();
    if !ALLOWED_OPEN_URL_SCHEMES.contains(&lower_scheme.as_str()) {
        return Err(PlatformError::InvalidUrl(format!(
            "refusing to open URL with unsupported scheme: {url}"
        )));
    }
    let rest = &url[colon + 1..];
    match lower_scheme.as_str() {
        "http" | "https" => {
            let Some(authority) = rest.strip_prefix("//") else {
                return Err(PlatformError::InvalidUrl(format!(
                    "http(s) URL has no authority: {url}"
                )));
            };
            let host = authority.split(['/', '?', '#']).next().unwrap_or("");
            if host.is_empty() {
                return Err(PlatformError::InvalidUrl(format!(
                    "http(s) URL has no host: {url}"
                )));
            }
        }
        "file" => {
            if !rest.starts_with("//") {
                return Err(PlatformError::InvalidUrl(format!(
                    "file URL must start with file://: {url}"
                )));
            }
        }
        "mailto" => {
            if rest.is_empty() {
                return Err(PlatformError::InvalidUrl(format!(
                    "mailto URL has no address: {url}"
                )));
            }
        }
        _ => {}
    }
    Ok(())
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
        // Matches tauri-plugin-opener::open_path: metadata must exist.
        fs::metadata(path).map_err(|e| PlatformError::io(path, e))?;
        open_with_system(path.as_os_str())
    }

    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        validate_opener_url(url)?;
        open_with_system(std::ffi::OsStr::new(url))
    }

    fn reveal(&self, path: &Path) -> Result<(), PlatformError> {
        fs::metadata(path).map_err(|e| PlatformError::io(path, e))?;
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
    fn system_opener_rejects_unknown_scheme_and_bad_urls() {
        let opener = SystemOpener::new();
        let err = opener.open_url("javascript:alert(1)").unwrap_err();
        assert!(matches!(err, PlatformError::InvalidUrl(_)));
        assert!(validate_opener_url("https://example.com/path?q=1").is_ok());
        assert!(validate_opener_url("mailto:a@b.c").is_ok());
        assert!(validate_opener_url("file:///tmp/a.log").is_ok());
        assert!(validate_opener_url("https://example.com/a b").is_err());
        assert!(validate_opener_url("https://example.com/a\nb").is_err());
        assert!(validate_opener_url("https:///no-host").is_err());
        assert!(validate_opener_url("file:relative").is_err());
        assert!(validate_opener_url("mailto:").is_err());
        assert!(validate_opener_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn message_and_ask_requests_match_plugin_defaults() {
        let message = MessageDialogRequest::message("hello");
        assert_eq!(message.buttons, MessageDialogButtons::Ok);
        assert_eq!(message.kind, MessageDialogKind::Info);
        let ask = MessageDialogRequest::ask("sure?").with_title("Confirm");
        assert_eq!(ask.buttons, MessageDialogButtons::YesNo);
        assert_eq!(ask.title.as_deref(), Some("Confirm"));
        assert!(MessageDialogResult::Yes.is_yes());
        assert!(MessageDialogResult::Ok.is_yes());
        assert!(!MessageDialogResult::No.is_yes());
        assert!(!MessageDialogResult::Cancel.is_yes());
    }

    #[test]
    fn opener_rejects_missing_paths_before_spawning() {
        let opener = SystemOpener::new();
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("does-not-exist");
        let err = opener.open_path(&missing).unwrap_err();
        assert!(matches!(err, PlatformError::Io { .. }));
    }
}
