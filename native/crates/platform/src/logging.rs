//! File logging matching v0.3.3 `tauri-plugin-log` 2.10.1 defaults.
//!
//! `src-tauri/src/main.rs` configures `TargetKind::LogDir { file_name:
//! Some("chess.log") }` at `LevelFilter::Info` with the plugin defaults:
//! - max file size 40,000 bytes,
//! - `RotationStrategy::KeepOne` (the active log is removed and recreated),
//! - `FileOpenStrategy::Append` (append across sessions),
//! - UTC timestamps and line format `[YYYY-MM-DD][HH:MM:SS][target][LEVEL] message`,
//! - log directory from `app_log_dir()` (`<app local data>/logs` on Linux/Windows,
//!   `~/Library/Logs/<id>` on macOS, matching [`crate::paths::AppDirs::log_file`]).
//!
//! The rotating writer is bounded and writes directly (no unbounded buffer).
//! Callers must not log token-bearing settings (`sessions`) or other secrets.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use crate::error::PlatformError;
use crate::paths::AppDirs;

pub const DEFAULT_MAX_FILE_SIZE: u64 = 40_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RotationStrategy {
    /// Keep every rotated log, named `<file>_<utc-timestamp>.log`.
    KeepAll,
    /// Keep only the active log; rotating deletes the previous active file.
    KeepOne,
    /// Keep the newest `n` dated archives plus the active file.
    KeepSome(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileOpenStrategy {
    Append,
    RotateOnOpen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogConfig {
    pub max_file_size: u64,
    pub rotation_strategy: RotationStrategy,
    pub file_open_strategy: FileOpenStrategy,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            max_file_size: DEFAULT_MAX_FILE_SIZE,
            rotation_strategy: RotationStrategy::KeepOne,
            file_open_strategy: FileOpenStrategy::Append,
        }
    }
}

/// Pure UTC timestamp date/time parts for `unix_secs`.
/// Returns `(year, month, day, hour, minute, second)`.
pub fn utc_parts(unix_secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (unix_secs / 86_400) as i64;
    let secs_of_day = (unix_secs % 86_400) as u32;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    (
        year,
        month as u32,
        day as u32,
        secs_of_day / 3600,
        (secs_of_day % 3600) / 60,
        secs_of_day % 60,
    )
}

pub fn format_utc_timestamp(unix_secs: u64) -> String {
    let (year, month, day, hour, minute, second) = utc_parts(unix_secs);
    format!("{year:04}-{month:02}-{day:02}_{hour:02}-{minute:02}-{second:02}")
}

/// Plugin default formatter: `[YYYY-MM-DD][HH:MM:SS][target][LEVEL] message`.
pub fn format_log_line(
    unix_secs: u64,
    level: LogLevel,
    target: &str,
    message: &str,
) -> String {
    let (year, month, day, hour, minute, second) = utc_parts(unix_secs);
    format!(
        "[{year:04}-{month:02}-{day:02}][{hour:02}:{minute:02}:{second:02}][{target}][{}] {message}",
        level.as_str()
    )
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// Bounded rotating log file writer matching the Tauri log plugin.
pub struct RotatingLogFile {
    dir: PathBuf,
    file_name: String,
    path: PathBuf,
    max_size: u64,
    rotation_strategy: RotationStrategy,
    file_open_strategy: FileOpenStrategy,
    current_size: u64,
    inner: Option<File>,
}

impl RotatingLogFile {
    pub fn new(
        dir: impl AsRef<Path>,
        file_name: impl Into<String>,
        config: LogConfig,
    ) -> Result<Self, PlatformError> {
        let dir = dir.as_ref().to_path_buf();
        fs::create_dir_all(&dir).map_err(|e| PlatformError::io(&dir, e))?;
        let file_name = file_name.into();
        let path = dir.join(&file_name).with_extension("log");
        let mut rotator = Self {
            dir,
            file_name,
            path,
            max_size: config.max_file_size,
            rotation_strategy: config.rotation_strategy,
            file_open_strategy: config.file_open_strategy,
            current_size: 0,
            inner: None,
        };
        rotator.open_file()?;
        if rotator.current_size >= rotator.max_size
            || (rotator.current_size > 0
                && rotator.file_open_strategy == FileOpenStrategy::RotateOnOpen)
        {
            rotator.rotate(now_unix_secs())?;
        }
        if let RotationStrategy::KeepSome(keep_count) = rotator.rotation_strategy {
            rotator.remove_old_files(keep_count)?;
        }
        Ok(rotator)
    }

    /// Opens the v0.3.3 app log (`<app log dir>/chess.log`).
    pub fn open_app_log(dirs: &AppDirs) -> Result<Self, PlatformError> {
        Self::new(dirs.app_log.clone(), "chess.log", LogConfig::default())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn current_size(&self) -> u64 {
        self.current_size
    }

    fn open_file(&mut self) -> Result<(), PlatformError> {
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        options.mode(0o600);
        let file = options
            .open(&self.path)
            .map_err(|e| PlatformError::io(&self.path, e))?;
        self.current_size = file
            .metadata()
            .map_err(|e| PlatformError::io(&self.path, e))?
            .len();
        self.inner = Some(file);
        Ok(())
    }

    fn rotate(&mut self, timestamp: u64) -> Result<(), PlatformError> {
        if let Some(mut file) = self.inner.take() {
            let _ = file.flush();
        }
        if self.path.exists() {
            match self.rotation_strategy {
                RotationStrategy::KeepAll => self.rename_file_to_dated(timestamp)?,
                RotationStrategy::KeepSome(keep_count) => {
                    self.remove_old_files(keep_count.saturating_sub(1))?;
                    self.rename_file_to_dated(timestamp)?;
                }
                RotationStrategy::KeepOne => {
                    fs::remove_file(&self.path).map_err(|e| PlatformError::io(&self.path, e))?;
                }
            }
        }
        self.open_file()
    }

    fn remove_old_files(&self, keep_count: usize) -> Result<(), PlatformError> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) => return Err(PlatformError::io(&self.dir, e)),
        };
        let mut files: Vec<(PathBuf, String)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path == self.path {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(rest) = name.strip_prefix(self.file_name.as_str()) else {
                continue;
            };
            let Some(date) = rest
                .strip_prefix('_')
                .and_then(|rest| rest.strip_suffix(".log"))
            else {
                continue;
            };
            let date = date.to_owned();
            files.push((path, date));
        }
        files.sort_by(|a, b| a.1.cmp(&b.1));
        if files.len() > keep_count {
            for (path, _) in files.iter().take(files.len() - keep_count) {
                fs::remove_file(path).map_err(|e| PlatformError::io(path, e))?;
            }
        }
        Ok(())
    }

    fn rename_file_to_dated(&self, timestamp: u64) -> Result<(), PlatformError> {
        let to = self.dir.join(format!(
            "{}_{}.log",
            self.file_name,
            format_utc_timestamp(timestamp)
        ));
        if to.is_file() {
            let mut backup = to.clone();
            let backup_name = format!(
                "{}.bak",
                to.file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("chess.log")
            );
            backup.set_file_name(backup_name);
            fs::rename(&to, &backup).map_err(|e| PlatformError::io(&to, e))?;
        }
        fs::rename(&self.path, &to).map_err(|e| PlatformError::io(&self.path, e))
    }

    /// Writes one formatted log line, rotating first when the configured size
    /// would be exceeded (unless the active file is empty, matching the plugin).
    pub fn write_line(
        &mut self,
        level: LogLevel,
        target: &str,
        message: &str,
        timestamp: u64,
    ) -> Result<(), PlatformError> {
        let line = format!("{}\n", format_log_line(timestamp, level, target, message));
        let bytes = line.as_bytes();
        if self.inner.is_none() {
            self.open_file()?;
        }
        if self.current_size != 0 && self.current_size.saturating_add(bytes.len() as u64) > self.max_size
        {
            self.rotate(timestamp)?;
        }
        if let Some(file) = self.inner.as_mut() {
            file.write_all(bytes)
                .map_err(|e| PlatformError::io(&self.path, e))?;
            file.flush().map_err(|e| PlatformError::io(&self.path, e))?;
            self.current_size += bytes.len() as u64;
        }
        Ok(())
    }
}

/// Opens the configured app log file and writes a header line.
pub fn init_app_log(dirs: &AppDirs) -> Result<RotatingLogFile, PlatformError> {
    let mut log = RotatingLogFile::open_app_log(dirs)?;
    log.write_line(
        LogLevel::Info,
        "chess",
        "Log initialized",
        now_unix_secs(),
    )?;
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_formatting_matches_tauri_plugin_format_description() {
        assert_eq!(format_utc_timestamp(0), "1970-01-01_00-00-00");
        assert_eq!(format_utc_timestamp(1_700_000_000), "2023-11-14_22-13-20");
        let line = format_log_line(0, LogLevel::Info, "webview", "hello");
        assert_eq!(line, "[1970-01-01][00:00:00][webview][INFO] hello");
    }

    #[test]
    fn appends_by_default_and_formats_lines() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RotatingLogFile::new(dir.path(), "chess.log", LogConfig::default()).unwrap();
        log.write_line(LogLevel::Info, "app", "first", 0).unwrap();
        drop(log);
        let path = dir.path().join("chess.log");
        let mut second = RotatingLogFile::new(dir.path(), "chess.log", LogConfig::default()).unwrap();
        second.write_line(LogLevel::Warn, "app", "second", 0).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("[INFO] first"));
        assert!(text.contains("[WARN] second"));
        assert!(text.starts_with("[1970-01-01][00:00:00][app][INFO] first\n"));
    }

    #[test]
    fn keep_one_rotation_deletes_previous_active_file() {
        let dir = tempfile::tempdir().unwrap();
        let config = LogConfig {
            max_file_size: 40,
            rotation_strategy: RotationStrategy::KeepOne,
            file_open_strategy: FileOpenStrategy::Append,
        };
        let mut log = RotatingLogFile::new(dir.path(), "chess.log", config).unwrap();
        log.write_line(LogLevel::Info, "app", "aaaaaaaaaaaaaaaaaaaaaaaa", 1_000)
            .unwrap();
        log.write_line(LogLevel::Info, "app", "bbbbbbbbbbbbbbbbbbbbbbbb", 1_000)
            .unwrap();
        let text = fs::read_to_string(log.path()).unwrap();
        assert!(text.contains("bbbb"));
        assert!(!text.contains("aaaa"));
        let entries = fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(entries, 1);
    }

    #[test]
    fn keep_all_and_rotate_on_open_create_dated_archives() {
        let dir = tempfile::tempdir().unwrap();
        let config = LogConfig {
            max_file_size: 40_000,
            rotation_strategy: RotationStrategy::KeepAll,
            file_open_strategy: FileOpenStrategy::RotateOnOpen,
        };
        let mut log = RotatingLogFile::new(dir.path(), "chess.log", config).unwrap();
        log.write_line(LogLevel::Error, "app", "one", 1_700_000_000)
            .unwrap();
        // Force rotation at a deterministic timestamp (test helper path).
        log.rotate(1_700_000_000).unwrap();
        assert!(dir
            .path()
            .join("chess.log_2023-11-14_22-13-20.log")
            .is_file());
        log.write_line(LogLevel::Info, "app", "two", 1_700_000_001)
            .unwrap();
        drop(log);
        // Reopening with RotateOnOpen archives the previous active file.
        let _reopened = RotatingLogFile::new(dir.path(), "chess.log", config).unwrap();
        assert!(dir.path().join("chess.log").is_file());
    }

    #[test]
    fn keep_some_prunes_oldest_dated_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("chess.log_2020-01-01_00-00-00.log"), b"old").unwrap();
        fs::write(dir.path().join("chess.log_2021-01-01_00-00-00.log"), b"mid").unwrap();
        fs::write(dir.path().join("chess.log_2022-01-01_00-00-00.log"), b"new").unwrap();
        let config = LogConfig {
            max_file_size: 40_000,
            rotation_strategy: RotationStrategy::KeepSome(2),
            file_open_strategy: FileOpenStrategy::Append,
        };
        let mut log = RotatingLogFile::new(dir.path(), "chess.log", config).unwrap();
        log.write_line(LogLevel::Info, "app", "x", 1_700_000_000)
            .unwrap();
        assert!(!dir.path().join("chess.log_2020-01-01_00-00-00.log").exists());
        assert!(dir.path().join("chess.log_2021-01-01_00-00-00.log").exists());
        assert!(dir.path().join("chess.log_2022-01-01_00-00-00.log").exists());
    }

    #[test]
    fn open_app_log_uses_paths_log_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut dirs = crate::paths::AppDirs::resolve_with(
            crate::paths::APP_IDENTIFIER,
            &crate::paths::PlatformEnv {
                os: crate::paths::PlatformKind::Linux,
                home: Some(dir.path().to_path_buf()),
                xdg_data_home: Some(dir.path().join("data")),
                xdg_config_home: None,
                xdg_cache_home: None,
                xdg_documents_dir: None,
                appdata: None,
                localappdata: None,
                userprofile: None,
            },
        )
        .unwrap();
        dirs.app_log = dir.path().join("logs");
        let log = RotatingLogFile::open_app_log(&dirs).unwrap();
        assert_eq!(log.path(), dirs.log_file());
        assert!(log.path().is_file());
    }
}
