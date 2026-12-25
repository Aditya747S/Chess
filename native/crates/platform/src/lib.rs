//! Platform-independent foundations for the native Chess rewrite.
//!
//! - [`paths`]: resolves the same directories Tauri v2 / the current app uses.
//! - [`atomic`]: crash-safe writes (temp in same directory, fsync, rename,
//!   previous copy) and bounded reads with backup fallback.
//! - [`settings`]: lossless flat Map representation of the current WebView
//!   localStorage settings plus idempotent migrations.
//! - [`storage`]: adapters for importing legacy WebView storage (JSON dump and
//!   real platform profile extraction for WebKitGTK/WKWebView/WebView2).
//! - [`dialogs`]: platform-neutral file dialog and opener traits/types.
//! - [`lock`]: single-instance/data lock and stale temp cleanup.
//!
//! This crate has no GPUI or webview dependency.

pub mod atomic;
pub mod dialogs;
pub mod lock;
pub mod paths;
pub mod settings;
pub mod sound;
pub mod storage;
pub mod updater;

mod error;

pub use error::PlatformError;
