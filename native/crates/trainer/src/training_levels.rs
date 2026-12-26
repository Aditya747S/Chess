//! Training-level setup pure state: material handicap FEN builder, mode/side
//! options and the calibrated engine strength-level table.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrainingLevelMode {
    Sparring,
    Friend,
    Fun,
    Handicap,
}

impl TrainingLevelMode {
    pub const fn title(self) -> &'static str {
        match self {
            TrainingLevelMode::Sparring => "Sparring",
            TrainingLevelMode::Friend => "Friend Mode",
            TrainingLevelMode::Fun => "Handicap & Fun",
            TrainingLevelMode::Handicap => "Handicap Position",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            TrainingLevelMode::Sparring => {
                "Fixed target strength opponent designed for practical, instructive training games."
            }
            TrainingLevelMode::Friend => {
                "Adaptive opponent whose playing strength scales smoothly around your selected Elo target."
            }
            TrainingLevelMode::Fun => {
                "Configure reduced engine strength and depth cap for a fun opponent."
            }
            TrainingLevelMode::Handicap => {
                "Start from a material-odds position with the chosen pieces removed."
            }
        }
    }

    pub const fn title_key(self) -> &'static str {
        match self {
            TrainingLevelMode::Sparring => "Training.Sparring",
            TrainingLevelMode::Friend => "Training.FriendMode",
            TrainingLevelMode::Fun => "Training.HandicapFun",
            TrainingLevelMode::Handicap => "Training.HandicapPosition",
        }
    }

    pub const fn description_key(self) -> &'static str {
        match self {
            TrainingLevelMode::Sparring => "Training.SparringDesc",
            TrainingLevelMode::Friend => "Training.FriendModeDesc",
            TrainingLevelMode::Fun => "Training.HandicapFunDesc",
            TrainingLevelMode::Handicap => "Training.HandicapPositionDesc",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrainingSide {
    White,
    Black,
    Random,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrainingOpponentType {
    Engine,
    Human,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainingLevelOptions {
    pub mode: TrainingLevelMode,
    pub elo: i32,
    pub depth: u32,
    pub white_handicap: String,
    pub black_handicap: String,
    pub side: TrainingSide,
    pub opponent_type: TrainingOpponentType,
    pub variant: String,
}

impl Default for TrainingLevelOptions {
    fn default() -> Self {
        Self {
            mode: TrainingLevelMode::Sparring,
            elo: 1400,
            depth: 4,
            white_handicap: "none".to_owned(),
            black_handicap: "none".to_owned(),
            side: TrainingSide::White,
            opponent_type: TrainingOpponentType::Engine,
            variant: "standard".to_owned(),
        }
    }
}

impl TrainingLevelOptions {
    pub fn odds_fen(&self) -> Option<String> {
        if self.mode == TrainingLevelMode::Handicap && self.variant == "standard" {
            build_combined_handicap_fen(&self.white_handicap, &self.black_handicap)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialHandicapOption {
    pub value: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub key: &'static str,
    pub black_squares: &'static [&'static str],
}


impl MaterialHandicapOption {
    pub const fn group_key(self) -> &'static str {
        match self.group {
            "Standard" => HANDICAP_GROUP_STANDARD,
            "Pawn Odds" => HANDICAP_GROUP_PAWN,
            "Minor Piece Odds" => HANDICAP_GROUP_MINOR,
            _ => HANDICAP_GROUP_MAJOR,
        }
    }
}
pub const HANDICAP_GROUP_STANDARD: &str = "Training.HandicapGroupStandard";
pub const HANDICAP_GROUP_PAWN: &str = "Training.HandicapGroupPawn";
pub const HANDICAP_GROUP_MINOR: &str = "Training.HandicapGroupMinor";
pub const HANDICAP_GROUP_MAJOR: &str = "Training.HandicapGroupMajor";

pub const MATERIAL_HANDICAPS: [MaterialHandicapOption; 18] = [
    MaterialHandicapOption { value: "none", label: "No material handicap", group: "Standard", key: "Training.HandicapNone", black_squares: &[] },
    MaterialHandicapOption { value: "pawn-f", label: "Pawn odds (f-pawn)", group: "Pawn Odds", key: "Training.HandicapPawnF", black_squares: &["f7"] },
    MaterialHandicapOption { value: "pawns-fg", label: "Two pawns (f + g)", group: "Pawn Odds", key: "Training.HandicapPawnsFg", black_squares: &["f7", "g7"] },
    MaterialHandicapOption { value: "pawns-ah", label: "Wing pawns (a + h)", group: "Pawn Odds", key: "Training.HandicapPawnsAh", black_squares: &["a7", "h7"] },
    MaterialHandicapOption { value: "no-pawns", label: "No pawns", group: "Pawn Odds", key: "Training.HandicapNoPawns", black_squares: &["a7", "b7", "c7", "d7", "e7", "f7", "g7", "h7"] },
    MaterialHandicapOption { value: "knight-b", label: "Knight odds (b-file)", group: "Minor Piece Odds", key: "Training.HandicapKnightB", black_squares: &["b8"] },
    MaterialHandicapOption { value: "knight-g", label: "Knight odds (g-file)", group: "Minor Piece Odds", key: "Training.HandicapKnightG", black_squares: &["g8"] },
    MaterialHandicapOption { value: "bishop-c", label: "Bishop odds (c-file)", group: "Minor Piece Odds", key: "Training.HandicapBishopC", black_squares: &["c8"] },
    MaterialHandicapOption { value: "bishop-f", label: "Bishop odds (f-file)", group: "Minor Piece Odds", key: "Training.HandicapBishopF", black_squares: &["f8"] },
    MaterialHandicapOption { value: "two-knights", label: "Two knights (b + g)", group: "Minor Piece Odds", key: "Training.HandicapTwoKnights", black_squares: &["b8", "g8"] },
    MaterialHandicapOption { value: "no-minors", label: "No minor pieces", group: "Minor Piece Odds", key: "Training.HandicapNoMinors", black_squares: &["b8", "c8", "f8", "g8"] },
    MaterialHandicapOption { value: "rook-a", label: "Rook odds (a-file)", group: "Major Piece Odds", key: "Training.HandicapRookA", black_squares: &["a8"] },
    MaterialHandicapOption { value: "rook-h", label: "Rook odds (h-file)", group: "Major Piece Odds", key: "Training.HandicapRookH", black_squares: &["h8"] },
    MaterialHandicapOption { value: "rook-pawn", label: "Rook + pawn (a + f)", group: "Major Piece Odds", key: "Training.HandicapRookPawn", black_squares: &["a8", "f7"] },
    MaterialHandicapOption { value: "rook-knight", label: "Rook + knight (a + b)", group: "Major Piece Odds", key: "Training.HandicapRookKnight", black_squares: &["a8", "b8"] },
    MaterialHandicapOption { value: "two-rooks", label: "Two rooks (a + h)", group: "Major Piece Odds", key: "Training.HandicapTwoRooks", black_squares: &["a8", "h8"] },
    MaterialHandicapOption { value: "queen", label: "Queen odds (d-file)", group: "Major Piece Odds", key: "Training.HandicapQueen", black_squares: &["d8"] },
    MaterialHandicapOption { value: "queen-rook", label: "Queen + rook (d + a)", group: "Major Piece Odds", key: "Training.HandicapQueenRook", black_squares: &["d8", "a8"] },
];

fn handicap_option(value: &str) -> &'static MaterialHandicapOption {
    MATERIAL_HANDICAPS
        .iter()
        .find(|option| option.value == value)
        .unwrap_or(&MATERIAL_HANDICAPS[0])
}

fn to_white_square(black_square: &str) -> String {
    let bytes = black_square.as_bytes();
    if bytes.len() < 2 {
        return black_square.to_owned();
    }
    let file = bytes[0] as char;
    match bytes[1] {
        b'8' => format!("{file}1"),
        b'7' => format!("{file}2"),
        _ => black_square.to_owned(),
    }
}

/// Builds the combined material-odds start FEN, or `None` when both sides
/// have the default "none" handicap.
pub fn build_combined_handicap_fen(white_odds: &str, black_odds: &str) -> Option<String> {
    let white = handicap_option(white_odds);
    let black = handicap_option(black_odds);
    if white.value == "none" && black.value == "none" {
        return None;
    }
    let mut removed: BTreeSet<String> = BTreeSet::new();
    for square in white.black_squares {
        removed.insert(to_white_square(square));
    }
    for square in black.black_squares {
        removed.insert((*square).to_owned());
    }
    let initial_ranks: [&str; 8] = [
        "rnbqkbnr",
        "pppppppp",
        "",
        "",
        "",
        "",
        "PPPPPPPP",
        "RNBQKBNR",
    ];
    let files = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'];
    let mut ranks = Vec::with_capacity(8);
    for (r_idx, rank) in initial_ranks.iter().enumerate() {
        let rank_num = 8 - r_idx;
        let pieces: Vec<char> = rank.chars().collect();
        let mut out = String::new();
        let mut empty = 0usize;
        for (f_idx, file) in files.iter().enumerate() {
            let square = format!("{file}{rank_num}");
            let piece = if removed.contains(&square) {
                None
            } else {
                pieces.get(f_idx).copied()
            };
            if let Some(piece) = piece {
                if empty > 0 {
                    out.push_str(&empty.to_string());
                    empty = 0;
                }
                out.push(piece);
            } else {
                empty += 1;
            }
        }
        if empty > 0 {
            out.push_str(&empty.to_string());
        }
        ranks.push(out);
    }
    let castling = [
        if !removed.contains("h1") { "K" } else { "" },
        if !removed.contains("a1") { "Q" } else { "" },
        if !removed.contains("h8") { "k" } else { "" },
        if !removed.contains("a8") { "q" } else { "" },
    ]
    .concat();
    let castling = if castling.is_empty() {
        "-".to_owned()
    } else {
        castling
    };
    Some(format!("{} w {castling} - 0 1", ranks.join("/")))
}

// ------------------------------------------------------------------ strength levels

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrengthLevel {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uci_elo: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nodes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_window_cp: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_chance: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrengthEngineInfo {
    pub min_elo: Option<i32>,
    pub max_elo: Option<i32>,
    pub supports_elo: Option<bool>,
}

pub const MIN_STRENGTH_ELO: i32 = 800;
pub const MAX_STRENGTH_ELO: i32 = 2600;
pub const MIN_ELO_DEPTH: u32 = 16;

const STRENGTH_TABLE: [(i32, StrengthLevel); 10] = [
    (800, StrengthLevel { uci_elo: Some(800), depth: Some(1), nodes: Some(2_000), random_window_cp: Some(400), random_chance: Some(0.5) }),
    (1000, StrengthLevel { uci_elo: Some(1000), depth: Some(2), nodes: Some(5_000), random_window_cp: Some(300), random_chance: Some(0.4) }),
    (1200, StrengthLevel { uci_elo: Some(1200), depth: Some(3), nodes: Some(10_000), random_window_cp: Some(250), random_chance: Some(0.3) }),
    (1400, StrengthLevel { uci_elo: Some(1400), depth: Some(4), nodes: Some(20_000), random_window_cp: Some(200), random_chance: Some(0.25) }),
    (1600, StrengthLevel { uci_elo: Some(1600), depth: Some(6), nodes: Some(40_000), random_window_cp: Some(150), random_chance: Some(0.2) }),
    (1800, StrengthLevel { uci_elo: Some(1800), depth: Some(8), nodes: Some(80_000), random_window_cp: Some(100), random_chance: Some(0.15) }),
    (2000, StrengthLevel { uci_elo: Some(2000), depth: Some(10), nodes: Some(150_000), random_window_cp: Some(60), random_chance: Some(0.1) }),
    (2200, StrengthLevel { uci_elo: Some(2200), depth: Some(12), nodes: Some(300_000), random_window_cp: Some(40), random_chance: Some(0.05) }),
    (2400, StrengthLevel { uci_elo: Some(2400), depth: Some(14), nodes: Some(600_000), random_window_cp: Some(20), random_chance: Some(0.0) }),
    (2600, StrengthLevel { uci_elo: Some(2600), depth: Some(16), nodes: Some(1_200_000), random_window_cp: Some(0), random_chance: Some(0.0) }),
];

pub fn strength_level(elo: i32) -> StrengthLevel {
    let target = elo;
    let mut level = STRENGTH_TABLE[0].1;
    for (entry_elo, entry_level) in STRENGTH_TABLE {
        if target >= entry_elo {
            level = entry_level;
        }
    }
    level
}

pub fn clamp_strength_elo(elo: i32, min_elo: Option<i32>, max_elo: Option<i32>) -> i32 {
    let mut value = elo;
    if let Some(min_elo) = min_elo {
        value = value.max(min_elo);
    }
    if let Some(max_elo) = max_elo {
        value = value.min(max_elo);
    }
    value
}

pub fn strength_level_for(elo: i32, engine: Option<StrengthEngineInfo>) -> StrengthLevel {
    let level = strength_level(elo);
    if engine.is_some_and(|info| info.supports_elo == Some(false)) {
        return StrengthLevel {
            uci_elo: None,
            depth: level.depth,
            nodes: level.nodes,
            random_window_cp: None,
            random_chance: None,
        };
    }
    let target = elo;
    let min_elo = engine.and_then(|info| info.min_elo);
    let max_elo = engine.and_then(|info| info.max_elo);
    let has_bounds = min_elo.is_some() || max_elo.is_some();
    let uci_elo = if has_bounds {
        clamp_strength_elo(target, min_elo, max_elo)
    } else {
        clamp_strength_elo(target, Some(MIN_STRENGTH_ELO), Some(MAX_STRENGTH_ELO))
    };
    StrengthLevel {
        uci_elo: Some(uci_elo),
        ..level
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineSetting {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", content = "c")]
pub enum StrengthGo {
    Depth(u32),
    Nodes(u32),
}

pub fn strength_setup_for(
    level: &StrengthLevel,
    base_settings: &[EngineSetting],
) -> (Vec<EngineSetting>, StrengthGo) {
    let mut base: Vec<EngineSetting> = base_settings.to_vec();
    if let Some(uci_elo) = level.uci_elo {
        let mut seen_limit = false;
        let mut seen_elo = false;
        for option in &mut base {
            if option.name == "UCI_LimitStrength" {
                seen_limit = true;
                option.value = "true".to_owned();
            } else if option.name == "UCI_Elo" {
                seen_elo = true;
                option.value = uci_elo.to_string();
            }
        }
        if !seen_limit {
            base.push(EngineSetting {
                name: "UCI_LimitStrength".to_owned(),
                value: "true".to_owned(),
            });
        }
        if !seen_elo {
            base.push(EngineSetting {
                name: "UCI_Elo".to_owned(),
                value: uci_elo.to_string(),
            });
        }
        return (
            base,
            StrengthGo::Depth(MIN_ELO_DEPTH.max(level.depth.unwrap_or(MIN_ELO_DEPTH))),
        );
    }
    let options: Vec<EngineSetting> = base
        .into_iter()
        .filter(|option| option.name != "UCI_LimitStrength" && option.name != "UCI_Elo")
        .collect();
    let go = match level.depth {
        Some(depth) => StrengthGo::Depth(depth),
        None => StrengthGo::Nodes(level.nodes.unwrap_or(100_000)),
    };
    (options, go)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handicap_fen_removes_mirrored_pieces_and_castling() {
        assert_eq!(build_combined_handicap_fen("none", "none"), None);
        let fen = build_combined_handicap_fen("queen", "rook-a").unwrap();
        assert_eq!(
            fen,
            "1nbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNB1KBNR w KQk - 0 1"
        );
        let both = build_combined_handicap_fen("pawn-f", "pawn-f").unwrap();
        assert!(both.contains("PPPPP1PP"));
        assert!(both.contains("ppppp1pp"));
    }

    #[test]
    fn strength_table_is_monotonic_and_clamped() {
        let mut prev = strength_level(MIN_STRENGTH_ELO);
        for elo in (MIN_STRENGTH_ELO..=MAX_STRENGTH_ELO).step_by(50) {
            let level = strength_level(elo);
            assert!(level.depth.unwrap_or(0) >= prev.depth.unwrap_or(0));
            assert!(level.nodes.unwrap_or(0) >= prev.nodes.unwrap_or(0));
            assert!(level.uci_elo.unwrap_or(0) >= prev.uci_elo.unwrap_or(0));
            assert!(level.random_window_cp.unwrap_or(0) <= prev.random_window_cp.unwrap_or(0));
            assert!(level.random_chance.unwrap_or(0.0) <= prev.random_chance.unwrap_or(0.0));
            prev = level;
        }
        assert_eq!(strength_level(100), strength_level(MIN_STRENGTH_ELO));
        assert_eq!(strength_level(9999), strength_level(MAX_STRENGTH_ELO));
        assert_eq!(strength_level(1500).uci_elo, Some(1400));
        assert_eq!(strength_level_for(1500, None).uci_elo, Some(1500));
        assert_eq!(strength_level_for(1500, Some(StrengthEngineInfo { max_elo: Some(1400), ..Default::default() })).uci_elo, Some(1400));
        assert_eq!(clamp_strength_elo(500, Some(1320), Some(2850)), 1320);
    }

    #[test]
    fn strength_setup_uses_one_strength_dial() {
        let level = strength_level_for(800, Some(StrengthEngineInfo {
            min_elo: Some(1320),
            max_elo: Some(2850),
            supports_elo: Some(true),
        }));
        assert_eq!(level.uci_elo, Some(1320));
        let base = vec![
            EngineSetting { name: "Threads".into(), value: "1".into() },
            EngineSetting { name: "UCI_Variant".into(), value: "chess".into() },
            EngineSetting { name: "UCI_Elo".into(), value: "900".into() },
        ];
        let (options, go) = strength_setup_for(&level, &base);
        assert_eq!(go, StrengthGo::Depth(MIN_ELO_DEPTH));
        assert_eq!(options.iter().filter(|o| o.name == "UCI_Elo").count(), 1);
        assert_eq!(
            options.iter().find(|o| o.name == "UCI_Elo").unwrap().value,
            "1320"
        );
        assert!(options.iter().any(|o| o.name == "UCI_LimitStrength" && o.value == "true"));

        let no_elo = strength_level_for(1200, Some(StrengthEngineInfo { supports_elo: Some(false), ..Default::default() }));
        assert_eq!(no_elo.uci_elo, None);
        let (options, go) = strength_setup_for(
            &no_elo,
            &[
                EngineSetting { name: "Threads".into(), value: "1".into() },
                EngineSetting { name: "UCI_LimitStrength".into(), value: "true".into() },
                EngineSetting { name: "UCI_Elo".into(), value: "1800".into() },
            ],
        );
        assert!(!options.iter().any(|o| o.name == "UCI_Elo"));
        assert!(options.iter().any(|o| o.name == "Threads"));
        assert_eq!(go, StrengthGo::Depth(no_elo.depth.unwrap_or(0)));
    }
}
