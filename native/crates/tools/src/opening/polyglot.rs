//! Polyglot opening book implementation ported from `src/utils/polyglot.ts`
//! (v0.3.3): Zobrist hashing, move encoding/decoding, `.bin` IO, book merging,
//! PGN-to-book building and PGN export.

use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::path::Path;
use std::ops::ControlFlow;

use chess_core::shakmaty::attacks::pawn_attacks;
use chess_core::{
    CastlingMode, CastlingSide, Chess, Color, EnPassantMode, Move, Piece, Position, Role, Square,
};
use pgn_reader::{RawTag, Reader, SanPlus, Skip, Visitor};
use serde::{Deserialize, Serialize};
use shakmaty::fen::Fen;
use shakmaty::FromSetup;

use crate::error::{Result as ToolsResult, ToolsError};

use super::zobrist::RANDOM;

/// Polyglot book entry: 64-bit Zobrist key as 16 lowercase hex digits
/// (big-endian), 16-bit move, weight and 32-bit learn value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolyglotEntry {
    pub key: String,
    #[serde(rename = "move")]
    pub r#move: u16,
    pub weight: u32,
    pub learn: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildBookOptions {
    pub min_games: Option<u32>,
    pub min_score: Option<f64>,
    pub uniform: Option<bool>,
}

impl BuildBookOptions {
    pub fn min_games(&self) -> u32 {
        self.min_games.unwrap_or(1)
    }

    pub fn min_score(&self) -> f64 {
        self.min_score.unwrap_or(0.0)
    }

    pub fn uniform(&self) -> bool {
        self.uniform.unwrap_or(false)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltBook {
    pub entries: Vec<PolyglotEntry>,
    /// FEN of every position seen while building, for PGN export.
    pub positions: BTreeMap<String, String>,
    pub games: u32,
    pub skipped_games: u32,
}

/// A decoded Polyglot move in the shape of the TS `NormalMove` (`to` is the
/// king destination for castling, matching `chessops`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodedPolyglotMove {
    pub from: u8,
    pub to: u8,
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

fn promotion_index(role: Role) -> u16 {
    match role {
        Role::Knight => 1,
        Role::Bishop => 2,
        Role::Rook => 3,
        Role::Queen => 4,
        _ => 0,
    }
}

fn promotion_role(index: u16) -> Option<Role> {
    match index {
        1 => Some(Role::Knight),
        2 => Some(Role::Bishop),
        3 => Some(Role::Rook),
        4 => Some(Role::Queen),
        _ => None,
    }
}

/// Parses a FEN as standard chess, returning `None` for invalid/illegal
/// positions (matching `positionFromFen` with default rules).
pub fn parse_standard_chess(fen: &str) -> Option<Chess> {
    let parsed: Fen = fen.trim().parse().ok()?;
    Chess::from_setup(parsed.into_setup(), CastlingMode::Standard).ok()
}

/// Polyglot Zobrist key of a position, as 16 lowercase hex digits.
pub fn polyglot_key(pos: &Chess) -> String {
    let mut hi: u32 = 0;
    let mut lo: u32 = 0;
    let mut xor = |index: usize| {
        let value = RANDOM[index];
        hi ^= (value >> 32) as u32;
        lo ^= value as u32;
    };

    let board = pos.board();
    for square in board.occupied() {
        let Some(piece) = board.piece_at(square) else {
            continue;
        };
        let kind = role_index(piece.role) * 2 + if piece.color == Color::White { 1 } else { 0 };
        xor((kind * 64 + square.to_u32()) as usize);
    }

    let white_king = board.king_of(Color::White);
    let black_king = board.king_of(Color::Black);
    for rook in pos.castles().castling_rights() {
        let Some(color) = board.piece_at(rook).map(|p| p.color) else {
            continue;
        };
        let king_square = match color {
            Color::White => white_king,
            Color::Black => black_king,
        };
        let side = if king_square.is_some_and(|king| rook.file() > king.file()) {
            0
        } else {
            1
        };
        xor(768 + if color == Color::White { 0 } else { 2 } + side);
    }

    if let Some(ep_square) = pos.ep_square(EnPassantMode::PseudoLegal) {
        let attackers = pawn_attacks(pos.turn().other(), ep_square);
        let pawns = board.by_piece(Piece {
            color: pos.turn(),
            role: Role::Pawn,
        });
        if (attackers & pawns).any() {
            xor(772 + ep_square.file().to_u32() as usize);
        }
    }

    if pos.turn() == Color::White {
        xor(780);
    }

    format!("{hi:08x}{lo:08x}")
}

/// Encodes a legal move as the Polyglot move field. Castling is stored as the
/// king moving onto its own rook; promotions use the piece index.
pub fn encode_polyglot_move(pos: &Chess, mv: Move) -> ToolsResult<u16> {
    if matches!(mv, Move::Put { .. }) {
        return Err(ToolsError::message(
            "Polyglot books do not support drops",
        ));
    }
    let from = mv
        .from()
        .ok_or_else(|| ToolsError::Polyglot("move has no origin".to_owned()))?;
    let to = mv.to();
    let _ = pos;
    let mut raw = ((from.to_u32() & 0x3f) << 6) | (to.to_u32() & 0x3f);
    if let Some(promotion) = mv.promotion() {
        raw |= u32::from(promotion_index(promotion)) << 12;
    }
    Ok((raw & 0xffff) as u16)
}

/// Decodes a Polyglot move field for a position. Castling resolves to the
/// king's destination square, matching the TS/chessops `NormalMove` shape.
pub fn decode_polyglot_move(pos: &Chess, raw: u16) -> Option<DecodedPolyglotMove> {
    if raw == 0 {
        return None;
    }
    let to = (raw & 0x3f) as u32;
    let from = ((raw >> 6) & 0x3f) as u32;
    if from >= 64 || to >= 64 {
        return None;
    }
    let from_sq = Square::new(from);
    let to_sq = Square::new(to);
    let piece = pos.board().piece_at(from_sq);
    let target = pos.board().piece_at(to_sq);
    if let (Some(piece), Some(target)) = (piece, target)
        && piece.role == Role::King
        && target.role == Role::Rook
        && target.color == piece.color
    {
        let side = if to_sq.file() < from_sq.file() {
            CastlingSide::QueenSide
        } else {
            CastlingSide::KingSide
        };
        return Some(DecodedPolyglotMove {
            from: from as u8,
            to: side.king_to(piece.color).to_u32() as u8,
            promotion: None,
        });
    }
    let promotion = promotion_role((raw >> 12) & 0x7);
    Some(DecodedPolyglotMove {
        from: from as u8,
        to: to as u8,
        promotion,
    })
}

/// Decodes a Polyglot move into a legal shakmaty move for `pos`.
pub fn decode_polyglot_move_to_chess(pos: &Chess, raw: u16) -> Option<Move> {
    if raw == 0 {
        return None;
    }
    let to = Square::new((raw & 0x3f) as u32);
    let from = Square::new(((raw >> 6) & 0x3f) as u32);
    let piece = pos.board().piece_at(from);
    let target = pos.board().piece_at(to);
    if let (Some(piece), Some(target)) = (piece, target)
        && piece.role == Role::King
        && target.role == Role::Rook
        && target.color == piece.color
    {
        let castle = Move::Castle { king: from, rook: to };
        if pos.is_legal(castle) {
            return Some(castle);
        }
    }
    let decoded = decode_polyglot_move(pos, raw)?;
    let from = Square::new(decoded.from as u32);
    let to = Square::new(decoded.to as u32);
    pos.legal_moves().iter().copied().find(|mv| {
        mv.from() == Some(from) && mv.to() == to && mv.promotion() == decoded.promotion
    })
}

fn key_from_bytes(bytes: &[u8], offset: usize) -> String {
    let mut key = String::with_capacity(16);
    for byte in &bytes[offset..offset + 8] {
        use std::fmt::Write as _;
        let _ = write!(key, "{byte:02x}");
    }
    key
}

/// Reads a `.bin` book. Fails when the size is not a multiple of 16 bytes.
pub fn read_polyglot_book(data: &[u8]) -> ToolsResult<Vec<PolyglotEntry>> {
    if data.len() % 16 != 0 {
        return Err(ToolsError::Polyglot(
            "file size must be a multiple of 16 bytes".to_owned(),
        ));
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

fn compare_entries(a: &PolyglotEntry, b: &PolyglotEntry) -> std::cmp::Ordering {
    a.key
        .cmp(&b.key)
        .then_with(|| b.weight.cmp(&a.weight))
        .then_with(|| a.r#move.cmp(&b.r#move))
}

fn write_key(key: &str, out: &mut [u8]) {
    for (index, slot) in out.iter_mut().enumerate() {
        let start = index * 2;
        let value = key
            .get(start..start + 2)
            .and_then(|part| u8::from_str_radix(part, 16).ok())
            .unwrap_or(0);
        *slot = value;
    }
}

/// Writes entries as `.bin`, sorted by key. Weights are clamped to 16 bits.
pub fn write_polyglot_book(entries: &[PolyglotEntry]) -> Vec<u8> {
    let mut sorted = entries.to_vec();
    sorted.sort_by(compare_entries);
    let mut bytes = Vec::with_capacity(sorted.len() * 16);
    for entry in &sorted {
        let mut key_bytes = [0u8; 8];
        write_key(&entry.key, &mut key_bytes);
        bytes.extend_from_slice(&key_bytes);
        bytes.extend_from_slice(&entry.r#move.to_be_bytes());
        let weight = (entry.weight as f64).round().clamp(0.0, 65535.0) as u16;
        bytes.extend_from_slice(&weight.to_be_bytes());
        bytes.extend_from_slice(&entry.learn.to_be_bytes());
    }
    bytes
}

/// Sums the weights of entries with the same key and move.
pub fn dedupe_entries(entries: &[PolyglotEntry]) -> Vec<PolyglotEntry> {
    let mut merged: HashMap<String, PolyglotEntry> = HashMap::new();
    for entry in entries {
        let id = format!("{}:{}", entry.key, entry.r#move);
        if let Some(current) = merged.get_mut(&id) {
            current.weight = current.weight.saturating_add(entry.weight);
        } else {
            merged.insert(id, entry.clone());
        }
    }
    let mut out: Vec<PolyglotEntry> = merged.into_values().collect();
    out.sort_by(compare_entries);
    out
}

fn scale_weights(entries: &[PolyglotEntry]) -> Vec<PolyglotEntry> {
    let max = entries.iter().map(|entry| entry.weight).max().unwrap_or(0);
    let factor = if max > 0xffff {
        0xffff as f64 / max as f64
    } else {
        1.0
    };
    entries
        .iter()
        .map(|entry| {
            let weight = if entry.weight > 0 {
                ((entry.weight as f64 * factor).round()).clamp(1.0, 65535.0) as u32
            } else {
                0
            };
            PolyglotEntry {
                weight,
                ..entry.clone()
            }
        })
        .collect()
}

/// Merges books, summing weights (or making every move equal when uniform).
pub fn merge_books(books: &[Vec<PolyglotEntry>], uniform: bool) -> Vec<PolyglotEntry> {
    let all: Vec<PolyglotEntry> = books.iter().flatten().cloned().collect();
    let merged = dedupe_entries(&all);
    if !uniform {
        return scale_weights(&merged);
    }
    let mut by_key: BTreeMap<String, Vec<PolyglotEntry>> = BTreeMap::new();
    for entry in merged {
        by_key.entry(entry.key.clone()).or_default().push(entry);
    }
    let uniform_entries: Vec<PolyglotEntry> = by_key
        .into_values()
        .flatten()
        .map(|entry| PolyglotEntry { weight: 1, ..entry })
        .collect();
    scale_weights(&uniform_entries)
}

// ------------------------------------------------------------------ PGN parsing

struct BookGame {
    headers: BTreeMap<String, String>,
    sans: Vec<SanPlus>,
}

struct BookCollector;

// Tags and movetext both need to reach end_game; use a single collector type
// carrying the parsed game so Reader::read_game can return it.
impl Visitor for BookCollector {
    type Tags = BTreeMap<String, String>;
    type Movetext = BookGame;
    type Output = BookGame;

    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Continue(BTreeMap::new())
    }

    fn tag(
        &mut self,
        tags: &mut Self::Tags,
        key: &[u8],
        value: RawTag<'_>,
    ) -> ControlFlow<Self::Output> {
        tags.insert(
            String::from_utf8_lossy(key).into_owned(),
            value.decode_utf8_lossy().into_owned(),
        );
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, tags: Self::Tags) -> ControlFlow<Self::Output, Self::Movetext> {
        ControlFlow::Continue(BookGame {
            headers: tags,
            sans: Vec::new(),
        })
    }

    fn san(
        &mut self,
        movetext: &mut Self::Movetext,
        san: SanPlus,
    ) -> ControlFlow<Self::Output> {
        movetext.sans.push(san);
        ControlFlow::Continue(())
    }

    fn begin_variation(
        &mut self,
        _movetext: &mut Self::Movetext,
    ) -> ControlFlow<Self::Output, Skip> {
        ControlFlow::Continue(Skip(true))
    }

    fn end_game(&mut self, movetext: Self::Movetext) -> Self::Output {
        movetext
    }
}

fn variant_is_chess(header: Option<&str>) -> bool {
    let Some(header) = header else {
        return true;
    };
    match header.trim().to_lowercase().as_str() {
        "" | "chess" | "chess960" | "chess 960" | "standard" | "from position" | "classical"
        | "normal" | "fischerandom" | "fischerrandom" | "fischer random" | "wild/0"
        | "wild/1" | "wild/2" | "wild/3" | "wild/4" | "wild/5" | "wild/6" | "wild/7"
        | "wild/8" | "wild/8a" => true,
        _ => false,
    }
}

fn starting_position(game: &BookGame) -> Option<Chess> {
    if !variant_is_chess(game.headers.get("Variant").map(String::as_str)) {
        return None;
    }
    match game.headers.get("FEN") {
        Some(fen) => {
            let parsed: Fen = fen.parse().ok()?;
            let setup = parsed.into_setup();
            Chess::from_setup(setup.clone(), CastlingMode::detect(&setup)).ok()
        }
        None => Some(Chess::default()),
    }
}

/// Streaming PGN-to-book accumulator: one game is parsed and applied at a time
/// so a large PGN does not need to be materialized as game trees.
#[derive(Default)]
pub struct BookBuilder {
    stats: HashMap<String, (String, u16, u32, f64)>,
    positions: BTreeMap<String, String>,
    games: u32,
    skipped_games: u32,
}

impl BookBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn games(&self) -> u32 {
        self.games
    }

    pub fn skipped_games(&self) -> u32 {
        self.skipped_games
    }

    fn process_game(&mut self, game: BookGame) {
        let Some(mut pos) = starting_position(&game) else {
            self.skipped_games = self.skipped_games.saturating_add(1);
            return;
        };
        let result = game
            .headers
            .get("Result")
            .map(String::as_str)
            .unwrap_or("*");
        let white_score = match result {
            "1-0" => 1.0,
            "0-1" => 0.0,
            _ => 0.5,
        };
        let mut played = false;

        for san_plus in game.sans {
            let key = polyglot_key(&pos);
            if !self.positions.contains_key(&key) {
                self.positions.insert(
                    key.clone(),
                    Fen::from_position(&pos, EnPassantMode::Legal).to_string(),
                );
            }
            let Ok(mv) = san_plus.san.to_move(&pos) else {
                break;
            };
            if matches!(mv, Move::Put { .. }) {
                break;
            }
            let raw = match encode_polyglot_move(&pos, mv) {
                Ok(raw) => raw,
                Err(_) => break,
            };
            let id = format!("{key}:{raw}");
            let side_score = if pos.turn() == Color::White {
                white_score
            } else {
                1.0 - white_score
            };
            if let Some((_, _, count, score)) = self.stats.get_mut(&id) {
                *count = count.saturating_add(1);
                *score += side_score;
            } else {
                self.stats.insert(id, (key, raw, 1, side_score));
            }
            pos.play_unchecked(mv);
            played = true;
        }

        if played {
            self.games = self.games.saturating_add(1);
        } else {
            self.skipped_games = self.skipped_games.saturating_add(1);
        }
    }

    /// Parses all games of one PGN text, one game at a time.
    pub fn add_pgn(&mut self, text: &str) -> bool {
        let mut reader = Reader::new(Cursor::new(text.as_bytes()));
        let mut visitor = BookCollector;
        loop {
            match reader.read_game(&mut visitor) {
                Ok(Some(game)) => self.process_game(game),
                Ok(None) => return true,
                Err(_) => {
                    self.skipped_games = self.skipped_games.saturating_add(1);
                    return false;
                }
            }
        }
    }

    pub fn finish(&self, options: &BuildBookOptions) -> BuiltBook {
        let min_games = options.min_games();
        let min_score = options.min_score();
        let uniform = options.uniform();
        let mut entries: Vec<PolyglotEntry> = Vec::new();
        for (_, (key, mv, count, score)) in &self.stats {
            if *count < min_games {
                continue;
            }
            if min_score > 0.0 && (*score / *count as f64) * 100.0 < min_score {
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
        BuiltBook {
            entries: scale_weights(&entries),
            positions: self.positions.clone(),
            games: self.games,
            skipped_games: self.skipped_games,
        }
    }
}

/// Build a book from in-memory PGN games. Each legal mainline move increments
/// its (position, move) weight by one; optional filters drop rare moves and
/// weak scores.
pub fn build_book(pgns: &[String], options: &BuildBookOptions) -> BuiltBook {
    let mut builder = BookBuilder::new();
    for text in pgns {
        builder.add_pgn(text);
    }
    builder.finish(options)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookPgn {
    pub pgn: String,
    pub skipped: usize,
}

/// Turn book moves into a PGN of one game per position. Positions without a
/// known FEN (for example entries loaded from a foreign `.bin`) are skipped.
pub fn book_to_pgn(
    entries: &[PolyglotEntry],
    positions: &BTreeMap<String, String>,
) -> BookPgn {
    let mut group_order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<PolyglotEntry>> = HashMap::new();
    for entry in entries {
        let group = groups.entry(entry.key.clone()).or_insert_with(|| {
            group_order.push(entry.key.clone());
            Vec::new()
        });
        group.push(entry.clone());
    }

    let mut games: Vec<String> = Vec::new();
    let mut skipped = 0usize;
    for key in group_order {
        let group = groups.remove(&key).unwrap_or_default();
        let fen = positions.get(&key);
        let pos = fen.and_then(|fen| parse_standard_chess(fen));
        let Some(fen) = fen else {
            skipped += group.len();
            continue;
        };
        let Some(pos) = pos else {
            skipped += group.len();
            continue;
        };
        let mut sorted = group;
        sorted.sort_by(|a, b| b.weight.cmp(&a.weight));
        let mut sans: Vec<String> = Vec::new();
        for entry in &sorted {
            if let Some(mv) = decode_polyglot_move_to_chess(&pos, entry.r#move)
                && pos.is_legal(mv)
            {
                sans.push(SanPlus::from_move(pos.clone(), mv).to_string());
            }
        }
        if sans.is_empty() {
            skipped += sorted.len();
            continue;
        }
        let prefix = if pos.turn() == Color::White {
            format!("{}. ", pos.fullmoves().get())
        } else {
            format!("{}... ", pos.fullmoves().get())
        };
        let mut parts = vec![format!("{prefix}{}", sans[0])];
        for san in sans.iter().skip(1) {
            parts.push(format!("({prefix}{san})"));
        }
        let line = parts.join(" ");
        games.push(format!(
            "[Event \"Polyglot book\"]\n[FEN \"{fen}\"]\n[SetUp \"1\"]\n\n{line} *\n"
        ));
    }
    BookPgn {
        pgn: games.join("\n"),
        skipped,
    }
}

pub fn write_polyglot_pgn_file(path: &Path, book: &BookPgn) -> ToolsResult<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, book.pgn.as_bytes())?;
    Ok(())
}

/// Reads PGN files one at a time and accumulates the book (each game is
/// applied while parsing instead of collecting every file/game in memory).
pub fn build_book_from_pgn_files(
    paths: &[std::path::PathBuf],
    options: &BuildBookOptions,
) -> ToolsResult<BuiltBook> {
    let mut builder = BookBuilder::new();
    for path in paths {
        let text = std::fs::read_to_string(path)?;
        builder.add_pgn(&text);
    }
    Ok(builder.finish(options))
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::san::San;

    const START_KEY: &str = "463b96181691fc9c";
    const E4: u16 = (12 << 6) | 28;
    const D4: u16 = (11 << 6) | 27;

    fn entry(key: &str, mv: u16, weight: u32) -> PolyglotEntry {
        PolyglotEntry {
            key: key.to_owned(),
            r#move: mv,
            weight,
            learn: 0,
        }
    }

    fn play(fen: &str, sans: &[&str]) -> Chess {
        let mut pos = parse_standard_chess(fen).unwrap_or_else(|| panic!("bad FEN {fen}"));
        for san in sans {
            let parsed = San::from_ascii(san.as_bytes()).unwrap();
            let mv = parsed.to_move(&pos).unwrap_or_else(|_| panic!("bad move {san}"));
            pos.play_unchecked(mv);
        }
        pos
    }

    #[test]
    fn hashing_matches_published_keys_and_en_passant_rule() {
        let start = Chess::default();
        assert_eq!(polyglot_key(&start), START_KEY);
        let after_e4 = play("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", &["e4"]);
        assert_eq!(polyglot_key(&after_e4), "823c9b50fd114196");

        let no_capture = play(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            &["e4", "d5"],
        );
        assert_eq!(polyglot_key(&no_capture), "0756b94461c50fb0");

        let capture = play(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            &["e4", "Nf6", "e5", "d5"],
        );
        let no_ep = parse_standard_chess(
            "rnbqkb1r/ppp1pppp/5n2/3pP3/8/8/PPPP1PPP/RNBQKBNR w KQkq - 0 3",
        )
        .unwrap();
        assert_ne!(polyglot_key(&capture), polyglot_key(&no_ep));
    }

    #[test]
    fn move_field_encodes_and_decodes_normal_castle_and_promotion() {
        let pos = Chess::default();
        let e4 = San::from_ascii(b"e4").unwrap().to_move(&pos).unwrap();
        assert_eq!(encode_polyglot_move(&pos, e4).unwrap(), E4);
        assert_eq!(
            decode_polyglot_move(&pos, E4),
            Some(DecodedPolyglotMove {
                from: 12,
                to: 28,
                promotion: None
            })
        );

        let castle_pos = play(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            &["e4", "e5", "Nf3", "Nc6", "Bc4", "Bc5"],
        );
        let castle = San::from_ascii(b"O-O").unwrap().to_move(&castle_pos).unwrap();
        let raw = encode_polyglot_move(&castle_pos, castle).unwrap();
        assert_eq!(raw, (4 << 6) | 7);
        assert_eq!(
            decode_polyglot_move(&castle_pos, raw),
            Some(DecodedPolyglotMove {
                from: 4,
                to: 6,
                promotion: None
            })
        );

        let promo_pos = parse_standard_chess("8/P7/8/8/8/8/8/K6k w - - 0 1").unwrap();
        let promo = Move::Normal {
            role: Role::Pawn,
            from: Square::A7,
            capture: None,
            to: Square::A8,
            promotion: Some(Role::Queen),
        };
        let raw = encode_polyglot_move(&promo_pos, promo).unwrap();
        assert_eq!(raw, (48 << 6) | 56 | (4 << 12));
        assert_eq!(
            decode_polyglot_move(&promo_pos, raw),
            Some(DecodedPolyglotMove {
                from: 48,
                to: 56,
                promotion: Some(Role::Queen)
            })
        );
    }

    #[test]
    fn book_io_matches_documented_layout() {
        let fixture: [u8; 16] = [
            0x46, 0x3b, 0x96, 0x18, 0x16, 0x91, 0xfc, 0x9c, 0x03, 0x1c, 0x00, 0x64, 0x00, 0x00,
            0x00, 0x07,
        ];
        assert_eq!(
            read_polyglot_book(&fixture).unwrap(),
            vec![PolyglotEntry {
                key: START_KEY.into(),
                r#move: E4,
                weight: 100,
                learn: 7
            }]
        );
        let mut learned_entry = entry(START_KEY, E4, 100);
        learned_entry.learn = 7;
        assert_eq!(write_polyglot_book(&[learned_entry]), fixture.to_vec());

        let fixture_entries = vec![entry(START_KEY, E4, 100), entry(START_KEY, D4, 50)];
        let bytes = write_polyglot_book(&fixture_entries);
        assert_eq!(bytes.len(), 32);
        assert_eq!(read_polyglot_book(&bytes).unwrap(), fixture_entries);
        assert_eq!(&bytes[8..16], &[0x03, 0x1c, 0x00, 0x64, 0, 0, 0, 0]);
        assert!(read_polyglot_book(&[0u8; 15]).is_err());

        let merged = dedupe_entries(&[
            entry(START_KEY, E4, 2),
            entry(START_KEY, E4, 3),
            entry(START_KEY, D4, 1),
        ]);
        assert_eq!(
            merged,
            vec![entry(START_KEY, E4, 5), entry(START_KEY, D4, 1)]
        );
    }

    fn games() -> [String; 3] {
        [
            "[Result \"1-0\"]\n1. e4 e5 2. Nf3 *".to_owned(),
            "[Result \"0-1\"]\n1. e4 c5 2. Nf3 *".to_owned(),
            "[Result \"1/2-1/2\"]\n1. d4 d5 *".to_owned(),
        ]
    }

    #[test]
    fn build_book_counts_filters_and_exports() {
        let pgns = games();
        let book = build_book(&pgns, &BuildBookOptions::default());
        let start: Vec<_> = book.entries.iter().filter(|e| e.key == START_KEY).collect();
        assert_eq!(start.iter().find(|e| e.r#move == E4).unwrap().weight, 2);
        assert_eq!(start.iter().find(|e| e.r#move == D4).unwrap().weight, 1);
        assert_eq!(book.games, 3);
        assert!(book.positions.get(START_KEY).unwrap().contains("rnbqkbnr"));

        let filtered = build_book(
            &pgns,
            &BuildBookOptions {
                min_games: Some(2),
                ..BuildBookOptions::default()
            },
        );
        let start: Vec<u16> = filtered
            .entries
            .iter()
            .filter(|e| e.key == START_KEY)
            .map(|e| e.r#move)
            .collect();
        assert_eq!(start, vec![E4]);

        let score_filtered = build_book(
            &pgns,
            &BuildBookOptions {
                min_score: Some(60.0),
                ..BuildBookOptions::default()
            },
        );
        assert!(
            score_filtered
                .entries
                .iter()
                .all(|e| e.key != START_KEY)
        );

        let uniform = build_book(
            &pgns,
            &BuildBookOptions {
                uniform: Some(true),
                ..BuildBookOptions::default()
            },
        );
        let weights: Vec<u32> = uniform
            .entries
            .iter()
            .filter(|e| e.key == START_KEY)
            .map(|e| e.weight)
            .collect();
        assert_eq!(weights, vec![1, 1]);

        let exported = book_to_pgn(&book.entries, &book.positions);
        assert_eq!(exported.skipped, 0);
        assert!(exported
            .pgn
            .contains(&format!("[FEN \"{}\"]", book.positions.get(START_KEY).unwrap())));
        assert!(exported.pgn.contains("1. e4 (1. d4)"));
    }

    #[test]
    fn merge_sums_and_flattens_weights() {
        let a = vec![entry(START_KEY, E4, 2), entry(START_KEY, D4, 1)];
        let b = vec![entry(START_KEY, E4, 3), entry("0000000000000001", E4, 1)];
        let merged = merge_books(&[a.clone(), b.clone()], false);
        let start_e4 = merged
            .iter()
            .find(|e| e.key == START_KEY && e.r#move == E4)
            .unwrap();
        assert_eq!(start_e4.weight, 5);
        let start_d4 = merged
            .iter()
            .find(|e| e.key == START_KEY && e.r#move == D4)
            .unwrap();
        assert_eq!(start_d4.weight, 1);
        assert_eq!(
            merged
                .iter()
                .find(|e| e.key == "0000000000000001")
                .unwrap()
                .weight,
            1
        );
        let uniform = merge_books(&[a, b], true);
        assert_eq!(uniform.iter().map(|e| e.weight).collect::<Vec<_>>(), vec![1, 1, 1]);
    }

    #[test]
    fn skips_invalid_games_and_ignores_variations() {
        let pgns = vec![
            "1. e4 (1. d4) e5 *".to_owned(),
            "1. Ke3 *".to_owned(),
            "[Variant \"atomic\"]\n1. e4 e5 *".to_owned(),
            "[FEN \"not a fen\"]\n1. e4 *".to_owned(),
        ];
        let book = build_book(&pgns, &BuildBookOptions::default());
        assert_eq!(book.games, 1);
        assert_eq!(book.skipped_games, 3);
        let start: Vec<_> = book.entries.iter().filter(|e| e.key == START_KEY).collect();
        assert_eq!(start.len(), 1);
        assert_eq!(start[0].r#move, E4);
    }

    #[test]
    fn book_to_pgn_skips_missing_positions() {
        let entries = vec![entry("0000000000000001", E4, 2)];
        let out = book_to_pgn(&entries, &BTreeMap::new());
        assert!(out.pgn.is_empty());
        assert_eq!(out.skipped, 1);
    }
}
