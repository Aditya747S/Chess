//! Clipboard boundary and system text clipboard for the native rewrite.
//!
//! v0.3.3 uses only the WebView `navigator.clipboard.writeText` API (copying
//! PGNs / lines in `BoardAnalysis.tsx`, `BoardGame.tsx`, `DeepAnalysisModal.tsx`,
//! `AssistedCalculationWindow.tsx`, `CalculationTrainingWindow.tsx`,
//! `state/store/tree.ts`). It never reads the clipboard and never uses image
//! clipboard APIs or a clipboard plugin, so only text write/read primitives are
//! exposed here (read is useful for paste shortcuts in the native shell; no
//! image clipboard API is added because the source never uses one).
//!
//! `SystemClipboard` uses the platform clipboard utilities (`wl-copy`/`xclip`/
//! `xsel`, `pbcopy`/`pbpaste`, PowerShell `Set-Clipboard`/`Get-Clipboard`) so
//! the crate stays GPUI/Tauri independent; the GPUI host can also implement the
//! trait with native window clipboard handles. `MemoryClipboard` is the
//! testable in-memory implementation. Inputs/outputs are bounded and never
//! logged.

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::error::PlatformError;

/// Upper bound for clipboard text exchanged with the OS helper.
pub const MAX_CLIPBOARD_BYTES: usize = 8 * 1024 * 1024;

pub trait Clipboard: Send + Sync {
    fn write_text(&self, text: &str) -> Result<(), PlatformError>;
    fn read_text(&self) -> Result<Option<String>, PlatformError>;
}

#[derive(Debug, Default)]
pub struct MemoryClipboard {
    text: Mutex<Option<String>>,
}

impl MemoryClipboard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> Option<String> {
        self.text.lock().ok().and_then(|guard| guard.clone())
    }
}

impl Clipboard for MemoryClipboard {
    fn write_text(&self, text: &str) -> Result<(), PlatformError> {
        if text.len() > MAX_CLIPBOARD_BYTES {
            return Err(PlatformError::TooLarge {
                path: std::path::PathBuf::from("clipboard"),
                limit: MAX_CLIPBOARD_BYTES,
            });
        }
        let mut guard = self.text.lock().map_err(|_| {
            PlatformError::Unavailable("clipboard lock was poisoned".into())
        })?;
        *guard = Some(text.to_owned());
        Ok(())
    }

    fn read_text(&self) -> Result<Option<String>, PlatformError> {
        let guard = self.text.lock().map_err(|_| {
            PlatformError::Unavailable("clipboard lock was poisoned".into())
        })?;
        Ok(guard.clone())
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClipboard;

impl SystemClipboard {
    pub fn new() -> Self {
        Self
    }
}

fn write_commands() -> &'static [(&'static str, &'static [&'static str])] {
    #[cfg(target_os = "macos")]
    {
        &[("pbcopy", &[] as &[&str])]
    }
    #[cfg(target_os = "windows")]
    {
        &[(
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "[Console]::In.ReadToEnd() | Set-Clipboard",
            ] as &[&str],
        )]
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        &[
            ("wl-copy", &[] as &[&str]),
            ("xclip", &["-selection", "clipboard"] as &[&str]),
            ("xsel", &["--clipboard", "--input"] as &[&str]),
        ]
    }
}

fn read_commands() -> &'static [(&'static str, &'static [&'static str])] {
    #[cfg(target_os = "macos")]
    {
        &[("pbpaste", &[] as &[&str])]
    }
    #[cfg(target_os = "windows")]
    {
        &[(
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Get-Clipboard -Raw",
            ] as &[&str],
        )]
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        &[
            ("wl-paste", &["--no-newline"] as &[&str]),
            ("xclip", &["-out", "-selection", "clipboard"] as &[&str]),
            ("xsel", &["--clipboard", "--output"] as &[&str]),
        ]
    }
}

impl Clipboard for SystemClipboard {
    fn write_text(&self, text: &str) -> Result<(), PlatformError> {
        if text.len() > MAX_CLIPBOARD_BYTES {
            return Err(PlatformError::TooLarge {
                path: std::path::PathBuf::from("clipboard"),
                limit: MAX_CLIPBOARD_BYTES,
            });
        }
        for &(program, args) in write_commands() {
            let Ok(mut child) = Command::new(program)
                .args(args.iter().copied())
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            else {
                continue;
            };
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().map(|status| status.success()).unwrap_or(false) {
                return Ok(());
            }
        }
        Err(PlatformError::Unavailable(
            "no system clipboard tool is available".into(),
        ))
    }

    fn read_text(&self) -> Result<Option<String>, PlatformError> {
        for &(program, args) in read_commands() {
            let Ok(output) = Command::new(program)
                .args(args.iter().copied())
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
            else {
                continue;
            };
            if !output.status.success() {
                continue;
            }
            if output.stdout.len() > MAX_CLIPBOARD_BYTES {
                return Err(PlatformError::TooLarge {
                    path: std::path::PathBuf::from("clipboard"),
                    limit: MAX_CLIPBOARD_BYTES,
                });
            }
            return String::from_utf8(output.stdout)
                .map(Some)
                .map_err(|_| PlatformError::InvalidSettings(
                    "system clipboard content is not valid UTF-8".into(),
                ));
        }
        Err(PlatformError::Unavailable(
            "no system clipboard tool is available".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_clipboard_roundtrips_text_and_bounds_input() {
        let clipboard = MemoryClipboard::new();
        assert_eq!(clipboard.read_text().unwrap(), None);
        clipboard.write_text("1. e4 e5").unwrap();
        assert_eq!(clipboard.read_text().unwrap().as_deref(), Some("1. e4 e5"));
        assert_eq!(clipboard.snapshot().as_deref(), Some("1. e4 e5"));
        assert!(clipboard
            .write_text(&"x".repeat(MAX_CLIPBOARD_BYTES + 1))
            .is_err());
    }
}
