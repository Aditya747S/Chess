//! Settings/state persistence contracts on top of `platform::{settings, paths,
//! atomic}`.
//!
//! Storage split in v0.3.3 (kept unchanged for migration):
//!
//! **localStorage** (stored in `settings.json` via `LegacySettings`, unknown
//! keys preserved verbatim): board/board-piece/theme/coach/puzzle settings,
//! `font-size-v2`, `i18nextLng`, directory overrides, `sessions` (may contain
//! account tokens — never log settings values), `recent-files` (bounded to 10),
//! `default-engine-matrix-v1`, `default-kibitzer-matrix-v1`,
//! `kibitzer-same-as-engines-v1`, pinned/detached/explain engine selection,
//! `tabs`-independent layout keys (`wb-windows-state-v5`,
//! `wb-compact-windows-state-v4`, `wb-fullscreen-windows-state-v1`,
//! `wb-game-report-window`, `ag-split:*`, `training-rail-width`,
//! `explain-moves-limit`, `chess-keybinds-v1`, Elo/tutor/training progress,
//! `gm-training-record-v1`, `path2000-board-v1-*`).
//!
//! **sessionStorage** (never written to `settings.json`): `tabs`, `activeTab`,
//! `expanded-directories`, `database-view`, `database-conversion-state`,
//! per-tab tree snapshots keyed by the tab id, `training-tab-config:<tabId>`
//! and the transient `lichess_player_alias`.
//!
//! Secrets and user data are never formatted into logs by this crate; errors
//! come from `PlatformError` and only carry paths/parse context.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::sync::Mutex;

use platform::atomic::WriteOutcome;
use platform::paths::{AppPaths, PathOverrides};
use platform::settings::{
    LegacySettings, LOCALE_KEY, MAX_SETTINGS_BYTES, default_settings, load_settings,
    migrate_settings, normalize_font_size_percent, save_settings,
};
use platform::PlatformError;
use platform::storage::StorageExport;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::keybinds::{KEYBINDS_STORAGE_KEY, KeyMap};
use crate::layout::{
    AG_SPLIT_PREFIX, TRAINING_RAIL_WIDTH_KEY, WB_COMPACT_WINDOWS_STATE_KEY,
    WB_FULLSCREEN_WINDOWS_STATE_KEY, WB_WINDOWS_STATE_KEY,
};
use crate::tabs::{
    ACTIVE_TAB_SESSION_KEY, EXPANDED_DIRECTORIES_SESSION_KEY, TABS_SESSION_KEY,
    TRAINING_TAB_CONFIG_PREFIX, Tab, WorkspaceState,
};
use crate::windows::{
    DETACHED_EVAL_KEY, ELO_FLAVOUR_SELECTED_KEY, EXPLAIN_MOVES_ENGINE_KEY,
    EXPLAIN_MOVES_LIMIT_KEY, GM_RECORD_KEY, PATH_BOARD_KEY_PREFIX, REPORT_GEOMETRY_KEY,
};

pub const RECENT_FILES_KEY: &str = "recent-files";
pub const MAX_RECENT_FILES: usize = 10;
pub const DEFAULT_ENGINE_MATRIX_KEY: &str = "default-engine-matrix-v1";
pub const DEFAULT_KIBITZER_MATRIX_KEY: &str = "default-kibitzer-matrix-v1";
pub const KIBITZER_SAME_AS_ENGINES_KEY: &str = "kibitzer-same-as-engines-v1";

pub const PINNED_ENGINE_IDS_KEY: &str = "pinned-engine-ids";

/// Serializes settings read-modify-write cycles shared by the UI thread and
/// background download/OAuth workers so concurrent saves cannot lose updates.
pub static SETTINGS_IO_LOCK: Mutex<()> = Mutex::new(());


/// Documented localStorage keys owned by the app/model layer (the full default
/// settings list lives in `platform::settings::default_settings`).
pub const LOCAL_STORAGE_KEYS: &[&str] = &[
    KEYBINDS_STORAGE_KEY,
    RECENT_FILES_KEY,
    DEFAULT_ENGINE_MATRIX_KEY,
    DEFAULT_KIBITZER_MATRIX_KEY,
    KIBITZER_SAME_AS_ENGINES_KEY,
    PINNED_ENGINE_IDS_KEY,
    "engine-defaults-seeded",
    "fun-engines-seeded",
    "standard-fun-engines-seeded",
    DETACHED_EVAL_KEY,
    EXPLAIN_MOVES_ENGINE_KEY,
    EXPLAIN_MOVES_LIMIT_KEY,
    REPORT_GEOMETRY_KEY,
    "wb-report-dock-side",
    "wb-analysis-board-open",
    WB_WINDOWS_STATE_KEY,
    WB_COMPACT_WINDOWS_STATE_KEY,
    WB_FULLSCREEN_WINDOWS_STATE_KEY,
    TRAINING_RAIL_WIDTH_KEY,
    ELO_FLAVOUR_SELECTED_KEY,
    "elo-flavours",
    "elo-flavour-ranges",
    "tutor-progress",
    GM_RECORD_KEY,
    "campaign-progress-v1",
    "campaign-wash-queue-v1",
    "path-to-2000-progress",
    "wb-game-drill-stats",
    "wb-half-mate-progress",
    "wb-vision-best-scores",
    "daily-test-history-v1",
    "challenge-101-history-v1",
    "strength-attempts-v1",
    "resistance-record",
    "report-settings",
    "sts-best-scores-v1",
    "mate-course-progress-v1",
    "tactical-repetition-v1",
    "bundled-repertoires-seeded-v3",
    "practice-auto-difficulty",
    "sessions",
];

/// Documented sessionStorage keys. Bare tab-id keys (tree snapshots) and
/// `training-tab-config:<id>` are session-only too.
pub const SESSION_STORAGE_KEYS: &[&str] = &[
    TABS_SESSION_KEY,
    ACTIVE_TAB_SESSION_KEY,
    EXPANDED_DIRECTORIES_SESSION_KEY,
    "database-view",
    "database-conversion-state",
    "lichess_player_alias",
];

pub const DYNAMIC_LOCAL_STORAGE_PREFIXES: &[&str] = &[
    AG_SPLIT_PREFIX,
    PATH_BOARD_KEY_PREFIX,
    "deck-",
];

pub const DYNAMIC_SESSION_STORAGE_PREFIXES: &[&str] = &[TRAINING_TAB_CONFIG_PREFIX];

pub(crate) fn read_json_setting<T: DeserializeOwned>(
    settings: &LegacySettings,
    key: &str,
) -> Option<T> {
    let value = settings.get(key)?;
    decode_json_value(value)
}

fn decode_json_value<T: DeserializeOwned>(value: Value) -> Option<T> {
    match value {
        Value::String(text) => serde_json::from_str(&text).ok(),
        other => serde_json::from_value(other).ok(),
    }
}

pub(crate) fn write_json_setting<T: Serialize>(
    settings: &mut LegacySettings,
    key: &str,
    value: &T,
) {
    if let Err(err) = write_json_setting_result(settings, key, value) {
        // Keep prior value intact; surface in debug logs only, no panic.
        // Caller uses typed restore defaults when value is missing/invalid.
        eprintln!("persistence: failed to serialize setting {key}: {err}");
    }
}

pub(crate) fn write_json_setting_result<T: Serialize>(
    settings: &mut LegacySettings,
    key: &str,
    value: &T,
) -> Result<(), serde_json::Error> {
    let text = serde_json::to_string(value)?;
    settings.set(key, Value::String(text));
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecentFileKind {
    Game,
    Repertoire,
    Tournament,
    Puzzle,
    Other,
}

impl Default for RecentFileKind {
    fn default() -> Self {
        Self::Other
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFile {
    pub name: String,
    pub path: String,
    #[serde(rename = "type")]
    pub kind: RecentFileKind,
    #[serde(rename = "lastOpened")]
    pub last_opened: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentFiles {
    entries: Vec<RecentFile>,
}

impl RecentFiles {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entries(&self) -> &[RecentFile] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Adds/refreshes a recent file at the front, deduplicating by path and
    /// bounding the list to [`MAX_RECENT_FILES`].
    pub fn add(
        &mut self,
        name: impl Into<String>,
        path: impl Into<String>,
        kind: RecentFileKind,
        now: u64,
    ) {
        let path = path.into();
        self.entries.retain(|entry| entry.path != path);
        self.entries.insert(
            0,
            RecentFile {
                name: name.into(),
                path,
                kind,
                last_opened: now,
            },
        );
        self.entries.truncate(MAX_RECENT_FILES);
    }

    pub fn restore(settings: &LegacySettings) -> Self {
        let mut entries = Vec::new();
        match settings.get(RECENT_FILES_KEY) {
            Some(Value::Array(items)) => {
                for item in items {
                    if entries.len() >= MAX_RECENT_FILES {
                        break;
                    }
                    if let Ok(entry) = serde_json::from_value::<RecentFile>(item) {
                        if !entry.path.is_empty()
                            && !entries.iter().any(|existing: &RecentFile| {
                                existing.path == entry.path
                            })
                        {
                            entries.push(entry);
                        }
                    }
                }
            }
            Some(Value::String(text)) => {
                if let Ok(items) = serde_json::from_str::<Vec<RecentFile>>(&text) {
                    for entry in items {
                        if entries.len() >= MAX_RECENT_FILES {
                            break;
                        }
                        if !entry.path.is_empty()
                            && !entries
                                .iter()
                                .any(|existing| existing.path == entry.path)
                        {
                            entries.push(entry);
                        }
                    }
                }
            }
            _ => {}
        }
        Self { entries }
    }

    pub fn persist(&self, settings: &mut LegacySettings) {
        write_json_setting(settings, RECENT_FILES_KEY, &self.entries);
    }

    /// Remove entries whose paths no longer exist on disk. Returns number removed.
    pub fn validate_existing(&mut self) -> usize {
        let before = self.entries.len();
        self.entries.retain(|entry| std::path::Path::new(&entry.path).exists());
        before.saturating_sub(self.entries.len())
    }

    /// Mark/open a recent file: move to front and refresh timestamp.
    pub fn touch_open(&mut self, path: &str, now: u64) -> bool {
        if let Some(pos) = self.entries.iter().position(|e| e.path == path) {
            let mut entry = self.entries.remove(pos);
            entry.last_opened = now;
            self.entries.insert(0, entry);
            return true;
        }
        false
    }

    pub fn remove_path(&mut self, path: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.path != path);
        before != self.entries.len()
    }
}

pub const DUE_POSITIONS_KEY: &str = "wb-due-positions-v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DuePosition {
    pub id: String,
    pub fen: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub due_at: u64,
    #[serde(default)]
    pub interval_days: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuePositions {
    #[serde(default)]
    pub items: Vec<DuePosition>,
}

impl DuePositions {
    pub fn restore(settings: &LegacySettings) -> Self {
        read_json_setting(settings, DUE_POSITIONS_KEY).unwrap_or_default()
    }

    pub fn persist(&self, settings: &mut LegacySettings) {
        write_json_setting(settings, DUE_POSITIONS_KEY, self);
    }

    pub fn due_now(&self, now: u64) -> Vec<&DuePosition> {
        let mut items: Vec<&DuePosition> = self.items.iter().filter(|p| p.due_at <= now).collect();
        items.sort_by_key(|p| p.due_at);
        items
    }

    pub fn upsert(&mut self, pos: DuePosition) {
        if let Some(existing) = self.items.iter_mut().find(|p| p.id == pos.id) {
            *existing = pos;
        } else {
            self.items.push(pos);
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|p| p.id != id);
        before != self.items.len()
    }
}

pub type DefaultEngineMatrix = BTreeMap<String, BTreeMap<String, String>>;

pub fn get_default_engine<'a>(
    matrix: &'a DefaultEngineMatrix,
    variant: &str,
    speed: &str,
) -> Option<&'a str> {
    matrix
        .get(variant)?
        .get(speed)
        .map(String::as_str)
        .filter(|id| !id.is_empty())
}

pub fn apply_default_engine(
    matrix: &DefaultEngineMatrix,
    engine_id: &str,
    variants: &[String],
    speeds: &[String],
) -> DefaultEngineMatrix {
    if engine_id.is_empty() {
        return matrix.clone();
    }
    let mut next = matrix.clone();
    for variant in variants {
        let entry = next.entry(variant.clone()).or_default();
        for speed in speeds {
            entry.insert(speed.clone(), engine_id.to_owned());
        }
    }
    next
}

pub fn default_engine_matrix_from_settings(settings: &LegacySettings) -> DefaultEngineMatrix {
    read_json_setting(settings, DEFAULT_ENGINE_MATRIX_KEY).unwrap_or_default()
}

pub fn default_kibitzer_matrix_from_settings(settings: &LegacySettings) -> DefaultEngineMatrix {
    read_json_setting(settings, DEFAULT_KIBITZER_MATRIX_KEY).unwrap_or_default()
}

pub fn kibitzer_same_as_engines_from_settings(settings: &LegacySettings) -> bool {
    settings.get_bool(KIBITZER_SAME_AS_ENGINES_KEY).unwrap_or(true)
}

pub fn resolved_kibitzer_matrix_from_settings(settings: &LegacySettings) -> DefaultEngineMatrix {
    if kibitzer_same_as_engines_from_settings(settings) {
        default_engine_matrix_from_settings(settings)
    } else {
        default_kibitzer_matrix_from_settings(settings)
    }
}

pub fn write_default_engine_matrix(settings: &mut LegacySettings, matrix: &DefaultEngineMatrix) {
    write_json_setting(settings, DEFAULT_ENGINE_MATRIX_KEY, matrix);
}

pub fn write_default_kibitzer_matrix(
    settings: &mut LegacySettings,
    matrix: &DefaultEngineMatrix,
) {
    write_json_setting(settings, DEFAULT_KIBITZER_MATRIX_KEY, matrix);
}

pub fn write_kibitzer_same_as_engines(settings: &mut LegacySettings, same: bool) {
    settings.set(KIBITZER_SAME_AS_ENGINES_KEY, Value::Bool(same));
}

pub fn pinned_engine_ids_from_settings(settings: &LegacySettings) -> Vec<String> {
    read_json_setting(settings, PINNED_ENGINE_IDS_KEY).unwrap_or_default()
}

pub fn write_pinned_engine_ids(settings: &mut LegacySettings, ids: &[String]) {
    write_json_setting(settings, PINNED_ENGINE_IDS_KEY, &ids.to_vec());
}

pub fn engine_defaults_seeded(settings: &LegacySettings) -> bool {
    settings.get_bool("engine-defaults-seeded").unwrap_or(false)
}

pub fn write_engine_defaults_seeded(settings: &mut LegacySettings, seeded: bool) {
    settings.set("engine-defaults-seeded", Value::Bool(seeded));
}

pub fn fun_engines_seeded(settings: &LegacySettings) -> bool {
    settings.get_bool("fun-engines-seeded").unwrap_or(false)
}

pub fn write_fun_engines_seeded(settings: &mut LegacySettings, seeded: bool) {
    settings.set("fun-engines-seeded", Value::Bool(seeded));
}

pub fn standard_fun_engines_seeded(settings: &LegacySettings) -> bool {
    settings
        .get_bool("standard-fun-engines-seeded")
        .unwrap_or(false)
}

pub fn write_standard_fun_engines_seeded(settings: &mut LegacySettings, seeded: bool) {
    settings.set("standard-fun-engines-seeded", Value::Bool(seeded));
}


/// Serializes the workspace sessionStorage pair (`tabs`, `activeTab`) exactly
/// as `JSON.stringify` in v0.3.3.
pub fn encode_workspace_session(workspace: &WorkspaceState) -> (String, String) {
    let tabs = serde_json::to_string(workspace.tabs()).unwrap_or_else(|_| "[]".to_owned());
    let active = serde_json::to_string(&workspace.active_tab_id())
        .unwrap_or_else(|_| "null".to_owned());
    (tabs, active)
}

/// Decodes the sessionStorage pair, tolerating missing/corrupt values.
pub fn decode_workspace_session(
    tabs_json: Option<&str>,
    active_json: Option<&str>,
) -> WorkspaceState {
    let tabs = tabs_json
        .and_then(|raw| serde_json::from_str::<Vec<Tab>>(raw).ok())
        .unwrap_or_default();
    let active = active_json
        .and_then(|raw| serde_json::from_str::<Option<String>>(raw).ok())
        .flatten();
    WorkspaceState::restore_session(tabs, active)
}

/// Merges imported legacy WebView localStorage entries into `settings`.
/// Existing native keys win; absent keys (including unknown keys) are copied,
/// decoded from their raw localStorage string form. Returns number added.
pub fn merge_legacy_local_entries(
    settings: &mut LegacySettings,
    export: &StorageExport,
) -> usize {
    let mut added = 0usize;
    for (key, raw) in &export.entries {
        if settings.contains_key(key) {
            continue;
        }
        let value = serde_json::from_str::<Value>(raw).unwrap_or_else(|_| Value::String(raw.clone()));
        settings.set(key.clone(), value);
        added += 1;
    }
    added
}

/// Merges imported legacy sessionStorage entries into a `SessionStore`.
pub fn merge_legacy_session_entries(
    session: &mut crate::session_store::SessionStore,
    export: &StorageExport,
) -> usize {
    let mut added = 0usize;
    for (key, raw) in &export.session_entries {
        if session.contains_key(key) {
            continue;
        }
        if session.set(key.clone(), raw.clone()) {
            added += 1;
        }
    }
    added
}

/// Imports the legacy WebView profile for the current platform (read-only;
/// source files are copied to a private temp directory by `platform::storage`).
pub fn import_legacy_profile(
    dirs: &platform::paths::AppDirs,
    platform: platform::paths::PlatformKind,
) -> Option<StorageExport> {
    use platform::storage::{LegacyStorageAdapter, ProfileStorageAdapter, StorageProvider};
    let provider = match platform {
        platform::paths::PlatformKind::Linux => StorageProvider::WebKitGtk,
        platform::paths::PlatformKind::MacOs => StorageProvider::WkWebView,
        platform::paths::PlatformKind::Windows => StorageProvider::WebView2,
    };
    ProfileStorageAdapter::new(provider, dirs).export().ok()
}

/// Settings file store. Unknown keys are kept in `LegacySettings`; known keys
/// are accessed through typed helpers. Values are never logged.
pub struct SettingsStore {
    paths: AppPaths,
    settings: LegacySettings,
    from_backup: bool,
}

impl SettingsStore {
    /// Loads and migrates settings. A missing file starts from the migrated
    /// defaults without writing; a corrupt file falls back to `.previous` via
    /// `platform::atomic` (`load_settings`). Other errors are returned so
    /// corrupt user data is never silently overwritten.
    pub fn load(paths: AppPaths) -> Result<Self, PlatformError> {
        let path = paths.settings_file();
        match load_settings(&path) {
            Ok((mut settings, from_backup)) => {
                migrate_settings(&mut settings);
                Ok(Self {
                    paths,
                    settings,
                    from_backup,
                })
            }
            Err(PlatformError::Io { ref source, .. })
                if source.kind() == ErrorKind::NotFound =>
            {
                let mut settings = default_settings();
                migrate_settings(&mut settings);
                Ok(Self {
                    paths,
                    settings,
                    from_backup: false,
                })
            }
            Err(error) => Err(error),
        }
    }

    /// Loads native settings and, when a legacy WebView profile is present,
    /// merges absent legacy localStorage entries before applying migrations.
    /// Existing native keys always win and the legacy profile is never modified.
    pub fn load_with_legacy_import(
        paths: AppPaths,
        platform: platform::paths::PlatformKind,
    ) -> Result<(Self, usize), PlatformError> {
        let export = import_legacy_profile(&paths.dirs, platform);
        let mut store = Self::load(paths)?;
        let mut imported = 0usize;
        if let Some(export) = export {
            imported = merge_legacy_local_entries(&mut store.settings, &export);
            if imported > 0 {
                migrate_settings(&mut store.settings);
            }
        }
        Ok((store, imported))
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    pub fn settings(&self) -> &LegacySettings {
        &self.settings
    }

    pub fn settings_mut(&mut self) -> &mut LegacySettings {
        &mut self.settings
    }

    pub fn from_backup(&self) -> bool {
        self.from_backup
    }

    pub fn max_settings_bytes(&self) -> usize {
        MAX_SETTINGS_BYTES
    }

    pub fn font_size_percent(&self) -> u32 {
        self.settings.font_size_percent()
    }

    pub fn set_font_size_percent(&mut self, value: f64) -> u32 {
        let normalized = normalize_font_size_percent(value);
        self.settings
            .set(platform::settings::FONT_SIZE_KEY, Value::from(normalized));
        normalized
    }

    pub fn locale(&self) -> String {
        self.settings.locale()
    }

    pub fn set_locale(&mut self, locale: impl Into<String>) {
        let locale = locale.into();
        let locale = locale.trim();
        let value = if locale.is_empty() {
            platform::settings::DEFAULT_LOCALE
        } else {
            locale
        };
        self.settings.set(LOCALE_KEY, Value::String(value.to_owned()));
    }

    pub fn directory_overrides(&self) -> PathOverrides {
        self.settings.directory_overrides()
    }

    /// Applies custom directory settings to the resolved platform paths.
    pub fn resolved_paths(&self) -> AppPaths {
        AppPaths::from_dirs(self.paths.dirs.clone(), self.settings.directory_overrides())
    }

    pub fn recent_files(&self) -> RecentFiles {
        RecentFiles::restore(&self.settings)
    }

    pub fn set_recent_files(&mut self, recent: &RecentFiles) {
        recent.persist(&mut self.settings);
    }

    pub fn add_recent_file(
        &mut self,
        name: impl Into<String>,
        path: impl Into<String>,
        kind: RecentFileKind,
        now: u64,
    ) {
        let mut recent = self.recent_files();
        recent.add(name, path, kind, now);
        self.set_recent_files(&recent);
    }

    pub fn validate_recent_files(&mut self) -> usize {
        let mut recent = self.recent_files();
        let removed = recent.validate_existing();
        if removed > 0 {
            self.set_recent_files(&recent);
        }
        removed
    }

    pub fn touch_recent_file(&mut self, path: &str, now: u64) -> bool {
        let mut recent = self.recent_files();
        let changed = recent.touch_open(path, now);
        if changed {
            self.set_recent_files(&recent);
        }
        changed
    }

    pub fn due_positions(&self) -> DuePositions {
        DuePositions::restore(&self.settings)
    }

    pub fn set_due_positions(&mut self, positions: &DuePositions) {
        positions.persist(&mut self.settings);
    }

    pub fn keymap(&self, platform: platform::paths::PlatformKind) -> KeyMap {
        KeyMap::restore_from_settings(&self.settings, platform)
    }

    pub fn set_keymap(&mut self, keymap: &KeyMap, platform: platform::paths::PlatformKind) {
        keymap.write_to_settings(&mut self.settings, platform);
    }

    pub fn default_engine_matrix(&self) -> DefaultEngineMatrix {
        default_engine_matrix_from_settings(&self.settings)
    }

    pub fn set_default_engine_matrix(&mut self, matrix: &DefaultEngineMatrix) {
        write_default_engine_matrix(&mut self.settings, matrix);
    }

    pub fn default_kibitzer_matrix(&self) -> DefaultEngineMatrix {
        default_kibitzer_matrix_from_settings(&self.settings)
    }

    pub fn set_default_kibitzer_matrix(&mut self, matrix: &DefaultEngineMatrix) {
        write_default_kibitzer_matrix(&mut self.settings, matrix);
    }

    pub fn kibitzer_same_as_engines(&self) -> bool {
        kibitzer_same_as_engines_from_settings(&self.settings)
    }

    pub fn set_kibitzer_same_as_engines(&mut self, same: bool) {
        write_kibitzer_same_as_engines(&mut self.settings, same);
    }

    pub fn resolved_kibitzer_matrix(&self) -> DefaultEngineMatrix {
        resolved_kibitzer_matrix_from_settings(&self.settings)
    }

    pub fn pinned_engine_ids(&self) -> Vec<String> {
        pinned_engine_ids_from_settings(&self.settings)
    }

    pub fn set_pinned_engine_ids(&mut self, ids: &[String]) {
        write_pinned_engine_ids(&mut self.settings, ids);
    }

    /// Atomic save through `platform::settings::save_settings` (temp file,
    /// sync, previous backup retained, unchanged files untouched).
    pub fn save(&self) -> Result<WriteOutcome, PlatformError> {
        save_settings(&self.paths.settings_file(), &self.settings)
    }

    pub fn session_store(&self) -> crate::session_store::SessionStore {
        crate::session_store::SessionStore::load(crate::session_store::session_store_path(
            &self.resolved_paths(),
        ))
    }

    pub fn load_session(&self) -> crate::tabs::WorkspaceState {
        self.session_store().restore_workspace()
    }

    pub fn save_session(
        &self,
        workspace: &crate::tabs::WorkspaceState,
    ) -> Result<WriteOutcome, PlatformError> {
        let mut session = self.session_store();
        session.save_workspace(workspace);
        session.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tabs::{FileInfoMetadata, FileType, GameOrigin, TabType};
    use platform::paths::{APP_IDENTIFIER, PlatformEnv, PlatformKind};
    use std::path::PathBuf;

    fn temp_paths(dir: &std::path::Path) -> AppPaths {
        let env = PlatformEnv {
            os: PlatformKind::Linux,
            home: Some(dir.to_path_buf()),
            xdg_data_home: Some(dir.join("data")),
            xdg_config_home: Some(dir.join("config")),
            xdg_cache_home: Some(dir.join("cache")),
            xdg_documents_dir: Some(dir.join("documents")),
            appdata: None,
            localappdata: None,
            userprofile: None,
        };
        AppPaths::resolve_with(APP_IDENTIFIER, &env, PathOverrides::default()).unwrap()
    }

    #[test]
    fn recent_files_are_deduplicated_newest_first_and_bounded() {
        let mut recent = RecentFiles::new();
        for i in 0..15 {
            recent.add(
                format!("Game {i}"),
                format!("/games/{i}.pgn"),
                RecentFileKind::Game,
                i as u64,
            );
        }
        assert_eq!(recent.len(), MAX_RECENT_FILES);
        assert_eq!(recent.entries()[0].path, "/games/14.pgn");
        assert_eq!(recent.entries()[0].last_opened, 14);
        assert_eq!(recent.entries().last().unwrap().path, "/games/5.pgn");

        recent.add("Renamed", "/games/7.pgn", RecentFileKind::Repertoire, 99);
        assert_eq!(recent.len(), MAX_RECENT_FILES);
        assert_eq!(recent.entries()[0].path, "/games/7.pgn");
        assert_eq!(recent.entries()[0].last_opened, 99);
        assert_eq!(recent.entries()[0].name, "Renamed");
        assert_eq!(
            recent
                .entries()
                .iter()
                .filter(|entry| entry.path == "/games/7.pgn")
                .count(),
            1
        );
    }

    #[test]
    fn recent_files_round_trip_through_settings() {
        let mut settings = LegacySettings::new();
        let mut recent = RecentFiles::new();
        recent.add("A", "/a.pgn", RecentFileKind::Game, 1);
        recent.persist(&mut settings);
        assert_eq!(
            settings.get(RECENT_FILES_KEY),
            Some(serde_json::json!([
                {"name": "A", "path": "/a.pgn", "type": "game", "lastOpened": 1}
            ]))
        );
        let restored = RecentFiles::restore(&settings);
        assert_eq!(restored, recent);

        let mut malformed = LegacySettings::new();
        malformed.set(
            RECENT_FILES_KEY,
            serde_json::json!("[{\"name\":\"bad\"}, 42]"),
        );
        assert!(RecentFiles::restore(&malformed).is_empty());
    }

    #[test]
    fn engine_matrix_helpers_match_current_defaults_logic() {
        let mut matrix = DefaultEngineMatrix::new();
        assert_eq!(get_default_engine(&matrix, "standard", "blitz"), None);
        let variants = vec!["standard".to_owned()];
        let speeds = vec!["bullet".to_owned(), "blitz".to_owned()];
        matrix = apply_default_engine(&matrix, "sf", &variants, &speeds);
        assert_eq!(
            get_default_engine(&matrix, "standard", "blitz"),
            Some("sf")
        );
        let unchanged = apply_default_engine(&matrix, "", &variants, &speeds);
        assert_eq!(unchanged, matrix);
        matrix
            .get_mut("standard")
            .unwrap()
            .insert("blitz".to_owned(), String::new());
        assert_eq!(get_default_engine(&matrix, "standard", "blitz"), None);

        let mut settings = LegacySettings::new();
        assert!(kibitzer_same_as_engines_from_settings(&settings));
        write_default_engine_matrix(&mut settings, &matrix);
        write_default_kibitzer_matrix(&mut settings, &DefaultEngineMatrix::new());
        assert_eq!(
            resolved_kibitzer_matrix_from_settings(&settings),
            matrix
        );
        write_kibitzer_same_as_engines(&mut settings, false);
        assert!(resolved_kibitzer_matrix_from_settings(&settings).is_empty());
        assert_eq!(
            default_engine_matrix_from_settings(&settings),
            matrix
        );
    }

    #[test]
    fn workspace_session_round_trip_matches_session_storage_json() {
        let mut ws = WorkspaceState::new();
        let origin = GameOrigin::File {
            file: crate::tabs::FileMetadata {
                kind: "file".to_owned(),
                name: "game".to_owned(),
                path: "/tmp/game.pgn".to_owned(),
                num_games: 1,
                metadata: FileInfoMetadata {
                    kind: FileType::Game,
                    tags: vec![],
                },
                last_modified: 7,
            },
            game_number: 0,
        };
        let id = ws.create_tab_with_origin(TabType::Analysis, "Game", origin);
        let (tabs_json, active_json) = encode_workspace_session(&ws);
        assert!(tabs_json.starts_with('['));
        assert_eq!(active_json, format!("\"{id}\""));
        let restored = decode_workspace_session(Some(&tabs_json), Some(&active_json));
        assert_eq!(restored.tabs(), ws.tabs());
        assert_eq!(restored.active_tab_id(), Some(id.as_str()));
        assert_eq!(restored.tabs()[1].game_origin.game_number(), 0);

        let fallback = decode_workspace_session(Some("not json"), Some("not json"));
        assert_eq!(fallback.tabs().len(), 1);
        assert_eq!(fallback.tabs()[0].kind, TabType::Analysis);
    }

    #[test]
    fn settings_store_loads_defaults_and_round_trips_known_and_unknown_keys() {
        let temp = tempfile::tempdir().unwrap();
        let paths = temp_paths(temp.path());
        let mut store = SettingsStore::load(paths.clone()).unwrap();
        assert_eq!(store.font_size_percent(), 100);
        assert_eq!(store.locale(), "en-US");
        assert_eq!(store.set_font_size_percent(134.0), 135);
        store.set_locale("de-DE");

        let mut recent = RecentFiles::new();
        recent.add("A", "/a.pgn", RecentFileKind::Game, 10);
        store.set_recent_files(&recent);

        let mut matrix = DefaultEngineMatrix::new();
        matrix
            .entry("standard".to_owned())
            .or_default()
            .insert("blitz".to_owned(), "sf".to_owned());
        write_default_engine_matrix(store.settings_mut(), &matrix);
        let secret = r#"[{"provider":"lichess","token":"do-not-log"}]"#;
        store
            .settings_mut()
            .set("sessions", Value::String(secret.to_owned()));
        store.settings_mut().set(
            "future-unknown",
            serde_json::json!({"nested": [1, 2, 3], "flag": true}),
        );

        assert_eq!(store.save().unwrap(), WriteOutcome::Written);
        assert_eq!(store.save().unwrap(), WriteOutcome::Unchanged);

        let reloaded = SettingsStore::load(paths).unwrap();
        assert!(!reloaded.from_backup());
        assert_eq!(reloaded.font_size_percent(), 135);
        assert_eq!(reloaded.locale(), "de-DE");
        assert_eq!(reloaded.recent_files(), recent);
        assert_eq!(
            default_engine_matrix_from_settings(reloaded.settings()),
            matrix
        );
        assert_eq!(
            reloaded.settings().get_raw("sessions"),
            Some(&Value::String(secret.to_owned()))
        );
        assert_eq!(
            reloaded.settings().get_raw("future-unknown"),
            Some(&serde_json::json!({"nested": [1, 2, 3], "flag": true}))
        );
        assert_eq!(
            reloaded.paths().settings_file().file_name().and_then(|n| n.to_str()),
            Some("settings.json")
        );
        let config_root = temp.path().join("config").join(APP_IDENTIFIER);
        assert_eq!(
            reloaded.paths().settings_file().parent().unwrap(),
            config_root.as_path()
        );
    }

    #[test]
    fn settings_store_round_trips_keymap_and_custom_directories() {
        let temp = tempfile::tempdir().unwrap();
        let paths = temp_paths(temp.path());
        let mut store = SettingsStore::load(paths.clone()).unwrap();
        store
            .settings_mut()
            .set("document-dir", Value::String("/custom/docs".to_owned()));
        let mut keymap = KeyMap::default_for(PlatformKind::Linux);
        keymap.set_keys(crate::keybinds::KeyAction::SwapOrientation, "g");
        store.set_keymap(&keymap, PlatformKind::Linux);
        store.save().unwrap();

        let reloaded = SettingsStore::load(paths).unwrap();
        assert_eq!(
            reloaded.keymap(PlatformKind::Linux).keys(crate::keybinds::KeyAction::SwapOrientation),
            "g"
        );
        assert_eq!(
            reloaded.resolved_paths().document_dir,
            PathBuf::from("/custom/docs")
        );
        assert_eq!(
            reloaded.directory_overrides().document_dir,
            Some(PathBuf::from("/custom/docs"))
        );
    }

    #[test]
    fn legacy_storage_export_merges_without_overwriting_native_keys() {
        use platform::storage::StorageExport;
        let mut settings = LegacySettings::new();
        settings.set("font-size-v3", Value::from(120));
        let mut export = StorageExport::default();
        export.entries.insert("font-size-v3".into(), "99".into());
        export.entries.insert("font-size-v2".into(), "125".into());
        export.entries.insert("future-legacy".into(), "{\"x\":1}".into());
        export.session_entries.insert("tabs".into(), "[]".into());
        assert_eq!(merge_legacy_local_entries(&mut settings, &export), 2);
        assert_eq!(settings.font_size_percent(), 120);
        assert_eq!(settings.get_raw("font-size-v2"), Some(&Value::String("125".into())));
        assert_eq!(settings.get("future-legacy"), Some(serde_json::json!({"x":1})));
        let mut session = crate::session_store::SessionStore::new();
        session.set("tabs", "keep");
        assert_eq!(merge_legacy_session_entries(&mut session, &export), 0);
        let mut empty = crate::session_store::SessionStore::new();
        assert_eq!(merge_legacy_session_entries(&mut empty, &export), 1);
        assert_eq!(empty.get("tabs"), Some("[]"));
    }
}
