//! Gaviota endgame tablebase probe contract & table directory discovery
//! ported from v0.3.3 `src-tauri/src/gaviota.rs` (native `libgtb` C-FFI
//! linkage is intentionally opt-in so CI builds stay portable).

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Stable probe result matching v0.3.3 `GaviotaProbe`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GaviotaProbe {
    /// `"win"`, `"loss"`, `"draw"`, `"illegal"`, or `"unknown"`.
    pub outcome: String,
    /// Distance to mate in plies for won or lost positions.
    pub dtm: Option<u32>,
    /// Best move in UCI notation when the tablebase can rank legal moves.
    pub best_move: Option<String>,
}

/// Counts `.gtb.cp4` (or `.gtb`) tablebase files available in `dir`.
pub fn count_gaviota_files(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            let path = entry.path();
            if !path.is_file() {
                return false;
            }
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            name.ends_with(".gtb.cp4") || name.ends_with(".gtb")
        })
        .count()
}

/// Returns `true` when `dir` contains at least one Gaviota tablebase file.
pub fn has_gaviota_tables(dir: &Path) -> bool {
    count_gaviota_files(dir) > 0
}
