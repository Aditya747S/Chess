//! Lossless settings representation compatible with the current WebView
//! localStorage keys (`src/state/atoms.ts`, `workbench.ts` and the training
//! state modules).
//!
//! Settings are kept as a flat JSON object. Unknown keys are preserved as-is;
//! reads decode the raw localStorage JSON-string encoding on demand. Migrations
//! only touch known keys and never delete unknown/versioned data.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::atomic::{atomic_write_json_with_mode, read_with_backup, WriteOutcome};
use crate::error::PlatformError;
use crate::paths::PathOverrides;

/// New persisted font scale key in the native rewrite. Values are whole
/// percentages in 70..=150 with 100 as the default (the new 100% baseline).
pub const FONT_SIZE_KEY: &str = "font-size-v3";
/// Current-app font key. Kept untouched for rollback; only read to derive
/// `font-size-v3` when v3 is absent.
pub const LEGACY_FONT_SIZE_V2_KEY: &str = "font-size-v2";
/// Pre-v2 key from the previous settings generation. Kept untouched for
/// rollback; only read when `font-size-v2` is absent/unparseable.
pub const LEGACY_FONT_SIZE_KEY: &str = "font-size";
pub const DEFAULT_FONT_SIZE: u32 = 100;
pub const MIN_FONT_SIZE: u32 = 70;
pub const MAX_FONT_SIZE: u32 = 150;
/// Snapping step used by the old v2 UI on commit; v3 stores/migrates integer
/// percentages without snapping so appearance is preserved across the rebase.
pub const FONT_SIZE_STEP: u32 = 5;
/// Legacy percent scale divisor: old 125% corresponds to the new 100% baseline.
pub const LEGACY_FONT_SIZE_SCALE: f64 = 1.25;

pub const LOCALE_KEY: &str = "i18nextLng";
pub const DEFAULT_LOCALE: &str = "en-US";
pub const COLOR_SCHEME_KEY: &str = "chess-color-scheme";

pub const DOCUMENT_DIR_KEY: &str = "document-dir";
pub const DATABASES_DIR_KEY: &str = "databases-dir";
pub const ENGINES_DIR_KEY: &str = "engines-dir";
pub const PUZZLES_DIR_KEY: &str = "puzzles-dir";

/// Upper bound for settings files; keeps reads bounded even on corruption.
pub const MAX_SETTINGS_BYTES: usize = 32 * 1024 * 1024;

/// Flat key/value JSON map representing localStorage entries. Values are kept
/// exactly as imported (raw localStorage strings or typed JSON values).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LegacySettings {
    entries: BTreeMap<String, Value>,
}

impl LegacySettings {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_entries(entries: BTreeMap<String, Value>) -> Self {
        Self { entries }
    }

    /// Imports a JSON object map from an exported localStorage dump. String
    /// values are normally raw localStorage strings and are decoded lazily by
    /// typed accessors; unknown keys remain untouched.
    pub fn from_storage_json(json_text: &str) -> Result<Self, PlatformError> {
        let value: Value = serde_json::from_str(json_text)?;
        let Some(object) = value.as_object() else {
            return Err(PlatformError::InvalidSettings(
                "storage dump must be a JSON object keyed by localStorage key".into(),
            ));
        };
        let mut entries = BTreeMap::new();
        for (key, value) in object {
            entries.insert(key.clone(), value.clone());
        }
        Ok(Self { entries })
    }

    /// Builds settings from raw `key -> localStorage string` pairs.
    pub fn from_storage_map<I>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (String, String)>,
    {
        let mut entries = BTreeMap::new();
        for (key, raw) in pairs {
            entries.insert(key, Value::String(raw));
        }
        Self { entries }
    }

    /// Raw storage map form (values that are strings stay raw; typed values
    /// are compact JSON strings, which is what localStorage stores).
    pub fn to_storage_map(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (key, value) in &self.entries {
            let raw = match value {
                Value::String(text) => text.clone(),
                other => serde_json::to_string(other).unwrap_or_default(),
            };
            out.insert(key.clone(), raw);
        }
        out
    }

    pub fn entries(&self) -> &BTreeMap<String, Value> {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// Unmodified stored JSON value.
    pub fn get_raw(&self, key: &str) -> Option<&Value> {
        self.entries.get(key)
    }

    /// Decoded value (raw localStorage JSON strings are parsed once).
    pub fn get(&self, key: &str) -> Option<Value> {
        self.entries.get(key).map(decode_stored_value)
    }

    pub fn get_string(&self, key: &str) -> Option<String> {
        match self.get(key)? {
            Value::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get(key)? {
            Value::Bool(value) => Some(value),
            Value::String(value) => match value.as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn get_f64(&self, key: &str) -> Option<f64> {
        match self.get(key)? {
            Value::Number(number) => number.as_f64(),
            Value::String(value) => value.trim().parse::<f64>().ok(),
            _ => None,
        }
    }

    pub fn get_u32(&self, key: &str) -> Option<u32> {
        let number = self.get_f64(key)?;
        if number.is_finite() && number >= 0.0 && number <= u32::MAX as f64 {
            Some(number as u32)
        } else {
            None
        }
    }

    pub fn set(&mut self, key: impl Into<String>, value: Value) {
        self.entries.insert(key.into(), value);
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        self.entries.remove(key)
    }

    pub fn font_size_percent(&self) -> u32 {
        let parsed = self
            .get(FONT_SIZE_KEY)
            .as_ref()
            .and_then(parse_font_size)
            .unwrap_or(f64::from(DEFAULT_FONT_SIZE));
        normalize_font_size_percent(parsed)
    }

    pub fn locale(&self) -> String {
        self.get_string(LOCALE_KEY)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_LOCALE.to_owned())
    }

    pub fn color_scheme(&self) -> Option<String> {
        self.get_string(COLOR_SCHEME_KEY)
    }

    pub fn directory_overrides(&self) -> PathOverrides {
        let document = self.get_string(DOCUMENT_DIR_KEY);
        let databases = self.get_string(DATABASES_DIR_KEY);
        let engines = self.get_string(ENGINES_DIR_KEY);
        let puzzles = self.get_string(PUZZLES_DIR_KEY);
        PathOverrides::from_custom_dirs(
            document.as_deref(),
            databases.as_deref(),
            engines.as_deref(),
            puzzles.as_deref(),
        )
    }
}

fn decode_stored_value(value: &Value) -> Value {
    match value {
        // atomWithStorage writes JSON.stringify(value) into localStorage, so
        // exported dumps contain strings like "120", "\"merida\"", "true".
        Value::String(text) => serde_json::from_str::<Value>(text).unwrap_or_else(|_| value.clone()),
        other => other.clone(),
    }
}

fn parse_font_size(value: &Value) -> Option<f64> {
    let parsed = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    };
    parsed.filter(|number| number.is_finite())
}

/// Validates a `font-size-v3` value: clamp to 70..=150 and round to the
/// nearest whole integer. No snap-to-5: migrated values such as 98% must keep
/// their appearance.
pub fn normalize_font_size_percent(value: f64) -> u32 {
    if !value.is_finite() {
        return DEFAULT_FONT_SIZE;
    }
    value
        .round()
        .clamp(f64::from(MIN_FONT_SIZE), f64::from(MAX_FONT_SIZE)) as u32
}

/// Maps an old percent value O into the new baseline:
/// `clamp(70..=150, round(O / 1.25))` (old 125 -> 100, 100 -> 80, 150 -> 120,
/// 70 -> 56 -> clamped to 70). No snap-to-5.
pub fn derive_font_size_percent(old_percent: f64) -> u32 {
    if !old_percent.is_finite() {
        return DEFAULT_FONT_SIZE;
    }
    normalize_font_size_percent((old_percent / LEGACY_FONT_SIZE_SCALE).round())
}

/// Known defaults from v0.3.3 atoms/workbench/training state. Only applied
/// when the key is absent.
fn default_entries() -> Vec<(&'static str, Value)> {
    vec![
        // directories.ts / atoms.ts
        (DOCUMENT_DIR_KEY, json!("")),
        (DATABASES_DIR_KEY, json!("")),
        (ENGINES_DIR_KEY, json!("")),
        (PUZZLES_DIR_KEY, json!("")),
        // Locale / UI
        (LOCALE_KEY, json!(DEFAULT_LOCALE)),
        ("table-view", json!(false)),
        ("show-tabbar-v2", json!(false)),
        ("native-bar", json!(false)),
        // Board / notation settings (atoms.ts)
        ("letters", json!("symbols")),
        ("move-method", json!("both")),
        ("piece-animation", json!("normal")),
        ("spell-check", json!(false)),
        ("move-input", json!(false)),
        ("show-dests", json!(true)),
        ("move-highlight", json!(true)),
        ("snap-dests", json!(true)),
        ("show-arrows", json!(true)),
        ("show-consecutive-arrows", json!(false)),
        ("show-variation-arrows", json!(false)),
        ("erase-drawables-on-click", json!(false)),
        ("auto-promote", json!(true)),
        ("auto-save", json!(true)),
        ("preview-board-on-hover", json!(true)),
        ("flip-board-after-move", json!(false)),
        ("board-scroll", json!(true)),
        ("material-display", json!("diff")),
        ("show-material", json!(false)),
        ("default-panel-tab-v2", json!("notation")),
        ("forced-ep", json!(false)),
        ("show-coordinates-v2", json!("no")),
        ("sound-collection", json!("standard")),
        ("sound-volume", json!(0.8)),
        ("piece-set-v3", json!("merida")),
        ("custom-piece-sets", json!([])),
        ("board-image-v3", json!("aero-blue.svg")),
        ("custom-board-colors", json!(null)),
        ("custom-board-textures", json!(null)),
        ("custom-board-bg", json!(null)),
        ("custom-accent-color", json!(null)),
        ("custom-surface-color", json!(null)),
        ("theme-presets-v1", json!([])),
        ("is-3d", json!(false)),
        ("mantine-primary-color", json!("blue")),
        (
            "coach-settings-v1",
            json!({
                "enabled": false,
                "level": "balanced",
                "thresholdCp": 50,
                "showPopup": true,
                "playSound": true,
                "dynamicHints": false,
                "openingHints": false,
                "showThreat": false,
                "showThreatenedSquares": false,
                "showSpy": false,
                "showPlans": false,
            }),
        ),
        // Accounts / recent / database selection (sessions may hold tokens;
        // preserved verbatim, never logged by this crate)
        ("sessions", json!([])),
        ("recent-files", json!([])),
        ("reference-database", json!(null)),
        ("puzzle-db", json!(null)),
        // Game / engine defaults / matrices keyed by variant and speed
        ("game-input-color", json!("white")),
        ("game-same-time-control", json!(true)),
        ("default-engine-matrix-v1", json!({})),
        ("default-kibitzer-matrix-v1", json!({})),
        ("kibitzer-same-as-engines-v1", json!(true)),
        ("game-opening-book-path", json!(null)),
        ("game-opening-book-enabled", json!(false)),
        ("game-opening-book-max-ply", json!(40)),
        ("detached-engine", json!(null)),
        ("pinned-engine-ids", json!([])),
        ("engine-defaults-seeded", json!(false)),
        ("fun-engines-seeded", json!(false)),
        ("standard-fun-engines-seeded", json!(false)),
        // Puzzles
        ("hide-puzzle-rating", json!(false)),
        ("progressive-puzzles", json!(false)),
        ("puzzle-jump-immediately", json!(true)),
        ("track-puzzle-time", json!(true)),
        ("puzzle-ratings", json!([1000, 1500])),
        ("puzzle-theme", json!(null)),
        ("coverage-min-games", json!(50)),
        ("show-eval-bar", json!(false)),
        // Lichess / master explorer options (atoms.ts)
        (
            "lichess-all-options",
            json!({
                "ratings": [1000, 1200, 1400, 1600, 1800, 2000, 2200, 2500],
                "speeds": ["bullet", "blitz", "rapid", "classical", "correspondence"],
                "color": "white",
            }),
        ),
        ("lichess-master-options", json!({})),
        ("practice-auto-difficulty", json!("none")),
        // Workbench chrome (workbench.ts)
        ("wb-ribbon-collapsed", json!(false)),
        ("wb-show-statusbar", json!(true)),
        ("wb-show-clocks", json!(true)),
        ("wb-clock-style", json!("digital")),
        ("wb-show-game-setup-dock", json!(true)),
        ("wb-show-move-controls-dock", json!(true)),
        ("wb-show-eval-panel", json!(false)),
        ("wb-report-dock-side", json!("right")),
        ("wb-explain-moves-engine", json!(null)),
        ("wb-analysis-board-open", json!(false)),
        ("wb-auto-analysis", json!(false)),
        // Training progress (all preserved verbatim once present)
        ("campaign-progress-v1", json!({})),
        ("campaign-wash-queue-v1", json!([])),
        ("path-to-2000-progress", json!({})),
        ("wb-game-drill-stats", json!({})),
        ("wb-half-mate-progress", json!({})),
        ("wb-vision-best-scores", json!({})),
        ("daily-test-history-v1", json!({})),
        ("challenge-101-history-v1", json!({})),
        ("strength-attempts-v1", json!([])),
        ("elo-flavour-selected", json!("lichess")),
        (
            "resistance-record",
            json!({"bestPlies": 0, "lastResult": null, "lastPlies": 0}),
        ),
        // Report modal defaults (ReportModal.tsx)
        (
            "report-settings",
            json!({
                "novelty": true,
                "reversed": true,
                "variations": true,
                "goMode": {"t": "Time", "c": 500},
                "engine": "",
            }),
        ),
    ]
}

/// All defaults applied by [`migrate_settings`] when missing.
pub fn default_settings() -> LegacySettings {
    let mut settings = LegacySettings::new();
    for (key, value) in default_entries() {
        settings.entries.insert(key.to_owned(), value);
    }
    settings.entries.insert(FONT_SIZE_KEY.to_owned(), json!(DEFAULT_FONT_SIZE));
    settings
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MigrationReport {
    pub changes: Vec<String>,
}

impl MigrationReport {
    pub fn is_changed(&self) -> bool {
        !self.changes.is_empty()
    }

    fn note(&mut self, message: impl Into<String>) {
        self.changes.push(message.into());
    }
}

fn set_if_changed(settings: &mut LegacySettings, key: &str, value: Value) -> bool {
    if settings.get(key).as_ref() == Some(&value) {
        return false;
    }
    settings.set(key, value);
    true
}

/// Idempotent settings migration:
/// 1. if `font-size-v3` is absent, derives it from old `font-size-v2`, else
///    legacy `font-size`, else 100, mapping O -> clamp(70..=150, round(O/1.25))
///    without snap-to-5; `font-size-v2` and `font-size` are never modified and
///    remain for rollback,
/// 2. if `font-size-v3` is present, validates/clamps/rounds it to an integer,
/// 3. adds missing directory/locale/default keys without overwriting values,
/// 4. leaves unknown keys and variant-keyed matrices untouched.
pub fn migrate_settings(settings: &mut LegacySettings) -> MigrationReport {
    let mut report = MigrationReport::default();

    if !settings.contains_key(FONT_SIZE_KEY) {
        let derived = settings
            .get(LEGACY_FONT_SIZE_V2_KEY)
            .as_ref()
            .and_then(parse_font_size)
            .or_else(|| {
                settings
                    .get(LEGACY_FONT_SIZE_KEY)
                    .as_ref()
                    .and_then(parse_font_size)
            })
            .map(derive_font_size_percent)
            .unwrap_or(DEFAULT_FONT_SIZE);
        settings.set(FONT_SIZE_KEY, json!(derived));
        report.note(format!("derived {FONT_SIZE_KEY} as {derived}"));
    } else {
        let desired_font = settings
            .get(FONT_SIZE_KEY)
            .as_ref()
            .and_then(parse_font_size)
            .map(normalize_font_size_percent)
            .unwrap_or(DEFAULT_FONT_SIZE);
        if set_if_changed(settings, FONT_SIZE_KEY, json!(desired_font)) {
            report.note(format!(
                "normalized {FONT_SIZE_KEY} to {desired_font}"
            ));
        }
    }

    for (key, value) in default_entries() {
        if settings.contains_key(key) {
            continue;
        }
        settings.set(key, value);
        report.note(format!("applied default {key}"));
    }

    if !settings.contains_key(LOCALE_KEY) {
        settings.set(LOCALE_KEY, json!(DEFAULT_LOCALE));
        report.note(format!("applied default {LOCALE_KEY}"));
    }

    report
}

/// Loads settings from `path`, falling back to the `.previous` backup when the
/// primary is missing/corrupt. Caller can then run [`migrate_settings`].
pub fn load_settings(path: &Path) -> Result<(LegacySettings, bool), PlatformError> {
    let read = read_with_backup(path, MAX_SETTINGS_BYTES, |bytes| {
        serde_json::from_slice::<LegacySettings>(bytes).is_ok()
    })?;
    let settings: LegacySettings = serde_json::from_slice(&read.bytes)?;
    Ok((settings, read.from_backup))
}

/// Saves settings atomically; unchanged files are not rewritten. On Unix the
/// file and its `.previous` backup are kept private (`0600`) because `sessions`
/// can contain live account access tokens.
pub fn save_settings(
    path: &Path,
    settings: &LegacySettings,
) -> Result<WriteOutcome, PlatformError> {
    #[cfg(unix)]
    let mode = Some(0o600);
    #[cfg(not(unix))]
    let mode = None;
    atomic_write_json_with_mode(path, settings, mode)
}

/// Imports a WebView localStorage JSON dump (flat object), applies migrations,
/// and returns the migrated settings. Unknown keys are preserved.
pub fn import_settings_from_dump_json(json_text: &str) -> Result<LegacySettings, PlatformError> {
    let mut settings = LegacySettings::from_storage_json(json_text)?;
    migrate_settings(&mut settings);
    Ok(settings)
}

/// Reads a JSON dump file (bounded), imports and migrates settings.
pub fn import_settings_from_dump_file(path: &Path) -> Result<LegacySettings, PlatformError> {
    let bytes = crate::atomic::read_bounded(path, MAX_SETTINGS_BYTES)?;
    let json = String::from_utf8(bytes).map_err(|e| {
        PlatformError::InvalidSettings(format!(
            "storage dump {} is not valid UTF-8: {e}",
            path.display()
        ))
    })?;
    import_settings_from_dump_json(&json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn unknown_keys_are_preserved_verbatim() {
        let raw = r#"{
            "custom-variant": "{\"key\":\"chess960\",\"nested\":[1,2,3]}",
            "future-ui": 42,
            "font-size-v2": "120",
            "document-dir": "\"/custom/docs\""
        }"#;
        let mut settings = LegacySettings::from_storage_json(raw).unwrap();
        let unknown_raw = settings.get_raw("custom-variant").cloned().unwrap();
        let future_raw = settings.get_raw("future-ui").cloned().unwrap();

        let report = migrate_settings(&mut settings);
        assert!(report.is_changed());
        assert_eq!(settings.get_raw("custom-variant"), Some(&unknown_raw));
        assert_eq!(settings.get_raw("future-ui"), Some(&future_raw));
        // Old v2 key is preserved verbatim for rollback; v3 is derived at 0.8.
        assert_eq!(settings.get_raw(LEGACY_FONT_SIZE_V2_KEY), Some(&json!("120")));
        assert_eq!(settings.get(FONT_SIZE_KEY), Some(json!(96)));

        let json_text = serde_json::to_string(&settings).unwrap();
        let roundtrip = LegacySettings::from_storage_json(&json_text).unwrap();
        assert_eq!(
            roundtrip.get_raw("custom-variant"),
            Some(&unknown_raw),
            "unknown keys must survive serialization"
        );
        assert_eq!(roundtrip.font_size_percent(), 96);
        assert_eq!(roundtrip.get_raw(LEGACY_FONT_SIZE_V2_KEY), Some(&json!("120")));
        assert_eq!(roundtrip.directory_overrides().document_dir.unwrap(), Path::new("/custom/docs"));
    }

    #[test]
    fn defaults_are_applied_when_missing_and_not_overwritten() {
        let mut settings = LegacySettings::from_storage_json(r#"{"font-size-v2":"85"}"#).unwrap();
        let report = migrate_settings(&mut settings);
        assert!(report.is_changed());
        // 85 / 1.25 = 68 -> clamped to the 70 minimum; old v2 stays untouched.
        assert_eq!(settings.font_size_percent(), 70);
        assert_eq!(settings.get(FONT_SIZE_KEY), Some(json!(70)));
        assert_eq!(settings.get_raw(LEGACY_FONT_SIZE_V2_KEY), Some(&json!("85")));
        assert_eq!(settings.get(DOCUMENT_DIR_KEY), Some(json!("")));
        assert_eq!(settings.get(DATABASES_DIR_KEY), Some(json!("")));
        assert_eq!(settings.get(LOCALE_KEY), Some(json!("en-US")));
        assert_eq!(settings.locale(), "en-US");
        assert_eq!(settings.get("show-dests"), Some(json!(true)));
        assert_eq!(
            settings.get("lichess-all-options").unwrap()["ratings"][0],
            json!(1000)
        );
        assert_eq!(settings.get("default-engine-matrix-v1"), Some(json!({})));

        // Existing values win over defaults, including an existing v3.
        let mut custom = LegacySettings::from_storage_map([
            (LOCALE_KEY.to_owned(), "\"de-DE\"".to_owned()),
            ("sound-volume".to_owned(), "0.3".to_owned()),
            ("piece-set-v3".to_owned(), "\"staunty\"".to_owned()),
            (FONT_SIZE_KEY.to_owned(), "98".to_owned()),
            (LEGACY_FONT_SIZE_V2_KEY.to_owned(), "125".to_owned()),
        ]);
        migrate_settings(&mut custom);
        assert_eq!(custom.locale(), "de-DE");
        assert_eq!(custom.get_f64("sound-volume"), Some(0.3));
        assert_eq!(custom.get_string("piece-set-v3").as_deref(), Some("staunty"));
        assert_eq!(custom.font_size_percent(), 98);
        assert_eq!(custom.get_raw(LEGACY_FONT_SIZE_V2_KEY), Some(&json!("125")));
    }

    #[test]
    fn migration_is_idempotent_and_does_not_rewrite() {
        let mut settings = LegacySettings::new();
        let first = migrate_settings(&mut settings);
        assert!(first.is_changed());
        let after_first = settings.clone();
        let second = migrate_settings(&mut settings);
        assert!(!second.is_changed(), "{:?}", second.changes);
        assert_eq!(settings, after_first);
    }

    #[test]
    fn font_size_migration_rebases_v2_and_keeps_old_keys_untouched() {
        // 125% old baseline becomes the new 100% default.
        let mut settings =
            LegacySettings::from_storage_json(r#"{"font-size-v2":"125"}"#).unwrap();
        let first = migrate_settings(&mut settings);
        assert!(first.is_changed());
        assert_eq!(settings.font_size_percent(), 100);
        assert_eq!(settings.get(FONT_SIZE_KEY), Some(json!(100)));
        // v2 is untouched for rollback and no legacy key is introduced.
        assert_eq!(settings.get_raw(LEGACY_FONT_SIZE_V2_KEY), Some(&json!("125")));
        assert_eq!(settings.get_raw(LEGACY_FONT_SIZE_KEY), None);
        assert!(!migrate_settings(&mut settings).is_changed());

        for (old, expected) in [
            (125.0, 100),
            (100.0, 80),
            (150.0, 120),
            (70.0, 70),
            (123.0, 98),
            (137.0, 110),
        ] {
            let mut migrated = LegacySettings::new();
            migrated.set(LEGACY_FONT_SIZE_V2_KEY, json!(old));
            migrate_settings(&mut migrated);
            assert_eq!(
                migrated.font_size_percent(),
                expected,
                "old {old} should map to {expected}"
            );
            assert_eq!(
                migrated.get_raw(LEGACY_FONT_SIZE_V2_KEY),
                Some(&json!(old)),
                "old v2 value must not be rewritten"
            );
        }

        // Legacy `font-size` fallback is used only when v2 is absent; both old
        // keys stay untouched.
        let mut legacy =
            LegacySettings::from_storage_json(r#"{"font-size":"122"}"#).unwrap();
        migrate_settings(&mut legacy);
        assert_eq!(legacy.font_size_percent(), 98);
        assert_eq!(legacy.get_raw(LEGACY_FONT_SIZE_KEY), Some(&json!("122")));
        assert_eq!(legacy.get_raw(LEGACY_FONT_SIZE_V2_KEY), None);
        assert!(!migrate_settings(&mut legacy).is_changed());

        // v2 takes precedence over legacy font-size.
        let mut both = LegacySettings::from_storage_json(
            r#"{"font-size":"150","font-size-v2":"100"}"#,
        )
        .unwrap();
        migrate_settings(&mut both);
        assert_eq!(both.font_size_percent(), 80);
        assert_eq!(both.get_raw(LEGACY_FONT_SIZE_KEY), Some(&json!("150")));
        assert_eq!(both.get_raw(LEGACY_FONT_SIZE_V2_KEY), Some(&json!("100")));

        // Existing v3 wins; migration only validates/clamps/rounds it.
        for (raw_v3, expected) in [
            ("\"garbage\"", 100),
            ("\"160\"", 150),
            ("\"10\"", 70),
            ("\"149.6\"", 150),
            ("\"148.2\"", 148),
        ] {
            let mut existing = LegacySettings::from_storage_json(&format!(
                r#"{{"font-size-v3":{raw_v3},"font-size-v2":"125"}}"#
            ))
            .unwrap();
            migrate_settings(&mut existing);
            assert_eq!(existing.font_size_percent(), expected, "v3 {raw_v3}");
            assert_eq!(existing.get_raw(LEGACY_FONT_SIZE_V2_KEY), Some(&json!("125")));
        }

        // Helpers: clamp/round without snap-to-5.
        assert_eq!(derive_font_size_percent(125.0), 100);
        assert_eq!(derive_font_size_percent(100.0), 80);
        assert_eq!(derive_font_size_percent(150.0), 120);
        assert_eq!(derive_font_size_percent(70.0), 70);
        assert_eq!(derive_font_size_percent(123.0), 98);
        for (input, expected) in [
            (137.4, 137),
            (10.0, 70),
            (149.6, 150),
            (f64::NAN, 100),
        ] {
            assert_eq!(normalize_font_size_percent(input), expected);
        }

        // No old value -> default 100.
        let mut none = LegacySettings::new();
        migrate_settings(&mut none);
        assert_eq!(none.font_size_percent(), 100);
        assert_eq!(none.get(FONT_SIZE_KEY), Some(json!(100)));
    }

    #[test]
    fn load_falls_back_to_backup_and_save_is_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut settings = LegacySettings::from_storage_json(
            r#"{"font-size-v2":"110","keep":{"a":1}}"#,
        )
        .unwrap();
        migrate_settings(&mut settings);
        assert_eq!(save_settings(&path, &settings).unwrap(), WriteOutcome::Written);

        let mut next = settings.clone();
        next.set("keep", json!({"a": 2}));
        assert_eq!(save_settings(&path, &next).unwrap(), WriteOutcome::Written);
        assert_eq!(save_settings(&path, &next).unwrap(), WriteOutcome::Unchanged);

        std::fs::write(&path, b"{broken").unwrap();
        let (loaded, from_backup) = load_settings(&path).unwrap();
        assert!(from_backup);
        assert_eq!(loaded.get("keep"), Some(json!({"a": 1})));
        assert_eq!(loaded.font_size_percent(), 88);
        assert_eq!(loaded.get_raw(LEGACY_FONT_SIZE_V2_KEY), Some(&json!("110")));
    }

    #[cfg(unix)]
    #[test]
    fn saved_settings_are_private_to_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut settings = LegacySettings::from_storage_json(r#"{"sessions":"[{\"lichess\":{\"accessToken\":\"secret\"}}]"}"#).unwrap();
        migrate_settings(&mut settings);
        save_settings(&path, &settings).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn storage_dump_accepts_raw_local_storage_json_values() {
        let dump = r#"{
            "tabs": "[{\"name\":\"Analysis\"}]",
            "sessions": "[]",
            "pinned-engine-ids": "[\"engine-1\"]",
            "font-size-v2": "115"
        }"#;
        let mut settings = LegacySettings::from_storage_json(dump).unwrap();
        assert_eq!(settings.get_string("tabs").as_deref(), Some("[{\"name\":\"Analysis\"}]"));
        assert_eq!(settings.get_raw("pinned-engine-ids"), Some(&json!("[\"engine-1\"]")));
        // Reads use v3 only; migrated v3 rebases old 115% to 92%, keeping v2.
        migrate_settings(&mut settings);
        assert_eq!(settings.font_size_percent(), 92);
        assert_eq!(settings.get_raw("font-size-v2"), Some(&json!("115")));
        // Unknown keys round-trip unchanged as raw strings.
        let map = settings.to_storage_map();
        assert_eq!(map["pinned-engine-ids"], "[\"engine-1\"]");
    }
}
