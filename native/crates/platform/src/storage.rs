//! Adapter boundary for importing the current WebView localStorage/sessionStorage.
//!
//! - [`JsonDumpStorageAdapter`]: reads a flat JSON object export (recommended,
//!   works on every platform) or a `{ "localStorage": {...}, "sessionStorage": {...} }`
//!   export.
//! - [`ProfileStorageAdapter`]: discovers and reads the real WebView profile
//!   storage formats for Linux (WebKitGTK SQLite), macOS (WKWebView SQLite) and
//!   Windows (WebView2 Chromium LevelDB).
//!
//! Extraction always copies source files to a private temporary directory with
//! bounded streaming copies before parsing; the live profile is never opened
//! for writing. Parsers are version-tolerant and bounded:
//!
//! - WebKit/WKWebView: any SQLite table with `key`/`value` columns (`ItemTable`,
//!   `ItemTableV2`, ...), values as UTF-16LE/UTF-8/Latin-1 BLOB or TEXT.
//! - WebView2: LevelDB `.log` write-ahead logs (CRC32C + WriteBatch sequence
//!   numbers) and `.ldb`/`.sst` tables (footer, index/data blocks, raw and
//!   Snappy compressed) merged by sequence with tombstones.
//! - Chromium localStorage key formats (`_<origin>\0<key>`,
//!   `_<origin>\0\x01<utf16 key>`, `<origin>\0<key>`) and value encodings
//!   (format byte `0/1/2` + UTF-16LE/Latin-1/UTF-8) are decoded tolerantly;
//!   sessionStorage `map-<namespace>-<key>` records are preserved separately.
//!
//! Unparseable/corrupt records and files are skipped. If the structured
//! LevelDB parser finds nothing, a bounded raw marker scan salvages older /
//! damaged logs. A JSON dump remains the lossless fallback when a profile
//! cannot be decoded.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use crate::atomic::read_bounded;
use crate::error::PlatformError;
use crate::leveldb::{self, LatestEntries};
use crate::paths::AppDirs;
use crate::settings::LegacySettings;

/// Upper bound for a single profile storage file copied/read.
const MAX_PROFILE_FILE_BYTES: usize = 64 * 1024 * 1024;
/// Upper bound for total extracted entries and decoded string bytes.
const MAX_STORAGE_ENTRIES: usize = 65_536;
const MAX_STORAGE_VALUE_BYTES: usize = 16 * 1024 * 1024;
const MAX_STORAGE_TOTAL_BYTES: usize = 64 * 1024 * 1024;
/// Discovery bounds: prevents scanning huge profile trees.
const MAX_DISCOVERY_DEPTH: usize = 3;
const MAX_DISCOVERY_ENTRIES: usize = 4096;
const MAX_LEVELDB_FILES: usize = 512;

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
            Self::WebKitGtk => "WebKitGTK storage (Linux)",
            Self::WkWebView => "WKWebView storage (macOS)",
            Self::WebView2 => "WebView2 storage (Windows)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageScope {
    Local,
    Session,
}

/// Raw storage key -> string value maps. `entries` is localStorage;
/// `session_entries` is sessionStorage (ephemeral, preserved when present).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StorageExport {
    pub entries: BTreeMap<String, String>,
    pub session_entries: BTreeMap<String, String>,
    pub truncated: bool,
}

impl StorageExport {
    /// Converts the export into the lossless settings map. Local entries win;
    /// session entries are preserved for keys not present in localStorage.
    pub fn into_settings(self) -> LegacySettings {
        let mut merged = self.entries;
        for (key, value) in self.session_entries {
            merged.entry(key).or_insert(value);
        }
        LegacySettings::from_storage_map(merged)
    }

    fn merge(&mut self, other: StorageExport) {
        self.truncated |= other.truncated;
        for (key, value) in other.entries {
            self.entries.entry(key).or_insert(value);
        }
        for (key, value) in other.session_entries {
            self.session_entries.entry(key).or_insert(value);
        }
    }
}

/// Source of legacy WebView storage entries.
pub trait LegacyStorageAdapter {
    fn provider(&self) -> StorageProvider;

    /// Exports every entry. Must not mutate the source.
    fn export(&self) -> Result<StorageExport, PlatformError>;
}

fn raw_value_to_string(value: Value) -> Result<String, PlatformError> {
    match value {
        Value::String(text) => Ok(text),
        other => Ok(serde_json::to_string(&other)?),
    }
}

fn insert_dump_object(
    object: &serde_json::Map<String, Value>,
    target: &mut BTreeMap<String, String>,
    budget: &mut StorageBudget,
) -> Result<(), PlatformError> {
    for (key, value) in object {
        let raw = raw_value_to_string(value.clone())?;
        budget.insert(&mut *target, key.clone(), raw);
    }
    Ok(())
}

/// Reads a flat JSON object exported from WebView storage (for example via
/// DevTools `Object.fromEntries(...)` or a native bridge), or a structured
/// `{ "localStorage": {...}, "sessionStorage": {...} }` export. Values may be
/// raw localStorage strings or already-decoded JSON.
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
        let mut export = StorageExport::default();
        let mut budget = StorageBudget::default();
        let structured = object.len() <= 2
            && !object.is_empty()
            && object
                .keys()
                .all(|key| key == "localStorage" || key == "sessionStorage");
        if structured {
            if let Some(local) = object.get("localStorage") {
                let Some(local) = local.as_object() else {
                    return Err(PlatformError::InvalidSettings(
                        "storage dump `localStorage` must be an object".into(),
                    ));
                };
                insert_dump_object(local, &mut export.entries, &mut budget)?;
            }
            if let Some(session) = object.get("sessionStorage") {
                let Some(session) = session.as_object() else {
                    return Err(PlatformError::InvalidSettings(
                        "storage dump `sessionStorage` must be an object".into(),
                    ));
                };
                insert_dump_object(session, &mut export.session_entries, &mut budget)?;
            }
        } else {
            insert_dump_object(object, &mut export.entries, &mut budget)?;
        }
        export.truncated = budget.truncated;
        Ok(export)
    }
}

#[derive(Default)]
struct StorageBudget {
    entries: usize,
    bytes: usize,
    truncated: bool,
}

impl StorageBudget {
    fn insert(&mut self, map: &mut BTreeMap<String, String>, key: String, value: String) {
        if key.is_empty() || key.len() > 1024 || value.len() > MAX_STORAGE_VALUE_BYTES {
            self.truncated = true;
            return;
        }
        if map.contains_key(&key) {
            map.insert(key, value);
            return;
        }
        let size = key.len() + value.len();
        if self.entries >= MAX_STORAGE_ENTRIES || self.bytes.saturating_add(size) > MAX_STORAGE_TOTAL_BYTES
        {
            self.truncated = true;
            return;
        }
        self.entries += 1;
        self.bytes += size;
        map.insert(key, value);
    }
}

/// Candidate localStorage profile locations for documented platforms.
pub fn candidate_profile_paths(provider: StorageProvider, dirs: &AppDirs) -> Vec<PathBuf> {
    match provider {
        StorageProvider::JsonDump => Vec::new(),
        StorageProvider::WebKitGtk => {
            let base = &dirs.app_local_data;
            vec![
                base.join("localstorage"),
                base.join("LocalStorage"),
                base.join("webkitgtk/localstorage"),
                base.join("website-data/localstorage"),
                base.join("website-data/LocalStorage"),
                base.join("webkitgtk"),
                base.join("website-data"),
                base.clone(),
            ]
        }
        StorageProvider::WebView2 => {
            let base = &dirs.app_local_data;
            vec![
                base.join("EBWebView/Default/Local Storage/leveldb"),
                base.join("EBWebView/Default/Local Storage"),
                base.join("EBWebView/Local Storage/leveldb"),
                base.join("EBWebView/Local Storage"),
                base.join("Local Storage/leveldb"),
                base.join("Local Storage"),
                base.join("EBWebView"),
                base.clone(),
            ]
        }
        StorageProvider::WkWebView => {
            let wk = dirs.home.join("Library/WebKit").join(&dirs.identifier);
            let sandboxed = dirs
                .home
                .join("Library/Containers")
                .join(&dirs.identifier)
                .join("Data/Library/WebKit")
                .join(&dirs.identifier);
            let sandboxed_shared = dirs
                .home
                .join("Library/Containers")
                .join(&dirs.identifier)
                .join("Data/Library/WebKit");
            vec![
                wk.join("WebsiteData/LocalStorage"),
                wk.join("WebsiteData/LocalStorage/localstorage.sqlite3"),
                wk.join("WebsiteData/LocalStorage/localstorage.sqlite"),
                wk.join("LocalStorage"),
                wk.join("WebsiteData"),
                wk.clone(),
                sandboxed.join("WebsiteData/LocalStorage"),
                sandboxed.join("LocalStorage"),
                sandboxed.join("WebsiteData"),
                sandboxed.clone(),
                sandboxed_shared.join("WebsiteData/LocalStorage"),
                sandboxed_shared.join("WebsiteData"),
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

/// Candidate sessionStorage profile locations (ephemeral, retrieved when the
/// running WebView persisted them).
pub fn candidate_session_paths(provider: StorageProvider, dirs: &AppDirs) -> Vec<PathBuf> {
    match provider {
        StorageProvider::JsonDump => Vec::new(),
        StorageProvider::WebKitGtk => {
            let base = &dirs.app_local_data;
            vec![
                base.join("sessionstorage"),
                base.join("SessionStorage"),
                base.join("website-data/sessionstorage"),
                base.join("website-data/SessionStorage"),
                base.join("webkitgtk/sessionstorage"),
                base.join("Session Storage"),
            ]
        }
        StorageProvider::WebView2 => {
            let base = &dirs.app_local_data;
            vec![
                base.join("EBWebView/Default/Session Storage/leveldb"),
                base.join("EBWebView/Default/Session Storage"),
                base.join("EBWebView/Session Storage/leveldb"),
                base.join("EBWebView/Session Storage"),
                base.join("Session Storage/leveldb"),
                base.join("Session Storage"),
            ]
        }
        StorageProvider::WkWebView => {
            let wk = dirs.home.join("Library/WebKit").join(&dirs.identifier);
            let sandboxed = dirs
                .home
                .join("Library/Containers")
                .join(&dirs.identifier)
                .join("Data/Library/WebKit")
                .join(&dirs.identifier);
            vec![
                wk.join("WebsiteData/SessionStorage"),
                wk.join("WebsiteData/sessionstorage"),
                wk.join("SessionStorage"),
                sandboxed.join("WebsiteData/SessionStorage"),
                sandboxed.join("SessionStorage"),
                sandboxed
                    .parent()
                    .map(|p| p.join("WebsiteData/SessionStorage"))
                    .unwrap_or_else(|| wk.join("WebsiteData/SessionStorage")),
                dirs.home
                    .join("Library/WebKit/WebsiteData/SessionStorage"),
            ]
        }
    }
}

/// A discovered on-disk storage source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageSource {
    pub path: PathBuf,
    pub kind: StorageSourceKind,
    pub scope: StorageScope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageSourceKind {
    /// WebKit/WKWebView SQLite `ItemTable` database (`*.localstorage` or
    /// `localstorage.sqlite3`).
    WebKitSqlite,
    /// Chromium/WebView2 LevelDB directory containing `.log`/`.ldb`/`.sst` files.
    LevelDbDir,
    /// A JSON dump file.
    JsonDump,
}

/// Discovers concrete storage sources under candidate paths.
pub fn discover_profile_sources(provider: StorageProvider, dirs: &AppDirs) -> Vec<StorageSource> {
    let mut found = Vec::new();
    let mut seen: BTreeMap<(PathBuf, u8, u8), ()> = BTreeMap::new();
    let mut scanned = 0usize;

    let mut push = |found: &mut Vec<StorageSource>,
                    seen: &mut BTreeMap<(PathBuf, u8, u8), ()>,
                    path: PathBuf,
                    kind: StorageSourceKind,
                    scope: StorageScope| {
        let key = (
            path.clone(),
            match kind {
                StorageSourceKind::WebKitSqlite => 0,
                StorageSourceKind::LevelDbDir => 1,
                StorageSourceKind::JsonDump => 2,
            },
            match scope {
                StorageScope::Local => 0,
                StorageScope::Session => 1,
            },
        );
        if seen.contains_key(&key) {
            return;
        }
        seen.insert(key, ());
        found.push(StorageSource { path, kind, scope });
    };

    for (scope, candidates) in [
        (StorageScope::Local, candidate_profile_paths(provider, dirs)),
        (StorageScope::Session, candidate_session_paths(provider, dirs)),
    ] {
        for candidate in candidates {
            if scanned >= MAX_DISCOVERY_ENTRIES {
                break;
            }
            match fs::symlink_metadata(&candidate) {
                Ok(meta) if meta.file_type().is_dir() => match provider {
                    StorageProvider::WebKitGtk | StorageProvider::WkWebView => {
                        collect_webkit_sqlite_sources(
                            &candidate,
                            0,
                            &mut scanned,
                            &mut found,
                            &mut seen,
                            &mut push,
                            scope,
                        );
                    }
                    StorageProvider::WebView2 => {
                        collect_leveldb_sources(
                            &candidate,
                            0,
                            &mut scanned,
                            &mut found,
                            &mut seen,
                            &mut push,
                            scope,
                        );
                    }
                    StorageProvider::JsonDump => {}
                },
                Ok(_) => match provider {
                    StorageProvider::WebKitGtk | StorageProvider::WkWebView => {
                        if is_webkit_localstorage_file(&candidate) {
                            push(
                                &mut found,
                                &mut seen,
                                candidate,
                                StorageSourceKind::WebKitSqlite,
                                scope,
                            );
                        }
                    }
                    StorageProvider::WebView2 => {
                        if is_leveldb_file(&candidate) || looks_like_leveldb_dir(&candidate) {
                            push(
                                &mut found,
                                &mut seen,
                                candidate,
                                StorageSourceKind::LevelDbDir,
                                scope,
                            );
                        }
                    }
                    StorageProvider::JsonDump => {}
                },
                Err(_) => {}
            }
        }
    }
    found.sort_by(|a, b| {
        (a.scope == StorageScope::Local)
            .cmp(&(b.scope == StorageScope::Local))
            .reverse()
            .then(a.path.cmp(&b.path))
    });
    found
}

fn collect_webkit_sqlite_sources(
    candidate: &Path,
    depth: usize,
    scanned: &mut usize,
    found: &mut Vec<StorageSource>,
    seen: &mut BTreeMap<(PathBuf, u8, u8), ()>,
    push: &mut impl FnMut(
        &mut Vec<StorageSource>,
        &mut BTreeMap<(PathBuf, u8, u8), ()>,
        PathBuf,
        StorageSourceKind,
        StorageScope,
    ),
    scope: StorageScope,
) {
    if depth > MAX_DISCOVERY_DEPTH || *scanned >= MAX_DISCOVERY_ENTRIES {
        return;
    }
    let Ok(entries) = fs::read_dir(candidate) else {
        return;
    };
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        if *scanned >= MAX_DISCOVERY_ENTRIES {
            break;
        }
        *scanned += 1;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            if is_webkit_localstorage_file(&path) {
                push(
                    found,
                    seen,
                    path,
                    StorageSourceKind::WebKitSqlite,
                    scope,
                );
            }
        } else if meta.is_dir() {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if (scope == StorageScope::Local && name.contains("session"))
                || (scope == StorageScope::Session && name.contains("local"))
            {
                continue;
            }
            collect_webkit_sqlite_sources(
                &path, depth + 1, scanned, found, seen, &mut *push, scope,
            );
        }
    }
}

fn is_webkit_localstorage_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".localstorage") {
        return true;
    }
    if lower.ends_with("-wal")
        || lower.ends_with("-shm")
        || lower.ends_with("-journal")
        || lower == "lock"
    {
        return false;
    }
    lower == "localstorage.sqlite3" || lower == "localstorage.sqlite"
}

fn collect_leveldb_sources(
    candidate: &Path,
    depth: usize,
    scanned: &mut usize,
    found: &mut Vec<StorageSource>,
    seen: &mut BTreeMap<(PathBuf, u8, u8), ()>,
    push: &mut impl FnMut(
        &mut Vec<StorageSource>,
        &mut BTreeMap<(PathBuf, u8, u8), ()>,
        PathBuf,
        StorageSourceKind,
        StorageScope,
    ),
    scope: StorageScope,
) {
    if depth > MAX_DISCOVERY_DEPTH || *scanned >= MAX_DISCOVERY_ENTRIES {
        return;
    }
    if looks_like_leveldb_dir(candidate) {
        push(
            found,
            seen,
            candidate.to_path_buf(),
            StorageSourceKind::LevelDbDir,
            scope,
        );
    }
    let Ok(entries) = fs::read_dir(candidate) else {
        return;
    };
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        if *scanned >= MAX_DISCOVERY_ENTRIES {
            break;
        }
        *scanned += 1;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        // Descend into known profile containers only; this reaches `Default/
        // Local Storage/leveldb` and session storage without scanning photos
        // or unrelated profile directories.
        if (scope == StorageScope::Local && name.contains("session"))
            || (scope == StorageScope::Session && name.contains("local"))
        {
            continue;
        }
        if name == "ebwebview"
            || name == "default"
            || name == "local storage"
            || name == "session storage"
            || name == "leveldb"
            || name == "localstorage"
            || name == "sessionstorage"
            || name == "website-data"
        {
            collect_leveldb_sources(&path, depth + 1, scanned, found, seen, &mut *push, scope);
        }
    }
}

fn is_leveldb_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".log")
        || lower.ends_with(".ldb")
        || lower.ends_with(".sst")
        || lower == "current"
        || lower.starts_with("manifest-")
}

fn looks_like_leveldb_dir(path: &Path) -> bool {
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".log") || lower.ends_with(".ldb") || lower.ends_with(".sst") {
            return true;
        }
    }
    false
}

/// Platform-profile adapter. Discovers and extracts localStorage/sessionStorage
/// from real WebView profiles. Never mutates the source profile: files are
/// copied with bounded streaming copies to a private temporary directory
/// (including SQLite WAL/SHM/journal when present) before parsing.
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

    pub fn session_candidates(&self) -> Vec<PathBuf> {
        candidate_session_paths(self.provider, &self.dirs)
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
                .chain(self.session_candidates().iter())
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(PlatformError::StorageNotFound {
                provider: self.provider.label(),
                probed: candidates,
            });
        }

        let temp = tempfile::tempdir().map_err(|e| PlatformError::io("tempdir", e))?;
        let mut merged = StorageExport::default();
        let mut any_parsed = false;
        let mut last_err: Option<PlatformError> = None;

        for (idx, source) in sources.iter().enumerate() {
            let result = match source.kind {
                StorageSourceKind::WebKitSqlite => {
                    extract_webkit_sqlite(&source.path, temp.path(), idx, source.scope)
                }
                StorageSourceKind::LevelDbDir => {
                    extract_webview2_leveldb(&source.path, temp.path(), idx, source.scope)
                }
                StorageSourceKind::JsonDump => {
                    JsonDumpStorageAdapter::from_file(&source.path).and_then(|a| a.export())
                }
            };
            match result {
                Ok(export) => {
                    any_parsed = true;
                    merged.merge(export);
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        if !any_parsed {
            if let Some(err) = last_err {
                return Err(err);
            }
            return Err(PlatformError::StorageCorrupt {
                provider: self.provider.label(),
                path: self.dirs.app_local_data.clone(),
                reason: "candidate files existed but no storage could be decoded".into(),
            });
        }
        Ok(merged)
    }
}

fn copy_file_streaming(src: &Path, dst: &Path) -> Result<u64, PlatformError> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| PlatformError::io(parent, e))?;
    }
    let meta = fs::metadata(src).map_err(|e| PlatformError::io(src, e))?;
    if !meta.is_file() {
        return Err(PlatformError::io(
            src,
            io::Error::new(io::ErrorKind::InvalidInput, "not a regular file"),
        ));
    }
    if meta.len() > MAX_PROFILE_FILE_BYTES as u64 {
        return Err(PlatformError::TooLarge {
            path: src.to_path_buf(),
            limit: MAX_PROFILE_FILE_BYTES,
        });
    }
    let mut input = File::open(src).map_err(|e| PlatformError::io(src, e))?;
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // Copied profiles can contain live account tokens; keep temp copies private.
    #[cfg(unix)]
    options.mode(0o600);
    let mut output = options.open(dst).map_err(|e| PlatformError::io(dst, e))?;
    let mut limited = (&mut input).take(MAX_PROFILE_FILE_BYTES as u64 + 1);
    let copied = io::copy(&mut limited, &mut output).map_err(|e| PlatformError::io(dst, e))?;
    if copied > MAX_PROFILE_FILE_BYTES as u64 {
        let _ = fs::remove_file(dst);
        return Err(PlatformError::TooLarge {
            path: src.to_path_buf(),
            limit: MAX_PROFILE_FILE_BYTES,
        });
    }
    output.flush().map_err(|e| PlatformError::io(dst, e))?;
    Ok(copied)
}

/// Copy a WebKit SQLite DB and its WAL/SHM/journal sidecars to temp for safe
/// read-only parsing. Sidecars are best-effort; oversized sidecars are skipped.
fn copy_sqlite_to_temp(src: &Path, temp_dir: &Path, idx: usize) -> Result<PathBuf, PlatformError> {
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("localstorage.sqlite");
    let dest_dir = temp_dir.join(format!("wk-{idx}"));
    fs::create_dir_all(&dest_dir).map_err(|e| PlatformError::io(&dest_dir, e))?;
    let dest = dest_dir.join(name);
    copy_file_streaming(src, &dest)?;
    for suffix in ["-wal", "-shm", "-journal"] {
        let sidecar_src = PathBuf::from(format!("{}{}", src.display(), suffix));
        if sidecar_src.is_file() {
            let sidecar_dst = PathBuf::from(format!("{}{}", dest.display(), suffix));
            let _ = copy_file_streaming(&sidecar_src, &sidecar_dst);
        }
    }
    Ok(dest)
}

fn decode_utf16le(bytes: &[u8]) -> Option<String> {
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .collect();
    String::from_utf16(&units).ok()
}

fn decode_utf16be(bytes: &[u8]) -> Option<String> {
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_be_bytes([chunk[0], chunk[1]]))
        .collect();
    String::from_utf16(&units).ok()
}

fn has_utf16_nul_pattern(bytes: &[u8]) -> bool {
    bytes.len() >= 2
        && bytes.len() % 2 == 0
        && bytes
            .iter()
            .skip(1)
            .step_by(2)
            .any(|&byte| byte == 0)
}

fn decode_latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}

fn decode_text_payload(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    if bytes.starts_with(&[0xff, 0xfe]) {
        return decode_utf16le(&bytes[2..]);
    }
    if bytes.starts_with(&[0xfe, 0xff]) {
        return decode_utf16be(&bytes[2..]);
    }
    if has_utf16_nul_pattern(bytes) {
        if let Some(text) = decode_utf16le(bytes) {
            if !text.contains('\u{FFFD}') {
                return Some(text);
            }
        }
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        if !text.contains('\0') {
            return Some(text.to_owned());
        }
    }
    if bytes.len() % 2 == 0 {
        if let Some(text) = decode_utf16le(bytes) {
            if !text.contains('\u{FFFD}') {
                return Some(text);
            }
        }
    }
    if bytes
        .iter()
        .all(|&b| b >= 0x20 || matches!(b, b'\n' | b'\r' | b'\t'))
    {
        return Some(decode_latin1(bytes));
    }
    None
}

fn decode_webkit_value_blob(blob: &[u8]) -> String {
    decode_text_payload(blob).unwrap_or_else(|| String::from_utf8_lossy(blob).into_owned())
}

fn decode_webkit_key(raw: &[u8]) -> Option<String> {
    let text = decode_text_payload(raw)?;
    if text.is_empty() || text.len() > 1024 || text.contains('\u{FFFD}') {
        return None;
    }
    if text.chars().any(char::is_control) {
        return None;
    }
    Some(text)
}

fn find_key_value_table(conn: &Connection) -> Option<String> {
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table'")
        .ok()?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .ok()?
        .filter_map(|entry| entry.ok())
        .collect::<Vec<_>>();
    for name in names {
        let escaped = name.replace('"', "\"\"");
        let probe = format!("SELECT key, value FROM \"{escaped}\" LIMIT 0");
        if conn.prepare(&probe).is_ok() {
            return Some(name);
        }
    }
    None
}

fn extract_webkit_sqlite(
    src: &Path,
    temp_dir: &Path,
    idx: usize,
    scope: StorageScope,
) -> Result<StorageExport, PlatformError> {
    let copied = copy_sqlite_to_temp(src, temp_dir, idx)?;
    // The temp copy is private and disposable, so opening it read-write lets
    // SQLite recover sidecar WAL frames the live app left behind. The original
    // profile is never opened.
    let conn = Connection::open_with_flags(
        &copied,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .or_else(|_| {
        Connection::open_with_flags(
            &copied,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
    })
    .map_err(|e| PlatformError::StorageCorrupt {
        provider: "WebKit SQLite",
        path: src.to_path_buf(),
        reason: format!("failed to open copied localStorage SQLite: {e}"),
    })?;

    let Some(table) = find_key_value_table(&conn) else {
        return Err(PlatformError::StorageCorrupt {
            provider: "WebKit SQLite",
            path: src.to_path_buf(),
            reason: "no table with key/value columns was found".into(),
        });
    };
    let escaped = table.replace('"', "\"\"");
    let query = format!("SELECT key, value FROM \"{escaped}\"");
    let mut stmt = conn
        .prepare(&query)
        .map_err(|e| PlatformError::StorageCorrupt {
            provider: "WebKit SQLite",
            path: src.to_path_buf(),
            reason: format!("failed to prepare {table}: {e}"),
        })?;
    let mut rows = stmt.query([]).map_err(|e| PlatformError::StorageCorrupt {
        provider: "WebKit SQLite",
        path: src.to_path_buf(),
        reason: format!("failed to query {table}: {e}"),
    })?;

    let mut export = StorageExport::default();
    let mut budget = StorageBudget::default();
    let target = match scope {
        StorageScope::Local => &mut export.entries,
        StorageScope::Session => &mut export.session_entries,
    };
    loop {
        match rows.next() {
            Ok(Some(row)) => {
                let key_raw = row.get::<_, rusqlite::types::Value>(0).ok();
                let value_raw = row.get::<_, rusqlite::types::Value>(1).ok();
                let Some(key_raw) = key_raw else {
                    budget.truncated = true;
                    continue;
                };
                let Some(key) = (match key_raw {
                    rusqlite::types::Value::Text(text) => Some(text),
                    rusqlite::types::Value::Blob(blob) => decode_webkit_key(&blob),
                    rusqlite::types::Value::Integer(value) => Some(value.to_string()),
                    rusqlite::types::Value::Real(value) => Some(value.to_string()),
                    rusqlite::types::Value::Null => None,
                }) else {
                    budget.truncated = true;
                    continue;
                };
                let value = match value_raw {
                    Some(rusqlite::types::Value::Blob(blob)) => {
                        if blob.len() > MAX_STORAGE_VALUE_BYTES {
                            budget.truncated = true;
                            continue;
                        }
                        decode_webkit_value_blob(&blob)
                    }
                    Some(rusqlite::types::Value::Text(text)) => text,
                    Some(rusqlite::types::Value::Integer(value)) => value.to_string(),
                    Some(rusqlite::types::Value::Real(value)) => value.to_string(),
                    Some(rusqlite::types::Value::Null) | None => String::new(),
                };
                budget.insert(&mut *target, key, value);
            }
            Ok(None) => break,
            Err(_) => {
                // Corruption tolerance: keep rows read before the error.
                budget.truncated = true;
                break;
            }
        }
    }
    export.truncated = budget.truncated;
    Ok(export)
}

fn copy_leveldb_dir_to_temp(
    src_dir: &Path,
    temp_dir: &Path,
    idx: usize,
) -> Result<(PathBuf, usize, usize), PlatformError> {
    let dest = temp_dir.join(format!("ldb-{idx}"));
    fs::create_dir_all(&dest).map_err(|e| PlatformError::io(&dest, e))?;
    let entries = fs::read_dir(src_dir).map_err(|e| PlatformError::io(src_dir, e))?;
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| {
                    let lower = name.to_ascii_lowercase();
                    lower.ends_with(".log")
                        || lower.ends_with(".ldb")
                        || lower.ends_with(".sst")
                })
                .unwrap_or(false)
        })
        .collect();
    paths.sort();
    let mut copied = 0usize;
    let mut skipped = 0usize;
    for path in paths.into_iter().take(MAX_LEVELDB_FILES) {
        let Some(name) = path.file_name() else {
            continue;
        };
        match copy_file_streaming(&path, &dest.join(name)) {
            Ok(_) => copied += 1,
            Err(_) => skipped += 1,
        }
    }
    Ok((dest, copied, skipped))
}

fn decode_chromium_key_bytes(bytes: &[u8]) -> Option<String> {
    let text = decode_text_payload(bytes)?;
    if text.is_empty() || text.len() > 1024 || text.contains('\u{FFFD}') {
        return None;
    }
    if text.chars().any(char::is_control) {
        return None;
    }
    Some(text)
}

struct DecodedChromiumKey {
    key: String,
    session: bool,
}

fn decode_chromium_key(raw: &[u8]) -> Option<DecodedChromiumKey> {
    if raw.len() < 3 || raw.len() > 4096 {
        return None;
    }
    if raw.starts_with(b"map-") {
        let rest = &raw[4..];
        let dash = rest.iter().position(|&byte| byte == b'-')?;
        if dash == 0 || dash > 64 {
            return None;
        }
        if !rest[..dash]
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        {
            return None;
        }
        let key = decode_chromium_key_bytes(&rest[dash + 1..])?;
        return Some(DecodedChromiumKey {
            key,
            session: true,
        });
    }
    let (origin_start, origin_end, key_start) = if raw[0] == b'_' {
        let sep = raw[1..].iter().position(|&byte| byte == 0)? + 1;
        (1usize, sep, sep + 1)
    } else {
        let sep = raw.iter().position(|&byte| byte == 0)?;
        if sep == 0 {
            return None;
        }
        (0usize, sep, sep + 1)
    };
    if origin_end <= origin_start || key_start >= raw.len() {
        return None;
    }
    let origin = &raw[origin_start..origin_end];
    if origin.len() > 512
        || !origin.iter().all(|byte| {
            byte.is_ascii_graphic() || *byte == b'.' || *byte == b':' || *byte == b'/'
        })
    {
        return None;
    }
    let origin_text = std::str::from_utf8(origin).ok()?;
    if !(origin_text.contains("://")
        || origin_text.contains("localhost")
        || origin_text.contains("tauri")
        || origin_text == "file")
    {
        return None;
    }
    let mut key_slice = &raw[key_start..];
    // Older Chromium/WebKit bridge format uses an extra 0x01 marker before
    // the key. Only strip it when it is not a printable ASCII key byte.
    if key_slice.first() == Some(&0x01) {
        key_slice = &key_slice[1..];
    }
    let key = decode_chromium_key_bytes(key_slice)?;
    Some(DecodedChromiumKey {
        key,
        session: false,
    })
}

fn decode_chromium_value(raw: &[u8]) -> String {
    if raw.is_empty() {
        return String::new();
    }
    // Chromium's DOMStorage value encoding starts with a format byte:
    // 0 = 8-bit/Latin-1 (older versions also had plain bytes), 1 = 16-bit
    // UTF-16LE, 2 = UTF-8/newer. Content heuristics keep older prefixes working.
    if raw[0] <= 2 && raw.len() > 1 {
        let marker = raw[0];
        let rest = &raw[1..];
        if rest.starts_with(&[0xff, 0xfe]) || rest.starts_with(&[0xfe, 0xff]) {
            if let Some(text) = decode_text_payload(rest) {
                return text;
            }
        }
        match marker {
            0 => {
                if has_utf16_nul_pattern(rest) {
                    if let Some(text) = decode_utf16le(rest) {
                        if !text.contains('\u{FFFD}') {
                            return text;
                        }
                    }
                }
                if !rest.contains(&0) {
                    return decode_latin1(rest);
                }
            }
            1 => {
                let utf16_candidate = has_utf16_nul_pattern(rest)
                    || (rest.len() % 2 == 0 && rest.iter().any(|byte| *byte >= 0x80));
                if utf16_candidate {
                    if let Some(text) = decode_utf16le(rest) {
                        if !text.contains('\u{FFFD}') {
                            return text;
                        }
                    }
                }
            }
            _ => {}
        }
        if let Some(text) = decode_text_payload(rest) {
            return text;
        }
    }
    decode_text_payload(raw).unwrap_or_else(|| String::from_utf8_lossy(raw).into_owned())
}

fn extract_webview2_leveldb(
    src_dir: &Path,
    temp_dir: &Path,
    idx: usize,
    scope: StorageScope,
) -> Result<StorageExport, PlatformError> {
    let (copied_dir, copied_files, _skipped) =
        copy_leveldb_dir_to_temp(src_dir, temp_dir, idx)?;
    if copied_files == 0 {
        return Err(PlatformError::StorageCorrupt {
            provider: "WebView2 LevelDB",
            path: src_dir.to_path_buf(),
            reason: "leveldb directory contained no readable .log/.ldb/.sst files".into(),
        });
    }
    let mut files: Vec<PathBuf> = fs::read_dir(&copied_dir)
        .map_err(|e| PlatformError::io(&copied_dir, e))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();

    let mut latest = LatestEntries::default();
    for path in &files {
        // Corrupt/truncated files are tolerated; other files still contribute.
        let _ = leveldb::parse_file(path, &mut latest);
    }
    let truncated_from_parser = latest.truncated;
    let latest_entries = latest.into_latest();
    let had_structured_entries = !latest_entries.is_empty();

    let mut export = StorageExport::default();
    let mut budget = StorageBudget::default();
    for (raw_key, raw_value) in latest_entries {
        let Some(decoded) = decode_chromium_key(&raw_key) else {
            continue;
        };
        let Some(value_bytes) = raw_value else {
            // Tombstone.
            continue;
        };
        let value = decode_chromium_value(&value_bytes);
        let session = scope == StorageScope::Session || decoded.session;
        let target = if session {
            &mut export.session_entries
        } else {
            &mut export.entries
        };
        budget.insert(&mut *target, decoded.key, value);
    }

    // Fallback for malformed/older logs where structured parsing salvaged
    // nothing: streaming raw marker scan of the copied .log files with a
    // bounded window (never loads a whole profile file).
    if !had_structured_entries && export.entries.is_empty() && export.session_entries.is_empty() {
        for path in files.iter().filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.to_ascii_lowercase().ends_with(".log"))
                .unwrap_or(false)
        }) {
            let _ = scan_leveldb_log_stream(path, scope, &mut export, &mut budget);
            if budget.entries > 0 {
                break;
            }
        }
    }
    export.truncated |= truncated_from_parser || budget.truncated;
    Ok(export)
}


const FALLBACK_SCAN_CHUNK_BYTES: usize = 1024 * 1024;
const FALLBACK_SCAN_OVERLAP_BYTES: usize = 128 * 1024;

fn scan_leveldb_log_stream(
    path: &Path,
    scope: StorageScope,
    export: &mut StorageExport,
    budget: &mut StorageBudget,
) -> Result<(), PlatformError> {
    let mut file = File::open(path).map_err(|e| PlatformError::io(path, e))?;
    let mut chunk = vec![0u8; FALLBACK_SCAN_CHUNK_BYTES];
    let mut carry: Vec<u8> = Vec::new();
    let mut total = 0usize;
    loop {
        let read = file
            .read(&mut chunk)
            .map_err(|e| PlatformError::io(path, e))?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read);
        if total > MAX_PROFILE_FILE_BYTES {
            break;
        }
        let mut window = Vec::with_capacity(carry.len() + read);
        window.extend_from_slice(&carry);
        window.extend_from_slice(&chunk[..read]);
        let scanned = parse_leveldb_localstorage_records(&window);
        for (key, value) in scanned.entries {
            if scope == StorageScope::Session {
                budget.insert(&mut export.session_entries, key, value);
            } else {
                budget.insert(&mut export.entries, key, value);
            }
        }
        let keep = window.len().min(FALLBACK_SCAN_OVERLAP_BYTES);
        carry = window[window.len() - keep..].to_vec();
    }
    Ok(())
}

/// Tolerant raw scan for Chromium/WebView2 localStorage records, used only as
/// a fallback for logs whose structured header/CRC cannot be parsed. It looks
/// for `_<origin>\0\x01<utf16le key>` followed by a UTF-16LE JSON-ish value in a
/// bounded window.
fn parse_leveldb_localstorage_records(bytes: &[u8]) -> StorageExport {
    let mut out = StorageExport::default();
    let mut i = 0usize;
    while i + 2 < bytes.len() {
        if bytes[i] == 0x00 && bytes[i + 1] == 0x01 {
            if let Some((key, value)) = try_extract_leveldb_kv(bytes, i) {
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
    !key.chars()
        .any(|c| c.is_control() || (!c.is_ascii_graphic() && c != ' '))
        && !key.chars().all(|c| c == '.' || c == '-')
}

fn try_extract_leveldb_kv(bytes: &[u8], sep: usize) -> Option<(String, String)> {
    let origin_start = find_origin_start(bytes, sep)?;
    let origin = std::str::from_utf8(&bytes[origin_start..sep]).ok()?;
    if !origin.starts_with("http")
        && !origin.starts_with("file")
        && !origin.starts_with("tauri")
    {
        if !origin.contains("://") && !origin.contains("localhost") {
            return None;
        }
    }
    let key_start = sep + 2;
    let (key, key_end) = decode_utf16le_until_control(bytes, key_start, 512)?;
    if key.is_empty() {
        return None;
    }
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

fn decode_utf16le_until_control(
    bytes: &[u8],
    start: usize,
    max_chars: usize,
) -> Option<(String, usize)> {
    let mut units: Vec<u16> = Vec::new();
    let mut i = start;
    while i + 1 < bytes.len() && units.len() < max_chars {
        let unit = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        if unit == 0 {
            break;
        }
        let ch = char::from_u32(unit as u32).unwrap_or('\u{FFFD}');
        if ch.is_control() && ch != '\n' && ch != '\r' && ch != '\t' {
            break;
        }
        if (0xD800..=0xDFFF).contains(&unit) {
            break;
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
    let mut s = start;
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
    if !matches!(first_char, '"' | '[' | '{' | 't' | 'f' | 'n' | '-' | '0'..='9') {
        return None;
    }
    let (decoded, end) = decode_utf16le_until_control(bytes, s, 1024 * 256)?;
    if decoded.len() < 2 {
        return None;
    }
    if serde_json::from_str::<serde_json::Value>(&decoded).is_err() {
        return None;
    }
    Some((decoded, end))
}

/// Convenience: export via an adapter and migrate into [`LegacySettings`].
pub fn import_storage(adapter: &dyn LegacyStorageAdapter) -> Result<LegacySettings, PlatformError> {
    Ok(adapter.export()?.into_settings())
}

/// Import a JSON dump file into migrated [`LegacySettings`].
pub fn import_settings_from_dump_file(path: &Path) -> Result<LegacySettings, PlatformError> {
    let adapter = JsonDumpStorageAdapter::from_file(path)?;
    let mut settings = import_storage(&adapter)?;
    crate::settings::migrate_settings(&mut settings);
    Ok(settings)
}

/// Import localStorage/sessionStorage from a platform WebView profile into
/// migrated [`LegacySettings`].
///
/// This is backup/rollback-safe: source files are copied to a private temp
/// directory before parsing and the original profile is never modified.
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
    use serde_json::Value;
    use std::fs;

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
        assert_eq!(settings.get_raw(v2_key), Some(&Value::String("130".into())));
        assert_eq!(settings.font_size_percent(), 100);
        crate::settings::migrate_settings(&mut settings);
        assert_eq!(settings.font_size_percent(), 104);
        assert_eq!(settings.get_raw(v2_key), Some(&Value::String("130".into())));
        assert_eq!(
            settings.get_raw("pinned-engine-ids"),
            Some(&Value::String("[\"a\",\"b\"]".into()))
        );
    }

    #[test]
    fn json_dump_supports_structured_local_and_session_storage() {
        let adapter = JsonDumpStorageAdapter::from_json(
            r#"{
                "localStorage": {"font-size-v2": "125"},
                "sessionStorage": {"tabs": "[]", "font-size-v2": "\"ignored-session-duplicate\""}
            }"#,
        );
        let export = adapter.export().unwrap();
        assert_eq!(export.entries["font-size-v2"], "125");
        assert_eq!(export.session_entries["tabs"], "[]");
        let settings = export.into_settings();
        assert_eq!(settings.get_raw("font-size-v2"), Some(&Value::String("125".into())));
        assert_eq!(settings.get_raw("tabs"), Some(&Value::String("[]".into())));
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
        drop(conn);
        let _ = fs::write(ls_dir.join("https_tauri.localhost_0.localstorage-wal"), b"");

        let mut app_dirs = dirs();
        app_dirs.app_local_data = dir.path().to_path_buf();
        let adapter = ProfileStorageAdapter::new(StorageProvider::WebKitGtk, &app_dirs);
        let sources = adapter.discovered_sources();
        assert!(!sources.is_empty());
        let export = adapter.export().unwrap();
        assert_eq!(export.entries.get("font-size-v2").map(String::as_str), Some("125"));
        assert_eq!(
            export.entries.get("pinned-engine-ids").map(String::as_str),
            Some("[\"e1\"]")
        );

        let settings = import_settings_from_profile(StorageProvider::WebKitGtk, &app_dirs).unwrap();
        assert_eq!(settings.font_size_percent(), 100); // 125/1.25
        assert_eq!(settings.get_raw("font-size-v2"), Some(&Value::String("125".into())));
        assert_eq!(
            settings.get_raw("future-key"),
            Some(&Value::String("{\"nested\":true}".into()))
        );
        // Source DB untouched.
        let conn2 = rusqlite::Connection::open(&db_path).unwrap();
        let count: i64 = conn2
            .query_row("SELECT COUNT(*) FROM ItemTable", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 3);
    }

    #[test]
    fn webkit_blob_values_decode_utf16le_and_utf8_without_mojibake() {
        let dir = tempfile::tempdir().unwrap();
        let wk = dir.path().join("Library/WebKit/app.chess.desktop/WebsiteData/LocalStorage");
        fs::create_dir_all(&wk).unwrap();
        let db_path = wk.join("localstorage.sqlite3");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE ItemTable(key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);
             INSERT INTO ItemTable(key, value) VALUES ('notes', CAST(X'6e006f00740065007300' AS BLOB));
             INSERT INTO ItemTable(key, value) VALUES ('utf8', CAST(X'7b2261223a317d' AS BLOB));",
        )
        .unwrap();
        drop(conn);
        let mut app_dirs = dirs();
        app_dirs.home = dir.path().to_path_buf();
        app_dirs.app_local_data = dir.path().join("appdata");
        let adapter = ProfileStorageAdapter::new(StorageProvider::WkWebView, &app_dirs);
        let export = adapter.export().unwrap();
        assert_eq!(export.entries.get("notes").map(String::as_str), Some("notes"));
        assert_eq!(export.entries.get("utf8").map(String::as_str), Some("{\"a\":1}"));
    }

    #[test]
    fn webkit_session_storage_is_preserved_separately() {
        let dir = tempfile::tempdir().unwrap();
        let ss = dir.path().join("sessionstorage");
        fs::create_dir_all(&ss).unwrap();
        let db_path = ss.join("https_tauri.localhost_0.localstorage");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE ItemTable(key TEXT, value BLOB);
             INSERT INTO ItemTable(key, value) VALUES ('tabs', '[]');",
        )
        .unwrap();
        drop(conn);
        let mut app_dirs = dirs();
        app_dirs.app_local_data = dir.path().to_path_buf();
        let adapter = ProfileStorageAdapter::new(StorageProvider::WebKitGtk, &app_dirs);
        let export = adapter.export().unwrap();
        assert!(export.entries.is_empty());
        assert_eq!(export.session_entries.get("tabs").map(String::as_str), Some("[]"));
    }

    #[test]
    fn profile_adapter_reports_missing_sources() {
        let dir = tempfile::tempdir().unwrap();
        let mut app_dirs = dirs();
        app_dirs.app_local_data = dir.path().join("empty");
        app_dirs.home = dir.path().to_path_buf();
        let adapter = ProfileStorageAdapter::new(StorageProvider::WebView2, &app_dirs);
        let err = adapter.export().unwrap_err();
        assert!(matches!(err, PlatformError::StorageNotFound { .. }));
    }

    #[test]
    fn corrupt_webkit_sqlite_reports_corrupt_not_unsupported() {
        let dir = tempfile::tempdir().unwrap();
        let ls_dir = dir.path().join("localstorage");
        fs::create_dir_all(&ls_dir).unwrap();
        fs::write(
            ls_dir.join("https_tauri.localhost_0.localstorage"),
            b"not a sqlite database",
        )
        .unwrap();
        let mut app_dirs = dirs();
        app_dirs.app_local_data = dir.path().to_path_buf();
        let adapter = ProfileStorageAdapter::new(StorageProvider::WebKitGtk, &app_dirs);
        let err = adapter.export().unwrap_err();
        assert!(matches!(err, PlatformError::StorageCorrupt { .. }));
    }

    fn varint32(mut value: u32, out: &mut Vec<u8>) {
        loop {
            let mut byte = (value & 0x7f) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if value == 0 {
                break;
            }
        }
    }

    fn wal_batch(seq: u64, entries: &[(&[u8], &[u8])]) -> Vec<u8> {
        let mut batch = Vec::new();
        batch.extend_from_slice(&seq.to_le_bytes());
        batch.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for (key, value) in entries {
            batch.push(1);
            varint32(key.len() as u32, &mut batch);
            batch.extend_from_slice(key);
            varint32(value.len() as u32, &mut batch);
            batch.extend_from_slice(value);
        }
        batch
    }

    fn wal_record(data: &[u8]) -> Vec<u8> {
        let mut body = vec![1u8];
        body.extend_from_slice(data);
        let crc = crate::leveldb::crc32c_masked(&body);
        let mut out = Vec::new();
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u16).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    fn utf16le(text: &str) -> Vec<u8> {
        text.encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect()
    }

    #[test]
    fn webview2_leveldb_wal_decodes_chromium_localstorage_records() {
        let dir = tempfile::tempdir().unwrap();
        let leveldb_dir = dir
            .path()
            .join("EBWebView/Default/Local Storage/leveldb");
        fs::create_dir_all(&leveldb_dir).unwrap();

        let mut key1 = b"_https://tauri.localhost".to_vec();
        key1.push(0);
        key1.extend_from_slice(b"font-size-v2");
        let mut value1 = vec![0x01];
        value1.extend_from_slice(&utf16le("125"));

        let mut key2 = b"_https://tauri.localhost\x00\x01".to_vec();
        key2.extend_from_slice(&utf16le("pinned-engine-ids"));
        let mut value2 = vec![0x01];
        value2.extend_from_slice(&utf16le("[\"e1\"]"));

        let log = wal_record(&wal_batch(1, &[(&key1[..], &value1[..]), (&key2[..], &value2[..])]));
        fs::write(leveldb_dir.join("000003.log"), log).unwrap();

        let mut app_dirs = dirs();
        app_dirs.app_local_data = dir.path().to_path_buf();
        let adapter = ProfileStorageAdapter::new(StorageProvider::WebView2, &app_dirs);
        let export = adapter.export().unwrap();
        assert_eq!(
            export.entries.get("font-size-v2").map(String::as_str),
            Some("125")
        );
        assert_eq!(
            export.entries.get("pinned-engine-ids").map(String::as_str),
            Some("[\"e1\"]")
        );
        let settings = import_settings_from_profile(StorageProvider::WebView2, &app_dirs).unwrap();
        assert_eq!(settings.font_size_percent(), 100);
    }

    #[test]
    fn webview2_session_storage_map_keys_are_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let leveldb_dir = dir
            .path()
            .join("EBWebView/Default/Session Storage/leveldb");
        fs::create_dir_all(&leveldb_dir).unwrap();
        let key = b"map-3-training-tab-config:abc";
        let value = b"\x01{\"active\":true}";
        let log = wal_record(&wal_batch(1, &[(&key[..], &value[..])]));
        fs::write(leveldb_dir.join("000003.log"), log).unwrap();
        let mut app_dirs = dirs();
        app_dirs.app_local_data = dir.path().to_path_buf();
        let adapter = ProfileStorageAdapter::new(StorageProvider::WebView2, &app_dirs);
        let export = adapter.export().unwrap();
        assert!(export.entries.is_empty());
        assert_eq!(
            export
                .session_entries
                .get("training-tab-config:abc")
                .map(String::as_str),
            Some("{\"active\":true}")
        );
    }

    #[test]
    fn chromium_value_markers_decode_latin1_and_utf16le() {
        let mut latin1 = vec![0u8];
        latin1.extend_from_slice(b"caf\xe9");
        assert_eq!(decode_chromium_value(&latin1), "café");
        let mut utf16 = vec![1u8];
        utf16.extend_from_slice(&utf16le("café"));
        assert_eq!(decode_chromium_value(&utf16), "café");
        let mut utf16_ascii = vec![1u8];
        utf16_ascii.extend_from_slice(&utf16le("125"));
        assert_eq!(decode_chromium_value(&utf16_ascii), "125");
        assert_eq!(decode_chromium_value(b"\x02plain utf8"), "plain utf8");
    }

    #[test]
    fn leveldb_log_scan_extracts_utf16le_records() {
        let mut blob: Vec<u8> = Vec::new();
        blob.extend_from_slice(b"garbage-prefix");
        blob.extend_from_slice(b"_https://tauri.localhost");
        blob.push(0x00);
        blob.push(0x01);
        for u in "font-size-v2".encode_utf16() {
            blob.extend_from_slice(&u.to_le_bytes());
        }
        blob.push(0x00);
        blob.push(0x00);
        blob.extend_from_slice(&[0x01, 0x00, 0x00, 0x00]);
        for u in "\"125\"".encode_utf16() {
            blob.extend_from_slice(&u.to_le_bytes());
        }
        blob.push(0x00);
        blob.push(0x00);
        let export = parse_leveldb_localstorage_records(&blob);
        assert_eq!(
            export.entries.get("font-size-v2").map(String::as_str),
            Some("\"125\"")
        );
    }
}
