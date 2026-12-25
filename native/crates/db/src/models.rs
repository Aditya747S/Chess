//! Data contracts matching `src-tauri/src/db/models.rs` and generated TS
//! bindings at v0.3.3. `other` keeps all unsupported PGN headers and variant
//! metadata (`Variant`, titles, ECO, etc.) so round-trips do not drop fields.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Outcome {
    #[serde(rename = "1-0")]
    WhiteWin,
    #[serde(rename = "0-1")]
    BlackWin,
    #[serde(rename = "1/2-1/2")]
    Draw,
    #[serde(rename = "*")]
    #[default]
    Unknown,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WhiteWin => "1-0",
            Self::BlackWin => "0-1",
            Self::Draw => "1/2-1/2",
            Self::Unknown => "*",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "1-0" => Self::WhiteWin,
            "0-1" => Self::BlackWin,
            "1/2-1/2" => Self::Draw,
            _ => Self::Unknown,
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Game row as returned by the current `get_games` command. `moves` is the
/// restored PGN movetext including comments/variations; `other` must retain
/// variant-related tags such as `Variant` exactly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedGame {
    pub id: i32,
    pub fen: String,
    pub event: String,
    pub site: String,
    pub date: Option<String>,
    pub time: Option<String>,
    pub round: Option<String>,
    pub white: String,
    pub white_elo: Option<i32>,
    pub black: String,
    pub black_elo: Option<i32>,
    pub result: Outcome,
    pub ply_count: Option<i32>,
    pub moves: String,
    pub time_control: Option<String>,
    pub other: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub name: Option<String>,
    pub elo: Option<i32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub name: Option<String>,
    pub games_count: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionStats {
    #[serde(rename = "move")]
    pub move_: String,
    pub total: i32,
    pub white: i32,
    pub draw: i32,
    pub black: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerGameInfo {
    pub site_stats_data: Vec<SiteStatsData>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum GameOutcome {
    #[default]
    Won = 0,
    Drawn = 1,
    Lost = 2,
}

impl GameOutcome {
    pub fn from_str(result_str: &str, is_white: bool) -> Option<Self> {
        match result_str {
            "1-0" => Some(if is_white {
                Self::Won
            } else {
                Self::Lost
            }),
            "1/2-1/2" => Some(Self::Drawn),
            "0-1" => Some(if is_white {
                Self::Lost
            } else {
                Self::Won
            }),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteStatsData {
    pub site: String,
    pub player: String,
    pub data: Vec<StatsData>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatsData {
    pub date: String,
    pub is_player_white: bool,
    pub player_elo: i32,
    pub result: GameOutcome,
    pub time_control: String,
}

/// Puzzle row as stored in a DuckDB puzzle database (`puzzles` table).
///
/// Mapping to the trainer domain (`trainer::puzzle::Puzzle::from_db_row`):
/// - `moves` is a space-separated UCI move list in Lichess order: the first
///   move is the opponent setup move, the remaining moves are the solution.
/// - `rating`/`rating_deviation`/`popularity`/`nb_plays` map verbatim.
/// - Themes are not stored on this row; load them via
///   `puzzle_db::get_themes_for_puzzle` / `PuzzleDatabase::themes_for_puzzle`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Puzzle {
    pub id: i32,
    pub fen: String,
    pub moves: String,
    pub rating: i32,
    pub rating_deviation: i32,
    pub popularity: i32,
    pub nb_plays: i32,
}

impl Puzzle {
    /// UCI moves in Lichess order (setup move first, then solution moves).
    pub fn moves_uci(&self) -> impl Iterator<Item = &str> {
        self.moves.split_whitespace()
    }
}

/// Matches `DatabaseInfo` in v0.3.3. Conversion/schema flags are separate so
/// readers can report compatibility without opening/mutating a database.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseInfo {
    pub needs_conversion: bool,
    pub needs_schema_conversion: bool,
    pub title: String,
    pub description: String,
    pub player_count: i32,
    pub event_count: i32,
    pub game_count: i32,
    pub storage_size: u64,
    pub filename: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PuzzleDatabaseInfo {
    pub title: String,
    pub description: String,
    pub puzzle_count: i32,
    pub storage_size: u64,
    pub path: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_serializes_exactly_like_current_pgn_results() {
        assert_eq!(serde_json::to_string(&Outcome::WhiteWin).unwrap(), "\"1-0\"");
        assert_eq!(serde_json::to_string(&Outcome::BlackWin).unwrap(), "\"0-1\"");
        assert_eq!(serde_json::to_string(&Outcome::Draw).unwrap(), "\"1/2-1/2\"");
        assert_eq!(serde_json::to_string(&Outcome::Unknown).unwrap(), "\"*\"");
        assert_eq!(Outcome::parse("1/2-1/2"), Outcome::Draw);
        assert_eq!(Outcome::parse("invalid"), Outcome::Unknown);
    }
}
