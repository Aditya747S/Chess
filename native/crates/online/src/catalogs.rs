//! Public database/puzzle-database download catalogs ported from v0.3.3
//! `src/utils/db.ts`, `AddDatabase.tsx`, `AddPuzzle.tsx`, `puzzles.ts`.
//! Download itself goes through `download::download_file`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{OnlineError, Service};
use crate::http::{HttpRequest, HttpTransport};

pub const DEFAULT_DATABASES_URL: &str = "https://www.encroissant.org/databases";
pub const DEFAULT_PUZZLE_DATABASES_URL: &str = "https://www.encroissant.org/puzzle_databases";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RemoteDatabase {
    #[serde(default, alias = "needsConversion")]
    pub needs_conversion: bool,
    #[serde(default, alias = "needsSchemaConversion")]
    pub needs_schema_conversion: bool,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, alias = "playerCount")]
    pub player_count: i64,
    #[serde(default, alias = "eventCount")]
    pub event_count: i64,
    #[serde(default, alias = "gameCount")]
    pub game_count: i64,
    #[serde(default, alias = "storageSize")]
    pub storage_size: u64,
    #[serde(default)]
    pub filename: String,
    #[serde(default, rename = "downloadLink", alias = "download_link")]
    pub download_link: Option<String>,
    #[serde(default)]
    pub filter: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PuzzleDatabaseInfo {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, alias = "puzzle_count")]
    pub puzzle_count: i64,
    #[serde(default, alias = "storage_size")]
    pub storage_size: u64,
    #[serde(default)]
    pub path: String,
    #[serde(default, rename = "downloadLink", alias = "download_link")]
    pub download_link: Option<String>,
}

/// Local installed database identity used by the Add Database card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstalledDatabaseInfo {
    pub title: String,
    pub filename: String,
    pub usable: bool,
}

pub fn default_database_url() -> &'static str {
    DEFAULT_DATABASES_URL
}

pub fn puzzle_database_url() -> &'static str {
    DEFAULT_PUZZLE_DATABASES_URL
}

pub async fn fetch_default_databases(
    transport: &dyn HttpTransport,
) -> Result<Vec<RemoteDatabase>, OnlineError> {
    let request = HttpRequest::get(Service::Encroissant, DEFAULT_DATABASES_URL);
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::DatabaseCatalog {
            message: format!("status {} for {}", response.status, response.url),
        });
    }
    response.json::<Vec<RemoteDatabase>>().map_err(|error| {
        OnlineError::DatabaseCatalog {
            message: error.to_string(),
        }
    })
}

pub async fn fetch_default_puzzle_databases(
    transport: &dyn HttpTransport,
) -> Result<Vec<PuzzleDatabaseInfo>, OnlineError> {
    let request = HttpRequest::get(Service::Encroissant, DEFAULT_PUZZLE_DATABASES_URL);
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::PuzzleCatalog {
            message: format!("status {} for {}", response.status, response.url),
        });
    }
    response
        .json::<Vec<PuzzleDatabaseInfo>>()
        .map_err(|error| OnlineError::PuzzleCatalog {
            message: error.to_string(),
        })
}

pub fn database_download_path(databases_dir: &Path, title: &str) -> PathBuf {
    databases_dir.join(format!("{title}.duckdb"))
}

pub fn puzzle_download_path(puzzles_dir: &Path, title: &str) -> PathBuf {
    puzzles_dir.join(format!("{title}.duckdb"))
}

pub fn lichess_pgn_path(databases_dir: &Path, player: &str) -> PathBuf {
    databases_dir.join(format!("{player}_lichess.pgn"))
}

pub fn chesscom_pgn_path(databases_dir: &Path, player: &str) -> PathBuf {
    databases_dir.join(format!("{player}_chesscom.pgn"))
}

/// `isDefaultDatabaseInstalled`: success rows matching title or `${title}.duckdb`.
pub fn is_default_database_installed(databases: &[InstalledDatabaseInfo], title: &str) -> bool {
    databases.iter().any(|database| {
        database.usable
            && (database.title == title || database.filename == format!("{title}.duckdb"))
    })
}

fn normalized_database_title(title: &str) -> String {
    let lower = title.to_lowercase();
    for suffix in [".duckdb", ".db3"] {
        if let Some(stripped) = lower.strip_suffix(suffix) {
            return stripped.to_owned();
        }
    }
    lower
}

/// `isPuzzleDatabaseInstalled` (puzzles.ts): extension-insensitive title match.
pub fn is_puzzle_database_installed(databases: &[PuzzleDatabaseInfo], title: &str) -> bool {
    let wanted = normalized_database_title(title);
    databases
        .iter()
        .any(|database| normalized_database_title(&database.title) == wanted)
}

pub fn is_default_database_downloadable(database: &RemoteDatabase) -> bool {
    database
        .download_link
        .as_deref()
        .is_some_and(|link| !link.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_database_catalog_fields() {
        let db: RemoteDatabase = serde_json::from_str(
            r#"{"title":"Lichess Elite","description":"d","player_count":10,"event_count":2,"game_count":100,"storage_size":12345,"filename":"elite.duckdb","downloadLink":"https://x/db.duckdb"}"#,
        )
        .unwrap();
        assert_eq!(db.title, "Lichess Elite");
        assert_eq!(db.game_count, 100);
        assert_eq!(db.download_link.as_deref(), Some("https://x/db.duckdb"));
        assert!(is_default_database_downloadable(&db));
    }

    #[test]
    fn detects_installed_databases_by_title_or_filename() {
        let installed = vec![InstalledDatabaseInfo {
            title: "Elite".into(),
            filename: "elite.duckdb".into(),
            usable: true,
        }];
        assert!(is_default_database_installed(&installed, "Elite"));
        assert!(is_default_database_installed(&installed, "elite"));
        let error_row = vec![InstalledDatabaseInfo {
            title: "Elite".into(),
            filename: "elite.duckdb".into(),
            usable: false,
        }];
        assert!(!is_default_database_installed(&error_row, "Elite"));
    }

    #[test]
    fn puzzle_database_install_match_ignores_extensions() {
        let puzzles = vec![PuzzleDatabaseInfo {
            title: "Lichess Puzzles 2026.duckdb".into(),
            ..Default::default()
        }];
        assert!(is_puzzle_database_installed(&puzzles, "Lichess Puzzles 2026"));
        assert!(is_puzzle_database_installed(
            &puzzles,
            "Lichess Puzzles 2026.duckdb"
        ));
        let db3 = vec![PuzzleDatabaseInfo {
            title: "Lichess Puzzles 2026.db3".into(),
            ..Default::default()
        }];
        assert!(is_puzzle_database_installed(&db3, "Lichess Puzzles 2026"));
        let other = vec![PuzzleDatabaseInfo {
            title: "Other Puzzles.duckdb".into(),
            ..Default::default()
        }];
        assert!(!is_puzzle_database_installed(&other, "Lichess Puzzles 2026"));
    }

    #[test]
    fn download_paths_match_account_card_conversion_names() {
        let dir = Path::new("/data/db");
        assert_eq!(
            lichess_pgn_path(dir, "Magnus"),
            PathBuf::from("/data/db/Magnus_lichess.pgn")
        );
        assert_eq!(
            chesscom_pgn_path(dir, "Magnus"),
            PathBuf::from("/data/db/Magnus_chesscom.pgn")
        );
        assert_eq!(
            database_download_path(dir, "Elite"),
            PathBuf::from("/data/db/Elite.duckdb")
        );
    }
}
