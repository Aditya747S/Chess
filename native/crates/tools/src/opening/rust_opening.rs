//! Native ports of the v0.3.3 Rust opening lookup (`src-tauri/src/opening.rs`)
//! and opening-book selection/application (`src-tauri/src/game.rs`).

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Cursor, Read, Seek, SeekFrom};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chess_core::{CastlingMode, Chess, EnPassantMode, Position, Variant};
use pgn_reader::{RawTag, Reader, Visitor};
use serde::{Deserialize, Serialize};
use shakmaty::fen::Fen;
use shakmaty::san::San;
use shakmaty::uci::UciMove;
use shakmaty::{FromSetup, Setup};
use strsim::{jaro_winkler, sorensen_dice};

use crate::error::{Result as ToolsResult, ToolsError};

use super::polyglot::{
    PolyglotEntry, decode_polyglot_move_to_chess, parse_standard_chess, polyglot_key,
    read_polyglot_book,
};

const TSV_DATA: [&str; 5] = [
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src-tauri/data/a.tsv")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src-tauri/data/b.tsv")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src-tauri/data/c.tsv")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src-tauri/data/d.tsv")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src-tauri/data/e.tsv")),
];
const FISCHER_RANDOM_DATA: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src-tauri/data/frc.tsv"));

pub const OPENING_TRAINING_BOOK_FILE: &str = "opening-training-book.pgn";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    pub eco: String,
    pub name: String,
    pub setup: Setup,
    pub pgn: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutOpening {
    pub name: String,
    pub fen: String,
}

fn parse_tsv_openings(tsv: &str) -> Vec<Opening> {
    let mut lines = tsv.lines();
    let header = lines.next().unwrap_or("");
    assert_eq!(header, "eco\tname\tpgn", "Failed to deserialize opening");
    let mut positions = Vec::new();
    for row in lines {
        if row.is_empty() {
            continue;
        }
        let fields: Vec<&str> = row.split('\t').collect();
        if fields.len() != 3 {
            panic!("Failed to deserialize opening");
        }
        let (eco, name, pgn) = (fields[0], fields[1], fields[2]);
        let mut pos = Chess::default();
        for token in pgn.split_whitespace() {
            if let Ok(san) = token.parse::<San>() {
                let mv = san.to_move(&pos).expect("legal move");
                pos.play_unchecked(mv);
            }
        }
        positions.push(Opening {
            eco: eco.to_owned(),
            name: name.to_owned(),
            setup: pos.to_setup(EnPassantMode::Legal),
            pgn: Some(pgn.to_owned()),
        });
    }
    positions
}

fn parse_frc_openings(tsv: &str) -> Vec<Opening> {
    let mut lines = tsv.lines();
    let header = lines.next().unwrap_or("");
    assert_eq!(header, "name\tfen", "Failed to deserialize opening");
    let mut positions = Vec::new();
    for row in lines {
        if row.is_empty() {
            continue;
        }
        let Some((name, fen_text)) = row.split_once('\t') else {
            panic!("Failed to deserialize opening");
        };
        let fen: Fen = fen_text.parse().expect("Failed to parse fen");
        positions.push(Opening {
            eco: "FRC".to_owned(),
            name: name.to_owned(),
            setup: fen.into_setup(),
            pgn: None,
        });
    }
    positions
}

fn build_openings() -> Vec<Opening> {
    let mut positions = vec![
        Opening {
            eco: "Extra".to_owned(),
            name: "Starting Position".to_owned(),
            setup: Setup::default(),
            pgn: None,
        },
        Opening {
            eco: "Extra".to_owned(),
            name: "Empty Board".to_owned(),
            setup: Setup::empty(),
            pgn: None,
        },
    ];
    for tsv in TSV_DATA {
        positions.extend(parse_tsv_openings(tsv));
    }
    positions.extend(parse_frc_openings(FISCHER_RANDOM_DATA));
    positions
}

fn openings() -> &'static Vec<Opening> {
    static OPENINGS: OnceLock<Vec<Opening>> = OnceLock::new();
    OPENINGS.get_or_init(build_openings)
}

fn position_key(position: &Chess) -> String {
    Fen::from_position(position, EnPassantMode::Legal)
        .to_string()
        .split_whitespace()
        .take(4)
        .collect::<Vec<_>>()
        .join(" ")
}

fn openings_by_key() -> &'static HashMap<String, String> {
    static BY_KEY: OnceLock<HashMap<String, String>> = OnceLock::new();
    BY_KEY.get_or_init(|| {
        let mut map = HashMap::new();
        for opening in openings().iter() {
            let Ok(position) = Chess::from_setup(
                opening.setup.clone(),
                CastlingMode::detect(&opening.setup),
            ) else {
                continue;
            };
            map.entry(position_key(&position))
                .or_insert_with(|| opening.name.clone());
        }
        map
    })
}

/// Parses the bundled opening table ahead of the first lookup, so the first
/// move does not pay for it.
pub fn warm_openings() {
    let _ = openings();
}

pub fn get_opening_from_fen(fen: &str) -> ToolsResult<String> {
    let fen: Fen = fen.parse()?;
    get_opening_from_setup(fen.into_setup())
}

pub fn get_opening_from_name(name: &str) -> ToolsResult<String> {
    openings()
        .iter()
        .find(|o| o.name == name)
        .map(|o| o.pgn.clone().expect("opening without pgn"))
        .ok_or(ToolsError::NoOpeningFound)
}

pub fn get_opening_from_fens(fens: &[String]) -> ToolsResult<String> {
    for fen in fens.iter().rev() {
        if let Ok(opening) = get_opening_from_fen(fen) {
            return Ok(opening);
        }
    }
    Err(ToolsError::NoOpeningFound)
}

pub fn get_opening_from_setup(setup: Setup) -> ToolsResult<String> {
    openings()
        .iter()
        .find(|o| o.setup == setup)
        .map(|o| o.name.clone())
        .ok_or(ToolsError::NoOpeningFound)
}

/// Opening name for a position key (FEN without the clock fields).
pub fn get_opening_from_position_key(key: &str) -> Option<String> {
    openings_by_key().get(key).cloned()
}

pub fn search_opening_name(query: &str) -> ToolsResult<Vec<OutOpening>> {
    let lower_query = query.to_lowercase();
    let mut best_matches: Vec<(Opening, f64)> = openings()
        .iter()
        .map(|opening| {
            let lower_name = opening.name.to_lowercase();
            let sorenson_score = sorensen_dice(&lower_query, &lower_name);
            let jaro_score = jaro_winkler(&lower_query, &lower_name);
            (opening.clone(), sorenson_score.max(jaro_score))
        })
        .filter(|(_, score)| *score > 0.8)
        .collect();
    best_matches.sort_by(|a, b| b.1.total_cmp(&a.1));
    Ok(best_matches
        .into_iter()
        .take(15)
        .map(|(opening, _)| OutOpening {
            name: opening.name,
            fen: Fen::try_from_setup(opening.setup)
                .expect("opening setup is serializable as FEN")
                .to_string(),
        })
        .collect())
}

pub fn opening_count() -> usize {
    openings().len()
}

// ------------------------------------------------------------------ game opening book

pub fn default_opening_book_max_ply() -> usize {
    40
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningBookConfig {
    pub path: String,
    #[serde(default = "default_opening_book_max_ply")]
    pub max_ply: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningBookSelection {
    pub initial_fen: String,
    pub initial_moves: Vec<String>,
}

/// Outcome of applying an opening book setting to a new game, matching
/// `BookAction`/`apply_opening_book` in `src-tauri/src/game.rs`.
pub enum OpeningBookAction {
    /// `.pgn`/`.epd`: seed the game with a selected line.
    Selection(OpeningBookSelection),
    /// `.bin`: use this Polyglot book for weighted moves up to `max_ply`.
    Polyglot {
        book: PolyglotBook,
        max_ply: usize,
    },
    /// `.bin` while both players are human: no engine book move is needed.
    Skip,
}

/// File-backed (or in-memory for zip extraction) Polyglot book with binary
/// search by Zobrist key so large books do not need to be loaded into RAM
/// (`public/training/library/Openings/GMopenings.bin` is ~13 MB).
pub struct PolyglotBook {
    path: Option<PathBuf>,
    bytes: Option<Vec<u8>>,
    entries: u64,
}

impl std::fmt::Debug for PolyglotBook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PolyglotBook")
            .field("path", &self.path)
            .field("entries", &self.entries)
            .finish()
    }
}

impl PolyglotBook {
    pub fn load(path: impl AsRef<Path>) -> ToolsResult<Self> {
        let path = path.as_ref().to_path_buf();
        let len = std::fs::metadata(&path)?.len();
        if len % 16 != 0 {
            return Err(ToolsError::Polyglot(
                "file size must be a multiple of 16 bytes".to_owned(),
            ));
        }
        Ok(Self {
            path: Some(path),
            bytes: None,
            entries: len / 16,
        })
    }

    pub fn from_bytes(bytes: Vec<u8>) -> ToolsResult<Self> {
        if bytes.len() % 16 != 0 {
            return Err(ToolsError::Polyglot(
                "file size must be a multiple of 16 bytes".to_owned(),
            ));
        }
        Ok(Self {
            entries: (bytes.len() / 16) as u64,
            path: None,
            bytes: Some(bytes),
        })
    }

    pub fn len(&self) -> u64 {
        self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries == 0
    }

    fn read_at(&self, file: &mut Option<File>, index: u64) -> ToolsResult<[u8; 16]> {
        let mut buf = [0u8; 16];
        if let Some(bytes) = &self.bytes {
            let start = (index * 16) as usize;
            buf.copy_from_slice(&bytes[start..start + 16]);
        } else {
            let handle = file.as_mut().expect("file handle opened");
            handle.seek(SeekFrom::Start(index * 16))?;
            handle.read_exact(&mut buf)?;
        }
        Ok(buf)
    }

    /// Returns all entries whose key equals `key` (16 lowercase hex digits).
    pub fn entries_for_key(&self, key: &str) -> ToolsResult<Vec<PolyglotEntry>> {
        let target = u64::from_str_radix(key, 16)
            .map_err(|_| ToolsError::message(format!("Invalid Polyglot key: {key}")))?;
        let mut file = match &self.path {
            Some(path) if self.bytes.is_none() => Some(File::open(path)?),
            _ => None,
        };
        let mut lo = 0u64;
        let mut hi = self.entries;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let raw = self.read_at(&mut file, mid)?;
            let value = u64::from_be_bytes([
                raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
            ]);
            if value < target {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut out = Vec::new();
        let mut index = lo;
        while index < self.entries {
            let raw = self.read_at(&mut file, index)?;
            let value = u64::from_be_bytes([
                raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
            ]);
            if value != target {
                break;
            }
            let entry = read_polyglot_book(&raw)?
                .into_iter()
                .next()
                .expect("16 bytes is one entry");
            out.push(entry);
            index += 1;
        }
        Ok(out)
    }

    pub fn get_all_moves_from_fen(&self, fen: &str) -> ToolsResult<Vec<PolyglotEntry>> {
        let Some(pos) = parse_standard_chess(fen) else {
            return Ok(Vec::new());
        };
        self.entries_for_key(&polyglot_key(&pos))
    }
}

pub fn opening_book_ext(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".epd") {
        Some("epd")
    } else if lower.ends_with(".pgn") {
        Some("pgn")
    } else if lower.ends_with(".bin") {
        Some("bin")
    } else {
        None
    }
}

pub fn normalize_polyglot_uci(uci: &str) -> String {
    match uci {
        "e1h1" => "e1g1".to_string(),
        "e1a1" => "e1c1".to_string(),
        "e8h8" => "e8g8".to_string(),
        "e8a8" => "e8c8".to_string(),
        _ => uci.to_string(),
    }
}

fn parse_fen_to_position(fen: &str) -> Result<Chess, ToolsError> {
    let fen: Fen = fen.parse()?;
    let setup = fen.as_setup().clone();
    let castling_mode = CastlingMode::detect(&setup);
    match Chess::from_setup(setup, castling_mode) {
        Ok(pos) => Ok(pos),
        Err(err) => err
            .ignore_too_much_material()
            .map_err(|err| ToolsError::Position(err.to_string())),
    }
}

/// Picks a random non-empty EPD line (the line is used verbatim as the initial
/// FEN/moves seed, matching `select_random_epd_entry`).
pub fn select_random_epd_entry(
    reader: impl BufRead,
    rng: &mut impl FnMut(u64) -> u64,
) -> ToolsResult<OpeningBookSelection> {
    let mut selected: Option<String> = None;
    let mut seen: u64 = 0;
    for line in reader.lines().map_while(|line| line.ok()) {
        let line = line.trim().to_owned();
        if line.is_empty() {
            continue;
        }
        seen += 1;
        if rng(seen) == 0 {
            selected = Some(line);
        }
    }
    let initial_fen = selected.ok_or_else(|| {
        ToolsError::message("Opening book EPD has no entries")
    })?;
    Ok(OpeningBookSelection {
        initial_fen,
        initial_moves: Vec::new(),
    })
}

struct OpeningBookPgnVisitor<'a, R: FnMut(u64) -> u64> {
    selected: Option<OpeningBookSelection>,
    seen: usize,
    current_position: Chess,
    initial_position: Chess,
    castling_mode: CastlingMode,
    initial_fen: Option<String>,
    moves: Vec<String>,
    skip: bool,
    rng: &'a mut R,
}

impl<'a, R: FnMut(u64) -> u64> OpeningBookPgnVisitor<'a, R> {
    fn new(rng: &'a mut R) -> Self {
        let start = Chess::default();
        Self {
            selected: None,
            seen: 0,
            current_position: start.clone(),
            initial_position: start,
            castling_mode: CastlingMode::Standard,
            initial_fen: None,
            moves: Vec::new(),
            skip: false,
            rng,
        }
    }
}

impl<'a, R: FnMut(u64) -> u64> Visitor for OpeningBookPgnVisitor<'a, R> {
    type Tags = ();
    type Movetext = ();
    type Output = Option<OpeningBookSelection>;

    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        let start = Chess::default();
        self.current_position = start.clone();
        self.initial_position = start;
        self.castling_mode = CastlingMode::Standard;
        self.initial_fen = None;
        self.moves.clear();
        self.skip = false;
        ControlFlow::Continue(())
    }

    fn tag(
        &mut self,
        _tags: &mut Self::Tags,
        key: &[u8],
        value: RawTag<'_>,
    ) -> ControlFlow<Self::Output, Self::Tags> {
        if key == b"FEN" {
            let fen_text = value.decode_utf8_lossy().into_owned();
            match parse_fen_to_position(&fen_text) {
                Ok(position) => {
                    let parsed_fen: Fen = match fen_text.parse() {
                        Ok(fen) => fen,
                        Err(_) => {
                            self.skip = true;
                            return ControlFlow::Continue(());
                        }
                    };
                    self.current_position = position.clone();
                    self.initial_position = position;
                    self.castling_mode = CastlingMode::detect(parsed_fen.as_setup());
                    self.initial_fen = Some(fen_text);
                }
                Err(_) => {
                    self.skip = true;
                }
            }
        }
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, _tags: Self::Tags) -> ControlFlow<Self::Output, Self::Movetext> {
        ControlFlow::Continue(())
    }

    fn san(
        &mut self,
        _movetext: &mut Self::Movetext,
        san: pgn_reader::SanPlus,
    ) -> ControlFlow<Self::Output, Self::Movetext> {
        if self.skip {
            return ControlFlow::Continue(());
        }
        let mv = match san.san.to_move(&self.current_position) {
            Ok(mv) => mv,
            Err(_) => {
                self.skip = true;
                return ControlFlow::Continue(());
            }
        };
        let uci = UciMove::from_move(mv, self.castling_mode).to_string();
        self.moves.push(uci);
        self.current_position.play_unchecked(mv);
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, _movetext: Self::Movetext) -> Self::Output {
        if self.skip || self.moves.is_empty() {
            return None;
        }
        let initial_fen = self.initial_fen.clone().unwrap_or_else(|| {
            Fen::from_position(&self.initial_position, EnPassantMode::Legal).to_string()
        });
        let candidate = OpeningBookSelection {
            initial_fen,
            initial_moves: self.moves.clone(),
        };
        self.seen += 1;
        if (&mut *self.rng)(self.seen as u64) == 0 {
            self.selected = Some(candidate.clone());
        }
        Some(candidate)
    }
}

pub fn select_random_pgn_entry(
    input: impl Read,
    rng: &mut impl FnMut(u64) -> u64,
) -> ToolsResult<OpeningBookSelection> {
    let mut reader = Reader::new(input);
    let mut visitor = OpeningBookPgnVisitor::new(rng);
    while reader
        .read_game(&mut visitor)
        .map_err(|err| ToolsError::message(err.to_string()))?
        .is_some()
    {}
    visitor
        .selected
        .ok_or_else(|| ToolsError::message("Opening book PGN has no valid games"))
}

fn read_zip_inner(path: &str) -> ToolsResult<(String, Vec<u8>)> {
    let file = File::open(Path::new(path))?;
    let mut archive = zip::ZipArchive::new(BufReader::new(file))?;
    if archive.len() != 1 {
        return Err(ToolsError::message(
            "Opening book zip must contain exactly one file",
        ));
    }
    let mut inner = archive.by_index(0)?;
    let name = inner.name()?.into_owned();
    let mut buf = Vec::new();
    inner.read_to_end(&mut buf)?;
    Ok((name, buf))
}

/// Applies an opening book path/extension exactly like `apply_opening_book`
/// in `src-tauri/src/game.rs` (`.epd`, `.pgn`, `.bin`, and single-file `.zip`
/// containing one of those formats).
pub fn apply_opening_book(
    config: &OpeningBookConfig,
    is_human_vs_human: bool,
    rng: &mut impl FnMut(u64) -> u64,
) -> ToolsResult<OpeningBookAction> {
    let path = &config.path;
    let max_ply = config.max_ply.max(1);
    let ext = PathBuf::from(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());

    let extension = ext.as_deref();
    match extension {
        Some("epd") => {
            let file = File::open(Path::new(path.as_str()))?;
            let selection = select_random_epd_entry(BufReader::new(file), rng)?;
            Ok(OpeningBookAction::Selection(selection))
        }
        Some("pgn") => {
            let file = File::open(Path::new(path.as_str()))?;
            let selection = select_random_pgn_entry(file, rng)?;
            Ok(OpeningBookAction::Selection(selection))
        }
        Some("bin") => {
            if is_human_vs_human {
                Ok(OpeningBookAction::Skip)
            } else {
                Ok(OpeningBookAction::Polyglot {
                    book: PolyglotBook::load(Path::new(path.as_str()))?,
                    max_ply,
                })
            }
        }
        Some("zip") => {
            let (inner_name, data) = read_zip_inner(path)?;
            match opening_book_ext(&inner_name) {
                Some("epd") => {
                    let selection =
                        select_random_epd_entry(Cursor::new(data), rng)?;
                    Ok(OpeningBookAction::Selection(selection))
                }
                Some("pgn") => {
                    let selection = select_random_pgn_entry(Cursor::new(data), rng)?;
                    Ok(OpeningBookAction::Selection(selection))
                }
                Some("bin") => {
                    if is_human_vs_human {
                        Ok(OpeningBookAction::Skip)
                    } else {
                        Ok(OpeningBookAction::Polyglot {
                            book: PolyglotBook::from_bytes(data)?,
                            max_ply,
                        })
                    }
                }
                _ => Err(ToolsError::message(
                    "Zip must contain a .pgn, .epd, or .bin file",
                )),
            }
        }
        _ => Err(ToolsError::message(
            "Unsupported opening book format. Use .pgn, .epd, .bin, or .zip",
        )),
    }
}

/// Applies an optional opening-book config to the game's initial FEN/moves and
/// returns the Polyglot book + max ply when one should drive engine moves,
/// mirroring `apply_opening_book`/`GameController` fields in `game.rs`.
pub fn apply_opening_book_to_game(
    opening_book: Option<&OpeningBookConfig>,
    initial_fen: &mut Option<String>,
    initial_moves: &mut Vec<String>,
    is_human_vs_human: bool,
    rng: &mut impl FnMut(u64) -> u64,
) -> ToolsResult<Option<(PolyglotBook, usize)>> {
    let Some(config) = opening_book else {
        return Ok(None);
    };
    match apply_opening_book(config, is_human_vs_human, rng)? {
        OpeningBookAction::Selection(selection) => {
            *initial_fen = Some(selection.initial_fen);
            *initial_moves = selection.initial_moves;
            Ok(None)
        }
        OpeningBookAction::Polyglot { book, max_ply } => Ok(Some((book, max_ply))),
        OpeningBookAction::Skip => Ok(None),
    }
}

/// Selects a weighted index from `weights`; zero total weight falls back to a
/// uniform choice. `rng(upper)` must return a value in `0..upper`.
pub fn choose_weighted_index(
    weights: &[u32],
    rng: &mut impl FnMut(u64) -> u64,
) -> Option<usize> {
    if weights.is_empty() {
        return None;
    }
    let total: u64 = weights.iter().map(|weight| u64::from(*weight)).sum();
    if total == 0 {
        let index = (rng(weights.len() as u64) as usize).min(weights.len() - 1);
        return Some(index);
    }
    let mut target = rng(total);
    for (index, weight) in weights.iter().enumerate() {
        let weight = u64::from(*weight);
        if target < weight {
            return Some(index);
        }
        target -= weight;
    }
    Some(weights.len().saturating_sub(1))
}

/// Port of `try_polyglot_book_move` in `src-tauri/src/game.rs`: only standard
/// chess, up to `max_ply`, weighted by book weights, legal moves only.
pub fn try_polyglot_book_move(
    book: &PolyglotBook,
    position: &chess_core::GamePosition,
    moves_len: usize,
    max_ply: usize,
    rng: &mut impl FnMut(u64) -> u64,
) -> Option<String> {
    if moves_len >= max_ply {
        return None;
    }
    if position.variant() != Variant::Standard {
        return None;
    }
    let fen = position.to_fen();
    let pos = parse_standard_chess(&fen)?;
    let entries = book.get_all_moves_from_fen(&fen).ok()?;
    if entries.is_empty() {
        return None;
    }
    let mut legal_moves: Vec<(String, u32)> = Vec::new();
    for entry in entries {
        let Some(mv) = decode_polyglot_move_to_chess(&pos, entry.r#move) else {
            continue;
        };
        if !pos.is_legal(mv) {
            continue;
        }
        let uci = normalize_polyglot_uci(&UciMove::from_move(mv, CastlingMode::Standard).to_string());
        legal_moves.push((uci, entry.weight));
    }
    if legal_moves.is_empty() {
        return None;
    }
    let weights: Vec<u32> = legal_moves.iter().map(|(_, weight)| *weight).collect();
    let index = choose_weighted_index(&weights, rng)?;
    legal_moves.get(index).map(|(uci, _)| uci.clone())
}

/// Copies the bundled opening-training PGN book into the app data openings
/// directory only when missing (`src-tauri/src/main.rs` setup has the same
/// existing-copy-wins shortcut). Returns `true` when a copy was installed.
pub fn install_default_opening_book(
    resource_openings_dir: &Path,
    app_openings_dir: &Path,
) -> std::io::Result<bool> {
    let book_path = app_openings_dir.join(OPENING_TRAINING_BOOK_FILE);
    if book_path.is_file() {
        return Ok(false);
    }
    std::fs::create_dir_all(app_openings_dir)?;
    std::fs::copy(
        resource_openings_dir.join(OPENING_TRAINING_BOOK_FILE),
        &book_path,
    )?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn opening_lookup_matches_source_tests() {
        let opening =
            get_opening_from_fen("rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPPKPPP/RNBQ1BNR b kq - 1 2")
                .unwrap();
        assert_eq!(opening, "Bongcloud Attack");

        let mut position = Chess::default();
        for san in ["e4", "e5", "Ke2"] {
            let san: San = san.parse().unwrap();
            let mv = san.to_move(&position).unwrap();
            position.play_unchecked(mv);
        }
        assert_eq!(
            get_opening_from_position_key(&position_key(&position)).as_deref(),
            Some("Bongcloud Attack")
        );

        let pgn = get_opening_from_name("Bongcloud Attack").unwrap();
        assert!(pgn.contains("Ke2"));
        let fens = vec![
            String::from("bad fen"),
            String::from("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"),
        ];
        assert_eq!(get_opening_from_fens(&fens).unwrap(), "Starting Position");
        assert!(matches!(
            get_opening_from_fen("4k3/8/8/8/8/8/8/4K3 w - - 0 1"),
            Err(ToolsError::NoOpeningFound)
        ));
        let results = search_opening_name("bongcloud").unwrap();
        assert!(results.len() <= 15);
        assert!(results.iter().all(|o| !o.name.is_empty() && !o.fen.is_empty()));
        assert!(opening_count() > 4000);
    }

    #[test]
    fn epd_pgn_and_zip_book_selection() {
        let temp = tempfile::tempdir().unwrap();
        let epd = temp.path().join("book.epd");
        std::fs::write(&epd, "\nFEN1\n\n FEN2 \n").unwrap();
        let action = apply_opening_book(
            &OpeningBookConfig {
                path: epd.to_string_lossy().into_owned(),
                max_ply: 40,
            },
            false,
            &mut |_| 0,
        )
        .unwrap();
        match action {
            OpeningBookAction::Selection(selection) => {
                assert_eq!(selection.initial_fen, "FEN2");
                assert!(selection.initial_moves.is_empty());
            }
            _ => panic!("expected selection"),
        }

        let pgn = temp.path().join("book.pgn");
        std::fs::write(
            &pgn,
            "[Result \"1-0\"]\n1. e4 e5 *\n[Result \"*\"]\n1. d4 d5 *\n",
        )
        .unwrap();
        let action = apply_opening_book(
            &OpeningBookConfig {
                path: pgn.to_string_lossy().into_owned(),
                max_ply: 0,
            },
            false,
            &mut |_| 0,
        )
        .unwrap();
        match action {
            OpeningBookAction::Selection(selection) => {
                assert_eq!(selection.initial_moves, vec!["d2d4".to_owned(), "d7d5".to_owned()]);
                assert!(selection.initial_fen.starts_with("rnbqkbnr"));
            }
            _ => panic!("expected selection"),
        }

        // PGN with a FEN header keeps its initial FEN and move list.
        let fen_pgn = temp.path().join("fen.pgn");
        std::fs::write(
            &fen_pgn,
            "[FEN \"4k3/8/8/8/8/8/4P3/4K3 w - - 0 1\"]\n1. e3 *\n",
        )
        .unwrap();
        let action = apply_opening_book(
            &OpeningBookConfig {
                path: fen_pgn.to_string_lossy().into_owned(),
                max_ply: 40,
            },
            false,
            &mut |_| 0,
        )
        .unwrap();
        match action {
            OpeningBookAction::Selection(selection) => {
                assert_eq!(selection.initial_fen, "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1");
                assert_eq!(selection.initial_moves, vec!["e2e3".to_owned()]);
            }
            _ => panic!("expected selection"),
        }

        let zip_path = temp.path().join("book.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            writer.start_file("inner.epd", options).unwrap();
            writer.write_all(b"ZIPPED\n").unwrap();
            writer.finish().unwrap();
        }
        let action = apply_opening_book(
            &OpeningBookConfig {
                path: zip_path.to_string_lossy().into_owned(),
                max_ply: 40,
            },
            false,
            &mut |_| 0,
        )
        .unwrap();
        match action {
            OpeningBookAction::Selection(selection) => assert_eq!(selection.initial_fen, "ZIPPED"),
            _ => panic!("expected selection"),
        }

        let bad = temp.path().join("book.txt");
        std::fs::write(&bad, "").unwrap();
        let err = apply_opening_book(
            &OpeningBookConfig {
                path: bad.to_string_lossy().into_owned(),
                max_ply: 40,
            },
            false,
            &mut |_| 0,
        )
        .err()
        .unwrap();
        assert_eq!(
            err.to_string(),
            "Unsupported opening book format. Use .pgn, .epd, .bin, or .zip"
        );

        let empty_epd = temp.path().join("empty.epd");
        std::fs::write(&empty_epd, "\n").unwrap();
        let err = apply_opening_book(
            &OpeningBookConfig {
                path: empty_epd.to_string_lossy().into_owned(),
                max_ply: 40,
            },
            false,
            &mut |_| 0,
        )
        .err()
        .unwrap();
        assert_eq!(err.to_string(), "Opening book EPD has no entries");
    }

    #[test]
    fn polyglot_book_move_selection_uses_weights_and_limits() {
        let start = chess_core::GamePosition::start(Variant::Standard);
        let key = polyglot_key(&Chess::default());
        let mut bytes = Vec::new();
        for raw in [
            (12u16 << 6) | 28,
            (11u16 << 6) | 27,
        ] {
            bytes.extend_from_slice(&u64::from_str_radix(&key, 16).unwrap().to_be_bytes());
            bytes.extend_from_slice(&raw.to_be_bytes());
            bytes.extend_from_slice(&1u16.to_be_bytes());
            bytes.extend_from_slice(&0u32.to_be_bytes());
        }
        let book = PolyglotBook::from_bytes(bytes).unwrap();
        assert_eq!(
            try_polyglot_book_move(&book, &start, 0, 1, &mut |upper| upper - 1).as_deref(),
            Some("d2d4")
        );
        assert_eq!(
            try_polyglot_book_move(&book, &start, 0, 1, &mut |_| 0).as_deref(),
            Some("e2e4")
        );
        assert!(try_polyglot_book_move(&book, &start, 1, 1, &mut |_| 0).is_none());
        assert_eq!(
            choose_weighted_index(&[3, 1], &mut |upper| if upper == 4 { 3 } else { 0 }),
            Some(1)
        );
        assert_eq!(normalize_polyglot_uci("e1h1"), "e1g1");
        assert_eq!(normalize_polyglot_uci("e8h8"), "e8g8");
    }

    #[test]
    fn install_default_book_preserves_existing_copy() {
        let temp = tempfile::tempdir().unwrap();
        let resources = temp.path().join("resources");
        let app = temp.path().join("app/openings");
        std::fs::create_dir_all(&resources).unwrap();
        std::fs::write(resources.join(OPENING_TRAINING_BOOK_FILE), b"bundled").unwrap();
        assert!(install_default_opening_book(&resources, &app).unwrap());
        assert_eq!(std::fs::read(app.join(OPENING_TRAINING_BOOK_FILE)).unwrap(), b"bundled".to_vec());
        std::fs::write(app.join(OPENING_TRAINING_BOOK_FILE), b"user").unwrap();
        assert!(!install_default_opening_book(&resources, &app).unwrap());
        assert_eq!(std::fs::read(app.join(OPENING_TRAINING_BOOK_FILE)).unwrap(), b"user".to_vec());
    }
}
