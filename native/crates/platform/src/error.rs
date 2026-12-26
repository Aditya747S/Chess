use std::path::PathBuf;

/// Structured errors for path, persistence, settings and storage operations.
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not resolve {what}: {reason}")]
    PathResolution {
        what: &'static str,
        reason: &'static str,
    },
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("file {path} exceeds the {limit}-byte limit")]
    TooLarge { path: PathBuf, limit: usize },
    #[error("no valid copy of {path} was found (backup also checked)")]
    NoValidCopy { path: PathBuf },
    #[error("data lock already held at {0}")]
    LockHeld(PathBuf),
    #[error("timed out waiting for data lock at {0}")]
    LockTimeout(PathBuf),
    #[error("no legacy storage found for {provider} (probed: {probed})")]
    StorageNotFound {
        provider: &'static str,
        probed: String,
    },
    #[error("legacy storage for {provider} at {path} could not be decoded: {reason}")]
    StorageCorrupt {
        provider: &'static str,
        path: PathBuf,
        reason: String,
    },
    #[error("invalid settings: {0}")]
    InvalidSettings(String),
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    #[error("signature verification failed: {0}")]
    Verification(String),
    #[error("archive error: {0}")]
    Archive(String),
    #[error("operation unavailable: {0}")]
    Unavailable(String),
}

impl PlatformError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
