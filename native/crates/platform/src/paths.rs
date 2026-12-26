//! Directory resolution matching the current Tauri v2 app.
//!
//! The identifier comes from `src-tauri/tauri.conf.json` (`app.chess.desktop`).
//! Tauri v2 resolves `app_config_dir`, `app_data_dir`, `app_cache_dir` and
//! `app_log_dir` from `dirs` (XDG on Linux, Application Support on macOS,
//! Roaming/Local AppData on Windows). Tests exercise the pure resolver without
//! touching process environment.

use std::path::{Path, PathBuf};

use crate::error::PlatformError;

/// Bundle identifier from `src-tauri/tauri.conf.json`.
pub const APP_IDENTIFIER: &str = "app.chess.desktop";

pub const DATABASES_SUBDIR: &str = "db";
pub const ENGINES_SUBDIR: &str = "engines";
pub const PUZZLES_SUBDIR: &str = "puzzles";
pub const OPENINGS_SUBDIR: &str = "openings";
pub const TRAINING_RESOURCES_SUBDIR: &str = "training-resources";
pub const DOCUMENT_SUBDIR: &str = "Chess";

/// Persisted paths directly created by the current Rust backend.
pub const ANALYSIS_PROJECTS_FILE: &str = "analysis-projects.sqlite";
pub const WINDOW_STATE_FILE: &str = ".window-state.json";
pub const SETTINGS_FILE: &str = "settings.json";
pub const LOG_FILE: &str = "chess.log";
pub const ENGINES_FILE: &str = "engines.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformKind {
    Linux,
    MacOs,
    Windows,
}

/// Inputs for directory resolution. Production fills these from the process
/// environment; tests fill them directly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformEnv {
    pub os: PlatformKind,
    pub home: Option<PathBuf>,
    pub xdg_data_home: Option<PathBuf>,
    pub xdg_config_home: Option<PathBuf>,
    pub xdg_cache_home: Option<PathBuf>,
    pub xdg_documents_dir: Option<PathBuf>,
    pub appdata: Option<PathBuf>,
    pub localappdata: Option<PathBuf>,
    pub userprofile: Option<PathBuf>,
}

impl PlatformEnv {
    /// Reads the current process environment using the host OS conventions.
    pub fn from_process() -> Self {
        #[cfg(target_os = "windows")]
        let os = PlatformKind::Windows;
        #[cfg(target_os = "macos")]
        let os = PlatformKind::MacOs;
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let os = PlatformKind::Linux;

        let home = env_path("HOME").or_else(|| env_path("USERPROFILE"));
        let config_home = env_path("XDG_CONFIG_HOME");
        let documents = if os == PlatformKind::Linux {
            match home.as_deref() {
                Some(home) => xdg_documents_dir(home, config_home.as_deref()),
                None => None,
            }
        } else {
            None
        };
        Self {
            os,
            home,
            xdg_data_home: env_path("XDG_DATA_HOME"),
            xdg_config_home: config_home,
            xdg_cache_home: env_path("XDG_CACHE_HOME"),
            xdg_documents_dir: documents,
            appdata: env_path("APPDATA"),
            localappdata: env_path("LOCALAPPDATA"),
            userprofile: env_path("USERPROFILE"),
        }
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    let value = std::env::var_os(name)?;
    if value.is_empty() {
        None
    } else {
        Some(PathBuf::from(value))
    }
}

fn absolute_or_none(path: Option<PathBuf>) -> Option<PathBuf> {
    path.filter(|p| p.is_absolute())
}

/// Mirrors `dirs::document_dir()` on Linux: reads `XDG_DOCUMENTS_DIR` from
/// `$XDG_CONFIG_HOME/user-dirs.dirs`.
fn xdg_documents_dir(home: &Path, config_home: Option<&Path>) -> Option<PathBuf> {
    let config = config_home
        .filter(|p| p.is_absolute())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| home.join(".config"));
    let text = std::fs::read_to_string(config.join("user-dirs.dirs")).ok()?;
    for line in text.lines() {
        let line = line.trim();
        let Some(value) = line.strip_prefix("XDG_DOCUMENTS_DIR=") else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        let path = if let Some(rest) = value.strip_prefix("$HOME") {
            let rest = rest.strip_prefix('/').unwrap_or(rest);
            home.join(rest)
        } else {
            PathBuf::from(value)
        };
        if path.is_absolute() {
            return Some(path);
        }
    }
    None
}

/// Base directories matching Tauri v2's path resolver for the given identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppDirs {
    pub identifier: String,
    pub home: PathBuf,
    pub app_data: PathBuf,
    pub app_config: PathBuf,
    pub app_local_data: PathBuf,
    pub app_cache: PathBuf,
    pub app_log: PathBuf,
    /// OS documents directory (before appending `Chess`).
    pub documents: PathBuf,
}

impl AppDirs {
    pub fn resolve(identifier: &str) -> Result<Self, PlatformError> {
        Self::resolve_with(identifier, &PlatformEnv::from_process())
    }

    pub fn resolve_with(identifier: &str, env: &PlatformEnv) -> Result<Self, PlatformError> {
        match env.os {
            PlatformKind::Linux => {
                let home = require(env.home.clone(), "home directory")?;
                let data_home = absolute_or_none(env.xdg_data_home.clone())
                    .unwrap_or_else(|| home.join(".local/share"));
                let config_home = absolute_or_none(env.xdg_config_home.clone())
                    .unwrap_or_else(|| home.join(".config"));
                let cache_home = absolute_or_none(env.xdg_cache_home.clone())
                    .unwrap_or_else(|| home.join(".cache"));
                let documents = absolute_or_none(env.xdg_documents_dir.clone())
                    .unwrap_or_else(|| home.join("Documents"));
                let app_local_data = data_home.join(identifier);
                Ok(Self {
                    identifier: identifier.to_owned(),
                    app_data: data_home.join(identifier),
                    app_config: config_home.join(identifier),
                    app_log: app_local_data.join("logs"),
                    app_local_data,
                    app_cache: cache_home.join(identifier),
                    documents,
                    home,
                })
            }
            PlatformKind::MacOs => {
                let home = require(env.home.clone(), "home directory")?;
                let support = home.join("Library/Application Support").join(identifier);
                Ok(Self {
                    identifier: identifier.to_owned(),
                    app_data: support.clone(),
                    app_config: support.clone(),
                    app_local_data: support,
                    app_cache: home.join("Library/Caches").join(identifier),
                    app_log: home.join("Library/Logs").join(identifier),
                    documents: home.join("Documents"),
                    home,
                })
            }
            PlatformKind::Windows => {
                let profile = env
                    .userprofile
                    .clone()
                    .or_else(|| env.home.clone())
                    .ok_or(PlatformError::PathResolution {
                        what: "user profile directory",
                        reason: "USERPROFILE/HOME is not set",
                    })?;
                let roaming = env
                    .appdata
                    .clone()
                    .unwrap_or_else(|| profile.join("AppData/Roaming"));
                let local = env
                    .localappdata
                    .clone()
                    .unwrap_or_else(|| profile.join("AppData/Local"));
                let local_app = local.join(identifier);
                Ok(Self {
                    identifier: identifier.to_owned(),
                    app_data: roaming.join(identifier),
                    app_config: roaming.join(identifier),
                    app_local_data: local_app.clone(),
                    app_cache: local.join(identifier),
                    app_log: local_app.join("logs"),
                    documents: profile.join("Documents"),
                    home: profile,
                })
            }
        }
    }

    pub fn databases_dir(&self) -> PathBuf {
        self.app_data.join(DATABASES_SUBDIR)
    }

    pub fn engines_dir(&self) -> PathBuf {
        self.app_data.join(ENGINES_SUBDIR)
    }

    pub fn puzzles_dir(&self) -> PathBuf {
        self.app_data.join(PUZZLES_SUBDIR)
    }

    pub fn openings_dir(&self) -> PathBuf {
        self.app_data.join(OPENINGS_SUBDIR)
    }

    /// `getTrainingResourcesDir` in v0.3.3 `src/utils/trainingResources.ts`.
    pub fn training_resources_dir(&self) -> PathBuf {
        self.app_data.join(TRAINING_RESOURCES_SUBDIR)
    }

    pub fn default_document_dir(&self) -> PathBuf {
        self.documents.join(DOCUMENT_SUBDIR)
    }

    pub fn analysis_projects_file(&self) -> PathBuf {
        self.app_data.join(ANALYSIS_PROJECTS_FILE)
    }

    pub fn window_state_file(&self) -> PathBuf {
        self.app_config.join(WINDOW_STATE_FILE)
    }

    pub fn settings_file(&self) -> PathBuf {
        self.app_config.join(SETTINGS_FILE)
    }

    pub fn log_file(&self) -> PathBuf {
        self.app_log.join(LOG_FILE)
    }

    pub fn engines_file(&self) -> PathBuf {
        self.engines_dir().join(ENGINES_FILE)
    }
}

/// Custom directory values stored under the current localStorage keys.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PathOverrides {
    pub document_dir: Option<PathBuf>,
    pub databases_dir: Option<PathBuf>,
    pub engines_dir: Option<PathBuf>,
    pub puzzles_dir: Option<PathBuf>,
}

impl PathOverrides {
    /// Empty values are treated as "use the default", matching `directories.ts`.
    pub fn from_custom_dirs(
        document_dir: Option<&str>,
        databases_dir: Option<&str>,
        engines_dir: Option<&str>,
        puzzles_dir: Option<&str>,
    ) -> Self {
        let clean = |value: Option<&str>| {
            value
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        Self {
            document_dir: clean(document_dir),
            databases_dir: clean(databases_dir),
            engines_dir: clean(engines_dir),
            puzzles_dir: clean(puzzles_dir),
        }
    }
}

/// Effective app paths, honoring the custom directory settings exactly like
/// `src/utils/directories.ts`. Openings always stay under app data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    pub dirs: AppDirs,
    pub document_dir: PathBuf,
    pub databases_dir: PathBuf,
    pub engines_dir: PathBuf,
    pub puzzles_dir: PathBuf,
    pub openings_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve(identifier: &str) -> Result<Self, PlatformError> {
        Ok(Self::from_dirs(
            AppDirs::resolve(identifier)?,
            PathOverrides::default(),
        ))
    }

    pub fn resolve_with(
        identifier: &str,
        env: &PlatformEnv,
        overrides: PathOverrides,
    ) -> Result<Self, PlatformError> {
        Ok(Self::from_dirs(
            AppDirs::resolve_with(identifier, env)?,
            overrides,
        ))
    }

    pub fn from_dirs(dirs: AppDirs, overrides: PathOverrides) -> Self {
        let document_dir = overrides
            .document_dir
            .unwrap_or_else(|| dirs.default_document_dir());
        let databases_dir = overrides
            .databases_dir
            .unwrap_or_else(|| dirs.databases_dir());
        let engines_dir = overrides
            .engines_dir
            .unwrap_or_else(|| dirs.engines_dir());
        let puzzles_dir = overrides
            .puzzles_dir
            .unwrap_or_else(|| dirs.puzzles_dir());
        let openings_dir = dirs.openings_dir();
        Self {
            dirs,
            document_dir,
            databases_dir,
            engines_dir,
            puzzles_dir,
            openings_dir,
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.dirs.settings_file()
    }

    pub fn engines_file(&self) -> PathBuf {
        self.engines_dir.join(ENGINES_FILE)
    }

    pub fn analysis_projects_file(&self) -> PathBuf {
        self.dirs.analysis_projects_file()
    }

    pub fn window_state_file(&self) -> PathBuf {
        self.dirs.window_state_file()
    }

    pub fn log_file(&self) -> PathBuf {
        self.dirs.log_file()
    }

    pub fn instance_lock_file(&self) -> PathBuf {
        self.dirs.app_data.join(crate::lock::INSTANCE_LOCK_FILE)
    }

    pub fn instance_endpoint_file(&self) -> PathBuf {
        self.dirs
            .app_data
            .join(crate::instance::INSTANCE_ENDPOINT_FILE)
    }

    /// Creates the standard app-owned directories (does not create custom dirs
    /// unless they are the resolved targets).
    pub fn ensure_standard_dirs(&self) -> Result<(), PlatformError> {
        for dir in [
            &self.dirs.app_data,
            &self.dirs.app_config,
            &self.dirs.app_local_data,
            &self.dirs.app_cache,
            &self.dirs.app_log,
            &self.databases_dir,
            &self.engines_dir,
            &self.puzzles_dir,
            &self.openings_dir,
            &self.document_dir,
        ] {
            ensure_dir(dir)?;
        }
        Ok(())
    }
}

/// Creates a directory if missing, reporting the path on failure.
pub fn ensure_dir(path: &Path) -> Result<(), PlatformError> {
    std::fs::create_dir_all(path).map_err(|e| PlatformError::io(path, e))
}

fn require(value: Option<PathBuf>, what: &'static str) -> Result<PathBuf, PlatformError> {
    value.ok_or(PlatformError::PathResolution {
        what,
        reason: "environment variable is not set",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linux_env() -> PlatformEnv {
        PlatformEnv {
            os: PlatformKind::Linux,
            home: Some(PathBuf::from("/home/alice")),
            xdg_data_home: None,
            xdg_config_home: None,
            xdg_cache_home: None,
            xdg_documents_dir: Some(PathBuf::from("/home/alice/Documents")),
            appdata: None,
            localappdata: None,
            userprofile: None,
        }
    }

    #[test]
    fn linux_defaults_match_tauri_v2_directories() {
        let dirs = AppDirs::resolve_with(APP_IDENTIFIER, &linux_env()).unwrap();
        let home = PathBuf::from("/home/alice");
        assert_eq!(dirs.app_data, home.join(".local/share/app.chess.desktop"));
        assert_eq!(dirs.app_local_data, dirs.app_data);
        assert_eq!(dirs.app_config, home.join(".config/app.chess.desktop"));
        assert_eq!(dirs.app_cache, home.join(".cache/app.chess.desktop"));
        assert_eq!(dirs.app_log, dirs.app_data.join("logs"));
        assert_eq!(dirs.databases_dir(), dirs.app_data.join("db"));
        assert_eq!(dirs.engines_dir(), dirs.app_data.join("engines"));
        assert_eq!(dirs.puzzles_dir(), dirs.app_data.join("puzzles"));
        assert_eq!(dirs.openings_dir(), dirs.app_data.join("openings"));
        assert_eq!(
            dirs.training_resources_dir(),
            dirs.app_data.join("training-resources")
        );
        assert_eq!(dirs.default_document_dir(), home.join("Documents/Chess"));
        assert_eq!(
            dirs.analysis_projects_file(),
            dirs.app_data.join("analysis-projects.sqlite")
        );
        assert_eq!(
            dirs.window_state_file(),
            dirs.app_config.join(".window-state.json")
        );
    }

    #[test]
    fn xdg_overrides_are_used_only_when_absolute() {
        let mut env = linux_env();
        env.xdg_data_home = Some(PathBuf::from("/data"));
        env.xdg_config_home = Some(PathBuf::from("relative-ignored"));
        env.xdg_cache_home = Some(PathBuf::from("/cache"));
        let dirs = AppDirs::resolve_with(APP_IDENTIFIER, &env).unwrap();
        assert_eq!(dirs.app_data, PathBuf::from("/data/app.chess.desktop"));
        assert_eq!(
            dirs.app_config,
            PathBuf::from("/home/alice/.config/app.chess.desktop")
        );
        assert_eq!(dirs.app_cache, PathBuf::from("/cache/app.chess.desktop"));
    }

    #[test]
    fn macos_and_windows_layouts_match_tauri_and_dirs() {
        let mac_env = PlatformEnv {
            os: PlatformKind::MacOs,
            home: Some(PathBuf::from("/Users/alice")),
            xdg_data_home: None,
            xdg_config_home: None,
            xdg_cache_home: None,
            xdg_documents_dir: None,
            appdata: None,
            localappdata: None,
            userprofile: None,
        };
        let mac = AppDirs::resolve_with(APP_IDENTIFIER, &mac_env).unwrap();
        assert_eq!(
            mac.app_data,
            PathBuf::from("/Users/alice/Library/Application Support/app.chess.desktop")
        );
        assert_eq!(mac.app_config, mac.app_data);
        assert_eq!(
            mac.app_cache,
            PathBuf::from("/Users/alice/Library/Caches/app.chess.desktop")
        );
        assert_eq!(
            mac.app_log,
            PathBuf::from("/Users/alice/Library/Logs/app.chess.desktop")
        );
        assert_eq!(
            mac.default_document_dir(),
            PathBuf::from("/Users/alice/Documents/Chess")
        );

        let win_env = PlatformEnv {
            os: PlatformKind::Windows,
            home: None,
            xdg_data_home: None,
            xdg_config_home: None,
            xdg_cache_home: None,
            xdg_documents_dir: None,
            appdata: Some(PathBuf::from("C:/Users/Alice/AppData/Roaming")),
            localappdata: Some(PathBuf::from("C:/Users/Alice/AppData/Local")),
            userprofile: Some(PathBuf::from("C:/Users/Alice")),
        };
        let win = AppDirs::resolve_with(APP_IDENTIFIER, &win_env).unwrap();
        assert_eq!(
            win.app_data,
            PathBuf::from("C:/Users/Alice/AppData/Roaming").join(APP_IDENTIFIER)
        );
        assert_eq!(win.app_config, win.app_data);
        assert_eq!(
            win.app_local_data,
            PathBuf::from("C:/Users/Alice/AppData/Local").join(APP_IDENTIFIER)
        );
        assert_eq!(win.app_cache, win.app_local_data);
        assert_eq!(win.app_log, win.app_local_data.join("logs"));
        assert_eq!(
            win.default_document_dir(),
            PathBuf::from("C:/Users/Alice/Documents/Chess")
        );
    }

    #[test]
    fn custom_directory_overrides_work_and_empty_values_use_defaults() {
        let env = linux_env();
        let overrides = PathOverrides::from_custom_dirs(
            Some("/custom/docs"),
            Some(""),
            Some("/custom/engines"),
            None,
        );
        let paths = AppPaths::resolve_with(APP_IDENTIFIER, &env, overrides).unwrap();
        assert_eq!(paths.document_dir, PathBuf::from("/custom/docs"));
        assert_eq!(
            paths.databases_dir,
            PathBuf::from("/home/alice/.local/share/app.chess.desktop/db")
        );
        assert_eq!(paths.engines_dir, PathBuf::from("/custom/engines"));
        assert_eq!(
            paths.puzzles_dir,
            PathBuf::from("/home/alice/.local/share/app.chess.desktop/puzzles")
        );
        assert_eq!(
            paths.openings_dir,
            PathBuf::from("/home/alice/.local/share/app.chess.desktop/openings")
        );
        assert_eq!(
            paths.engines_file(),
            PathBuf::from("/custom/engines/engines.json")
        );
    }

    #[test]
    fn xdg_user_dirs_documents_dir_is_parsed() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let config = home.join(".config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("user-dirs.dirs"),
            "# comment\nXDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\nXDG_DOCUMENTS_DIR=\"$HOME/Docs/Chess Notes\"\n",
        )
        .unwrap();
        let parsed = xdg_documents_dir(home, None).unwrap();
        assert_eq!(parsed, home.join("Docs/Chess Notes"));
    }

    #[test]
    fn missing_home_is_a_structured_error() {
        let env = PlatformEnv {
            os: PlatformKind::Linux,
            home: None,
            xdg_data_home: None,
            xdg_config_home: None,
            xdg_cache_home: None,
            xdg_documents_dir: None,
            appdata: None,
            localappdata: None,
            userprofile: None,
        };
        let err = AppDirs::resolve_with(APP_IDENTIFIER, &env).unwrap_err();
        assert!(matches!(err, PlatformError::PathResolution { .. }));
    }
}
