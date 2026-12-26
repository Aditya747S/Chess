//! Errors from the media, vision, tablebase and opening tool foundations.
//!
//! Messages that originate in the v0.3.3 Tauri commands keep their exact text
//! so the native UI can show the same diagnostics.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ToolsError {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Fen(#[from] shakmaty::fen::ParseFenError),
    #[error("{0}")]
    Position(String),
    #[error(transparent)]
    Core(#[from] chess_core::CoreError),
    #[error("No opening found")]
    NoOpeningFound,
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("Invalid Polyglot book: {0}")]
    Polyglot(String),
    #[error("{0}")]
    Zip(#[from] zip::result::ZipError),
}

pub type Result<T> = std::result::Result<T, ToolsError>;

impl ToolsError {
    pub fn message(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }

    /// Locale key for fixed tool errors; free-form diagnostics keep their
    /// source text (`Message` / `Position`).
    pub fn translation_key(&self) -> Option<&'static str> {
        match self {
            Self::NoOpeningFound => Some("Tools.Error.NoOpeningFound"),
            Self::Polyglot(_) => Some("online.error.polyglot_invalid"),
            _ => None,
        }
    }
}
