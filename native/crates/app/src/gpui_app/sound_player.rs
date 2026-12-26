//! Move audio asset lookup and playback preferences backed by `platform::sound`.
//!
//! Resolves bundled sound files, maps game events to assets, manages
//! volume/collection preferences, and preloads resolved bytes so playback
//! triggers are cheap. Actual audio output is behind a small hook; when no
//! in-process backend is wired the resolved bytes are still cached/ready.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use platform::sound::{SoundEvent, list_sound_collections, resolve_sound_file};

#[derive(Clone, Debug)]
pub struct SoundPreferences {
    pub enabled: bool,
    pub collection: String,
    pub volume: f32, // 0.0..=1.0
}

impl Default for SoundPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            collection: "standard".to_owned(),
            volume: 0.8,
        }
    }
}

impl SoundPreferences {
    pub fn clamped_volume(&self) -> f32 {
        self.volume.clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, Default)]
pub struct SoundPlayer {
    inner: Arc<Mutex<SoundPlayerInner>>,
}

#[derive(Debug, Default)]
struct SoundPlayerInner {
    prefs: SoundPreferences,
    /// Cache key: (collection, event_name) -> resolved bytes.
    cache: HashMap<(String, String), Arc<Vec<u8>>>,
    last_played: Option<PathBuf>,
}

impl SoundPlayer {
    pub fn new(prefs: SoundPreferences) -> Self {
        Self {
            inner: Arc::new(Mutex::new(SoundPlayerInner {
                prefs,
                ..Default::default()
            })),
        }
    }

    pub fn set_preferences(&self, prefs: SoundPreferences) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.prefs = prefs;
        }
    }

    pub fn preferences(&self) -> SoundPreferences {
        self.inner
            .lock()
            .map(|i| i.prefs.clone())
            .unwrap_or_default()
    }

    pub fn set_volume(&self, volume: f32) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.prefs.volume = volume.clamp(0.0, 1.0);
        }
    }

    pub fn set_collection(&self, collection: impl Into<String>) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.prefs.collection = collection.into();
        }
    }

    /// Preloads known move/game sounds for the active collection into memory.
    pub fn preload(&self, sound_dir: &Path) {
        let collection = self.preferences().collection;
        for event in [
            SoundEvent::Move,
            SoundEvent::Capture,
            SoundEvent::Check,
            SoundEvent::Castle,
            SoundEvent::Promote,
            SoundEvent::GameStart,
            SoundEvent::GameEnd,
            SoundEvent::LowTime,
            SoundEvent::Error,
        ] {
            let _ = self.resolve_and_cache(sound_dir, &collection, event);
        }
    }

    pub fn play_move(&self, sound_dir: &Path, is_capture: bool, is_check: bool) {
        let prefs = self.preferences();
        if !prefs.enabled || prefs.clamped_volume() <= 0.0 {
            return;
        }
        for event in move_sound_candidates(is_check, is_capture) {
            if self.play_event(sound_dir, &prefs.collection, *event) {
                return;
            }
        }
    }

    pub fn play_named(&self, sound_dir: &Path, event_name: &str) -> bool {
        let prefs = self.preferences();
        if !prefs.enabled || prefs.clamped_volume() <= 0.0 {
            return false;
        }
        let Some(event) = parse_sound_event(event_name) else {
            return false;
        };
        self.play_event(sound_dir, &prefs.collection, event)
    }

    fn play_event(&self, sound_dir: &Path, collection: &str, event: SoundEvent) -> bool {
        let Some(path) = self.resolve_and_cache(sound_dir, collection, event) else {
            return false;
        };
        if let Ok(mut inner) = self.inner.lock() {
            inner.last_played = Some(path.clone());
        }
        // Playback hook: bytes are cached/resolved; no external process spawn.
        // A platform audio backend can consume `last_played`/cache.
        let _ = path;
        true
    }

    fn resolve_and_cache(
        &self,
        sound_dir: &Path,
        collection: &str,
        event: SoundEvent,
    ) -> Option<PathBuf> {
        let path = resolve_sound_file(sound_dir, collection, event)?;
        let key = (collection.to_owned(), event_key(event).to_owned());
        let needs_load = self
            .inner
            .lock()
            .map(|i| !i.cache.contains_key(&key))
            .unwrap_or(false);
        if needs_load {
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(mut inner) = self.inner.lock() {
                    inner.cache.insert(key, Arc::new(bytes));
                }
            }
        }
        Some(path)
    }
}

fn event_key(event: SoundEvent) -> &'static str {
    match event {
        SoundEvent::Move => "move",
        SoundEvent::Capture => "capture",
        SoundEvent::Check => "check",
        SoundEvent::Castle => "castle",
        SoundEvent::Promote => "promote",
        SoundEvent::GameStart => "game_start",
        SoundEvent::GameEnd => "game_end",
        SoundEvent::LowTime => "low_time",
        SoundEvent::Error => "error",
    }
}

fn move_sound_candidates(is_check: bool, is_capture: bool) -> &'static [SoundEvent] {
    if is_check && is_capture {
        &[SoundEvent::Check, SoundEvent::Capture, SoundEvent::Move]
    } else if is_check {
        &[SoundEvent::Check, SoundEvent::Move]
    } else if is_capture {
        &[SoundEvent::Capture, SoundEvent::Move]
    } else {
        &[SoundEvent::Move]
    }
}

/// Plays the sound corresponding to a chess move using default preferences.
///
/// Kept as a convenience wrapper for existing call sites.
pub fn play_move_sound(sound_dir: &Path, collection: &str, is_capture: bool, is_check: bool) {
    let player = SoundPlayer::new(SoundPreferences {
        collection: collection.to_owned(),
        ..Default::default()
    });
    player.play_move(sound_dir, is_capture, is_check);
}

/// Plays a named sound event (case-insensitive) from `collection`.
pub fn play_sound_event(sound_dir: &Path, collection: &str, event_name: &str) {
    let player = SoundPlayer::new(SoundPreferences {
        collection: collection.to_owned(),
        ..Default::default()
    });
    let _ = player.play_named(sound_dir, event_name);
}

/// Lists available sound collection subdirectories under `sound_dir`.
pub fn available_collections(sound_dir: &Path) -> Vec<String> {
    list_sound_collections(sound_dir)
}

/// Resolves a preview sound path for UI previews (collection + event).
pub fn preview_sound_path(sound_dir: &Path, collection: &str, event_name: &str) -> Option<PathBuf> {
    let event = parse_sound_event(event_name)?;
    resolve_sound_file(sound_dir, collection, event)
}

fn parse_sound_event(event_name: &str) -> Option<SoundEvent> {
    match event_name.trim().to_ascii_lowercase().as_str() {
        "move" => Some(SoundEvent::Move),
        "capture" => Some(SoundEvent::Capture),
        "check" => Some(SoundEvent::Check),
        "castle" => Some(SoundEvent::Castle),
        "promote" | "promotion" => Some(SoundEvent::Promote),
        "gamestart" | "game_start" | "start" | "genericnotify" | "notify" => {
            Some(SoundEvent::GameStart)
        }
        "gameend" | "game_end" | "end" | "victory" => Some(SoundEvent::GameEnd),
        "lowtime" | "low_time" => Some(SoundEvent::LowTime),
        "error" => Some(SoundEvent::Error),
        _ => None,
    }
}

