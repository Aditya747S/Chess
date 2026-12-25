//! Native collection readers. The implementation lives in `formats`; this
//! module keeps the historical collection APIs available.

pub use crate::formats::*;

use serde::{Deserialize, Serialize};

/// Compatibility shape for `.lst` mate lines (`FEN,move`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MateListEntry {
    pub fen: String,
    pub key_move: String,
}

pub fn parse_mate_lst(text: &str, limit: usize) -> Vec<MateListEntry> {
    parse_mate_list(text, limit)
        .into_iter()
        .map(|seed| MateListEntry {
            fen: seed.fen,
            key_move: seed.solution.first().cloned().unwrap_or_default(),
        })
        .collect()
}

pub fn parse_halfmate_lst(text: &str) -> Vec<HalfMateEntry> {
    parse_mate_lines(text)
}

pub use crate::lines::play_uci as play_uci_fen;
