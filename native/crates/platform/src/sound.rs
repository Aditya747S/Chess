//! Sound pack discovery and event asset lookup replacing v0.3.3
//! `src-tauri/src/sound.rs` (native apps read sound files directly without
//! the old WebKitGTK loopback HTTP server).

use std::path::{Path, PathBuf};

/// Known audio extensions supported by bundled sound packs.
pub const SOUND_EXTENSIONS: &[&str] = &["mp3", "ogg", "wav", "flac"];

/// Canonical game sound event names matching v0.3.3 sound collections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundEvent {
    Move,
    Capture,
    Check,
    Castle,
    Promote,
    GameStart,
    GameEnd,
    LowTime,
    Error,
}

impl SoundEvent {
    pub const fn stem(self) -> &'static str {
        match self {
            Self::Move => "Move",
            Self::Capture => "Capture",
            Self::Check => "Check",
            Self::Castle => "Castle",
            Self::Promote => "Promote",
            Self::GameStart => "GenericNotify",
            Self::GameEnd => "Victory",
            Self::LowTime => "LowTime",
            Self::Error => "Error",
        }
    }
}

/// Lists available sound collection subdirectories under `sound_root`.
pub fn list_sound_collections(sound_root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(sound_root) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                names.push(name.to_owned());
            }
        }
    }
    names.sort();
    names
}

/// Resolves the first matching audio file for `event` inside `collection`.
pub fn resolve_sound_file(
    sound_root: &Path,
    collection: &str,
    event: SoundEvent,
) -> Option<PathBuf> {
    let dir = sound_root.join(collection);
    let stem = event.stem();
    for ext in SOUND_EXTENSIONS {
        let candidate = dir.join(format!("{stem}.{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
        let lower = dir.join(format!("{}.{ext}", stem.to_ascii_lowercase()));
        if lower.is_file() {
            return Some(lower);
        }
    }
    None
}
