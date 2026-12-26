//! Sound catalog, selection, volume/throttle state and the playback boundary,
//! ported from `src/utils/sound.ts`, `src/components/settings/SoundSelect.tsx`,
//! and `src-tauri/src/sound.rs` (v0.3.3).
//!
//! The Tauri app used Web Audio: it resolved `sound/<collection>/<type>.mp3`,
//! preloaded/decoded Move/Capture/Check once, and on Linux fetched the files
//! from a localhost Range-capable HTTP server. This crate keeps the same
//! catalog/selection/throttle/preload semantics and exposes a [`SoundBackend`]
//! trait that the GPUI app can implement with its audio output. The asset
//! files remain in the repository `sound/` directory; no re-encoding is done.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// localStorage keys and defaults from `src/state/atoms.ts`.
pub const SOUND_COLLECTION_KEY: &str = "sound-collection";
pub const SOUND_VOLUME_KEY: &str = "sound-volume";
pub const DEFAULT_SOUND_COLLECTION: &str = "standard";
pub const DEFAULT_SOUND_VOLUME: f32 = 0.8;

/// Defaults seeded into the settings map for `sound-collection` and
/// `sound-volume` (`src/state/atoms.ts`).
#[derive(Clone, Debug, PartialEq)]
pub struct SoundSettings {
    pub collection: String,
    pub volume: f32,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            collection: DEFAULT_SOUND_COLLECTION.to_owned(),
            volume: DEFAULT_SOUND_VOLUME,
        }
    }
}

/// `snapToFive` from `VolumeSlider.tsx`: a percentage snaps to the nearest
/// multiple of five when within `threshold` (default 1).
pub fn snap_volume_percent(value: f64, threshold: f64) -> f64 {
    let nearest = (value / 5.0).round() * 5.0;
    if (value - nearest).abs() <= threshold {
        nearest
    } else {
        value
    }
}

pub fn clamp_volume(volume: f32) -> f32 {
    volume.clamp(0.0, 1.0)
}

/// `playSound` plays at most one sound every 75 ms.
pub const MIN_PLAY_INTERVAL_MS: u64 = 75;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SoundType {
    Move,
    Capture,
    Check,
    Castles,
}

impl SoundType {
    pub const fn as_str(self) -> &'static str {
        match self {
            SoundType::Move => "Move",
            SoundType::Capture => "Capture",
            SoundType::Check => "Check",
            SoundType::Castles => "Castles",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundCollection {
    pub id: &'static str,
    /// Label shown by the v0.3.3 SoundSelect component.
    pub label: &'static str,
    /// Sound files shipped for this collection.
    pub files: &'static [SoundType],
}

const FULL: &[SoundType] = &[SoundType::Move, SoundType::Capture, SoundType::Check];
const LISP: &[SoundType] = &[
    SoundType::Move,
    SoundType::Capture,
    SoundType::Check,
    SoundType::Castles,
];
const STANDARD: &[SoundType] = &[SoundType::Move, SoundType::Capture];

/// Collection ids/labels in the exact SoundSelect order.
pub const SOUND_COLLECTIONS: [SoundCollection; 8] = [
    SoundCollection { id: "futuristic", label: "Futuristic", files: FULL },
    SoundCollection { id: "lisp", label: "Lisp", files: LISP },
    SoundCollection { id: "nes", label: "NES", files: FULL },
    SoundCollection { id: "piano", label: "Piano", files: FULL },
    SoundCollection { id: "robot", label: "Robot", files: FULL },
    SoundCollection { id: "sfx", label: "SFX", files: FULL },
    SoundCollection { id: "standard", label: "Standard", files: STANDARD },
    SoundCollection { id: "woodland", label: "WoodLand", files: FULL },
];

pub fn sound_collection(id: &str) -> Option<&'static SoundCollection> {
    SOUND_COLLECTIONS.iter().find(|collection| collection.id == id)
}

/// `preloadSounds` warms Move, Capture and Check for the current collection.
pub const PRELOAD_TYPES: [SoundType; 3] = [SoundType::Move, SoundType::Capture, SoundType::Check];

/// Selection from `playSound(capture, check)`:
/// Move, Capture if capturing, then Check for non-standard collections.
pub fn select_sound_type(collection: &str, capture: bool, check: bool) -> SoundType {
    let mut kind = SoundType::Move;
    if capture {
        kind = SoundType::Capture;
    }
    if collection != "standard" && check {
        kind = SoundType::Check;
    }
    kind
}

/// Candidate path relative to the `sound/` resource directory.
pub fn sound_resource_relative(collection: &str, kind: SoundType) -> String {
    format!("sound/{collection}/{}.mp3", kind.as_str())
}

/// Path inside the bundled/resource `sound/` directory.
pub fn sound_file_path(sound_dir: &Path, collection: &str, kind: SoundType) -> PathBuf {
    sound_dir.join(collection).join(format!("{}.mp3", kind.as_str()))
}

pub fn sound_relative_path(collection: &str, kind: SoundType) -> String {
    format!("{collection}/{}.mp3", kind.as_str())
}

/// URL built by the v0.3.3 Linux sound server frontend path.
pub fn linux_sound_url(port: u16, collection: &str, kind: SoundType) -> String {
    format!(
        "http://127.0.0.1:{port}/{collection}/{}.mp3",
        kind.as_str()
    )
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SoundAsset {
    pub collection: String,
    pub kind: SoundType,
}

impl SoundAsset {
    pub fn new(collection: impl Into<String>, kind: SoundType) -> Self {
        Self {
            collection: collection.into(),
            kind,
        }
    }

    pub fn relative_path(&self) -> String {
        sound_relative_path(&self.collection, self.kind)
    }

    pub fn resource_relative(&self) -> String {
        sound_resource_relative(&self.collection, self.kind)
    }

    pub fn file_path(&self, sound_dir: &Path) -> PathBuf {
        sound_file_path(sound_dir, &self.collection, self.kind)
    }
}

/// Playback integration boundary. Implementations load/decode an asset once
/// (see [`SoundController::preload`]) and play the returned buffer at a volume
/// in `0.0..=1.0`. Errors are surfaced to the caller; preload failures are not
/// cached and retry on the next attempt, matching `bufferCache` in `sound.ts`.
pub trait SoundBackend {
    type Sound;
    type Error: std::fmt::Display;

    fn load(&mut self, asset: &SoundAsset) -> Result<Self::Sound, Self::Error>;
    fn play(&mut self, sound: &Self::Sound, volume: f32) -> Result<(), Self::Error>;
}

/// Stateful sound controller: collection/volume, 75 ms throttle, lazy decoded
/// cache and preload behavior of `src/utils/sound.ts`.
pub struct SoundController<B: SoundBackend> {
    collection: String,
    volume: f32,
    last_time_ms: Option<u64>,
    loaded: BTreeMap<SoundAsset, B::Sound>,
    backend: B,
}

impl<B: SoundBackend> SoundController<B> {
    pub fn new(backend: B) -> Self {
        Self {
            collection: DEFAULT_SOUND_COLLECTION.to_owned(),
            volume: DEFAULT_SOUND_VOLUME,
            last_time_ms: None,
            loaded: BTreeMap::new(),
            backend,
        }
    }

    pub fn with_state(backend: B, collection: impl Into<String>, volume: f32) -> Self {
        Self {
            collection: collection.into(),
            volume,
            last_time_ms: None,
            loaded: BTreeMap::new(),
            backend,
        }
    }

    pub fn collection(&self) -> &str {
        &self.collection
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn set_collection(&mut self, collection: impl Into<String>) {
        self.collection = collection.into();
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume;
    }

    pub fn loaded_count(&self) -> usize {
        self.loaded.len()
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    pub fn asset_for(&self, capture: bool, check: bool) -> SoundAsset {
        SoundAsset::new(
            self.collection.clone(),
            select_sound_type(&self.collection, capture, check),
        )
    }

    fn ensure_loaded(&mut self, asset: &SoundAsset) -> Result<(), B::Error> {
        if self.loaded.contains_key(asset) {
            return Ok(());
        }
        let sound = self.backend.load(asset)?;
        self.loaded.insert(asset.clone(), sound);
        Ok(())
    }

    /// Loads one asset once; a failed load stays retryable.
    pub fn preload_asset(&mut self, asset: &SoundAsset) -> Result<(), B::Error> {
        self.ensure_loaded(asset)
    }

    /// Loads the current collection's Move/Capture/Check assets. Failures are
    /// ignored (the next preload or play retries), matching `preloadSounds`.
    pub fn preload(&mut self) {
        let collection = self.collection.clone();
        for kind in PRELOAD_TYPES {
            let asset = SoundAsset::new(collection.clone(), kind);
            let _ = self.ensure_loaded(&asset);
        }
    }

    /// Plays the move/capture/check sound, or `None` when throttled. A load or
    /// playback error is returned to the caller (the Tauri UI logged it).
    pub fn play(
        &mut self,
        capture: bool,
        check: bool,
        now_ms: u64,
    ) -> Option<Result<(), B::Error>> {
        if let Some(last) = self.last_time_ms
            && now_ms.saturating_sub(last) < MIN_PLAY_INTERVAL_MS
        {
            return None;
        }
        self.last_time_ms = Some(now_ms);
        let asset = self.asset_for(capture, check);
        if let Err(err) = self.ensure_loaded(&asset) {
            return Some(Err(err));
        }
        let Self {
            loaded,
            backend,
            volume,
            ..
        } = self;
        let Some(sound) = loaded.get(&asset) else {
            return None;
        };
        Some(backend.play(sound, *volume))
    }
}

// ------------------------------------------------------------------ Linux HTTP sound server helpers

/// Legacy Tauri state for `get_sound_server_port`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundServerPort(pub u16);

pub fn get_sound_server_port(port: SoundServerPort) -> Result<u16, String> {
    Ok(port.0)
}

/// Parses a single HTTP `Range: bytes=...` header exactly like
/// `parse_range` in `src-tauri/src/sound.rs`.
pub fn parse_range(range_header: &str, total_len: usize) -> Option<(usize, usize)> {
    let range_str = range_header.strip_prefix("bytes=")?;
    let mut parts = range_str.splitn(2, '-');
    let start_str = parts.next()?.trim();
    let end_str = parts.next()?.trim();
    if total_len == 0 {
        return None;
    }

    let (start, end) = if start_str.is_empty() {
        let suffix: usize = end_str.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        (total_len.saturating_sub(suffix), total_len - 1)
    } else {
        let start = start_str.parse().ok()?;
        let end = if end_str.is_empty() {
            total_len - 1
        } else {
            end_str.parse::<usize>().ok()?.min(total_len - 1)
        };
        (start, end)
    };

    if start <= end && start < total_len {
        Some((start, end))
    } else {
        None
    }
}

pub fn sound_content_type_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("mp3") => "audio/mpeg",
        Some("ogg") => "audio/ogg",
        Some("wav") => "audio/wav",
        Some("flac") => "audio/flac",
        _ => "application/octet-stream",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundFileError {
    NotFound,
    Forbidden,
    Internal,
}

impl SoundFileError {
    /// Locale key for the user-facing sound-loading failure.
    pub const fn translation_key(self) -> &'static str {
        match self {
            SoundFileError::NotFound => "Tools.Sound.NotFound",
            SoundFileError::Forbidden => "Tools.Sound.Forbidden",
            SoundFileError::Internal => "Tools.Sound.Internal",
        }
    }
}

impl std::fmt::Display for SoundFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            SoundFileError::NotFound => "sound file not found",
            SoundFileError::Forbidden => "sound path is outside the sound directory",
            SoundFileError::Internal => "sound directory is unavailable",
        })
    }
}

/// Concrete URL integration backend matching v0.3.3 `src/utils/sound.ts`:
/// Linux resolves `http://127.0.0.1:<port>/<collection>/<type>.mp3`, other
/// platforms use the asset-protocol URL for the bundled `sound/` file. Files
/// are read once into the controller cache; `on_play` hands the bytes/URL to
/// the platform audio output (Web Audio in v0.3.3).
pub struct UrlSoundBackend {
    sound_dir: PathBuf,
    linux_port: Option<u16>,
    asset_url: Box<dyn FnMut(&Path) -> String + Send>,
    on_play: Box<dyn FnMut(&LoadedSound, f32) + Send>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedSound {
    pub asset: SoundAsset,
    pub url: String,
    pub bytes: Vec<u8>,
}

impl UrlSoundBackend {
    pub fn new(
        sound_dir: impl Into<PathBuf>,
        linux_port: Option<u16>,
        asset_url: impl FnMut(&Path) -> String + Send + 'static,
        on_play: impl FnMut(&LoadedSound, f32) + Send + 'static,
    ) -> Self {
        Self {
            sound_dir: sound_dir.into(),
            linux_port,
            asset_url: Box::new(asset_url),
            on_play: Box::new(on_play),
        }
    }

    pub fn url_for(&mut self, asset: &SoundAsset) -> String {
        if let Some(port) = self.linux_port {
            linux_sound_url(port, &asset.collection, asset.kind)
        } else {
            let path = sound_file_path(&self.sound_dir, &asset.collection, asset.kind);
            (self.asset_url)(&path)
        }
    }
}

impl SoundBackend for UrlSoundBackend {
    type Sound = LoadedSound;
    type Error = String;

    fn load(&mut self, asset: &SoundAsset) -> Result<Self::Sound, Self::Error> {
        let path = resolve_sound_file(&self.sound_dir, &asset.relative_path())
            .map_err(|error| error.to_string())?;
        let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
        let url = self.url_for(asset);
        Ok(LoadedSound {
            asset: asset.clone(),
            url,
            bytes,
        })
    }

    fn play(&mut self, sound: &Self::Sound, volume: f32) -> Result<(), Self::Error> {
        (self.on_play)(sound, volume);
        Ok(())
    }
}

/// Canonical containment check from the Linux sound server.
pub fn resolve_sound_file(sound_dir: &Path, requested: &str) -> Result<PathBuf, SoundFileError> {
    let file_path = sound_dir.join(requested);
    let canonical = file_path.canonicalize().map_err(|_| SoundFileError::NotFound)?;
    let dir_canonical = sound_dir
        .canonicalize()
        .map_err(|_| SoundFileError::Internal)?;
    if !canonical.starts_with(&dir_canonical) {
        return Err(SoundFileError::Forbidden);
    }
    Ok(canonical)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundHttpResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub accept_ranges: &'static str,
    pub content_length: usize,
    pub content_range: Option<String>,
    pub access_control_allow_origin: &'static str,
    pub body: Vec<u8>,
}

/// Pure response builder matching `serve_sound` in `src-tauri/src/sound.rs`.
/// Status 200 with the full body is used for absent/invalid ranges.
pub fn sound_http_response(
    path: &Path,
    data: &[u8],
    range_header: Option<&str>,
) -> SoundHttpResponse {
    let total_len = data.len();
    let content_type = sound_content_type_for(path);
    if let Some(range_val) = range_header
        && let Some((start, end)) = parse_range(range_val, total_len)
    {
        let chunk = data[start..=end].to_vec();
        return SoundHttpResponse {
            status: 206,
            content_type,
            accept_ranges: "bytes",
            content_length: chunk.len(),
            content_range: Some(format!("bytes {start}-{end}/{total_len}")),
            access_control_allow_origin: "*",
            body: chunk,
        };
    }
    SoundHttpResponse {
        status: 200,
        content_type,
        accept_ranges: "bytes",
        content_length: total_len,
        content_range: None,
        access_control_allow_origin: "*",
        body: data.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MockBackend {
        loads: Vec<SoundAsset>,
        plays: Vec<(SoundAsset, f32)>,
        fail_loads: bool,
    }

    impl SoundBackend for MockBackend {
        type Sound = SoundAsset;
        type Error = String;

        fn load(&mut self, asset: &SoundAsset) -> Result<Self::Sound, Self::Error> {
            self.loads.push(asset.clone());
            if self.fail_loads {
                return Err("load failed".to_owned());
            }
            Ok(asset.clone())
        }

        fn play(&mut self, sound: &Self::Sound, volume: f32) -> Result<(), Self::Error> {
            self.plays.push((sound.clone(), volume));
            Ok(())
        }
    }

    #[test]
    fn catalog_has_unique_ids_registered_files_and_defaults() {
        let ids: Vec<&str> = SOUND_COLLECTIONS.iter().map(|c| c.id).collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
        assert!(sound_collection("standard").is_some());
        assert_eq!(DEFAULT_SOUND_COLLECTION, "standard");
        assert_eq!(DEFAULT_SOUND_VOLUME, 0.8);
        assert_eq!(snap_volume_percent(49.0, 1.0), 50.0);
        assert_eq!(snap_volume_percent(47.0, 1.0), 47.0);
        assert_eq!(clamp_volume(1.5), 1.0);
        assert_eq!(SoundSettings::default().volume, 0.8);
        assert_eq!(SOUND_COLLECTION_KEY, "sound-collection");
        assert_eq!(SOUND_VOLUME_KEY, "sound-volume");
        for collection in SOUND_COLLECTIONS {
            for kind in collection.files {
                let rel = sound_relative_path(collection.id, *kind);
                assert!(rel.ends_with(".mp3"));
                assert!(rel.starts_with(collection.id));
            }
        }
        assert_eq!(SOUND_COLLECTIONS[0].id, "futuristic");
        assert_eq!(SOUND_COLLECTIONS[7].id, "woodland");
        assert_eq!(SOUND_COLLECTIONS[6].label, "Standard");
    }

    #[test]
    fn sound_type_selection_matches_source() {
        assert_eq!(select_sound_type("standard", false, false), SoundType::Move);
        assert_eq!(select_sound_type("standard", true, false), SoundType::Capture);
        assert_eq!(select_sound_type("standard", false, true), SoundType::Move);
        assert_eq!(select_sound_type("standard", true, true), SoundType::Capture);
        assert_eq!(select_sound_type("sfx", false, true), SoundType::Check);
        assert_eq!(select_sound_type("sfx", true, true), SoundType::Check);
        assert_eq!(linux_sound_url(1234, "standard", SoundType::Move), "http://127.0.0.1:1234/standard/Move.mp3");
        assert_eq!(
            sound_resource_relative("standard", SoundType::Move),
            "sound/standard/Move.mp3"
        );
    }

    #[test]
    fn preload_is_deduplicated_and_player_throttles_at_seventy_five_ms() {
        let mut controller = SoundController::new(MockBackend::default());
        controller.preload();
        controller.preload();
        assert_eq!(controller.backend().loads.len(), 3);
        assert_eq!(controller.loaded_count(), 3);

        assert!(controller.play(false, false, 1_000).is_some());
        assert!(controller.backend().plays.len() == 1);
        assert_eq!(controller.backend().plays[0].1, 0.8);
        // Within 75 ms: dropped, including the lastTime update behavior.
        assert!(controller.play(true, true, 1_050).is_none());
        assert_eq!(controller.backend().plays.len(), 1);
        assert!(controller.play(true, true, 1_075).is_some());
        // Non-standard collection + check selects Check (overrides Capture).
        controller.set_collection("sfx");
        controller.set_volume(0.25);
        controller.preload();
        assert!(controller.play(true, true, 1_200).is_some());
        let last = controller.backend().plays.last().unwrap();
        assert_eq!(last.0.kind, SoundType::Check);
        assert_eq!(last.1, 0.25);
        assert_eq!(controller.backend().loads.len(), 6);
        // Decoded cache is reused when playing the same asset again.
        assert!(controller.play(false, false, 1_300).is_some());
        assert_eq!(controller.backend().loads.len(), 6);
    }

    #[test]
    fn failed_preload_is_retried_and_load_errors_surface() {
        let mut controller = SoundController::with_state(
            MockBackend {
                fail_loads: true,
                ..MockBackend::default()
            },
            "standard",
            0.8,
        );
        controller.preload();
        assert_eq!(controller.backend().loads.len(), 3);
        assert_eq!(controller.loaded_count(), 0);
        controller.backend_mut().fail_loads = false;
        assert!(controller.play(false, false, 100).unwrap().is_ok());
        assert_eq!(controller.backend().loads.len(), 4);
        assert_eq!(controller.loaded_count(), 1);
    }

    #[test]
    fn range_parser_and_http_response_match_server() {
        assert_eq!(parse_range("bytes=0-3", 10), Some((0, 3)));
        assert_eq!(parse_range("bytes=5-", 10), Some((5, 9)));
        assert_eq!(parse_range("bytes=-4", 10), Some((6, 9)));
        assert_eq!(parse_range("bytes=20-30", 10), None);
        assert_eq!(parse_range("items=0-1", 10), None);
        assert_eq!(parse_range("bytes=0-1", 0), None);
        assert_eq!(sound_content_type_for(Path::new("a.mp3")), "audio/mpeg");
        assert_eq!(sound_content_type_for(Path::new("a.ogg")), "audio/ogg");
        assert_eq!(sound_content_type_for(Path::new("a.wav")), "audio/wav");
        assert_eq!(sound_content_type_for(Path::new("a.flac")), "audio/flac");
        assert_eq!(sound_content_type_for(Path::new("a.txt")), "application/octet-stream");

        let data = b"0123456789";
        let partial = sound_http_response(Path::new("x.mp3"), data, Some("bytes=2-5"));
        assert_eq!(partial.status, 206);
        assert_eq!(partial.content_length, 4);
        assert_eq!(partial.content_range.as_deref(), Some("bytes 2-5/10"));
        assert_eq!(partial.body, b"2345".to_vec());
        let full = sound_http_response(Path::new("x.mp3"), data, None);
        assert_eq!(full.status, 200);
        assert_eq!(full.body, data.to_vec());
    }

    #[test]
    fn url_backend_loads_once_and_plays_via_callback() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("sound");
        std::fs::create_dir_all(dir.join("standard")).unwrap();
        std::fs::write(dir.join("standard/Move.mp3"), b"id3").unwrap();
        std::fs::write(dir.join("standard/Capture.mp3"), b"id3").unwrap();
        let played = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, f32)>::new()));
        let played_clone = std::sync::Arc::clone(&played);
        let backend = UrlSoundBackend::new(
            dir.clone(),
            Some(1234),
            |path| format!("asset://{}", path.display()),
            move |sound, volume| {
                played_clone
                    .lock()
                    .unwrap()
                    .push((sound.url.clone(), volume));
            },
        );
        let mut controller = SoundController::new(backend);
        controller.preload();
        controller.preload();
        assert_eq!(controller.loaded_count(), 2);
        assert!(controller.play(false, false, 100).unwrap().is_ok());
        let calls = played.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "http://127.0.0.1:1234/standard/Move.mp3");
        assert_eq!(calls[0].1, 0.8);
    }

    #[test]
    fn sound_file_resolution_rejects_traversal_and_missing_files() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("sound");
        std::fs::create_dir_all(dir.join("standard")).unwrap();
        std::fs::write(dir.join("standard/Move.mp3"), b"id3").unwrap();
        std::fs::write(temp.path().join("secret.mp3"), b"secret").unwrap();
        assert!(resolve_sound_file(&dir, "standard/Move.mp3").is_ok());
        assert_eq!(
            resolve_sound_file(&dir, "../secret.mp3"),
            Err(SoundFileError::Forbidden)
        );
        assert_eq!(
            resolve_sound_file(&dir, "standard/Missing.mp3"),
            Err(SoundFileError::NotFound)
        );
    }
}
