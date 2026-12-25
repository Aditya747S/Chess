//! Small adapters between `chess_core::GameTree` nodes (PGN comments) and the
//! report/annotation inputs used by v0.3.3.

use chess_core::annotation::parse_annotation;
use chess_core::Node;
use serde::{Deserialize, Serialize};

use crate::score::ScoreValue;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityAnnotations {
    pub brilliant: bool,
    pub great: bool,
    pub interesting: bool,
}

impl QualityAnnotations {
    /// Maps move-quality NAGs to the three annotation groups `gameAnalysisReport`
    /// checks (`!!`, `!`, `!?`).
    pub fn from_nags(nags: &[u8]) -> Self {
        Self {
            brilliant: nags.contains(&3),
            great: nags.contains(&1),
            interesting: nags.contains(&5),
        }
    }
}

/// White-relative evaluation stored in a PGN comment (`[%eval ...]` /
/// Cute Chess), if present.
pub fn node_score(node: &Node) -> Option<ScoreValue> {
    let note = parse_annotation(&node.comment);
    if let Some(mate) = note.mate_distance {
        return Some(ScoreValue::Mate(mate));
    }
    note.eval_cp.map(ScoreValue::Cp)
}

/// Clock remaining after the move in seconds, from `[%clk]`/TCEC fields.
pub fn node_clock(node: &Node) -> Option<f64> {
    parse_annotation(&node.comment).clock
}

/// Elapsed move time in seconds from `[%emt]`/Cute Chess fields, if positive.
pub fn node_elapsed(node: &Node) -> Option<f64> {
    parse_annotation(&node.comment)
        .elapsed
        .filter(|elapsed| *elapsed > 0.0)
}

/// `moveTimeSeconds(node, parentClock)` from `gameAnalysisReport.ts`.
pub fn move_time(node_comment: &str, parent_comment: &str) -> Option<f64> {
    let note = parse_annotation(node_comment);
    if let Some(elapsed) = note.elapsed {
        if elapsed > 0.0 {
            return Some(elapsed);
        }
    }
    let parent_clock = parse_annotation(parent_comment).clock?;
    let clock = note.clock?;
    let elapsed = parent_clock - clock;
    if elapsed > 0.0 {
        Some(elapsed)
    } else {
        None
    }
}
