//! Native sessionStorage adapter matching the v0.3.3 WebView session keys.
//!
//! The old app keeps `tabs`, `activeTab`, `expanded-directories`,
//! `database-view`, `database-conversion-state`, per-tab tree snapshots keyed
//! by tab id, `training-tab-config:<tabId>` and `lichess_player_alias` in
//! WebView sessionStorage. Native builds cannot rely on a WebView session, so
//! this store mirrors those exact keys in a bounded, atomically written JSON
//! file (`<app config>/session-storage.json`) while preserving unknown keys.
//! The format is a flat JSON object of key -> raw string, matching how the
//! WebView stores each value.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use platform::atomic::{WriteOutcome, atomic_write, read_with_backup};
use platform::paths::AppPaths;
use platform::settings::MAX_SETTINGS_BYTES;
use platform::PlatformError;
use serde_json::Value;

use crate::persistence::{decode_workspace_session, encode_workspace_session};
use crate::tabs::{
    ACTIVE_TAB_SESSION_KEY, EXPANDED_DIRECTORIES_SESSION_KEY, TABS_SESSION_KEY,
    TRAINING_TAB_CONFIG_PREFIX, WorkspaceState,
};

pub const SESSION_STORAGE_FILE: &str = "session-storage.json";
pub const DATABASE_VIEW_SESSION_KEY: &str = "database-view";
pub const DATABASE_CONVERSION_SESSION_KEY: &str = "database-conversion-state";
pub const LICHESS_PLAYER_ALIAS_KEY: &str = "lichess_player_alias";
/// Bounded session storage file size; same cap as settings.json.
pub const MAX_SESSION_BYTES: usize = MAX_SETTINGS_BYTES;

pub fn session_store_path(paths: &AppPaths) -> PathBuf {
    paths.dirs.app_config.join(SESSION_STORAGE_FILE)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionStore {
    path: Option<PathBuf>,
    entries: BTreeMap<String, String>,
}

impl SessionStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads a session file, tolerating missing/corrupt files (corrupt primary
    /// falls back to `.previous`; if neither is valid, starts empty without
    /// touching the existing file).
    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let entries = match read_session_entries(&path) {
            Ok(entries) => entries,
            Err(err) => {
                eprintln!("session_store: failed to load {}: {err}; starting empty", path.display());
                BTreeMap::new()
            }
        };
        Self {
            path: Some(path),
            entries,
        }
    }

    pub fn from_storage_json(json_text: &str) -> Result<Self, PlatformError> {
        let value: Value = serde_json::from_str(json_text)?;
        let object = value.as_object().ok_or_else(|| {
            PlatformError::InvalidSettings(
                "session storage dump must be a JSON object keyed by sessionStorage key".into(),
            )
        })?;
        let mut entries = BTreeMap::new();
        for (key, value) in object {
            let raw = match value {
                Value::String(text) => text.clone(),
                other => serde_json::to_string(other)?,
            };
            entries.insert(key.clone(), raw);
        }
        Ok(Self {
            path: None,
            entries,
        })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn set_path(&mut self, path: impl Into<PathBuf>) {
        self.path = Some(path.into());
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &BTreeMap<String, String> {
        &self.entries
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    pub fn get_json<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        let raw = self.get(key)?;
        serde_json::from_str(raw).ok()
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// Sets a raw sessionStorage value; returns true when the value changed.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) -> bool {
        let key = key.into();
        let value = value.into();
        if self.entries.get(&key).map(String::as_str) == Some(value.as_str()) {
            return false;
        }
        self.entries.insert(key, value);
        true
    }

    pub fn remove(&mut self, key: &str) -> bool {
        self.entries.remove(key).is_some()
    }

    pub fn restore_workspace(&self) -> WorkspaceState {
        let mut workspace = decode_workspace_session(
            self.get(TABS_SESSION_KEY),
            self.get(ACTIVE_TAB_SESSION_KEY),
        );
        let ids: Vec<String> = workspace
            .tabs()
            .iter()
            .map(|tab| tab.value.clone())
            .collect();
        for id in ids {
            if self.tab_tree_dirty(&id) {
                workspace.mark_dirty(&id, true);
            }
        }
        workspace
    }

    pub fn save_workspace(&mut self, workspace: &WorkspaceState) -> bool {
        let (tabs, active) = encode_workspace_session(workspace);
        let tabs_changed = self.set(TABS_SESSION_KEY, tabs);
        let active_changed = self.set(ACTIVE_TAB_SESSION_KEY, active);
        tabs_changed || active_changed
    }

    pub fn expanded_directories(&self) -> Vec<String> {
        self.get_json(EXPANDED_DIRECTORIES_SESSION_KEY)
            .unwrap_or_default()
    }

    pub fn set_expanded_directories(&mut self, directories: &[String]) -> bool {
        match serde_json::to_string(directories) {
            Ok(raw) => self.set(EXPANDED_DIRECTORIES_SESSION_KEY, raw),
            Err(err) => {
                eprintln!("session_store: failed to serialize expanded-directories: {err}");
                false
            }
        }
    }

    /// The active database title from `database-view` (zustand persist shape
    /// `{ state: { database: { title } }, version }`). Used by `/databases` to
    /// reproduce the v0.3.3 redirect to the active database detail route.
    pub fn active_database_title(&self) -> Option<String> {
        let value: Value = self.get_json(DATABASE_VIEW_SESSION_KEY)?;
        value
            .pointer("/state/database/title")
            .or_else(|| value.pointer("/database/title"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(str::to_owned)
    }

    pub fn set_database_view_json(&mut self, raw: impl Into<String>) -> bool {
        self.set(DATABASE_VIEW_SESSION_KEY, raw)
    }

    pub fn tab_tree_snapshot(&self, tab_id: &str) -> Option<&str> {
        self.get(tab_id)
    }

    pub fn set_tab_tree_snapshot(&mut self, tab_id: &str, raw: impl Into<String>) -> bool {
        self.set(tab_id, raw)
    }

    pub fn tab_tree_dirty(&self, tab_id: &str) -> bool {
        let Some(raw) = self.get(tab_id) else {
            return false;
        };
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            return false;
        };
        value.pointer("/state/dirty") == Some(&Value::Bool(true))
            || value.get("dirty") == Some(&Value::Bool(true))
    }

    pub fn training_tab_config(&self, tab_id: &str) -> Option<&str> {
        self.get(&format!("{TRAINING_TAB_CONFIG_PREFIX}{tab_id}"))
    }

    pub fn set_training_tab_config(
        &mut self,
        tab_id: &str,
        raw: impl Into<String>,
    ) -> bool {
        self.set(format!("{TRAINING_TAB_CONFIG_PREFIX}{tab_id}"), raw)
    }

    /// Removes a closed tab's tree snapshot and training config, matching
    /// `tabClose.ts` (`treeStorage.removeItem(value)`) and session cleanup.
    pub fn remove_tab(&mut self, tab_id: &str) -> bool {
        let tree = self.remove(tab_id);
        let config = self.remove(&format!("{TRAINING_TAB_CONFIG_PREFIX}{tab_id}"));
        tree || config
    }

    pub fn save(&self) -> Result<WriteOutcome, PlatformError> {
        let Some(path) = &self.path else {
            return Ok(WriteOutcome::Unchanged);
        };
        let mut bytes = serde_json::to_vec_pretty(&self.entries)?;
        bytes.push(b'\n');
        if bytes.len() > MAX_SESSION_BYTES {
            return Err(PlatformError::InvalidSettings(format!(
                "session storage {} exceeds the {} byte limit",
                path.display(),
                MAX_SESSION_BYTES
            )));
        }
        atomic_write(path, &bytes)
    }
}

fn parse_entries(bytes: &[u8]) -> Option<BTreeMap<String, String>> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    let object = value.as_object()?;
    let mut entries = BTreeMap::new();
    for (key, value) in object {
        let raw = match value {
            Value::String(text) => text.clone(),
            other => serde_json::to_string(other).ok()?,
        };
        entries.insert(key.clone(), raw);
    }
    Some(entries)
}

fn read_session_entries(path: &Path) -> Result<BTreeMap<String, String>, PlatformError> {
    match read_with_backup(path, MAX_SESSION_BYTES, |bytes| parse_entries(bytes).is_some()) {
        Ok(read) => parse_entries(&read.bytes).ok_or_else(|| PlatformError::NoValidCopy {
            path: path.to_path_buf(),
        }),
        Err(PlatformError::Io { ref source, .. })
            if source.kind() == std::io::ErrorKind::NotFound =>
        {
            Ok(BTreeMap::new())
        }
        Err(PlatformError::NoValidCopy { .. }) => Ok(BTreeMap::new()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tabs::{GameOrigin, Tab, TabType};
    use platform::atomic::backup_path;

    #[test]
    fn workspace_restore_matches_session_storage_keys_and_dirty_tree() {
        let mut store = SessionStore::new();
        let tabs = vec![
            Tab::new("abc123", "Analysis", TabType::Analysis),
            Tab::new("play1", "Game", TabType::Play),
        ];
        let tabs_raw = serde_json::to_string(&tabs).unwrap();
        store.set(TABS_SESSION_KEY, &tabs_raw);
        store.set(ACTIVE_TAB_SESSION_KEY, "\"play1\"");
        store.set("abc123", r#"{"version":0,"state":{"dirty":true}}"#);
        let restored = store.restore_workspace();
        assert_eq!(restored.tabs().len(), 2);
        assert_eq!(restored.active_tab_id(), Some("play1"));
        assert!(restored.tab("abc123").is_some());
        // Analysis with GameOrigin::None is never dirty per v0.3.3 tabClose.ts.
        assert!(!restored.is_dirty("abc123"));
        let mut updated = restored.clone();
        updated.create_tab(TabType::Play, "Two");
        assert!(store.save_workspace(&updated));
        assert!(!store.save_workspace(&updated));
        let restored = store.restore_workspace();
        assert_eq!(restored.tabs().len(), 3);

        let mut store2 = SessionStore::new();
        let mut session_tab = Tab::new("tab-1", "Game", TabType::Analysis);
        session_tab.game_origin = GameOrigin::Database {
            database: "Lichess".to_owned(),
            game_id: 7,
        };
        store2.set(
            TABS_SESSION_KEY,
            serde_json::to_string(&vec![session_tab]).unwrap(),
        );
        store2.set(ACTIVE_TAB_SESSION_KEY, "\"tab-1\"");
        store2.set("tab-1", r#"{"version":0,"state":{"dirty":true}}"#);
        let restored = store2.restore_workspace();
        assert!(restored.is_dirty("tab-1"));
        assert_eq!(restored.dirty_tab_count(), 1);
    }

    #[test]
    fn save_load_roundtrip_preserves_unknown_keys_and_backup_fallback() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(SESSION_STORAGE_FILE);
        let mut store = SessionStore::load(&path);
        assert!(store.is_empty());
        assert!(store.set("future-key", "{\"x\":1}"));
        assert!(store.set("tab-1", "{\"version\":0,\"state\":{\"dirty\":false}}"));
        assert!(store.set_training_tab_config("tab-1", "{\"mode\":\"tactics\"}"));
        assert!(store.save_workspace(&WorkspaceState::new()));
        assert_eq!(store.save().unwrap(), WriteOutcome::Written);
        assert_eq!(store.save().unwrap(), WriteOutcome::Unchanged);

        let reloaded = SessionStore::load(&path);
        assert_eq!(reloaded.get("future-key"), Some("{\"x\":1}"));
        assert_eq!(reloaded.tab_tree_snapshot("tab-1"), Some("{\"version\":0,\"state\":{\"dirty\":false}}"));
        assert_eq!(reloaded.training_tab_config("tab-1"), Some("{\"mode\":\"tactics\"}"));
        assert!(reloaded.contains_key(TABS_SESSION_KEY));
        assert!(reloaded.contains_key(ACTIVE_TAB_SESSION_KEY));

        // A second changed save rotates the first version into `.previous`.
        assert!(store.set("after-backup", "kept"));
        assert_eq!(store.save().unwrap(), WriteOutcome::Written);
        assert!(backup_path(&path).exists());

        // Corrupt primary falls back to .previous.
        std::fs::write(&path, b"{broken").unwrap();
        let fallback = SessionStore::load(&path);
        assert_eq!(fallback.get("future-key"), Some("{\"x\":1}"));
        assert!(fallback.get("after-backup").is_none());

        // Missing and unrecoverable files both load empty.
        let missing = SessionStore::load(temp.path().join("missing.json"));
        assert!(missing.is_empty());
        let broken_path = temp.path().join("broken.json");
        std::fs::write(&broken_path, b"{broken").unwrap();
        assert!(SessionStore::load(&broken_path).is_empty());
    }

    #[test]
    fn expanded_directories_database_title_and_tab_cleanup() {
        let mut store = SessionStore::new();
        assert!(store.set_expanded_directories(&["/a".to_owned(), "/b".to_owned()]));
        assert_eq!(store.expanded_directories(), vec!["/a", "/b"]);
        assert!(!store.set_expanded_directories(&["/a".to_owned(), "/b".to_owned()]));

        assert_eq!(store.active_database_title(), None);
        assert!(store.set_database_view_json(
            r#"{"state":{"database":{"title":"My Games","path":"/x"}},"version":0}"#
        ));
        assert_eq!(store.active_database_title().as_deref(), Some("My Games"));
        assert!(store.set_database_view_json(
            r#"{"state":{"database":{"title":"  "}},"version":0}"#
        ));
        assert_eq!(store.active_database_title(), None);

        store.set("tab-1", "{}");
        store.set_training_tab_config("tab-1", "{}");
        store.set("tab-2", "{}");
        assert!(store.remove_tab("tab-1"));
        assert!(!store.contains_key("tab-1"));
        assert!(store.training_tab_config("tab-1").is_none());
        assert!(store.contains_key("tab-2"));
        assert!(!store.remove_tab("tab-1"));
    }

    #[test]
    fn storage_dump_import_and_invalid_input_handling() {
        let store = SessionStore::from_storage_json(
            r#"{"tabs":"[]","activeTab":"\"missing\"","future":42}"#,
        )
        .unwrap();
        assert_eq!(store.get("tabs"), Some("[]"));
        assert_eq!(store.get("activeTab"), Some("\"missing\""));
        assert_eq!(store.get("future"), Some("42"));
        assert!(SessionStore::from_storage_json("[]").is_err());
        // Dirty tree snapshots can be inspected directly.
        let mut store = SessionStore::new();
        store.set_tab_tree_snapshot("t", r#"{"state":{"dirty":true}}"#);
        assert!(store.tab_tree_dirty("t"));
        store.set_tab_tree_snapshot("t", "not json");
        assert!(!store.tab_tree_dirty("t"));
        store.set_tab_tree_snapshot("t", r#"{"dirty":true}"#);
        assert!(store.tab_tree_dirty("t"));
    }
}
