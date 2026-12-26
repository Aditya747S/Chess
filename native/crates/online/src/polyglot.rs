//! Polyglot opening book hashing, move encoding, binary IO and PGN book
//! build/merge/export ported from v0.3.3 `src/utils/polyglot.ts`.
//!
//! The 781 Zobrist random values are copied byte-for-byte from the baseline
//! source file (`data/polyglot_random.txt`).

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use chess_core::shakmaty::attacks::pawn_attacks;
use chess_core::{Color, EnPassantMode, GamePosition, Move, Position, Role, Square, Variant};
use serde::{Deserialize, Serialize};

use crate::error::OnlineError;

const RANDOM_HEX: &str = include_str!("../data/polyglot_random.txt");

static RANDOM: LazyLock<Vec<(u32, u32)>> = LazyLock::new(|| {
    RANDOM_HEX
        .split_whitespace()
        .map(|hex| {
            let hi = u32::from_str_radix(&hex[..8], 16).expect("polyglot random high");
            let lo = u32::from_str_radix(&hex[8..16], 16).expect("polyglot random low");
            (hi, lo)
        })
        .collect()
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolyglotEntry {
    /// 16 lowercase hex digits, big-endian. Sorts like the numeric key.
    pub key: String,
    #[serde(rename = "move")]
    pub r#move: u16,
    pub weight: u32,
    pub learn: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildBookOptions {
    pub min_games: Option<u32>,
    pub min_score: Option<f64>,
    pub uniform: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuiltBook {
    pub entries: Vec<PolyglotEntry>,
    /// FEN of every position seen while building, for PGN export.
    pub positions: BTreeMap<String, String>,
    pub games: u32,
    pub skipped_games: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedPolyglotMove {
    pub from: Square,
    pub to: Square,
    pub promotion: Option<Role>,
}

fn role_index(role: Role) -> u32 {
    match role {
        Role::Pawn => 0,
        Role::Knight => 1,
        Role::Bishop => 2,
        Role::Rook => 3,
        Role::Queen => 4,
        Role::King => 5,
    }
}

fn role_from_polyglot(index: u16) -> Option<Role> {
    match index {
        1 => Some(Role::Knight),
        2 => Some(Role::Bishop),
        3 => Some(Role::Rook),
        4 => Some(Role::Queen),
        _ => None,
    }
}

fn promotion_index(role: Role) -> u16 {
    match role {
        Role::Knight => 1,
        Role::Bishop => 2,
        Role::Rook => 3,
        Role::Queen => 4,
        Role::Pawn | Role::King => 0,
    }
}

/// Polyglot Zobrist key of a position, as 16 lowercase hex digits.
pub fn polyglot_key(pos: &GamePosition) -> String {
    let mut hi = 0u32;
    let mut lo = 0u32;
    let mut xor = |index: usize| {
        let (rhi, rlo) = RANDOM[index];
        hi = (hi ^ rhi) as u32;
        lo = (lo ^ rlo) as u32;
    };
    let board = pos.board();
    for index in 0..64u32 {
        let square = Square::new(index);
        let Some(piece) = board.piece_at(square) else {
            continue;
        };
        let kind = role_index(piece.role) * 2 + if piece.color == Color::White { 1 } else { 0 };
        xor((kind * 64 + index) as usize);
    }
    let white_king = board.king_of(Color::White);
    let black_king = board.king_of(Color::Black);
    for rook in pos.as_position().castles().castling_rights() {
        let Some(color) = board.piece_at(rook).map(|piece| piece.color) else {
            continue;
        };
        let king = if color == Color::White {
            white_king
        } else {
            black_king
        };
        let side = if king.is_some_and(|king| rook.file() > king.file()) {
            0
        } else {
            1
        };
        xor((768 + if color == Color::White { 0 } else { 2 } + side) as usize);
    }
    if let Some(ep) = pos.as_position().ep_square(EnPassantMode::PseudoLegal) {
        let attackers = pawn_attacks(pos.turn().other(), ep);
        let turn = pos.turn();
        let has_pawn = (0..64u32).any(|index| {
            let square = Square::new(index);
            attackers.contains(square)
                && board
                    .piece_at(square)
                    .is_some_and(|piece| piece.color == turn && piece.role == Role::Pawn)
        });
        if has_pawn {
            xor(772 + ep.file().to_u32() as usize);
        }
    }
    if pos.turn() == Color::White {
        xor(780);
    }
    format!("{hi:08x}{lo:08x}")
}

/// Encodes a legal move as a Polyglot move field. Castling is stored as the
/// king moving onto its own rook, promotions use the piece index.
pub fn encode_polyglot_move(pos: &GamePosition, mv: Move) -> Result<u16, OnlineError> {
    let (from, to, promotion) = match mv {
        Move::Normal {
            from,
            to,
            promotion,
            ..
        } => (from, to, promotion),
        Move::EnPassant { from, to } => (from, to, None),
        Move::Castle { king, rook } => (king, rook, None),
        Move::Put { .. } => return Err(OnlineError::PolyglotDropsUnsupported),
    };
    let _ = pos;
    let mut raw = ((from.to_u32() << 6) | to.to_u32()) & 0xffff;
    if let Some(role) = promotion {
        raw |= u32::from(promotion_index(role)) << 12;
    }
    Ok((raw & 0xffff) as u16)
}

fn king_castles_to(color: Color, king_side: bool) -> Square {
    match (color, king_side) {
        (Color::White, true) => Square::G1,
        (Color::White, false) => Square::C1,
        (Color::Black, true) => Square::G8,
        (Color::Black, false) => Square::C8,
    }
}

/// Decodes a Polyglot move field for the given position (matching
/// `decodePolyglotMove`, including king-onto-rook castling notation).
pub fn decode_polyglot_move(pos: &GamePosition, raw: u16) -> Option<DecodedPolyglotMove> {
    if raw == 0 {
        return None;
    }
    let to_index = (raw & 0x3f) as u32;
    let from_index = ((raw >> 6) & 0x3f) as u32;
    let from = Square::new(from_index);
    let to = Square::new(to_index);
    let piece = pos.piece_at(from);
    let target = pos.piece_at(to);
    if let (Some(piece), Some(target)) = (piece, target) {
        if piece.role == Role::King && target.role == Role::Rook && target.color == piece.color {
            let king_side = to.file() >= from.file();
            return Some(DecodedPolyglotMove {
                from,
                to: king_castles_to(piece.color, king_side),
                promotion: None,
            });
        }
    }
    let promotion = role_from_polyglot((raw >> 12) & 0x7);
    Some(DecodedPolyglotMove {
        from,
        to,
        promotion,
    })
}

/// Resolves a raw Polyglot move to the legal `Move` in `pos` (handles castling,
/// en passant and promotions).
pub fn decode_polyglot_legal_move(pos: &GamePosition, raw: u16) -> Option<Move> {
    if raw == 0 {
        return None;
    }
    let raw_to = Square::new((raw & 0x3f) as u32);
    let raw_from = Square::new(((raw >> 6) & 0x3f) as u32);
    let piece = pos.piece_at(raw_from);
    let target = pos.piece_at(raw_to);
        if let (Some(piece), Some(target)) = (piece, target) {
        if piece.role == Role::King && target.role == Role::Rook && target.color == piece.color {
            return pos.legal_moves().iter().copied().find(|mv| {
                matches!(mv, Move::Castle { king, rook } if *king == raw_from && *rook == raw_to)
            });
        }
    }
    let promotion = role_from_polyglot((raw >> 12) & 0x7);
    pos.legal_moves().iter().copied().find(|mv| {
        mv.from() == Some(raw_from)
            && mv.to() == raw_to
            && mv.promotion() == promotion
    })
}

fn key_from_bytes(bytes: &[u8], offset: usize) -> String {
    let mut key = String::with_capacity(16);
    for index in 0..8 {
        key.push_str(&format!("{:02x}", bytes[offset + index]));
    }
    key
}

/// Reads a `.bin` book. Rejects sizes that are not a multiple of 16 bytes.
pub fn read_polyglot_book(data: &[u8]) -> Result<Vec<PolyglotEntry>, OnlineError> {
    if data.len() % 16 != 0 {
        return Err(OnlineError::InvalidPolyglotBook {
            detail: "Invalid Polyglot book: file size must be a multiple of 16 bytes".to_owned(),
        });
    }
    let mut entries = Vec::with_capacity(data.len() / 16);
    let mut offset = 0usize;
    while offset < data.len() {
        entries.push(PolyglotEntry {
            key: key_from_bytes(data, offset),
            r#move: u16::from_be_bytes([data[offset + 8], data[offset + 9]]),
            weight: u16::from_be_bytes([data[offset + 10], data[offset + 11]]) as u32,
            learn: u32::from_be_bytes([
                data[offset + 12],
                data[offset + 13],
                data[offset + 14],
                data[offset + 15],
            ]),
        });
        offset += 16;
    }
    Ok(entries)
}

fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn compare_entries(a: &PolyglotEntry, b: &PolyglotEntry) -> std::cmp::Ordering {
    a.key
        .cmp(&b.key)
        .then_with(|| b.weight.cmp(&a.weight))
        .then_with(|| a.r#move.cmp(&b.r#move))
}

/// Writes entries as `.bin`, sorted by key. Weights are clamped to 16 bits.
pub fn write_polyglot_book(entries: &[PolyglotEntry]) -> Vec<u8> {
    let mut sorted: Vec<PolyglotEntry> = entries.to_vec();
    sorted.sort_by(compare_entries);
    let mut bytes = Vec::with_capacity(sorted.len() * 16);
    for entry in sorted {
        for index in 0..8 {
            let start = index * 2;
            let byte = entry
                .key
                .get(start..start + 2)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                .unwrap_or(0);
            bytes.push(byte);
        }
        bytes.extend_from_slice(&(entry.r#move & 0xffff).to_be_bytes());
        let weight = js_round(entry.weight as f64).clamp(0.0, 65535.0) as u16;
        bytes.extend_from_slice(&weight.to_be_bytes());
        bytes.extend_from_slice(&entry.learn.to_be_bytes());
    }
    bytes
}

/// Sums the weights of entries with the same key and move.
pub fn dedupe_entries(entries: &[PolyglotEntry]) -> Vec<PolyglotEntry> {
    let mut order: Vec<String> = Vec::new();
    let mut merged: HashMap<String, PolyglotEntry> = HashMap::new();
    for entry in entries {
        let id = format!("{}:{}", entry.key, entry.r#move);
        if let Some(current) = merged.get_mut(&id) {
            current.weight = current.weight.saturating_add(entry.weight);
        } else {
            order.push(id.clone());
            merged.insert(id, entry.clone());
        }
    }
    let mut out: Vec<PolyglotEntry> = order
        .into_iter()
        .filter_map(|id| merged.remove(&id))
        .collect();
    out.sort_by(compare_entries);
    out
}

fn scale_weights(entries: &[PolyglotEntry]) -> Vec<PolyglotEntry> {
    let max = entries.iter().map(|entry| entry.weight).max().unwrap_or(0);
    let factor = if max > 0xffff {
        65535.0 / max as f64
    } else {
        1.0
    };
    entries
        .iter()
        .map(|entry| {
            let mut entry = entry.clone();
            entry.weight = if entry.weight > 0 {
                let scaled = js_round(entry.weight as f64 * factor);
                scaled.clamp(1.0, 65535.0) as u32
            } else {
                0
            };
            entry
        })
        .collect()
}

/// Merges books, summing weights (or making every move equal when uniform).
pub fn merge_books(books: &[Vec<PolyglotEntry>], uniform: bool) -> Vec<PolyglotEntry> {
    let flat: Vec<PolyglotEntry> = books
        .iter()
        .flat_map(|book| book.iter().cloned())
        .collect();
    let mut merged = dedupe_entries(&flat);
    if uniform {
        for entry in merged.iter_mut() {
            entry.weight = 1;
        }
        // dedupe_entries sorts key/weight/move; weight change keeps key/move.
        merged.sort_by(compare_entries);
    }
    scale_weights(&merged)
}

/// Builds a book from PGN games. Each legal move increments its
/// (position, move) weight by one game; optional filters drop rare moves and
/// weak scores.
pub fn build_book(pgns: &[String], options: &BuildBookOptions) -> BuiltBook {
    let min_games = options.min_games.unwrap_or(1);
    let min_score = options.min_score.unwrap_or(0.0);
    let uniform = options.uniform.unwrap_or(false);
    let mut stats: HashMap<String, (String, u16, u32, f64)> = HashMap::new();
    let mut stat_order: Vec<String> = Vec::new();
    let mut positions: BTreeMap<String, String> = BTreeMap::new();
    let mut games = 0u32;
    let mut skipped_games = 0u32;

    for text in pgns {
        let parsed = match chess_core::parse_pgn(text) {
            Ok(games) => games,
            Err(_) => {
                skipped_games += 1;
                continue;
            }
        };
        for game in parsed {
            if game.variant != Variant::Standard {
                skipped_games += 1;
                continue;
            }
            let mut pos = game.node(chess_core::GameTree::ROOT).pos.clone();
            let result = game.header("Result").unwrap_or("*");
            let white_score: f64 = match result {
                "1-0" => 1.0,
                "0-1" => 0.0,
                _ => 0.5,
            };
            let mut played = false;
            for node_id in game.mainline() {
                let key = polyglot_key(&pos);
                positions
                    .entry(key.clone())
                    .or_insert_with(|| pos.to_fen());
                let Some(mv) = game.node(node_id).mv else {
                    break;
                };
                if matches!(mv, Move::Put { .. }) {
                    break;
                }
                let Ok(raw) = encode_polyglot_move(&pos, mv) else {
                    break;
                };
                let id = format!("{key}:{raw}");
                let side_score = if pos.turn() == Color::White {
                    white_score
                } else {
                    1.0 - white_score
                };
                if let Some(current) = stats.get_mut(&id) {
                    current.2 = current.2.saturating_add(1);
                    current.3 += side_score;
                } else {
                    stat_order.push(id.clone());
                    stats.insert(id, (key, raw, 1, side_score));
                }
                let _ = pos.play(mv);
                played = true;
            }
            if played {
                games += 1;
            } else {
                skipped_games += 1;
            }
        }
    }

    let mut entries: Vec<PolyglotEntry> = Vec::new();
    for id in stat_order {
        let Some((key, mv, count, score)) = stats.get(&id) else {
            continue;
        };
        if *count < min_games {
            continue;
        }
        if min_score > 0.0 && (score / *count as f64) * 100.0 < min_score {
            continue;
        }
        entries.push(PolyglotEntry {
            key: key.clone(),
            r#move: *mv,
            weight: if uniform { 1 } else { *count },
            learn: 0,
        });
    }
    entries.sort_by(compare_entries);
    let entries = scale_weights(&entries);
    BuiltBook {
        entries,
        positions,
        games,
        skipped_games,
    }
}

/// Turns book moves into a PGN of one game per position. Positions without a
/// known FEN (hidden `bookToPgn`) are skipped.
pub fn book_to_pgn(
    entries: &[PolyglotEntry],
    positions: &BTreeMap<String, String>,
) -> (String, usize) {
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<&PolyglotEntry>> = HashMap::new();
    for entry in entries {
        if !groups.contains_key(&entry.key) {
            order.push(entry.key.clone());
        }
        groups.entry(entry.key.clone()).or_default().push(entry);
    }
    let mut games: Vec<String> = Vec::new();
    let mut skipped = 0usize;
    for key in order {
        let Some(group) = groups.remove(&key) else {
            continue;
        };
        let group_len = group.len();
        let Some(fen) = positions.get(&key) else {
            skipped += group_len;
            continue;
        };
        let Ok(pos) = GamePosition::from_fen(fen) else {
            skipped += group_len;
            continue;
        };
        let mut sorted = group;
        sorted.sort_by(|a, b| b.weight.cmp(&a.weight));
        let mut sans: Vec<String> = Vec::new();
        for entry in sorted {
            if let Some(mv) = decode_polyglot_legal_move(&pos, entry.r#move) {
                sans.push(pos.san(mv));
            }
        }
        if sans.is_empty() {
            skipped += group_len;
            continue;
        }
        let prefix = if pos.turn() == Color::White {
            format!("{}. ", pos.fullmoves())
        } else {
            format!("{}... ", pos.fullmoves())
        };
        let mut line = format!("{prefix}{}", sans[0]);
        for san in &sans[1..] {
            line.push_str(&format!(" ({prefix}{san})"));
        }
        games.push(format!(
            "[Event \"Polyglot book\"]\n[FEN \"{fen}\"]\n[SetUp \"1\"]\n\n{line} *\n"
        ));
    }
    (games.join("\n"), skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    const START_KEY: &str = "463b96181691fc9c";
    const E4: u16 = (12 << 6) | 28;
    const D4: u16 = (11 << 6) | 27;

    fn start() -> GamePosition {
        GamePosition::start(Variant::Standard)
    }

    fn play_sans(sans: &[&str]) -> GamePosition {
        let mut pos = start();
        for san in sans {
            pos.play_san(san).unwrap();
        }
        pos
    }

    fn entry(key: &str, mv: u16, weight: u32) -> PolyglotEntry {
        PolyglotEntry {
            key: key.to_owned(),
            r#move: mv,
            weight,
            learn: 0,
        }
    }

    #[test]
    fn hashes_published_start_and_e4_keys() {
        assert_eq!(polyglot_key(&start()), START_KEY);
        let e4 = play_sans(&["e4"]);
        assert_eq!(polyglot_key(&e4), "823c9b50fd114196");
    }

    #[test]
    fn hashes_ep_only_when_a_capture_is_available() {
        let no_capture = play_sans(&["e4", "d5"]);
        assert_eq!(polyglot_key(&no_capture), "0756b94461c50fb0");
        let capture = play_sans(&["e4", "Nf6", "e5", "d5"]);
        let mut no_ep = play_sans(&["e4", "Nf6", "e5"]);
        no_ep.play_san("d5").unwrap();
        let no_ep_fen = "rnbqkb1r/ppp1pppp/5n2/3pP3/8/8/PPPP1PPP/RNBQKBNR w KQkq - 0 3";
        let no_ep_pos = GamePosition::from_fen(no_ep_fen).unwrap();
        assert_ne!(polyglot_key(&capture), polyglot_key(&no_ep_pos));
        let _ = no_ep;
    }

    #[test]
    fn encodes_and_decodes_normal_castling_and_promotion_moves() {
        let pos = start();
        let mv = pos.parse_san("e4").unwrap();
        let raw = encode_polyglot_move(&pos, mv).unwrap();
        assert_eq!(raw, E4);
        let decoded = decode_polyglot_move(&pos, E4).unwrap();
        assert_eq!(decoded.from, Square::E2);
        assert_eq!(decoded.to, Square::E4);
        assert_eq!(decoded.promotion, None);

        let castle_pos = play_sans(&["e4", "e5", "Nf3", "Nc6", "Bc4", "Bc5"]);
        let castle = castle_pos.parse_san("O-O").unwrap();
        let raw = encode_polyglot_move(&castle_pos, castle).unwrap();
        assert_eq!(raw, (4 << 6) | 7);
        let decoded = decode_polyglot_move(&castle_pos, raw).unwrap();
        assert_eq!(decoded.from, Square::E1);
        assert_eq!(decoded.to, Square::G1);
        assert!(decode_polyglot_legal_move(&castle_pos, raw).is_some());

        let promo_pos =
            GamePosition::from_fen("8/P7/8/8/8/8/8/K6k w - - 0 1").unwrap();
        let promo = Move::Normal {
            role: Role::Pawn,
            from: Square::A7,
            to: Square::A8,
            capture: None,
            promotion: Some(Role::Queen),
        };
        let raw = encode_polyglot_move(&promo_pos, promo).unwrap();
        assert_eq!(raw, (48 << 6) | 56 | (4 << 12));
        let decoded = decode_polyglot_move(&promo_pos, raw).unwrap();
        assert_eq!(decoded.promotion, Some(Role::Queen));
    }

    #[test]
    fn reads_and_writes_binary_layout_big_endian() {
        let fixture: [u8; 16] = [
            0x46, 0x3b, 0x96, 0x18, 0x16, 0x91, 0xfc, 0x9c, 0x03, 0x1c, 0x00, 0x64, 0x00, 0x00,
            0x00, 0x07,
        ];
        let entries = read_polyglot_book(&fixture).unwrap();
        let mut expected = entry(START_KEY, E4, 100);
        expected.learn = 7;
        assert_eq!(entries, vec![expected]);
        let mut written = write_polyglot_book(&entries);
        assert_eq!(written, fixture);
        assert!(read_polyglot_book(&[0u8; 15]).is_err());
        written.clear();

        let mut fixture_entries = vec![entry(START_KEY, E4, 100), entry(START_KEY, D4, 50)];
        fixture_entries[0].learn = 7;
        let bytes = write_polyglot_book(&fixture_entries);
        assert_eq!(bytes.len(), 32);
        assert_eq!(read_polyglot_book(&bytes).unwrap(), fixture_entries);
    }

    #[test]
    fn dedupes_and_merges_books() {
        let merged = dedupe_entries(&[
            entry(START_KEY, E4, 2),
            entry(START_KEY, E4, 3),
            entry(START_KEY, D4, 1),
        ]);
        assert_eq!(
            merged,
            vec![entry(START_KEY, E4, 5), entry(START_KEY, D4, 1)]
        );
        let a = vec![entry(START_KEY, E4, 2), entry(START_KEY, D4, 1)];
        let b = vec![entry(START_KEY, E4, 3), entry("0000000000000001", E4, 1)];
        let merged = merge_books(&[a.clone(), b.clone()], false);
        assert_eq!(
            merged
                .iter()
                .find(|e| e.key == START_KEY && e.r#move == E4)
                .unwrap()
                .weight,
            5
        );
        assert_eq!(merged.len(), 3);
        let uniform = merge_books(&[a, b], true);
        assert_eq!(uniform.iter().map(|e| e.weight).collect::<Vec<_>>(), vec![1, 1, 1]);
    }

    #[test]
    fn builds_book_and_exports_pgn() {
        let games = vec![
            "[Result \"1-0\"]\n1. e4 e5 2. Nf3 *".to_owned(),
            "[Result \"0-1\"]\n1. e4 c5 2. Nf3 *".to_owned(),
            "[Result \"1/2-1/2\"]\n1. d4 d5 *".to_owned(),
        ];
        let book = build_book(&games, &BuildBookOptions::default());
        let at_start: Vec<&PolyglotEntry> = book
            .entries
            .iter()
            .filter(|e| e.key == START_KEY)
            .collect();
        assert_eq!(
            at_start
                .iter()
                .find(|e| e.r#move == E4)
                .unwrap()
                .weight,
            2
        );
        assert_eq!(
            at_start
                .iter()
                .find(|e| e.r#move == D4)
                .unwrap()
                .weight,
            1
        );
        assert_eq!(book.games, 3);
        assert!(book.positions.get(START_KEY).unwrap().contains("rnbqkbnr"));
        let filtered = build_book(
            &games,
            &BuildBookOptions {
                min_games: Some(2),
                ..Default::default()
            },
        );
        let moves: Vec<u16> = filtered
            .entries
            .iter()
            .filter(|e| e.key == START_KEY)
            .map(|e| e.r#move)
            .collect();
        assert_eq!(moves, vec![E4]);
        let score_filtered = build_book(
            &games,
            &BuildBookOptions {
                min_score: Some(60.0),
                ..Default::default()
            },
        );
        assert!(!score_filtered
            .entries
            .iter()
            .any(|e| e.key == START_KEY));
        let uniform = build_book(
            &games,
            &BuildBookOptions {
                uniform: Some(true),
                ..Default::default()
            },
        );
        let weights: Vec<u32> = uniform
            .entries
            .iter()
            .filter(|e| e.key == START_KEY)
            .map(|e| e.weight)
            .collect();
        assert_eq!(weights, vec![1, 1]);
        let (pgn, skipped) = book_to_pgn(&book.entries, &book.positions);
        assert_eq!(skipped, 0);
        assert!(pgn.contains(&format!("[FEN \"{}\"]", book.positions.get(START_KEY).unwrap())));
        assert!(pgn.contains("1. e4 (1. d4)"));
    }
}
