//! Tactics library collections, puzzle parsing and manifest loading ported
//! from v0.3.3 `src/utils/tacticsLibrary.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::formats::parse_fns;

pub const GM_MATE_TACTICS_ROOT: &str = "/training/library/Trainings/Checkmates in GM games";
pub const UWE_TACTICS_ROOT: &str = "/training/library/Tactics/Tactics by Uwe Auerswald";
pub const LIBRARY_TACTICS_URL: &str = "/training/library-tactics.json";
pub const LIBRARY_DATA_ROOT: &str = "/training/library";
pub const LIBRARY_SAMPLE_LIMIT: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TacticsFamily {
    Tactics,
    Checkmate,
    Library,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TacticsFormat {
    Fns,
    Bm,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacticsCollection {
    pub id: String,
    pub label: String,
    pub path: String,
    pub family: TacticsFamily,
    pub format: TacticsFormat,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacticPuzzle {
    pub id: String,
    pub fen: String,
    pub label: String,
    pub solution: String,
}

pub fn tactics_collections() -> Vec<TacticsCollection> {
    vec![
        TacticsCollection {
            id: "tactic0".to_owned(),
            label: "Tactic 0 (Mixed)".to_owned(),
            path: "/training/tactics/tactic0.bm".to_owned(),
            family: TacticsFamily::Tactics,
            format: TacticsFormat::Bm,
        },
        TacticsCollection {
            id: "mate".to_owned(),
            label: "Checkmates".to_owned(),
            path: "/training/tactics/mate.fns".to_owned(),
            family: TacticsFamily::Checkmate,
            format: TacticsFormat::Fns,
        },
    ]
}

pub fn collection_by_id(id: &str) -> Option<TacticsCollection> {
    tactics_collections().into_iter().find(|c| c.id == id)
}

pub fn plain_label(raw: &str) -> String {
    raw.replace('_', " ").trim().to_owned()
}

/// Limits a `.fns` text payload to at most `limit` non-empty lines.
pub fn sample_fns_text(text: &str, limit: usize) -> String {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .take(limit)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Parses standard `.fns` tactic lines into [`TacticPuzzle`] entries.
pub fn tactic_puzzles_from_text(collection_id: &str, text: &str) -> Vec<TacticPuzzle> {
    parse_fns(text)
        .into_iter()
        .enumerate()
        .map(|(idx, entry)| TacticPuzzle {
            id: format!("{collection_id}:{idx}"),
            fen: entry.fen,
            label: plain_label(&entry.label),
            solution: entry.solution,
        })
        .collect()
}

/// Parses `tactic0.bm`-style pipe-delimited lines into [`TacticPuzzle`] entries.
pub fn tactic0_puzzles_from_text(text: &str) -> Vec<TacticPuzzle> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .enumerate()
        .filter_map(|(idx, line)| {
            let mut parts = line.split('|');
            let fen = parts.next()?.trim();
            if fen.is_empty() {
                return None;
            }
            let label = parts.next().map(plain_label).unwrap_or_default();
            let solution = parts.next().map(|s| s.trim().to_owned()).unwrap_or_default();
            Some(TacticPuzzle {
                id: format!("tactic0:{idx}"),
                fen: fen.to_owned(),
                label,
                solution,
            })
        })
        .collect()
}

/// Reads a JSON manifest array (`library-tactics.json`) into collections.
pub fn library_collections_from_manifest(raw: &Value) -> Vec<TacticsCollection> {
    let Some(items) = raw.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_owned();
            let label = item
                .get("label")
                .and_then(Value::as_str)
                .map(plain_label)
                .unwrap_or_else(|| id.clone());
            let path = item.get("path")?.as_str()?.to_owned();
            let format = match item.get("format").and_then(Value::as_str) {
                Some("bm") => TacticsFormat::Bm,
                _ => TacticsFormat::Fns,
            };
            Some(TacticsCollection {
                id,
                label,
                path,
                family: TacticsFamily::Library,
                format,
            })
        })
        .collect()
}
