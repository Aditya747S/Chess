//! Utility tools ported from v0.3.3 `src/utils/{tournament,polyglot,sound,
//! updater,htmlEntities,timeControl}.ts`.

pub mod assets;
pub mod error;
pub mod gaviota;
pub mod html_entities;
pub mod opening;
pub mod simulation;
pub mod simulation_runner;
pub mod sound;
pub mod vision;
pub mod vision_training;

use serde::{Deserialize, Serialize};

pub use error::{Result, ToolsError};
pub use gaviota::{
    GaviotaProbe, ParsedTbPosition, TbPosition, parse_tb_position, probe_position_with,
    role_to_tb, tb_from_chess,
};
#[cfg(feature = "gaviota")]
pub use gaviota::{probe_gaviota, probe_gaviota_resource};
pub use simulation::{
    PiecePath, SimulationAggregator, SimulationConfig, SimulationEngineOption,
    SimulationFirstMove, SimulationOutcome, SimulationResult, SimulationUpdateEvent,
};
pub use simulation_runner::run_simulation_with_policy;
pub use vision::{
    MAX_IMAGE_ALLOC, MAX_IMAGE_DIMENSION, MODEL_FILE_NAME, RgbImageBuffer, SIZE, SYMBOLS,
    fen_from_logits, imported_fen, model_path, placement, preprocess, resize_normalize,
};

pub use opening::endgame::{
    EndgameCategory, EndgameEntry, EndgameLibraryCache, EndgameSource, EndgameSourceId,
    endgame_catalog, endgame_library_from_texts, load_endgame_library_from_public,
    search_endgame_entries,
};
pub use opening::repertoire::{complete_opening_fen, create_tournament_initial_fen};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TournamentFormat {
    RoundRobin,
    Knockout,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TournamentPairing {
    pub round: usize,
    pub white_id: String,
    pub black_id: String,
}

/// Generates single round-robin pairings using the circle method.
pub fn generate_round_robin_pairings(
    participant_ids: &[String],
    double_round: bool,
) -> Vec<TournamentPairing> {
    if participant_ids.len() < 2 {
        return Vec::new();
    }
    let mut ids: Vec<Option<String>> = participant_ids.iter().cloned().map(Some).collect();
    if ids.len() % 2 == 1 {
        ids.push(None); // bye
    }
    let n = ids.len();
    let rounds = n - 1;
    let mut pairings = Vec::new();

    for round in 0..rounds {
        for i in 0..(n / 2) {
            let a = &ids[i];
            let b = &ids[n - 1 - i];
            if let (Some(p1), Some(p2)) = (a, b) {
                let (white, black) = if (i == 0 && round % 2 == 1) || (i > 0 && i % 2 == 1) {
                    (p2.clone(), p1.clone())
                } else {
                    (p1.clone(), p2.clone())
                };
                pairings.push(TournamentPairing {
                    round: round + 1,
                    white_id: white,
                    black_id: black,
                });
            }
        }
        // Rotate everything except index 0.
        let last = ids.pop().unwrap();
        ids.insert(1, last);
    }

    if double_round {
        let first_leg_len = pairings.len();
        for i in 0..first_leg_len {
            let p = pairings[i].clone();
            pairings.push(TournamentPairing {
                round: p.round + rounds,
                white_id: p.black_id,
                black_id: p.white_id,
            });
        }
    }
    pairings
}

/// Decodes a 16-bit Polyglot move integer into a UCI string (`e2e4`, `e7e8q`).
pub fn decode_polyglot_move(encoded: u16) -> String {
    let to_file = (encoded & 0x7) as u8;
    let to_rank = ((encoded >> 3) & 0x7) as u8;
    let from_file = ((encoded >> 6) & 0x7) as u8;
    let from_rank = ((encoded >> 9) & 0x7) as u8;
    let promo = ((encoded >> 12) & 0x7) as u8;

    let mut out = String::with_capacity(5);
    out.push((b'a' + from_file) as char);
    out.push((b'1' + from_rank) as char);
    out.push((b'a' + to_file) as char);
    out.push((b'1' + to_rank) as char);
    match promo {
        1 => out.push('n'),
        2 => out.push('b'),
        3 => out.push('r'),
        4 => out.push('q'),
        _ => {}
    }
    out
}

/// A single 16-byte big-endian Polyglot opening book entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolyglotEntry {
    pub key: u64,
    pub raw_move: u16,
    pub weight: u16,
    pub learn: u32,
}

impl PolyglotEntry {
    pub fn from_be_bytes(bytes: [u8; 16]) -> Self {
        Self {
            key: u64::from_be_bytes(bytes[0..8].try_into().unwrap()),
            raw_move: u16::from_be_bytes(bytes[8..10].try_into().unwrap()),
            weight: u16::from_be_bytes(bytes[10..12].try_into().unwrap()),
            learn: u32::from_be_bytes(bytes[12..16].try_into().unwrap()),
        }
    }

    pub fn uci_move(&self) -> String {
        decode_polyglot_move(self.raw_move)
    }
}

/// Decodes HTML entities found in legacy PGN comments/headers/opening names.
pub fn decode_html_entities(input: &str) -> String {
    html_entities::decode_html_entities(input)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub url: Option<String>,
}

/// Formats a PGN time control string (`"300+2"`) into a human-friendly label (`"5+2"`).
pub fn format_time_control(tc: &str) -> String {
    let trimmed = tc.trim();
    if trimmed.is_empty() || trimmed == "-" {
        return "—".to_owned();
    }
    if let Some((base_s, inc_s)) = trimmed.split_once('+') {
        if let (Ok(base), Ok(inc)) = (base_s.parse::<u64>(), inc_s.parse::<u64>()) {
            if base >= 60 && base % 60 == 0 {
                return format!("{}+{inc}", base / 60);
            }
        }
    } else if let Ok(base) = trimmed.parse::<u64>() {
        if base >= 60 && base % 60 == 0 {
            return format!("{}+0", base / 60);
        }
    }
    trimmed.to_owned()
}

/// Classifies a time control string matching v0.3.3 `src/utils/timeControl.ts`.
pub fn get_time_control(website: Option<&str>, time_control: &str) -> &'static str {
    if time_control.starts_with("1/") {
        return "daily";
    }
    if time_control == "-" {
        return "correspondence";
    }
    let mut parts = time_control.split('+');
    let initial = parts
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(f64::NAN);
    let increment = parts
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let total = initial + increment * 40.0;
    if website == Some("Chess.com") {
        if total < 180.0 {
            "bullet"
        } else if total <= 500.0 {
            "blitz"
        } else {
            "rapid"
        }
    } else if total < 30.0 {
        "ultra_bullet"
    } else if total < 180.0 {
        "bullet"
    } else if total < 480.0 {
        "blitz"
    } else if total < 1500.0 {
        "rapid"
    } else {
        "classical"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_round_robin_pairings() {
        let players = vec!["A".into(), "B".into(), "C".into(), "D".into()];
        let single = generate_round_robin_pairings(&players, false);
        assert_eq!(single.len(), 6);
        let double = generate_round_robin_pairings(&players, true);
        assert_eq!(double.len(), 12);
    }

    #[test]
    fn decodes_polyglot_e2e4() {
        // from e2 (file 4, rank 1) -> to e4 (file 4, rank 3)
        let raw = (4u16) | (3u16 << 3) | (4u16 << 6) | (1u16 << 9);
        assert_eq!(decode_polyglot_move(raw), "e2e4");
    }

    #[test]
    fn formats_time_control_minutes() {
        assert_eq!(format_time_control("300+2"), "5+2");
        assert_eq!(format_time_control("180"), "3+0");
        assert_eq!(format_time_control("-"), "—");
    }
}
