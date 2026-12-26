//! Tauri window-state plugin (`tauri-plugin-window-state` 2.5.0) file format.
//!
//! v0.3.3 configures the plugin with all `StateFlags` except `VISIBLE`,
//! `DECORATIONS` and `FULLSCREEN` (`src-tauri/src/main.rs`) and the default
//! filename `.window-state.json` in the app config directory. The file is a
//! JSON map from window label to:
//! `{ width, height, x, y, prev_x, prev_y, maximized, visible, decorated, fullscreen }`.
//! Writes are pretty JSON exactly like the plugin and use the crate's atomic
//! write + `.previous` backup; reads are bounded and tolerate corruption by
//! falling back to the backup or an empty map (matching the plugin's
//! `unwrap_or_default` on load).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::atomic::{atomic_write, backup_path, read_bounded};
use crate::error::PlatformError;

pub const MAX_WINDOW_STATE_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WindowState {
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    // Position before maximization (the plugin keeps it across maximize events).
    pub prev_x: i32,
    pub prev_y: i32,
    pub maximized: bool,
    pub visible: bool,
    pub decorated: bool,
    pub fullscreen: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            x: 0,
            y: 0,
            prev_x: 0,
            prev_y: 0,
            maximized: false,
            visible: true,
            decorated: true,
            fullscreen: false,
        }
    }
}

/// Bit flags matching `tauri_plugin_window_state::StateFlags`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowStateFlags(u32);

impl WindowStateFlags {
    pub const SIZE: Self = Self(1 << 0);
    pub const POSITION: Self = Self(1 << 1);
    pub const MAXIMIZED: Self = Self(1 << 2);
    pub const VISIBLE: Self = Self(1 << 3);
    pub const DECORATIONS: Self = Self(1 << 4);
    pub const FULLSCREEN: Self = Self(1 << 5);

    pub const fn all() -> Self {
        Self(0x3f)
    }

    /// Flags used by v0.3.3 `src-tauri/src/main.rs`: everything except
    /// `VISIBLE`, `DECORATIONS` and `FULLSCREEN`.
    pub const fn v033_configured() -> Self {
        Self(0x3f & !(Self::VISIBLE.0 | Self::DECORATIONS.0 | Self::FULLSCREEN.0))
    }

    pub const fn contains(self, flag: Self) -> bool {
        self.0 & flag.0 == flag.0
    }

    pub const fn bits(self) -> u32 {
        self.0
    }
}

impl Default for WindowStateFlags {
    fn default() -> Self {
        Self::all()
    }
}

/// Snapshot of live window values applied with a [`WindowStateFlags`] mask
/// (matching the plugin's `update_state`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowStateSnapshot {
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub prev_x: i32,
    pub prev_y: i32,
    pub maximized: bool,
    pub minimized: bool,
    pub visible: bool,
    pub decorated: bool,
    pub fullscreen: bool,
}

impl WindowState {
    pub fn apply_snapshot(&mut self, snapshot: &WindowStateSnapshot, flags: WindowStateFlags) {
        let is_maximized = flags.contains(WindowStateFlags::MAXIMIZED) && snapshot.maximized;
        if flags.contains(WindowStateFlags::MAXIMIZED) {
            self.maximized = snapshot.maximized;
        }
        if flags.contains(WindowStateFlags::FULLSCREEN) {
            self.fullscreen = snapshot.fullscreen;
        }
        if flags.contains(WindowStateFlags::DECORATIONS) {
            self.decorated = snapshot.decorated;
        }
        if flags.contains(WindowStateFlags::VISIBLE) {
            self.visible = snapshot.visible;
        }
        if flags.contains(WindowStateFlags::SIZE) && !is_maximized && !snapshot.minimized {
            if snapshot.width > 0 && snapshot.height > 0 {
                self.width = snapshot.width;
                self.height = snapshot.height;
            }
        }
        if flags.contains(WindowStateFlags::POSITION) && !is_maximized && !snapshot.minimized {
            self.prev_x = snapshot.prev_x;
            self.prev_y = snapshot.prev_y;
            self.x = snapshot.x;
            self.y = snapshot.y;
        }
    }
}

/// Loads the window-state map. Missing/corrupt files return an error; use
/// [`load_window_state_or_default`] for the plugin's tolerant startup path.
pub fn load_window_states(
    path: &Path,
) -> Result<BTreeMap<String, WindowState>, PlatformError> {
    let read = crate::atomic::read_with_backup(path, MAX_WINDOW_STATE_BYTES, |bytes| {
        serde_json::from_slice::<BTreeMap<String, WindowState>>(bytes).is_ok()
    })?;
    let states: BTreeMap<String, WindowState> = serde_json::from_slice(&read.bytes)?;
    Ok(states)
}

/// Plugin-compatible startup load: any error (missing, corrupt primary and
/// backup) yields an empty map instead of failing startup.
pub fn load_window_state_or_default(path: &Path) -> BTreeMap<String, WindowState> {
    load_window_states(path).unwrap_or_default()
}

/// Saves the map atomically using the exact plugin JSON layout (pretty JSON,
/// no trailing newline) and keeps the previous file as `.previous`.
pub fn save_window_states(
    path: &Path,
    states: &BTreeMap<String, WindowState>,
) -> Result<crate::atomic::WriteOutcome, PlatformError> {
    let bytes = serde_json::to_vec_pretty(states)?;
    atomic_write(path, &bytes)
}

pub fn get_window_state(path: &Path, label: &str) -> Option<WindowState> {
    load_window_state_or_default(path).get(label).cloned()
}

pub fn set_window_state(
    path: &Path,
    label: &str,
    state: WindowState,
) -> Result<crate::atomic::WriteOutcome, PlatformError> {
    let mut states = load_window_state_or_default(path);
    states.insert(label.to_owned(), state);
    save_window_states(path, &states)
}

/// Reads the backup path explicitly for diagnostic/rollback flows.
pub fn window_state_backup_path(path: &Path) -> std::path::PathBuf {
    backup_path(path)
}

/// Keeps the bounded-read error helper referenced for callers that load raw
/// bytes themselves.
pub fn read_window_state_bytes(path: &Path) -> Result<Vec<u8>, PlatformError> {
    read_bounded(path, MAX_WINDOW_STATE_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn serializes_exact_plugin_field_names_and_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".window-state.json");
        let mut states = BTreeMap::new();
        states.insert(
            "main".into(),
            WindowState {
                width: 1440,
                height: 900,
                x: 10,
                y: 20,
                prev_x: 1,
                prev_y: 2,
                maximized: false,
                visible: true,
                decorated: false,
                fullscreen: false,
            },
        );
        save_window_states(&path, &states).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        for field in [
            "\"width\"",
            "\"height\"",
            "\"x\"",
            "\"y\"",
            "\"prev_x\"",
            "\"prev_y\"",
            "\"maximized\"",
            "\"visible\"",
            "\"decorated\"",
            "\"fullscreen\"",
        ] {
            assert!(text.contains(field), "missing {field} in {text}");
        }
        assert!(!text.ends_with('\n'));
        let loaded = load_window_states(&path).unwrap();
        assert_eq!(loaded, states);

        // Unchanged writes do not rotate the backup.
        assert_eq!(save_window_states(&path, &states).unwrap(), crate::atomic::WriteOutcome::Unchanged);
        states.get_mut("main").unwrap().width = 1280;
        save_window_states(&path, &states).unwrap();
        assert_eq!(load_window_states(&path).unwrap()["main"].width, 1280);
        assert_eq!(
            load_window_states(&window_state_backup_path(&path)).unwrap()["main"].width,
            1440
        );
    }

    #[test]
    fn corrupt_primary_falls_back_to_backup_and_missing_defaults_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".window-state.json");
        let mut states = BTreeMap::new();
        states.insert("main".into(), WindowState::default());
        states.get_mut("main").unwrap().height = 800;
        save_window_states(&path, &states).unwrap();
        states.get_mut("main").unwrap().height = 700;
        save_window_states(&path, &states).unwrap();
        fs::write(&path, b"{broken").unwrap();
        let loaded = load_window_states(&path).unwrap();
        assert_eq!(loaded["main"].height, 800);
        let missing = dir.path().join("missing.json");
        assert!(load_window_state_or_default(&missing).is_empty());
        assert!(load_window_states(&missing).is_err());
        assert!(read_window_state_bytes(&path).is_ok());
    }

    #[test]
    fn v033_flags_ignore_visibility_decorations_fullscreen() {
        let mut state = WindowState::default();
        let unmaximized = WindowStateSnapshot {
            width: 1440,
            height: 900,
            x: 100,
            y: 50,
            prev_x: 90,
            prev_y: 40,
            maximized: false,
            minimized: false,
            visible: false,
            decorated: false,
            fullscreen: true,
        };
        state.apply_snapshot(&unmaximized, WindowStateFlags::v033_configured());
        assert_eq!(state.width, 1440);
        assert_eq!(state.x, 100);
        assert_eq!(state.prev_x, 90);
        assert!(!state.maximized);
        assert!(state.visible);
        assert!(state.decorated);
        assert!(!state.fullscreen);

        let snapshot = WindowStateSnapshot {
            maximized: true,
            width: 1920,
            height: 1080,
            x: 0,
            y: 0,
            ..unmaximized
        };
        state.apply_snapshot(&snapshot, WindowStateFlags::v033_configured());
        assert_eq!(state.width, 1440);
        assert_eq!(state.x, 100);
        assert_eq!(state.prev_x, 90);
        assert!(state.maximized);
        assert!(state.visible);
        assert!(state.decorated);
        assert!(!state.fullscreen);
        assert!(!WindowStateFlags::v033_configured().contains(WindowStateFlags::VISIBLE));

        let mut all = WindowState::default();
        all.apply_snapshot(&snapshot, WindowStateFlags::all());
        assert!(!all.visible);
        assert!(!all.decorated);
        assert!(all.fullscreen);
    }

    #[test]
    fn rejects_oversized_window_state_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".window-state.json");
        fs::write(&path, vec![b' '; MAX_WINDOW_STATE_BYTES + 1]).unwrap();
        assert!(load_window_states(&path).is_err());
    }
}
