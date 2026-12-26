//! Grandmaster games (`.xgm`): XPV decoding, collection filtering/move
//! frequencies, per-GM training record and the guess-the-GM-move drill state.

use std::collections::BTreeMap;

use chess_core::GamePosition;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use crate::formats::{
    GM_ARCHIVE_BASE_URL, GM_LIST_FILE, GM_LIST_URL, GM_MANIFEST_URL, GM_SUBDIR,
    GmGame, GmEntry, RESOURCE_DOWNLOADS_URL, decode_xgm_xpv, gm_archive_url, gm_xgm_file_name,
    is_gm_installed, parse_gm_list, parse_gm_manifest, parse_xgm, parse_xgm_line,
};

pub const GM_RECORD_STORAGE_KEY: &str = "gm-training-record-v1";
pub const INITIAL_FEN: &str =
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GmSide {
    White,
    Black,
}

impl GmSide {
    pub const fn marker(self) -> &'static str {
        match self {
            GmSide::White => "W",
            GmSide::Black => "B",
        }
    }
}

/// The `.xgm` compressed principal variation decoder, returning `None` for
/// truncated or undecodable lines (matches the TS `decodeXpv` contract).
pub fn decode_xpv(xpv: &str) -> Option<Vec<String>> {
    decode_xgm_xpv(xpv)
}

pub fn gm_collection_file_name(gm: &str) -> String {
    let mut chars = gm.chars();
    match chars.next() {
        Some(first) => {
            let mut out = first.to_uppercase().to_string();
            out.push_str(chars.as_str());
            format!("{out}.xgm")
        }
        None => ".xgm".to_owned(),
    }
}

fn encode_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn gm_asset_url(file_name: &str) -> String {
    format!("/training/gm/{}", encode_component(file_name))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GmCollection {
    pub gm: String,
    pub name: String,
}

/// Merges downloaded and bundled collections case-insensitively; downloaded
/// entries win, sorted by display name.
pub fn merge_gm_collections(
    downloaded: Vec<GmCollection>,
    bundled: Vec<GmCollection>,
) -> Vec<GmCollection> {
    let mut merged: BTreeMap<String, GmCollection> = BTreeMap::new();
    for entry in bundled {
        merged.insert(entry.gm.trim().to_lowercase(), entry);
    }
    for entry in downloaded {
        merged.insert(entry.gm.trim().to_lowercase(), entry);
    }
    let mut out: Vec<GmCollection> = merged.into_values().collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Merges GM catalog entries case-insensitively; downloaded entries win and
/// the result is sorted by display name.
pub fn merge_gm_entries(downloaded: Vec<GmEntry>, bundled: Vec<GmEntry>) -> Vec<GmEntry> {
    let mut merged: BTreeMap<String, GmEntry> = BTreeMap::new();
    for entry in bundled {
        merged.insert(entry.gm.trim().to_lowercase(), entry);
    }
    for entry in downloaded {
        merged.insert(entry.gm.trim().to_lowercase(), entry);
    }
    let mut out: Vec<GmEntry> = merged.into_values().collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Pure form of `listInstalledGms`: filters the list by installed `.xgm`
/// files, adds unlisted collection files, and merges them over the bundled
/// manifest entries.
pub fn installed_gm_entries(
    bundled: Vec<GmEntry>,
    listed: Vec<GmEntry>,
    installed_files: &[String],
) -> Vec<GmEntry> {
    let files: std::collections::BTreeSet<String> = installed_files
        .iter()
        .map(|name| name.to_lowercase())
        .collect();
    let mut downloaded: Vec<GmEntry> = listed
        .into_iter()
        .filter(|entry| files.contains(&gm_xgm_file_name(&entry.gm).to_lowercase()))
        .collect();
    for file in installed_files {
        let lower = file.to_lowercase();
        if !lower.ends_with(".xgm") {
            continue;
        }
        let gm = file[..file.len() - 4].to_owned();
        if downloaded
            .iter()
            .any(|entry| entry.gm.to_lowercase() == gm.to_lowercase())
        {
            continue;
        }
        downloaded.push(GmEntry {
            gm: gm.clone(),
            name: gm,
            file_size: 0,
            games: 0,
            sex: String::new(),
            birth_year: None,
        });
    }
    merge_gm_entries(downloaded, bundled)
}

/// Synchronous form of `loadGmGames`: the caller supplies the text for the
/// capitalised collection filename.
pub fn load_gm_games(
    gm: &str,
    read_text: impl FnOnce(&str) -> Option<String>,
) -> Vec<GmGame> {
    let file_name = gm_collection_file_name(gm);
    read_text(&file_name)
        .map(|text| parse_xgm(&text))
        .unwrap_or_default()
}

pub fn filter_games_by_side<'a>(games: &'a [GmGame], side: GmSide) -> Vec<&'a GmGame> {
    let marker = side.marker();
    games
        .iter()
        .filter(|game| game.color.to_uppercase().contains(marker))
        .collect()
}

pub fn games_matching_moves<'a>(
    games: &'a [GmGame],
    moves: &[String],
) -> Vec<&'a GmGame> {
    games
        .iter()
        .filter(|game| {
            moves
                .iter()
                .enumerate()
                .all(|(ply, mv)| game.moves.get(ply) == Some(mv))
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveFrequency {
    #[serde(rename = "move")]
    pub mv: String,
    pub count: u32,
    pub total: u32,
}

pub fn move_frequency(games: &[GmGame], ply: usize) -> Vec<MoveFrequency> {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    let mut total = 0u32;
    for game in games {
        let Some(mv) = game.moves.get(ply) else {
            continue;
        };
        *counts.entry(mv.clone()).or_default() += 1;
        total += 1;
    }
    let mut out: Vec<MoveFrequency> = counts
        .into_iter()
        .map(|(mv, count)| MoveFrequency { mv, count, total })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.mv.cmp(&b.mv)));
    out
}

pub fn most_common_move(games: &[GmGame], ply: usize) -> Option<String> {
    move_frequency(games, ply).into_iter().next().map(|entry| entry.mv)
}

pub fn random_move(
    games: &[GmGame],
    ply: usize,
    rng: &mut impl FnMut() -> f64,
) -> Option<String> {
    let options: Vec<&str> = games
        .iter()
        .filter_map(|game| game.moves.get(ply).map(String::as_str))
        .filter(|mv| !mv.is_empty())
        .collect();
    if options.is_empty() {
        return None;
    }
    let roll = rng();
    let roll = if roll.is_finite() { roll.clamp(0.0, 1.0) } else { 0.0 };
    let index = ((roll * options.len() as f64).floor() as usize)
        .min(options.len() - 1);
    options.get(index).map(|mv| (*mv).to_owned())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GmRecord {
    pub games: u32,
    pub points: u32,
    pub moves: u32,
    pub hints: u32,
}

pub const EMPTY_GM_RECORD: GmRecord = GmRecord {
    games: 0,
    points: 0,
    moves: 0,
    hints: 0,
};

pub type GmRecords = BTreeMap<String, GmRecord>;

pub fn normalize_gm_records(raw: &Value) -> GmRecords {
    let mut records = GmRecords::new();
    let Some(object) = raw.as_object() else {
        return records;
    };
    let field = |obj: &serde_json::Map<String, Value>, key: &str| {
        obj.get(key)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .map(|value| value.max(0.0).floor().min(f64::from(u32::MAX)) as u32)
            .unwrap_or(0)
    };
    for (gm, value) in object {
        let Some(obj) = value.as_object() else {
            continue;
        };
        records.insert(
            gm.clone(),
            GmRecord {
                games: field(obj, "games"),
                points: field(obj, "points"),
                moves: field(obj, "moves"),
                hints: field(obj, "hints"),
            },
        );
    }
    records
}

pub fn load_gm_records(json: &str) -> GmRecords {
    serde_json::from_str::<Value>(json)
        .map(|value| normalize_gm_records(&value))
        .unwrap_or_default()
}

pub fn save_gm_records(records: &GmRecords) -> String {
    serde_json::to_string(records).unwrap_or_else(|_| "{}".to_owned())
}

pub fn gm_hint_rate(record: &GmRecord) -> u32 {
    if record.moves == 0 {
        0
    } else {
        ((u64::from(record.hints) * 100) as f64 / f64::from(record.moves)).round() as u32
    }
}

pub fn record_gm_move(
    record: &GmRecord,
    already_counted: bool,
    top_move: Option<&str>,
    uci: &str,
) -> GmRecord {
    GmRecord {
        games: record.games + if already_counted { 0 } else { 1 },
        points: record.points + u32::from(top_move == Some(uci)),
        moves: record.moves + 1,
        hints: record.hints,
    }
}

pub fn record_gm_hint(record: &GmRecord) -> GmRecord {
    GmRecord {
        hints: record.hints + 1,
        ..*record
    }
}

pub fn create_drill(pool: Vec<GmGame>, side: GmSide, rng: &mut impl FnMut() -> f64) -> GmDrillState {
    let base = GmDrillState {
        finished: pool.is_empty(),
        pool,
        history: Vec::new(),
        sans: Vec::new(),
        fen: INITIAL_FEN.to_owned(),
        out_of_book: false,
        last_move: None,
        counted: false,
    };
    if side != GmSide::Black {
        return base;
    }
    let Some(reply) = random_move(&base.pool, 0, rng) else {
        return base;
    };
    let Some((fen, san)) = play_uci_san(INITIAL_FEN, &reply) else {
        return base;
    };
    let history = vec![reply.clone()];
    let next_pool: Vec<GmGame> = games_matching_moves(&base.pool, &history)
        .into_iter()
        .cloned()
        .collect();
    GmDrillState {
        pool: next_pool,
        history,
        sans: vec![san],
        fen,
        out_of_book: false,
        finished: false,
        last_move: Some(reply),
        counted: false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmDrillState {
    pub pool: Vec<GmGame>,
    pub history: Vec<String>,
    pub sans: Vec<String>,
    pub fen: String,
    pub out_of_book: bool,
    pub finished: bool,
    pub last_move: Option<String>,
    pub counted: bool,
}

fn play_uci_san(fen: &str, uci: &str) -> Option<(String, String)> {
    let mut pos = GamePosition::from_fen(fen).ok()?;
    let mv = pos.parse_uci(uci).ok()?;
    if !pos.is_legal(mv) {
        return None;
    }
    let san = pos.san(mv);
    pos.play_unchecked(mv);
    Some((pos.to_fen(), san))
}

pub fn after_user_move(
    drill: &GmDrillState,
    uci: &str,
    rng: &mut impl FnMut() -> f64,
) -> Option<GmDrillState> {
    let (played_fen, san) = play_uci_san(&drill.fen, uci)?;
    let mut history = drill.history.clone();
    history.push(uci.to_owned());
    let mut sans = drill.sans.clone();
    sans.push(san);
    let pool: Vec<GmGame> = games_matching_moves(&drill.pool, &history)
        .into_iter()
        .cloned()
        .collect();
    if pool.is_empty() {
        return Some(GmDrillState {
            pool,
            history,
            sans,
            fen: played_fen,
            out_of_book: true,
            finished: false,
            last_move: Some(uci.to_owned()),
            counted: true,
        });
    }
    let Some(reply) = random_move(&pool, history.len(), rng) else {
        return Some(GmDrillState {
            pool,
            history,
            sans,
            fen: played_fen,
            out_of_book: false,
            finished: true,
            last_move: Some(uci.to_owned()),
            counted: true,
        });
    };
    let Some((replied_fen, reply_san)) = play_uci_san(&played_fen, &reply) else {
        return Some(GmDrillState {
            pool: Vec::new(),
            history,
            sans,
            fen: played_fen,
            out_of_book: true,
            finished: false,
            last_move: Some(uci.to_owned()),
            counted: true,
        });
    };
    let mut next_history = history;
    next_history.push(reply.clone());
    let next_pool: Vec<GmGame> = games_matching_moves(&pool, &next_history)
        .into_iter()
        .cloned()
        .collect();
    let finished = !next_pool.is_empty()
        && next_pool
            .iter()
            .all(|game| game.moves.len() <= next_history.len());
    sans.push(reply_san);
    Some(GmDrillState {
        finished,
        pool: next_pool,
        history: next_history,
        sans,
        fen: replied_fen,
        out_of_book: false,
        last_move: Some(reply),
        counted: true,
    })
}

pub fn alternative_moves(drill: &GmDrillState) -> Vec<MoveFrequency> {
    if drill.out_of_book {
        return Vec::new();
    }
    move_frequency(&drill.pool, drill.history.len())
        .into_iter()
        .take(5)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_xpv(moves: &[&str]) -> String {
        let code = |square: &str| -> u8 {
            let bytes = square.as_bytes();
            ((bytes[1] - b'1') * 8 + (bytes[0] - b'a')) + 58
        };
        let mut out = String::new();
        for mv in moves {
            let bytes = mv.as_bytes();
            out.push(code(&String::from_utf8_lossy(&bytes[0..2])) as char);
            out.push(code(&String::from_utf8_lossy(&bytes[2..4])) as char);
            if bytes.len() == 5 {
                out.push(match bytes[4] {
                    b'q' => '2',
                    b'r' => '3',
                    b'b' => '4',
                    b'n' => '5',
                    _ => '1',
                });
            }
        }
        out
    }

    fn game_line(moves: &[&str], color: &str, opponent: &str) -> String {
        format!(
            "{}|Test Open|{}|2020.01.01|C20|1-0|{}",
            encode_xpv(moves),
            opponent,
            color
        )
    }

    #[test]
    fn xpv_and_xgm_parsing() {
        assert_eq!(decode_xpv(&encode_xpv(&["e2e4", "e7e5", "g1f3"])).unwrap(), vec!["e2e4", "e7e5", "g1f3"]);
        assert_eq!(encode_xpv(&["e2e4"]), "FV");
        assert_eq!(decode_xpv("CKph<Cxg;L").unwrap(), vec!["b2b3", "g7g6", "c1b2", "g8f6", "b1c3"]);
        assert_eq!(decode_xpv(&encode_xpv(&["e7e8q", "a2a1n"])).unwrap(), vec!["e7e8q", "a2a1n"]);
        assert!(decode_xpv("F").is_none());
        assert!(decode_xpv("F!").is_none());
        assert!(decode_xpv("FV9").is_none());
        assert!(decode_xpv("2FV").is_none());

        let game = parse_xgm_line(&game_line(&["d2d4", "d7d5"], "B", "Other, Player")).unwrap();
        assert_eq!(game.event, "Test Open");
        assert_eq!(game.opponent, "Other, Player");
        assert_eq!(game.moves, vec!["d2d4", "d7d5"]);
        assert_eq!(game.color, "B");
        let parsed = parse_xgm(
            &[
                game_line(&["e2e4"], "W", "A"),
                "not enough fields|1-0".to_owned(),
                "F!|Event|Opponent|2020|A00|1-0|W".to_owned(),
                String::new(),
                game_line(&["c2c4"], "B", "B"),
            ]
            .join("\n"),
        );
        assert_eq!(
            parsed.iter().map(|g| g.moves[0].as_str()).collect::<Vec<_>>(),
            vec!["e2e4", "c2c4"]
        );
    }

    #[test]
    fn filtering_frequency_and_merging() {
        let games = parse_xgm(
            &[
                game_line(&["e2e4", "e7e5"], "W", "A"),
                game_line(&["e2e4", "e7e5"], "W", "B"),
                game_line(&["e2e4", "c7c5"], "B", "C"),
                game_line(&["d2d4"], "B", "D"),
            ]
            .join("\n"),
        );
        assert_eq!(filter_games_by_side(&games, GmSide::White).len(), 2);
        assert_eq!(filter_games_by_side(&games, GmSide::Black).len(), 2);
        assert_eq!(
            games_matching_moves(&games, &["e2e4".into()]).len(),
            3
        );
        assert_eq!(games_matching_moves(&games, &["e2e4".into(), "c7c5".into()]).len(), 1);
        assert!(games_matching_moves(&games, &["e2e4".into(), "d7d5".into()]).is_empty());
        let freq = move_frequency(&games, 1);
        assert_eq!(freq[0], MoveFrequency { mv: "e7e5".into(), count: 2, total: 3 });
        assert_eq!(freq[1], MoveFrequency { mv: "c7c5".into(), count: 1, total: 3 });
        assert_eq!(most_common_move(&games, 1).as_deref(), Some("e7e5"));
        assert!(most_common_move(&games, 9).is_none());
        assert_eq!(random_move(&games, 1, &mut || 0.0).as_deref(), Some("e7e5"));

        assert_eq!(gm_collection_file_name("tal"), "Tal.xgm");
        assert_eq!(gm_asset_url("Polgarj.xgm"), "/training/gm/Polgarj.xgm");
        let merged = merge_gm_collections(
            vec![GmCollection { gm: "Carlsen".into(), name: "Carlsen, Magnus".into() }],
            vec![
                GmCollection { gm: "carlsen".into(), name: "Old Carlsen entry".into() },
                GmCollection { gm: "Tal".into(), name: "Tal, Mikhail".into() },
            ],
        );
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].gm, "Carlsen");
        assert_eq!(merged[1].gm, "Tal");
    }

    #[test]
    fn drill_pool_history_and_records() {
        let state = create_drill(
            parse_xgm(&game_line(&["e2e4", "e7e5"], "W", "A")),
            GmSide::White,
            &mut || 0.0,
        );
        assert_eq!(state.fen, INITIAL_FEN);
        assert!(!state.finished);
        let next = after_user_move(&state, "e2e4", &mut || 0.0).unwrap();
        assert_eq!(next.history, vec!["e2e4", "e7e5"]);
        assert_eq!(next.sans.len(), 2);
        assert!(next.finished);
        let record = record_gm_move(&EMPTY_GM_RECORD, false, Some("e2e4"), "e2e4");
        assert_eq!(record.games, 1);
        assert_eq!(record.points, 1);
        assert_eq!(record.moves, 1);
        let hinted = record_gm_hint(&record);
        assert_eq!(hinted.hints, 1);
        assert_eq!(gm_hint_rate(&hinted), 100);
        assert!(load_gm_records("bad json").is_empty());
        let records = normalize_gm_records(&serde_json::json!({"r": {"games": 2, "points": 1, "moves": 4, "hints": 1}}));
        assert_eq!(records["r"].games, 2);
        assert_eq!(load_gm_records(&save_gm_records(&records)), records);
    }
    #[test]
    fn installed_entries_merge_listed_and_unlisted_files() {
        let bundled = vec![
            GmEntry { gm: "Carlsen".into(), name: "Carlsen, Magnus".into(), file_size: 10, games: 2, sex: "M".into(), birth_year: Some(1990) },
            GmEntry { gm: "Tal".into(), name: "Tal, Mikhail".into(), file_size: 10, games: 2, sex: "M".into(), birth_year: Some(1936) },
        ];
        let listed = vec![
            GmEntry { gm: "carlsen".into(), name: "Carlsen, Magnus".into(), file_size: 10, games: 2, sex: "M".into(), birth_year: Some(1990) },
            GmEntry { gm: "Tal".into(), name: "Tal, Mikhail".into(), file_size: 10, games: 2, sex: "M".into(), birth_year: Some(1936) },
        ];
        let merged = installed_gm_entries(
            bundled,
            listed,
            &["Carlsen.xgm".to_owned(), "polgarj.XGM".to_owned(), "readme.txt".to_owned()],
        );
        assert_eq!(merged.len(), 3);
        assert!(merged.iter().any(|entry| entry.gm == "polgarj" && entry.games == 0));
        let direct = merge_gm_entries(
            vec![GmEntry { gm: "Carlsen".into(), name: "Carlsen, Magnus".into(), file_size: 10, games: 2, sex: "M".into(), birth_year: Some(1990) }],
            vec![GmEntry { gm: "carlsen".into(), name: "Old".into(), file_size: 10, games: 2, sex: "M".into(), birth_year: Some(1990) }],
        );
        assert_eq!(direct[0].name, "Carlsen, Magnus");
    }

}
