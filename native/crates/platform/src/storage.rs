//! Adapter boundary for importing the current WebView localStorage.
//!
//! - [`JsonDumpStorageAdapter`]: reads a flat JSON object export (recommended,
//!   works on every platform).
//! - [`ProfileStorageAdapter`]: discovers and reads WebView profile storage for
//!   Linux (WebKitGTK SQLite), macOS (WKWebView SQLite) and Windows (WebView2
//!   LevelDB log files). Extraction copies source files to a temp directory
//!   before reading so the live profile is never mutated (backup/rollback-safe
//!   reading). Real profile layouts vary by WebKit/WebView2 version; discovery
//!   probes documented candidate locations and parsing is best-effort for the
//!   known on-disk formats.
//!
//! Verified webview data-directory facts (Tauri 2.12.4 / wry 0.57.1):
//! - Linux and Windows: Tauri sets the webview data directory to
//!   `app_local_data_dir` (`~/.local/share/<id>` and
//!   `%LOCALAPPDATA%\<id>` respectively).
//! - macOS: wry uses the default `WKWebsiteDataStore`; exact on-disk paths
//!   vary by macOS/WebKit version and sandboxing.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::atomic::read_bounded;
use crate::error::PlatformError;
use crate::paths::AppDirs;
use crate::settings::LegacySettings;

/// Upper bound for a single profile storage file read into memory.
const MAX_PROFILE_FILE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageProvider {
    JsonDump,
    WebKitGtk,
    WkWebView,
    WebView2,
}

impl StorageProvider {
    pub fn label(self) -> &'static str {
        match self {
            Self::JsonDump => "JSON storage dump",
            Self::WebKitGtk => "WebKitGTK localStorage (Linux)",
            Self::WkWebView => "WKWebView localStorage (macOS)",
            Self::WebView2 => "WebView2 localStorage (Windows)",
        }
    }
}

/// Raw `localStorage` key -> string value map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StorageExport {
    pub entries: BTreeMap<String, String>,
}

impl StorageExport {
    /// Converts the export into the lossless settings map.
    pub fn into_settings(self) -> LegacySettings {
        LegacySettings::from_storage_map(self.entries)
    }

    fn merge(&mut self, other: StorageExport) {
        for (k, v) in other.entries {
            self.entries.entry(k).or_insert(v);
        }
    }
}

/// Source of legacy WebView localStorage entries.
pub trait LegacyStorageAdapter {
    fn provider(&self) -> StorageProvider;

    /// Exports every entry. Must not mutate the source.
    fn export(&self) -> Result<StorageExport, PlatformError>;
}

/// Reads a flat JSON object exported from WebView storage (for example via
/// DevTools `Object.fromEntries(...)` or a native bridge). Values may be raw
/// localStorage strings or already-decoded JSON.
#[derive(Clone, Debug)]
pub struct JsonDumpStorageAdapter {
    json: String,
}

impl JsonDumpStorageAdapter {
    pub fn from_json(json: impl Into<String>) -> Self {
        Self { json: json.into() }
    }

    pub fn from_file(path: &Path) -> Result<Self, PlatformError> {
        let bytes = read_bounded(path, crate::settings::MAX_SETTINGS_BYTES)?;
        let json = String::from_utf8(bytes).map_err(|e| {
            PlatformError::InvalidSettings(format!(
                "storage dump {} is not valid UTF-8: {e}",
                path.display()
            ))
        })?;
        Ok(Self { json })
    }
}

impl LegacyStorageAdapter for JsonDumpStorageAdapter {
    fn provider(&self) -> StorageProvider {
        StorageProvider::JsonDump
    }

    fn export(&self) -> Result<StorageExport, PlatformError> {
        let value: Value = serde_json::from_str(&self.json)?;
        let Some(object) = value.as_object() else {
            return Err(PlatformError::InvalidSettings(
                "storage dump must be a JSON object keyed by localStorage key".into(),
            ));
        };
        let mut entries = BTreeMap::new();
        for (key, value) in object {
            let raw = match value {
                Value::String(text) => text.clone(),
                other => serde_json::to_string(other)?,
            };
            entries.insert(key.clone(), raw);
        }
        Ok(StorageExport { entries })
    }
}

/// Candidate profile locations for documented platforms. These are hints and
/// also used by discovery probing.
pub fn candidate_profile_paths(provider: StorageProvider, dirs: &AppDirs) -> Vec<PathBuf> {
    match provider {
        StorageProvider::JsonDump => Vec::new(),
        StorageProvider::WebKitGtk => {
            // Tauri/wry sets WebKitGTK base data dir to app_local_data_dir.
            // WebKitGTK localStorage is typically under `localstorage/` as
            // per-origin SQLite files named like `https_tauri.localhost_0.localstorage`.
            let base = &dirs.app_local_data;
            vec![
                base.join("localstorage"),
                base.join("LocalStorage"),
                base.join("webkitgtk/localstorage"),
                base.join("website-data/localstorage"),
                base.clone(),
            ]
        }
        StorageProvider::WebView2 => {
            let base = &dirs.app_local_data;
            vec![
                base.join("EBWebView/Default/Local Storage/leveldb"),
                base.join("EBWebView/Default/Local Storage"),
                base.join("EBWebView"),
                base.clone(),
            ]
        }
        StorageProvider::WkWebView => {
            // WKWebView default data store lives under ~/Library/WebKit/<bundle-id>/...
            // but sandboxed or versioned layouts may differ.
            let wk = dirs.home.join("Library/WebKit").join(&dirs.identifier);
            let sandboxed = dirs
                .home
                .join("Library/Containers")
                .join(&dirs.identifier)
                .join("Data/Library/WebKit")
                .join(&dirs.identifier);
            vec![
                wk.join("WebsiteData/LocalStorage"),
                wk.join("WebsiteData/Default"),
                wk.join("WebsiteData"),
                wk.clone(),
                sandboxed.join("WebsiteData/LocalStorage"),
                sandboxed.join("WebsiteData"),
                dirs.home
                    .join("Library/WebKit/WebsiteData/LocalStorage"),
                dirs.home
                    .join("Library/Application Support")
                    .join(&dirs.identifier)
                    .join("WebKit/WebsiteData/LocalStorage"),
            ]
        }
    }
}

/// A discovered on-disk localStorage source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageSource {
    pub path: PathBuf,
    pub kind: StorageSourceKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageSourceKind {
    /// WebKit/WKWebView SQLite `ItemTable` database (`*.localstorage` or
    /// `localstorage.sqlite3`).
    WebKitSqlite,
    /// Chromium/WebView2 LevelDB directory containing `.log`/`.ldb` files.
    LevelDbDir,
    /// A JSON dump file.
    JsonDump,
}

/// Discovers concrete localStorage sources under candidate paths.
pub fn discover_profile_sources(provider: StorageProvider, dirs: &AppDirs) -> Vec<StorageSource> {
    let mut found = Vec::new();
    let mut seen: BTreeMap<PathBuf, ()> = BTreeMap::new();
    let push = |found: &mut Vec<StorageSource>, seen: &mut BTreeMap<PathBuf, ()>, path: PathBuf, kind: StorageSourceKind| {
        if seen.contains_key(&path) {
            return;
        }
        seen.insert(path.clone(), ());
        found.push(StorageSource { path, kind });
    };

    for candidate in candidate_profile_paths(provider, dirs) {
        if !candidate.exists() {
            continue;
        }
        match provider {
            StorageProvider::WebKitGtk | StorageProvider::WkWebView => {
                collect_webkit_sqlite_sources(&candidate, &mut found, &mut seen, &push);
            }
            StorageProvider::WebView2 => {
                collect_leveldb_sources(&candidate, &mut found, &mut seen, &push);
            }
            StorageProvider::JsonDump => {
                if candidate.is_file() {
                    push(&mut found, &mut seen, candidate, StorageSourceKind::JsonDump);
                }
            }
        }
    }
    found
}
fn collect_webkit_sqlite_sources(
    candidate: &Path,
    found: &mut Vec<StorageSource>,
    seen: &mut BTreeMap<PathBuf, ()>,
    push: &impl Fn(&mut Vec<StorageSource>, &mut BTreeMap<PathBuf, ()>, PathBuf, StorageSourceKind),
) {
    if candidate.is_file() {
        if is_webkit_localstorage_file(candidate) {
            push(found, seen, candidate.to_path_buf(), StorageSourceKind::WebKitSqlite);
        }
        return;
    }
    // A directory may itself be a LevelDB-ish container; for WebKit we look
    // for *.localstorage sqlite files and also localstorage.sqlite3.
    let direct = candidate.join("localstorage.sqlite3");
    if direct.is_file() {
        push(found, seen, direct, StorageSourceKind::WebKitSqlite);
    }
    let entries = match fs::read_dir(candidate) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            // one level deep: e.g. <base>/localstorage/<origin>.localstorage
            if let Ok(sub) = fs::read_dir(&path) {
                for sub_entry in sub.flatten() {
                    let sp = sub_entry.path();
                    if sp.is_file() && is_webkit_localstorage_file(&sp) {
                        push(found, seen, sp, StorageSourceKind::WebKitSqlite);
                    }
                }
            }
            continue;
        }
        if is_webkit_localstorage_file(&path) {
            push(found, seen, path, StorageSourceKind::WebKitSqlite);
        }
    }
}

fn is_webkit_localstorage_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".localstorage") || lower.ends_with(".localstorage-wal") {
        return lower.ends_with(".localstorage");
    }
    // Some layouts use a plain sqlite name.
    lower == "localstorage.sqlite3" || lower == "localstorage.sqlite"
}

fn collect_leveldb_sources(
    candidate: &Path,
    found: &mut Vec<StorageSource>,
    seen: &mut BTreeMap<PathBuf, ()>,
    push: &impl Fn(&mut Vec<StorageSource>, &mut BTreeMap<PathBuf, ()>, PathBuf, StorageSourceKind),
) {
    if candidate.is_file() {
        // A lone log/ldb file: treat its parent as the leveldb dir.
        if is_leveldb_file(candidate) {
            if let Some(parent) = candidate.parent() {
                push(found, seen, parent.to_path_buf(), StorageSourceKind::LevelDbDir);
            }
        }
        return;
    }
    if looks_like_leveldb_dir(candidate) {
        push(found, seen, candidate.to_path_buf(), StorageSourceKind::LevelDbDir);
        return;
    }
    // Probe common nested layout: .../Local Storage/leveldb
    let nested = candidate.join("leveldb");
    if nested.is_dir() && looks_like_leveldb_dir(&nested) {
        push(found, seen, nested, StorageSourceKind::LevelDbDir);
    }
    // Also look one level down.
    if let Ok(entries) = fs::read_dir(candidate) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && looks_like_leveldb_dir(&path) {
                push(found, seen, path, StorageSourceKind::LevelDbDir);
            }
        }
    }
}

fn is_leveldb_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".log") || lower.ends_with(".ldb") || lower == "current" || lower.starts_with("manifest-")
}

fn looks_like_leveldb_dir(path: &Path) -> bool {
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".log") || lower.ends_with(".ldb") || lower == "current" || lower.starts_with("manifest-") {
            return true;
        }
    }
    false
}

/// Platform-profile adapter. Discovers and extracts localStorage from real
/// WebView profiles. Never mutates the source profile: SQLite files are copied
/// to a temp directory (including WAL/SHM when present) before reading.
#[derive(Clone, Debug)]
pub struct ProfileStorageAdapter {
    provider: StorageProvider,
    dirs: AppDirs,
}

impl ProfileStorageAdapter {
    pub fn new(provider: StorageProvider, dirs: &AppDirs) -> Self {
        Self {
            provider,
            dirs: dirs.clone(),
        }
    }

    pub fn candidates(&self) -> Vec<PathBuf> {
        candidate_profile_paths(self.provider, &self.dirs)
    }

    pub fn discovered_sources(&self) -> Vec<StorageSource> {
        discover_profile_sources(self.provider, &self.dirs)
    }
}

impl LegacyStorageAdapter for ProfileStorageAdapter {
    fn provider(&self) -> StorageProvider {
        self.provider
    }

    fn export(&self) -> Result<StorageExport, PlatformError> {
        let sources = self.discovered_sources();
        if sources.is_empty() {
            let candidates = self
                .candidates()
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(PlatformError::UnsupportedStorage(format!(
                "{}: no localStorage files found (probed: {candidates}). Export WebView storage to a JSON dump instead.",
                self.provider.label()
            )));
        }

        let temp = tempfile::tempdir().map_err(|e| PlatformError::io("tempdir", e))?;
        let mut merged = StorageExport::default();
        let mut any_ok = false;
        let mut last_err: Option<PlatformError> = None;

        for (idx, source) in sources.iter().enumerate() {
            let result = match source.kind {
                StorageSourceKind::WebKitSqlite => {
                    extract_webkit_sqlite(&source.path, temp.path(), idx)
                }
                StorageSourceKind::LevelDbDir => extract_webview2_leveldb(&source.path, temp.path(), idx),
                StorageSourceKind::JsonDump => {
                    JsonDumpStorageAdapter::from_file(&source.path).and_then(|a| a.export())
                }
            };
            match result {
                Ok(export) => {
                    if !export.entries.is_empty() {
                        any_ok = true;
                    }
                    merged.merge(export);
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        if !any_ok {
            if let Some(err) = last_err {
                return Err(err);
            }
            // shortcut: sources existed but no recognizable localStorage entries
            // were parsed (e.g. empty profile or unsupported on-disk version).
            return Err(PlatformError::UnsupportedStorage(format!(
                "{}: found candidate files but no localStorage entries could be parsed; export a JSON dump for a lossless import.",
                self.provider.label()
            )));
        }
        Ok(merged)
    }
}

fn safe_copy_file(src: &Path, dst: &Path) -> Result<(), PlatformError> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| PlatformError::io(parent, e))?;
    }
    let meta = fs::metadata(src).map_err(|e| PlatformError::io(src, e))?;
    if meta.len() > MAX_PROFILE_FILE_BYTES as u64 {
        return Err(PlatformError::TooLarge {
            path: src.to_path_buf(),
            limit: MAX_PROFILE_FILE_BYTES,
        });
    }
    // Bounded copy.
    let bytes = read_bounded(src, MAX_PROFILE_FILE_BYTES)?;
    fs::write(dst, &bytes).map_err(|e| PlatformError::io(dst, e))?;
    Ok(())
}

/// Copy a WebKit SQLite DB and its WAL/SHM sidecars to temp for safe read-only parsing.
fn copy_sqlite_to_temp(src: &Path, temp_dir: &Path, idx: usize) -> Result<PathBuf, PlatformError> {
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("localstorage.sqlite");
    let dest_dir = temp_dir.join(format!("wk-{idx}"));
    fs::create_dir_all(&dest_dir).map_err(|e| PlatformError::io(&dest_dir, e))?;
    let dest = dest_dir.join(name);
    safe_copy_file(src, &dest)?;
    // Copy WAL/SHM if present (needed for a consistent read when app crashed mid-write).
    for suffix in ["-wal", "-shm", "-journal"] {
        let wal_name = format!("{name}{suffix}");
        let wal_src = src.with_file_name(&wal_name);
        if wal_src.exists() {
            let wal_dst = dest_dir.join(&wal_name);
            // Best-effort: if sidecar can't be copied we still try the main DB.
            let _ = safe_copy_file(&wal_src, &wal_dst);
        }
    }
    // Also handle the common WebKit naming where WAL is <file>-wal (SQLite default).
    let wal = PathBuf::from(format!("{}-wal", src.display()));
    if wal.exists() {
        let dst = PathBuf::from(format!("{}-wal", dest.display()));
        let _ = safe_copy_file(&wal, &dst);
    }
    let shm = PathBuf::from(format!("{}-shm", src.display()));
    if shm.exists() {
        let dst = PathBuf::from(format!("{}-shm", dest.display()));
        let _ = safe_copy_file(&shm, &dst);
    }
    Ok(dest)
}

fn decode_webkit_value_blob(blob: &[u8]) -> String {
    // WebKitGTK/WKWebView store localStorage values as UTF-16LE in the BLOB
    // column in many versions, but some store UTF-8/ASCII. Detect by trying
    // UTF-8 first (valid for ASCII/JSON strings) and falling back to UTF-16LE.
    if blob.is_empty() {
        return String::new();
    }
    if let Ok(s) = std::str::from_utf8(blob) {
        return s.to_owned();
    }
    // Try UTF-16LE (even length).
    if blob.len() % 2 == 0 {
        let units: Vec<u16> = blob
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        if let Ok(s) = String::from_utf16(&units) {
            return s;
        }
    }
    // Last resort: lossy UTF-8.
    String::from_utf8_lossy(blob).into_owned()
}

fn extract_webkit_sqlite(src: &Path, temp_dir: &Path, idx: usize) -> Result<StorageExport, PlatformError> {
    let copied = copy_sqlite_to_temp(src, temp_dir, idx)?;
    let conn = Connection::open_with_flags(
        &copied,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| PlatformError::InvalidSettings(format!("failed to open WebKit localStorage SQLite {}: {e}", src.display())))?;

    // WebKit schema: CREATE TABLE ItemTable(key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB)
    // Some variants use different table names; probe.
    let table = if table_exists(&conn, "ItemTable") {
        "ItemTable"
    } else if table_exists(&conn, "ItemTableV2") {
        "ItemTableV2"
    } else {
        // shortcut: unknown WebKit localStorage schema version.
        return Err(PlatformError::UnsupportedStorage(format!(
            "WebKit localStorage {} has no recognized ItemTable; export a JSON dump instead.",
            src.display()
        )));
    };

    let mut stmt = conn
        .prepare(&format!("SELECT key, value FROM {table}"))
        .map_err(|e| PlatformError::InvalidSettings(format!("failed to read {table} from {}: {e}", src.display())))?;
    let mut rows = stmt
        .query([])
        .map_err(|e| PlatformError::InvalidSettings(format!("failed to query {table} from {}: {e}", src.display())))?;

    let mut entries = BTreeMap::new();
    while let Some(row) = rows.next().map_err(|e| PlatformError::InvalidSettings(format!("failed reading row from {}: {e}", src.display())))? {
        let key: String = row.get(0).map_err(|e| PlatformError::InvalidSettings(format!("bad key in {}: {e}", src.display())))?;
        // value may be BLOB (UTF-16LE) or TEXT.
        let raw: rusqlite::types::Value = row.get(1).map_err(|e| PlatformError::InvalidSettings(format!("bad value in {}: {e}", src.display())))?;
        let value = match raw {
            rusqlite::types::Value::Blob(b) => decode_webkit_value_blob(&b),
            rusqlite::types::Value::Text(t) => t,
            rusqlite::types::Value::Integer(i) => i.to_string(),
            rusqlite::types::Value::Real(r) => r.to_string(),
            rusqlite::types::Value::Null => String::new(),
        };
        entries.insert(key, value);
    }
    Ok(StorageExport { entries })
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1")
        .and_then(|mut s| s.exists([name]))
        .unwrap_or(false)
}

fn copy_dir_to_temp(src_dir: &Path, temp_dir: &Path, idx: usize) -> Result<PathBuf, PlatformError> {
    let dest = temp_dir.join(format!("ldb-{idx}"));
    fs::create_dir_all(&dest).map_err(|e| PlatformError::io(&dest, e))?;
    let entries = fs::read_dir(src_dir).map_err(|e| PlatformError::io(src_dir, e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name() else { continue };
        let Some(name_str) = name.to_str() else { continue };
        let lower = name_str.to_ascii_lowercase();
        // Copy only leveldb data files; skip LOCK etc.
        if lower.ends_with(".log")
            || lower.ends_with(".ldb")
            || lower.ends_with(".sst")
            || lower == "current"
            || lower.starts_with("manifest-")
        {
            let _ = safe_copy_file(&path, &dest.join(name));
        }
    }
    Ok(dest)
}

fn extract_webview2_leveldb(src_dir: &Path, temp_dir: &Path, idx: usize) -> Result<StorageExport, PlatformError> {
    let copied = copy_dir_to_temp(src_dir, temp_dir, idx)?;
    let mut merged = StorageExport::default();

    // Read .log files first (most recent), then .ldb/.sst for completeness.
    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(&copied) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                files.push(path);
            }
        }
    }
    // Sort so .log files come last? Actually logs are most recent; we want
    // them to override older sst values. We'll parse in order: sst/ldb then log.
    files.sort_by(|a, b| {
        let rank = |p: &Path| {
            let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
            if n.ends_with(".log") { 2 } else if n.ends_with(".ldb") || n.ends_with(".sst") { 1 } else { 0 }
        };
        rank(a).cmp(&rank(b)).then(a.cmp(b))
    });

    let mut any = false;
    for path in files {
        let bytes = match read_bounded(&path, MAX_PROFILE_FILE_BYTES) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let parsed = parse_leveldb_localstorage_records(&bytes);
        if !parsed.entries.is_empty() {
            any = true;
            // Later files override earlier ones.
            for (k, v) in parsed.entries {
                merged.entries.insert(k, v);
            }
        }
    }

    // shortcut: full LevelDB SSTable compaction/parsing is not implemented;
    // we scan for recognizable localStorage record patterns in log/sst bytes.
    // A JSON dump is the lossless fallback when this misses entries.
    if !any {
        return Err(PlatformError::UnsupportedStorage(format!(
            "WebView2 LevelDB at {} contained no parseable localStorage records; export a JSON dump instead.",
            src_dir.display()
        )));
    }
    Ok(merged)
}

/// Best-effort scan for WebView2/Chromium localStorage records.
///
/// Chromium LevelDB localStorage encoding (observed):
/// - key: `_<storage_key>\x00\x01<key_utf16le>` where storage_key is like
///   `https://tauri.localhost` (ASCII/UTF-8).
/// - value: UTF-16LE string bytes (sometimes prefixed by a version byte `\x01`).
///
/// We scan for the `\x00\x01` separator preceded by an origin-like prefix and
/// followed by plausible UTF-16LE key bytes, then look for a nearby UTF-16LE
/// JSON/string value.
fn parse_leveldb_localstorage_records(bytes: &[u8]) -> StorageExport {
    let mut out = StorageExport::default();
    // Scan for the \x00\x01 marker that separates origin from key.
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == 0x00 && bytes[i + 1] == 0x01 {
            if let Some((key, value)) = try_extract_leveldb_kv(bytes, i) {
                // Only accept keys that look like our app's settings/storage keys
                // (printable, reasonable length) to avoid garbage.
                if is_plausible_storage_key(&key) {
                    out.entries.insert(key, value);
                }
            }
        }
        i += 1;
    }
    out
}

fn is_plausible_storage_key(key: &str) -> bool {
    if key.is_empty() || key.len() > 512 {
        return false;
    }
    // Must be mostly printable ASCII/identifier-ish or known prefixes.
    let ok_chars = key
        .chars()
        .all(|c| c.is_ascii_graphic() || c == ' ' || c == '-' || c == '_' || c == ':' || c == '.');
    if !ok_chars {
        return false;
    }
    // Avoid obvious garbage.
    !key.chars().all(|c| c == '.' || c == '-')
}

fn try_extract_leveldb_kv(bytes: &[u8], sep: usize) -> Option<(String, String)> {
    // Origin prefix: ASCII bytes immediately before sep, starting after a non-ascii/control boundary.
    let origin_start = find_origin_start(bytes, sep)?;
    let origin = std::str::from_utf8(&bytes[origin_start..sep]).ok()?;
    if !origin.starts_with("http") && !origin.starts_with("file") && !origin.starts_with("tauri") {
        // Also accept chrome-extension etc., but require a plausible scheme-ish prefix.
        if !origin.contains("://") && !origin.contains("localhost") {
            return None;
        }
    }

    // Key is UTF-16LE starting at sep+2, terminated when we hit a non-printable or a control boundary.
    let key_start = sep + 2;
    let (key, key_end) = decode_utf16le_until_control(bytes, key_start, 512)?;
    if key.is_empty() {
        return None;
    }

    // Value: search forward a limited window for a UTF-16LE encoded JSON-ish value.
    // In LevelDB log records the value often follows the key after a small header.
    // We look for a sequence that decodes as a JSON value/string starting with common chars.
    let search_end = (key_end + 1024 * 256).min(bytes.len());
    let mut j = key_end;
    while j + 2 <= search_end {
        if let Some((val, _end)) = try_decode_value_at(bytes, j, search_end) {
            return Some((key, val));
        }
        j += 1;
    }
    None
}

fn find_origin_start(bytes: &[u8], sep: usize) -> Option<usize> {
    // Walk backwards over printable ASCII.
    if sep == 0 {
        return None;
    }
    let mut start = sep;
    while start > 0 {
        let b = bytes[start - 1];
        if b.is_ascii_graphic() || b == b':' || b == b'/' || b == b'.' || b == b'_' || b == b'-' {
            start -= 1;
        } else {
            break;
        }
    }
    if start == sep {
        return None;
    }
    Some(start)
}

fn decode_utf16le_until_control(bytes: &[u8], start: usize, max_chars: usize) -> Option<(String, usize)> {
    let mut units: Vec<u16> = Vec::new();
    let mut i = start;
    while i + 1 < bytes.len() && units.len() < max_chars {
        let unit = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        if unit == 0 {
            break;
        }
        // Allow printable BMP chars and common whitespace.
        let ch = char::from_u32(unit as u32).unwrap_or('\u{FFFD}');
        if ch.is_control() && ch != '\n' && ch != '\r' && ch != '\t' {
            break;
        }
        // Heuristic: stop if it looks like we ran into binary garbage.
        if unit > 0x00FF && !ch.is_alphabetic() && !ch.is_numeric() && !" -_:./{}[]\",'()".contains(ch) {
            // allow some unicode but break on unlikely control-ish ranges
            if (0xD800..=0xDFFF).contains(&unit) {
                break;
            }
        }
        units.push(unit);
        i += 2;
    }
    if units.is_empty() {
        return None;
    }
    let s = String::from_utf16(&units).ok()?;
    Some((s, i))
}

fn try_decode_value_at(bytes: &[u8], start: usize, limit: usize) -> Option<(String, usize)> {
    // Try UTF-16LE value starting here. A localStorage value stored by Chromium
    // is typically a UTF-16LE string like `"..."` or `[ ... ]` or a number/boolean/null.
    // Sometimes prefixed with \x01 (version marker).
    let mut s = start;
    // Skip a possible version prefix byte (Chromium localStorage values often
    // start with 0x01 followed by UTF-16LE).
    if s < limit && bytes[s] == 0x01 {
        let next = s + 1;
        if next + 1 < limit {
            let u = u16::from_le_bytes([bytes[next], bytes[next + 1]]);
            let ch = char::from_u32(u as u32).unwrap_or('\0');
            if matches!(ch, '"' | '[' | '{' | 't' | 'f' | 'n' | '-' | '0'..='9') {
                s = next;
            }
        }
    }
    if s + 2 > limit {
        return None;
    }
    let first = u16::from_le_bytes([bytes[s], bytes[s + 1]]);
    let first_char = char::from_u32(first as u32)?;
    // JSON-ish starts.
    if !matches!(first_char, '"' | '[' | '{' | 't' | 'f' | 'n' | '-' | '0'..='9') {
        return None;
    }
    let (decoded, end) = decode_utf16le_until_control(bytes, s, 1024 * 256)?;
    if decoded.len() < 2 {
        return None;
    }
    // Validate it looks like a stored localStorage value.
    let looks_json = serde_json::from_str::<serde_json::Value>(&decoded).is_ok();
    if !looks_json {
        return None;
    }
    Some((decoded, end))
}

/// Convenience: export via an adapter and migrate into [`LegacySettings`].
pub fn import_storage(
    adapter: &dyn LegacyStorageAdapter,
) -> Result<LegacySettings, PlatformError> {
    Ok(adapter.export()?.into_settings())
}

/// Import a JSON dump file into migrated [`LegacySettings`].
pub fn import_settings_from_dump_file(path: &Path) -> Result<LegacySettings, PlatformError> {
    let adapter = JsonDumpStorageAdapter::from_file(path)?;
    let mut settings = import_storage(&adapter)?;
    crate::settings::migrate_settings(&mut settings);
    Ok(settings)
}

/// Import localStorage from a platform WebView profile into migrated [`LegacySettings`].
///
/// This is backup/rollback-safe: source files are copied to a temp directory
/// before parsing and the original profile is never modified.
pub fn import_settings_from_profile(
    provider: StorageProvider,
    dirs: &AppDirs,
) -> Result<LegacySettings, PlatformError> {
    let adapter = ProfileStorageAdapter::new(provider, dirs);
    let mut settings = import_storage(&adapter)?;
    crate::settings::migrate_settings(&mut settings);
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::{PlatformEnv, PlatformKind, APP_IDENTIFIER};

    fn dirs() -> AppDirs {
        let env = PlatformEnv {
            os: PlatformKind::Linux,
            home: Some(PathBuf::from("/home/alice")),
            xdg_data_home: None,
            xdg_config_home: None,
            xdg_cache_home: None,
            xdg_documents_dir: None,
            appdata: None,
            localappdata: None,
            userprofile: None,
        };
        AppDirs::resolve_with(APP_IDENTIFIER, &env).unwrap()
    }

    #[test]
    fn json_dump_imports_raw_and_typed_values() {
        let adapter = JsonDumpStorageAdapter::from_json(
            r#"{
                "font-size-v2": "130",
                "sessions": "[]",
                "pinned-engine-ids": "[\"a\",\"b\"]",
                "future-key": {"nested": true}
            }"#,
        );
        assert_eq!(adapter.provider(), StorageProvider::JsonDump);
        let export = adapter.export().unwrap();
        assert_eq!(export.entries["font-size-v2"], "130");
        assert_eq!(export.entries["future-key"], "{\"nested\":true}");

        let v2_key = crate::settings::LEGACY_FONT_SIZE_V2_KEY;
        let mut settings = import_storage(&adapter).unwrap();
        assert_eq!(
            settings.get_raw(v2_key),
            Some(&Value::String("130".into()))
        );
        assert_eq!(settings.font_size_percent(), 100);
        crate::settings::migrate_settings(&mut settings);
        assert_eq!(settings.font_size_percent(), 104);
        assert_eq!(
            settings.get_raw(v2_key),
            Some(&Value::String("130".into()))
        );
        assert_eq!(
            settings.get_raw("pinned-engine-ids"),
            Some(&Value::String("[\"a\",\"b\"]".into()))
        );
    }

    #[test]
    fn json_dump_rejects_non_objects() {
        let adapter = JsonDumpStorageAdapter::from_json("[]");
        assert!(matches!(
            adapter.export().unwrap_err(),
            PlatformError::InvalidSettings(_)
        ));
    }

    #[test]
    fn profile_adapter_discovers_webkit_sqlite_and_extracts() {
        let dir = tempfile::tempdir().unwrap();
        // Simulate a WebKitGTK localstorage dir with a real SQLite DB.
        let ls_dir = dir.path().join("localstorage");
        fs::create_dir_all(&ls_dir).unwrap();
        let db_path = ls_dir.join("https_tauri.localhost_0.localstorage");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE ItemTable(key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);
             INSERT INTO ItemTable(key, value) VALUES ('font-size-v2', '125');
             INSERT INTO ItemTable(key, value) VALUES ('pinned-engine-ids', '[\"e1\"]');
             INSERT INTO ItemTable(key, value) VALUES ('future-key', '{\"nested\":true}');",
        )
        .unwrap();
        // Add a WAL sidecar to ensure copy doesn't break.
        let _ = fs::write(ls_dir.join("https_tauri.localhost_0.localstorage-wal"), b"");

        let mut app_dirs = dirs();
        app_dirs.app_local_data = dir.path().to_path_buf();
        let adapter = ProfileStorageAdapter::new(StorageProvider::WebKitGtk, &app_dirs);
        let sources = adapter.discovered_sources();
        assert!(!sources.is_empty());
        let export = adapter.export().unwrap();
        assert_eq!(export.entries.get("font-size-v2").map(String::as_str), Some("125"));
        assert_eq!(export.entries.get("pinned-engine-ids").map(String::as_str), Some("[\"e1\"]"));

        let settings = import_settings_from_profile(StorageProvider::WebKitGtk, &app_dirs).unwrap();
        assert_eq!(settings.font_size_percent(), 100); // 125/1.25
        assert_eq!(settings.get_raw("font-size-v2"), Some(&Value::String("125".into())));
        assert_eq!(settings.get_raw("future-key"), Some(&Value::String("{\"nested\":true}".into())));
        // Source DB untouched.
        let conn2 = rusqlite::Connection::open(&db_path).unwrap();
        let count: i64 = conn2.query_row("SELECT COUNT(*) FROM ItemTable", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 3);
    }

    #[test]
    fn profile_adapter_reports_missing_sources() {
        let dir = tempfile::tempdir().unwrap();
        let mut app_dirs = dirs();
        app_dirs.app_local_data = dir.path().join("empty");
        app_dirs.home = dir.path().to_path_buf();
        let adapter = ProfileStorageAdapter::new(StorageProvider::WebView2, &app_dirs);
        let err = adapter.export().unwrap_err();
        assert!(matches!(err, PlatformError::UnsupportedStorage(_)));
    }

    #[test]
    fn leveldb_log_scan_extracts_utf16le_records() {
        // Build a synthetic LevelDB-ish log blob containing a localStorage record.
        // key: _https://tauri.localhost\x00\x01 + "font-size-v2" in UTF-16LE
        // value: "125" in UTF-16LE JSON string form (with quotes) -> "\"125\""
        let mut blob: Vec<u8> = Vec::new();
        blob.extend_from_slice(b"garbage-prefix");
        blob.extend_from_slice(b"_https://tauri.localhost");
        blob.push(0x00);
        blob.push(0x01);
        for u in "font-size-v2".encode_utf16() {
            blob.extend_from_slice(&u.to_le_bytes());
        }
        blob.push(0x00);
        blob.push(0x00); // null terminator
        blob.extend_from_slice(&[0x01, 0x00, 0x00, 0x00]); // padding
        for u in "\"125\"".encode_utf16() {
            blob.extend_from_slice(&u.to_le_bytes());
        }
        blob.push(0x00);
        blob.push(0x00);
        let export = parse_leveldb_localstorage_records(&blob);
        assert_eq!(export.entries.get("font-size-v2").map(String::as_str), Some("\"125\""));
    }
}
