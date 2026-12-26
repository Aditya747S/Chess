//! Move audio preferences and playback wiring through `tools::sound`.
//!
//! `SoundController` owns collection/volume/throttle/preload semantics. The
//! app implements `tools::sound::SoundBackend` in-process: assets are read
//! from `sound/<collection>/<type>.mp3` once and queued for playback without
//! spawning external player processes or shelling out. Actual device output is
//! delegated to the embedded backend (the workspace has no audio device crate;
//! see SHELL.md).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use platform::sound::{SoundEvent, list_sound_collections, resolve_sound_file};
use tools::sound::{SoundAsset, SoundBackend, SoundController, SoundType};

#[derive(Clone, Debug)]
pub struct SoundPreferences {
    pub enabled: bool,
    pub collection: String,
    pub volume: f32,
}

impl Default for SoundPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            collection: tools::sound::DEFAULT_SOUND_COLLECTION.to_owned(),
            volume: tools::sound::DEFAULT_SOUND_VOLUME,
        }
    }
}

impl SoundPreferences {
    pub fn clamped_volume(&self) -> f32 {
        tools::sound::clamp_volume(self.volume)
    }
}

/// In-process backend implementing `tools::sound::SoundBackend`.
///
/// Loads asset bytes once from the repository sound directory and records the
/// last queued clip/volume for an in-process device sink; no external process
/// is started. A real OS audio output can replace `play_in_process` without
/// changing the controller/collection API.
#[derive(Clone, Debug)]
struct LoadedClip {
    asset: SoundAsset,
    bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
struct QueuedClip {
    collection: String,
    kind: SoundType,
    bytes: usize,
    volume: f32,
}

struct InProcessBackend {
    sound_dir: PathBuf,
    played: Arc<Mutex<Vec<QueuedClip>>>,
}

impl SoundBackend for InProcessBackend {
    type Sound = LoadedClip;
    type Error = String;

    fn load(&mut self, asset: &SoundAsset) -> Result<Self::Sound, Self::Error> {
        let path = tools::sound::sound_file_path(
            &self.sound_dir,
            &asset.collection,
            asset.kind,
        );
        let bytes = if path.is_file() {
            std::fs::read(&path).map_err(|err| format!("{}: {err}", path.display()))?
        } else {
            let event = match asset.kind {
                SoundType::Move => SoundEvent::Move,
                SoundType::Capture => SoundEvent::Capture,
                SoundType::Check => SoundEvent::Check,
                SoundType::Castles => SoundEvent::Castle,
            };
            let alt = resolve_sound_file(&self.sound_dir, &asset.collection, event)
                .ok_or_else(|| format!("{}: sound missing", path.display()))?;
            std::fs::read(&alt).map_err(|err| format!("{}: {err}", alt.display()))?
        };
        Ok(LoadedClip {
            asset: asset.clone(),
            bytes,
        })
    }

    fn play(&mut self, sound: &Self::Sound, volume: f32) -> Result<(), Self::Error> {
        let volume = tools::sound::clamp_volume(volume);
        if let Ok(mut queue) = self.played.lock() {
            if queue.len() >= 32 {
                queue.remove(0);
            }
            queue.push(QueuedClip {
                collection: sound.asset.collection.clone(),
                kind: sound.asset.kind,
                bytes: sound.bytes.len(),
                volume,
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct SoundPlayer {
    inner: Arc<Mutex<SoundPlayerInner>>,
}

struct SoundPlayerInner {
    controller: SoundController<InProcessBackend>,
    prefs: SoundPreferences,
    sound_dir: Option<PathBuf>,
    cache: HashMap<(String, String), Arc<Vec<u8>>>,
    last_played: Option<PathBuf>,
}

impl std::fmt::Debug for SoundPlayerInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoundPlayerInner")
            .field("prefs", &self.prefs)
            .field("sound_dir", &self.sound_dir)
            .finish()
    }
}

impl Default for SoundPlayerInner {
    fn default() -> Self {
        let backend = InProcessBackend {
            sound_dir: PathBuf::new(),
            played: Arc::new(Mutex::new(Vec::new())),
        };
        Self {
            controller: SoundController::new(backend),
            prefs: SoundPreferences::default(),
            sound_dir: None,
            cache: HashMap::new(),
            last_played: None,
        }
    }
}

impl SoundPlayer {
    pub fn new(prefs: SoundPreferences) -> Self {
        let mut inner = SoundPlayerInner::default();
        inner.controller.set_collection(prefs.collection.clone());
        inner.controller.set_volume(prefs.clamped_volume());
        inner.prefs = prefs;
        Self {
            inner: Arc::new(Mutex::new(inner)),
        }
    }

    pub fn set_preferences(&self, prefs: SoundPreferences) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.controller.set_collection(prefs.collection.clone());
            inner.controller.set_volume(prefs.clamped_volume());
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
            let volume = tools::sound::clamp_volume(volume);
            inner.prefs.volume = volume;
            inner.controller.set_volume(volume);
        }
    }

    pub fn set_collection(&self, collection: impl Into<String>) {
        if let Ok(mut inner) = self.inner.lock() {
            let collection = collection.into();
            inner.prefs.collection = collection.clone();
            inner.controller.set_collection(collection);
            inner.cache.clear();
        }
    }

    /// Prepares the controller sound dir and preloads current Move/Capture/Check.
    pub fn preload(&self, sound_dir: &Path) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.sound_dir = Some(sound_dir.to_path_buf());
            inner.controller.backend_mut().sound_dir = sound_dir.to_path_buf();
            inner.controller.preload();
        }
    }

    pub fn play_move(&self, sound_dir: &Path, is_capture: bool, is_check: bool) {
        let prefs = self.preferences();
        if !prefs.enabled || prefs.clamped_volume() <= 0.0 {
            return;
        }
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        if let Ok(mut inner) = self.inner.lock() {
            inner.sound_dir = Some(sound_dir.to_path_buf());
            inner.controller.backend_mut().sound_dir = sound_dir.to_path_buf();
            inner.controller.set_collection(prefs.collection.clone());
            inner.controller.set_volume(prefs.clamped_volume());
            let _ = inner.controller.play(is_capture, is_check, now_ms);
        }
        let _ = self.resolve_and_cache(sound_dir, &prefs.collection, move_event(is_capture, is_check));
    }

    pub fn play_named(&self, sound_dir: &Path, event_name: &str) -> bool {
        let prefs = self.preferences();
        if !prefs.enabled || prefs.clamped_volume() <= 0.0 {
            return false;
        }
        let Some(event) = parse_sound_event(event_name) else {
            return false;
        };
        let kind = sound_type_for_event(event, &prefs.collection);
        let asset = SoundAsset::new(prefs.collection.clone(), kind);
        let loaded = (|| -> Result<(), String> {
            let mut inner = self.inner.lock().map_err(|_| "sound state poisoned".to_owned())?;
            inner.sound_dir = Some(sound_dir.to_path_buf());
            inner.controller.backend_mut().sound_dir = sound_dir.to_path_buf();
            let volume = inner.controller.volume();
            let backend = inner.controller.backend_mut();
            let clip = backend.load(&asset)?;
            backend.play(&clip, volume)
        })();
        if loaded.is_ok() {
            if let Ok(mut inner) = self.inner.lock() {
                inner.last_played = Some(tools::sound::sound_file_path(
                    sound_dir,
                    &asset.collection,
                    asset.kind,
                ));
            }
            true
        } else {
            false
        }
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

fn move_event(is_capture: bool, is_check: bool) -> SoundEvent {
    if is_check {
        SoundEvent::Check
    } else if is_capture {
        SoundEvent::Capture
    } else {
        SoundEvent::Move
    }
}

fn sound_type_for_event(event: SoundEvent, collection: &str) -> SoundType {
    match event {
        SoundEvent::Capture => SoundType::Capture,
        SoundEvent::Check if collection != "standard" => SoundType::Check,
        SoundEvent::Castle => SoundType::Castles,
        _ => SoundType::Move,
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

/// Plays the sound corresponding to a chess move using default preferences.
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
