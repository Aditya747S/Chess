//! Board image recognition contract ported from v0.3.3
//! `src-tauri/src/vision.rs` (model weights inference backend is opt-in so
//! builds without heavy ML dependencies stay fast and portable).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const VISION_WEIGHTS_EXTENSIONS: &[&str] = &["safetensors", "bin", "onnx", "pt"];

#[derive(Debug, Error)]
pub enum VisionError {
    #[error("vision weights file not found in {0}")]
    WeightsNotFound(String),
    #[error("image file not found: {0}")]
    ImageNotFound(String),
    #[error("vision inference backend is not enabled in this build")]
    BackendUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisionRecognitionResult {
    pub fen: String,
    pub weights_path: String,
}

/// Resolves the first model weights file found in `vision_dir`.
pub fn resolve_vision_weights(vision_dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(vision_dir).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| {
                        VISION_WEIGHTS_EXTENSIONS
                            .iter()
                            .any(|allowed| ext.eq_ignore_ascii_case(allowed))
                    })
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

/// Validates image and weights paths before invoking an inference backend.
pub fn validate_vision_request(image_path: &Path, weights_path: &Path) -> Result<(), VisionError> {
    if !image_path.is_file() {
        return Err(VisionError::ImageNotFound(image_path.display().to_string()));
    }
    if !weights_path.is_file() {
        return Err(VisionError::WeightsNotFound(
            weights_path.display().to_string(),
        ));
    }
    Ok(())
}
