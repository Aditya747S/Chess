//! Typed errors for online services. Every variant exposes a translation key
//! and structured parameters so the UI can localize messages without any
//! hardcoded user-facing strings.

use std::path::PathBuf;

use crate::keys::keys;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Service {
    Lichess,
    LichessExplorer,
    LichessTablebase,
    ChessCom,
    ChessComCallback,
    Encroissant,
    LucasChess,
    GitHub,
    LocalAsset,
    Other,
}

impl Service {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Lichess => "lichess",
            Self::LichessExplorer => "lichess-explorer",
            Self::LichessTablebase => "lichess-tablebase",
            Self::ChessCom => "chesscom",
            Self::ChessComCallback => "chesscom-callback",
            Self::Encroissant => "encroissant",
            Self::LucasChess => "lucaschess",
            Self::GitHub => "github",
            Self::LocalAsset => "asset",
            Self::Other => "other",
        }
    }
}

/// A key plus interpolation parameters. Keys with `{{name}}` placeholders in
/// the v0.3.3 locale files receive the same parameter names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub key: &'static str,
    pub params: Vec<(&'static str, String)>,
}

impl Message {
    pub fn new(key: &'static str) -> Self {
        Self {
            key,
            params: Vec::new(),
        }
    }

    pub fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.params.push((name, value.into()));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LichessExplorerKind {
    All,
    Masters,
    Player,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OnlineError {
    #[error("http {status} for {url}")]
    HttpStatus {
        service: Service,
        status: u16,
        status_text: String,
        url: String,
    },
    #[error("network error for {url}: {message}")]
    Network {
        service: Service,
        url: String,
        message: String,
    },
    #[error("could not decode response from {url}: {message}")]
    Decode {
        service: Service,
        url: String,
        message: String,
    },
    #[error("invalid URL: {url}")]
    InvalidUrl { url: String },
    #[error("invalid response: {detail}")]
    InvalidResponse { detail: String },
    #[error("Lichess explorer fetch failed ({kind:?}): {status} {status_text}")]
    LichessExplorerUnavailable {
        kind: LichessExplorerKind,
        status: u16,
        status_text: String,
    },
    #[error("could not load Lichess game {game_id}: {status_text}")]
    LichessGameLoad {
        game_id: String,
        status_text: String,
    },
    #[error("Chess.com game fetch failed for {url}")]
    ChessComGameFetchFailed { url: String },
    #[error("Lichess account unavailable ({username:?}) at {url}")]
    LichessAccountUnavailable {
        username: Option<String>,
        status: Option<u16>,
        url: String,
    },
    #[error("Chess.com account unavailable ({player}) at {url}")]
    ChessComAccountUnavailable {
        player: String,
        status: Option<u16>,
        url: String,
    },
    #[error("invalid Chess.com account response for {player}: {detail}")]
    ChessComAccountInvalid {
        player: String,
        status: Option<u16>,
        url: String,
        detail: String,
    },
    #[error("Chess.com games unavailable for {player} in {archive}: {status:?} {url}")]
    ChessComGamesUnavailable {
        player: String,
        archive: String,
        status: Option<u16>,
        url: String,
    },
    #[error("Chess.com event URLs are not supported: {url}")]
    ChessComEventUrl { url: String },
    #[error("unsupported Chess.com URL format: {url}")]
    ChessComUnsupportedUrl { url: String },
    #[error("Chess.com game unavailable ({url}) at {response_url}: {status:?}")]
    ChessComGameUnavailable {
        url: String,
        response_url: String,
        status: Option<u16>,
    },
    #[error("invalid Chess.com game response for {url}: {detail}")]
    ChessComGameInvalid {
        url: String,
        status: Option<u16>,
        response_url: String,
        detail: String,
    },
    #[error("could not decode Chess.com game {url}: {detail}")]
    ChessComGameDecode { url: String, detail: String },
    #[error("unsupported import URL: {url}")]
    UnsupportedImportUrl { url: String },
    #[error("invalid Lichess game URL")]
    LichessInvalidGameUrl,
    #[error("player not found")]
    PlayerNotFound,
    #[error("tablebase unavailable for {fen}")]
    TablebaseUnavailable { fen: String },
    #[error("invalid download options")]
    InvalidDownloadOptions,
    #[error("invalid Polyglot book: {detail}")]
    InvalidPolyglotBook { detail: String },
    #[error("Polyglot books do not support drops")]
    PolyglotDropsUnsupported,
    #[error("unknown bundled book: {id}")]
    UnknownBundledBook { id: String },
    #[error("failed to load asset {url}: {status:?}")]
    AssetLoad { url: String, status: Option<u16> },
    #[error("download from {url} exceeded {limit} bytes")]
    DownloadTooLarge { url: String, limit: u64 },
    #[error("download cancelled: {url}")]
    DownloadCancelled { url: String },
    #[error("checksum mismatch for {url}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        url: String,
        expected: String,
        actual: String,
    },
    #[error("archive error: {message}")]
    Archive { message: String },
    #[error("I/O error at {path:?}: {message}")]
    Io {
        path: Option<PathBuf>,
        message: String,
    },
    #[error("OAuth token exchange failed: {message}")]
    OAuthTokenExchange { message: String },
    #[error("OAuth callback server failed: {message}")]
    OAuthServer { message: String },
    #[error("invalid OAuth callback query: {detail}")]
    OAuthCallback { detail: String },
    #[error("OAuth state mismatch")]
    OAuthStateMismatch,
    #[error("database catalog error: {message}")]
    DatabaseCatalog { message: String },
    #[error("puzzle database catalog error: {message}")]
    PuzzleCatalog { message: String },
    #[error("engine catalog error: {message}")]
    EngineCatalog { message: String },
    #[error("training resource error: {message}")]
    TrainingResource { message: String },
    #[error("engine not found: {id}")]
    EngineNotFound { id: String },
    #[error("update fetch failed: {message}")]
    UpdateFetch { message: String },
    #[error("invalid update metadata: {message}")]
    UpdateParse { message: String },
    #[error("no update artifact for platform {platform}")]
    UpdatePlatformUnsupported { platform: String },
    #[error("sqlite error: {message}")]
    Sqlite { message: String },
    #[error("training format error: {message}")]
    TrainingFormat { message: String },
}

impl OnlineError {
    pub fn key(&self) -> &'static str {
        match self {
            Self::HttpStatus { .. } | Self::Network { .. } | Self::Decode { .. } => keys::ERR_NETWORK,
            Self::InvalidUrl { .. } => keys::ERR_INVALID_URL,
            Self::InvalidResponse { .. } => keys::ERR_INVALID_RESPONSE,
            Self::LichessAccountUnavailable { .. } => keys::ERR_LICHESS_ACCOUNT_FETCH,
            Self::ChessComAccountUnavailable { .. } => keys::ERR_CHESSCOM_ACCOUNT_FETCH,
            Self::ChessComAccountInvalid { .. } => keys::ERR_CHESSCOM_ACCOUNT_INVALID,
            Self::ChessComGamesUnavailable { .. } => keys::ERR_CHESSCOM_GAMES_FETCH,
            Self::ChessComEventUrl { .. } => keys::ERR_CHESSCOM_EVENT_URL,
            Self::ChessComUnsupportedUrl { .. } => keys::ERR_CHESSCOM_URL_FORMAT,
            Self::ChessComGameFetchFailed { .. } => keys::ERR_CHESSCOM_GAME_FETCH,
            Self::LichessExplorerUnavailable { kind, .. } => match kind {
                LichessExplorerKind::All => keys::ERR_LICHESS_GAMES_FETCH,
                LichessExplorerKind::Masters => keys::ERR_LICHESS_MASTERS_FETCH,
                LichessExplorerKind::Player => keys::ERR_LICHESS_PLAYER_GAMES_FETCH,
            },
            Self::LichessGameLoad { .. } => keys::ERR_LICHESS_GAME_LOAD,
            Self::ChessComGameUnavailable { .. } => keys::ERR_CHESSCOM_GAME_FETCH,
            Self::ChessComGameInvalid { .. } => keys::ERR_CHESSCOM_GAME_INVALID,
            Self::ChessComGameDecode { .. } => keys::ERR_CHESSCOM_GAME_INVALID,
            Self::UnsupportedImportUrl { .. } => keys::ERR_IMPORT_URL_UNSUPPORTED,
            Self::LichessInvalidGameUrl => keys::ERR_LICHESS_GAME_URL_INVALID,
            Self::PlayerNotFound => keys::ERR_FIDE_PLAYER_NOT_FOUND,
            Self::TablebaseUnavailable { .. } => keys::ERR_TABLEBASE_LOAD,
            Self::InvalidDownloadOptions => keys::ERR_DOWNLOAD_OPTIONS_INVALID,
            Self::InvalidPolyglotBook { .. } => keys::ERR_POLYGLOT_INVALID,
            Self::PolyglotDropsUnsupported => keys::ERR_POLYGLOT_DROPS,
            Self::UnknownBundledBook { .. } => keys::ERR_POLYGLOT_UNKNOWN_BOOK,
            Self::AssetLoad { .. } => keys::ERR_ASSET_LOAD,
            Self::DownloadTooLarge { .. } => keys::ERR_DOWNLOAD_TOO_LARGE,
            Self::DownloadCancelled { .. } => keys::ERR_DOWNLOAD_CANCELLED,
            Self::ChecksumMismatch { .. } => keys::ERR_CHECKSUM_MISMATCH,
            Self::Archive { .. } => keys::ERR_ARCHIVE,
            Self::Io { .. } => keys::ERR_IO,
            Self::OAuthTokenExchange { .. } => keys::ERR_OAUTH_TOKEN_EXCHANGE,
            Self::OAuthServer { .. } => keys::ERR_OAUTH_SERVER,
            Self::OAuthCallback { .. } => keys::ERR_OAUTH_CALLBACK,
            Self::OAuthStateMismatch => keys::ERR_OAUTH_STATE_MISMATCH,
            Self::DatabaseCatalog { .. } => keys::ERR_DATABASE_CATALOG_FETCH,
            Self::PuzzleCatalog { .. } => keys::ERR_PUZZLE_CATALOG_FETCH,
            Self::EngineCatalog { .. } => keys::ERR_ENGINE_CATALOG_FETCH,
            Self::TrainingResource { .. } => keys::ERR_TRAINING_RESOURCE_FETCH,
            Self::EngineNotFound { .. } => keys::ERR_ENGINE_NOT_FOUND,
            Self::UpdateFetch { .. } => keys::ERR_UPDATE_FETCH,
            Self::UpdateParse { .. } => keys::ERR_UPDATE_PARSE,
            Self::UpdatePlatformUnsupported { .. } => keys::ERR_UPDATE_PLATFORM,
            Self::Sqlite { .. } => keys::ERR_SQLITE,
            Self::TrainingFormat { .. } => keys::ERR_TRAINING_FORMAT,
        }
    }

    /// The message as a locale key plus the parameters that fill its
    /// placeholders. UI code renders this through `ui::i18n`.
    pub fn message(&self) -> Message {
        let key = self.key();
        match self {
            Self::HttpStatus {
                status,
                status_text,
                url,
                ..
            } => Message::new(key)
                .with("status", status.to_string())
                .with("statusText", status_text.clone())
                .with("url", url.clone()),
            Self::Network { url, message, .. } => {
                Message::new(key).with("url", url.clone()).with("message", message.clone())
            }
            Self::Decode { url, message, .. } => {
                Message::new(key).with("url", url.clone()).with("message", message.clone())
            }
            Self::InvalidUrl { url } | Self::UnsupportedImportUrl { url } => {
                Message::new(key).with("url", url.clone())
            }
            Self::LichessExplorerUnavailable {
                status,
                status_text,
                ..
            } => Message::new(key)
                .with("status", status.to_string())
                .with("statusText", status_text.clone()),
            Self::LichessGameLoad {
                game_id,
                status_text,
            } => Message::new(key)
                .with("gameId", game_id.clone())
                .with("statusText", status_text.clone()),
            Self::ChessComGameFetchFailed { url } => Message::new(key).with("url", url.clone()),
            Self::LichessAccountUnavailable { username, .. } => Message::new(key)
                .with("username", username.clone().unwrap_or_default())
                .with("website", "lichess.org"),
            Self::ChessComAccountUnavailable { player, .. } => {
                Message::new(key).with("player", player.clone()).with("website", "chess.com")
            }
            Self::ChessComAccountInvalid { player, detail, .. } => {
                Message::new(key).with("player", player.clone()).with("detail", detail.clone())
            }
            Self::ChessComGamesUnavailable { player, archive, .. } => Message::new(key)
                .with("player", player.clone())
                .with("archive", archive.clone()),
            Self::ChessComEventUrl { url } => Message::new(key).with("url", url.clone()),
            Self::ChessComUnsupportedUrl { url } => Message::new(key).with("url", url.clone()),
            Self::ChessComGameUnavailable { url, .. } => {
                Message::new(key).with("url", url.clone())
            }
            Self::ChessComGameInvalid { url, detail, .. } => {
                Message::new(key).with("url", url.clone()).with("detail", detail.clone())
            }
            Self::ChessComGameDecode { url, detail } => {
                Message::new(key).with("url", url.clone()).with("detail", detail.clone())
            }
            Self::TablebaseUnavailable { fen } => Message::new(key).with("fen", fen.clone()),
            Self::InvalidPolyglotBook { detail } => Message::new(key).with("detail", detail.clone()),
            Self::UnknownBundledBook { id } => Message::new(key).with("id", id.clone()),
            Self::AssetLoad { url, .. } => Message::new(key).with("url", url.clone()),
            Self::DownloadTooLarge { url, limit } => {
                Message::new(key).with("url", url.clone()).with("limit", limit.to_string())
            }
            Self::DownloadCancelled { url } => Message::new(key).with("url", url.clone()),
            Self::ChecksumMismatch {
                url,
                expected,
                actual,
            } => Message::new(key)
                .with("url", url.clone())
                .with("expected", expected.clone())
                .with("actual", actual.clone()),
            Self::Archive { message }
            | Self::OAuthTokenExchange { message }
            | Self::OAuthServer { message }
            | Self::DatabaseCatalog { message }
            | Self::PuzzleCatalog { message }
            | Self::EngineCatalog { message }
            | Self::TrainingResource { message }
            | Self::UpdateFetch { message }
            | Self::UpdateParse { message }
            | Self::Sqlite { message }
            | Self::TrainingFormat { message } => Message::new(key).with("message", message.clone()),
            Self::Io { path, message } => Message::new(key)
                .with("path", path.as_ref().map(|p| p.display().to_string()).unwrap_or_default())
                .with("message", message.clone()),
            Self::OAuthCallback { detail } | Self::InvalidResponse { detail } => {
                Message::new(key).with("detail", detail.clone())
            }
            Self::OAuthStateMismatch => Message::new(key),
            Self::EngineNotFound { id } => Message::new(key).with("id", id.clone()),
            Self::UpdatePlatformUnsupported { platform } => {
                Message::new(key).with("platform", platform.clone())
            }
            Self::InvalidDownloadOptions | Self::PolyglotDropsUnsupported | Self::PlayerNotFound => {
                Message::new(key)
            }
            Self::LichessInvalidGameUrl => Message::new(key),
        }
    }

    pub fn from_io(path: Option<PathBuf>, error: std::io::Error) -> Self {
        Self::Io {
            path,
            message: error.to_string(),
        }
    }
}

impl From<serde_json::Error> for OnlineError {
    fn from(value: serde_json::Error) -> Self {
        Self::InvalidResponse {
            detail: value.to_string(),
        }
    }
}

impl From<rusqlite::Error> for OnlineError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite {
            message: value.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::keys;

    #[test]
    fn error_keys_map_to_translation_and_stable_keys() {
        let error = OnlineError::InvalidDownloadOptions;
        assert_eq!(error.key(), keys::ERR_DOWNLOAD_OPTIONS_INVALID);
        assert_eq!(error.message().key, keys::ERR_DOWNLOAD_OPTIONS_INVALID);
        let error = OnlineError::LichessExplorerUnavailable {
            kind: LichessExplorerKind::Masters,
            status: 401,
            status_text: "Unauthorized".into(),
        };
        assert_eq!(error.key(), keys::ERR_LICHESS_MASTERS_FETCH);
        let message = error.message();
        assert_eq!(
            message.params.iter().find(|(name, _)| *name == "status").map(|(_, v)| v.as_str()),
            Some("401")
        );
        let error = OnlineError::ChessComEventUrl {
            url: "https://www.chess.com/events/1".into(),
        };
        assert_eq!(error.key(), keys::ERR_CHESSCOM_EVENT_URL);
        let error = OnlineError::HttpStatus {
            service: Service::Lichess,
            status: 500,
            status_text: "Internal".into(),
            url: "https://lichess.org/api".into(),
        };
        assert_eq!(error.key(), keys::ERR_NETWORK);
    }
}
