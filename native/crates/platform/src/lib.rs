//! Platform-independent foundations for the native Chess rewrite.
//!
//! - [`paths`]: resolves the same directories Tauri v2 / the current app uses.
//! - [`atomic`]: crash-safe writes (temp in same directory, fsync, rename,
//!   previous copy) and bounded reads with backup fallback.
//! - [`settings`]: lossless flat Map representation of the current WebView
//!   localStorage settings plus idempotent migrations.
//! - [`storage`]: adapters for importing legacy WebView localStorage and
//!   sessionStorage (JSON dump and real WebKitGTK/WKWebView/WebView2 profile
//!   extraction; SQLite and Chromium LevelDB WAL/SSTable parsers).
//! - [`dialogs`]: platform-neutral file/message dialog and opener traits/types,
//!   URL validation and a system opener.
//! - [`clipboard`]: text clipboard boundary used by the app.
//! - [`lock`]: data lock with bounded retry.
//! - [`instance`]: single-instance detection, stale-lock recovery and
//!   CLI/cwd handoff from second instances.
//! - [`launch`]: CLI file-open and `chess://` deep-link event parsing,
//!   drag-and-drop PGN filtering and temp-directory detection.
//! - [`window_state`]: Tauri window-state v2.5 `.window-state.json` format.
//! - [`logging`]: Tauri log plugin compatible rotating `chess.log` writer.
//! - [`desktop`]: Linux desktop/icon/deep-link registration and Windows URI
//!   registration commands.
//! - [`updater`]: update channel detection, `latest.json` selection and
//!   minisign verification of update artifacts.
//!
//! This crate has no GPUI or webview dependency.

pub mod atomic;
pub mod clipboard;
pub mod desktop;
pub mod dialogs;
pub mod instance;
pub mod launch;
pub mod lock;
pub mod logging;
pub mod paths;
pub mod settings;
pub mod sound;
pub mod storage;
pub mod updater;
pub mod window_state;

mod error;
mod leveldb;

pub use error::PlatformError;
