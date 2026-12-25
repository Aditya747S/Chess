//! Import Lucas Chess game collections (`.lcdb`, `.gm`, `.xgm`, `.sqlite`) into an app database.
//!
//! Lucas stores games as headers plus a compressed principal variation (`XPV`):
//! two characters per move (from/to square as `index + 58`) and an optional
//! promotion code. Each record is converted to SAN and handed to
//! [`crate::codec::parse_single_game`].
//!
//! `RoundRobin.sqlite` is not a game collection: its `Data` table maps a number
//! of players to a pickled round-robin schedule (`LI_JOURNEYS`) and the
//! optimizer state around it. Those settings are returned with the import
//! result instead of being reported as an empty database.
use std::io::{BufRead, BufReader};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    path::{Path, PathBuf},
};

use duckdb::Appender;
use rusqlite::{types::ValueRef, Connection as Sqlite, OpenFlags};
use serde::Serialize;
use shakmaty::{san::SanPlus, uci::UciMove, Chess};

use crate::codec::{chess_from_fen, parse_single_game, write_tags};
use crate::database::{game_appender, stored_game_values, Database};
use crate::format::DatabaseFormat;
use crate::import::{Cancellation, ImportPhase, ImportProgress};

type Error = crate::DbError;
type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, Clone, Serialize)]
pub struct LucasImportSource {
    pub file: String,
    pub imported: u32,
    pub skipped: u32,
    pub message: Option<String>,
    /// Parsed tournament settings for files that hold no games (`RoundRobin.sqlite`).
    pub settings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LucasImportResult {
    pub imported: u32,
    pub skipped: u32,
    pub sources: Vec<LucasImportSource>,
}

#[derive(Debug, Default, Clone)]
struct LucasGame {
    /// Canonical PGN tag names and values.
    tags: BTreeMap<String, String>,
    /// Start position when the XPV carries a `|fen|` prefix.
    fen: Option<String>,
    /// Coordinate moves (`e2e4`, `e7e8q`).
    moves: Vec<String>,
}

impl LucasGame {
    /// PGN with Lucas headers and SAN movetext, or None when no move is legal.
    fn to_pgn(&self) -> Option<String> {
        let start_fen = self.fen.as_deref().filter(|fen| !fen.trim().is_empty());
        let mut position = match start_fen {
            Some(fen) => chess_from_fen(fen).ok()?,
            None => Chess::new(),
        };
        let mut moves = Vec::new();
        for uci in &self.moves {
            let Ok(parsed) = UciMove::from_ascii(uci.as_bytes()) else {
                break;
            };
            let Ok(chess_move) = parsed.to_move(&position) else {
                break;
            };
            let san = SanPlus::from_move_and_play_unchecked(&mut position, chess_move);
            moves.push(san.to_string());
        }
        if moves.is_empty() {
            return None;
        }

        let mut tags = self.tags.clone();
        if let Some(fen) = start_fen {
            tags.insert("FEN".into(), fen.to_owned());
            tags.insert("SetUp".into(), "1".into());
        }
        let result = normalize_result(tags.get("Result").map(String::as_str).unwrap_or(""));
        tags.insert("Result".into(), result.clone());
        tags.retain(|_, value| !value.trim().is_empty());

        Some(format!(
            "{}\n{} {}\n",
            write_tags(&tags),
            moves.join(" "),
            result
        ))
    }
}

fn normalize_result(result: &str) -> String {
    match result.trim() {
        "1-0" => "1-0".into(),
        "0-1" => "0-1".into(),
        "1/2-1/2" | "1/2" => "1/2-1/2".into(),
        _ => "*".into(),
    }
}

fn square_name(index: usize) -> String {
    format!("{}{}", (b'a' + (index % 8) as u8) as char, index / 8 + 1)
}

/// Splits a Lucas XPV into its optional start FEN and the move string.
fn split_xpv(raw: &str) -> (Option<&str>, &str) {
    if let Some(rest) = raw.strip_prefix('|') {
        if let Some((fen, xpv)) = rest.split_once('|') {
            let fen = fen.trim();
            return (if fen.is_empty() { None } else { Some(fen) }, xpv);
        }
    }
    (None, raw)
}

/// Expands a Lucas principal variation, stopping at the first undecodable pair.
///
/// The encoding is `FasterCode.pv_xpv`: a square is its 0..63 index plus 58,
/// and a promotion is `'2'..'5'` for queen, rook, bishop and knight
/// (`bin/_fastercode/src/irina/util.c`, `pv_xpv_c`).
fn decode_xpv(xpv: &str) -> Vec<String> {
    const SQUARE_BASE: u8 = 58;
    let bytes = xpv.as_bytes();
    let mut moves = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let from = bytes[i];
        let to = bytes[i + 1];
        if !(SQUARE_BASE..=SQUARE_BASE + 63).contains(&from)
            || !(SQUARE_BASE..=SQUARE_BASE + 63).contains(&to)
        {
            break;
        }
        let mut chess_move = format!(
            "{}{}",
            square_name((from - SQUARE_BASE) as usize),
            square_name((to - SQUARE_BASE) as usize)
        );
        i += 2;
        if i < bytes.len() && bytes[i] < b':' {
            let role = match bytes[i] {
                b'2' => "q",
                b'3' => "r",
                b'4' => "b",
                b'5' => "n",
                _ => break,
            };
            chess_move.push_str(role);
            i += 1;
        }
        moves.push(chess_move);
    }
    moves
}

/// Accepts the coordinate tokens used by the Lucas text collections.
fn normalize_lucas_move(token: &str) -> Option<String> {
    let token = token.trim_end_matches(|c| matches!(c, '#' | '+' | '!' | '?'));
    let bytes = token.as_bytes();
    if !(4..=5).contains(&bytes.len()) {
        return None;
    }
    for (i, byte) in bytes.iter().take(4).enumerate() {
        let valid = match i {
            0 | 2 => (b'a'..=b'h').contains(byte),
            _ => (b'1'..=b'8').contains(byte),
        };
        if !valid {
            return None;
        }
    }
    let mut chess_move = token[..4].to_ascii_lowercase();
    if let Some(promotion) = bytes.get(4) {
        let promotion = (*promotion as char).to_ascii_lowercase();
        if !matches!(promotion, 'q' | 'r' | 'b' | 'n') {
            return None;
        }
        chess_move.push(promotion);
    }
    Some(chess_move)
}

/// Canonical PGN tag names Lucas knows (`Code/Base/Constantes.STANDARD_TAGS`).
const STANDARD_TAGS: &[&str] = &[
    "Event",
    "Site",
    "Date",
    "Round",
    "White",
    "Black",
    "Result",
    "WhiteTitle",
    "BlackTitle",
    "WhiteElo",
    "BlackElo",
    "WhiteUSCF",
    "WhiteFideID",
    "BlackFideID",
    "BlackUSCF",
    "WhiteNA",
    "BlackNA",
    "WhiteType",
    "BlackType",
    "EventDate",
    "EventSponsor",
    "ECO",
    "UTCTime",
    "UTCDate",
    "TimeControl",
    "TimeStart",
    "TimeEnd",
    "SetUp",
    "FEN",
    "PlyCount",
    "Section",
    "Stage",
    "Board",
    "Opening",
    "Variation",
    "SubVariation",
    "NIC",
    "Time",
    "Termination",
    "Annotator",
    "Mode",
    "WhiteAccuracy",
    "BlackAccuracy",
    "TotalAccuracy",
    "TacticThemes",
];

/// Common Lucas columns that are not in `STANDARD_TAGS`.
const EXTRA_TAGS: &[&str] = &["WhiteTeam", "BlackTeam", "EventType"];

/// `drots` in Lucas: the standard spelling when known, otherwise the column
/// name with its first letter capitalized and the rest lowercased
/// (`Util.primera_mayuscula`).
fn canonical_tag(name: &str) -> String {
    let upper = name.to_ascii_uppercase();
    if let Some(tag) = STANDARD_TAGS
        .iter()
        .chain(EXTRA_TAGS)
        .find(|tag| tag.to_ascii_uppercase() == upper)
    {
        return (*tag).to_owned();
    }
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
        None => String::new(),
    }
}

/// Folds one `Games` column into the game. `XPV` carries the moves and an
/// optional FEN prefix, `FEN` sets the start position, and every other column
/// becomes a PGN tag.
fn apply_column(game: &mut LucasGame, column: &str, value: Option<String>) {
    let Some(value) = value else { return };
    let value = value.trim_end_matches('\0').trim();
    match column.to_ascii_uppercase().as_str() {
        "XPV" => {
            let (fen, xpv) = split_xpv(value);
            if game.fen.is_none() {
                game.fen = fen.map(str::to_owned);
            }
            game.moves = decode_xpv(xpv);
        }
        // A dedicated FEN column (some Lucas databases) is the start position,
        // not a tag: the moves must be replayed from it.
        "FEN" => {
            if !value.is_empty() {
                game.fen = Some(value.to_owned());
            }
        }
        // shortcut: saved game bodies (_DATA_) are ignored, XPV always carries
        // the principal variation; upgrade when annotated Lucas games must
        // round-trip their full move tree.
        "_DATA_" => {}
        _ => {
            if !value.is_empty() {
                game.tags.insert(canonical_tag(column), value.to_owned());
            }
        }
    }
}

/// One line of a `.gm` / `.xgm` text collection.
fn parse_gm_line(line: &str) -> Option<LucasGame> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }

    // Lucas GM training collections (.xgm):
    // xpv|event|opponent|date|opening|result|color
    let fields: Vec<&str> = line.split('|').collect();
    if fields.len() == 7
        && !fields[0].contains('=')
        && matches!(fields[6].trim(), "W" | "B" | "WB" | "BW")
    {
        let mut game = LucasGame::default();
        game.moves = decode_xpv(fields[0]);
        for (tag, value) in [
            ("Event", fields[1]),
            ("Date", fields[3]),
            ("ECO", fields[4]),
            ("Result", fields[5]),
            ("GMPlayer", fields[2]),
        ] {
            let value = value.trim();
            if !value.is_empty() {
                game.tags.insert(tag.into(), value.to_owned());
            }
        }
        return (!game.moves.is_empty()).then_some(game);
    }

    // Header style: Event=...|...||d2d4 e7e6
    let (headers, moves) = line.split_once("||").unwrap_or((line, ""));
    let mut game = LucasGame::default();
    for field in headers.split('|') {
        let Some((key, value)) = field.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key.eq_ignore_ascii_case("XPV") {
            let (fen, xpv) = split_xpv(value);
            game.fen = fen.map(str::to_owned);
            game.moves = decode_xpv(xpv);
        } else if !value.is_empty() {
            game.tags.insert(canonical_tag(key), value.to_owned());
        }
    }
    if game.moves.is_empty() {
        game.moves = moves
            .split_whitespace()
            .filter_map(normalize_lucas_move)
            .collect();
    }
    (!game.moves.is_empty()).then_some(game)
}

fn append_lucas_game(appender: &mut Appender<'_>, game: LucasGame) -> Result<bool, Error> {
    let Some(pgn_text) = game.to_pgn() else {
        return Ok(false);
    };
    let stored = parse_single_game(&pgn_text)
        .map_err(|message| std::io::Error::new(std::io::ErrorKind::InvalidData, message))?;
    appender.append_row(duckdb::appender_params_from_iter(stored_game_values(stored)))?;
    Ok(true)
}

fn sqlite_error(error: rusqlite::Error) -> Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("Lucas database: {error}"),
    )
    .into()
}

fn source_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn table_exists(db: &Sqlite, name: &str) -> Result<bool, Error> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND lower(name) = lower(?1))",
        [name],
        |row| row.get(0),
    )
    .map_err(sqlite_error)
}

fn table_columns(db: &Sqlite, table: &str) -> Result<Vec<String>, Error> {
    let mut statement = db
        .prepare(&format!(
            "PRAGMA table_info(\"{}\")",
            table.replace('"', "\"\"")
        ))
        .map_err(sqlite_error)?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(sqlite_error)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_error)
}

fn cell_text(row: &rusqlite::Row, index: usize) -> Result<Option<String>, Error> {
    match row.get_ref(index).map_err(sqlite_error)? {
        ValueRef::Null => Ok(None),
        ValueRef::Text(bytes) => Ok(Some(String::from_utf8_lossy(bytes).into_owned())),
        ValueRef::Integer(value) => Ok(Some(value.to_string())),
        ValueRef::Real(value) => Ok(Some(value.to_string())),
        ValueRef::Blob(_) => Ok(None),
    }
}

fn import_sqlite(
    path: &Path,
    appender: &mut Appender<'_>,
    imported: &mut u32,
    progress: &mut impl FnMut(u32),
    cancel: &dyn Cancellation,
) -> Result<LucasImportSource, Error> {
    let db =
        Sqlite::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(sqlite_error)?;
    let mut source = LucasImportSource {
        file: source_name(path),
        imported: 0,
        skipped: 0,
        message: None,
        settings: Vec::new(),
    };

    if table_exists(&db, "Games")? {
        let columns = table_columns(&db, "Games")?;
        if columns.is_empty() {
            source.message = Some("The Games table has no columns".into());
            return Ok(source);
        }
        let select = columns
            .iter()
            .map(|column| format!("\"{}\"", column.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(",");
        let mut statement = db
            .prepare(&format!("SELECT {select} FROM Games"))
            .map_err(sqlite_error)?;
        let mut rows = statement.query([]).map_err(sqlite_error)?;
        while let Some(row) = rows.next().map_err(sqlite_error)? {
            if cancel.is_cancelled() {
                break;
            }
            let mut game = LucasGame::default();
            for (index, column) in columns.iter().enumerate() {
                apply_column(&mut game, column, cell_text(row, index)?);
            }
            if append_lucas_game(appender, game)? {
                *imported += 1;
                source.imported += 1;
                progress(*imported);
            } else {
                source.skipped += 1;
            }
        }
        return Ok(source);
    }

    if table_exists(&db, "Data")? {
        source.settings = read_round_robin(&db)?;
        source.message = Some(if source.settings.is_empty() {
            "No games table".into()
        } else {
            "Round-robin settings only; this file holds no games".into()
        });
        return Ok(source);
    }

    source.message = Some("No games table".into());
    Ok(source)
}

fn import_text(
    path: &Path,
    appender: &mut Appender<'_>,
    imported: &mut u32,
    progress: &mut impl FnMut(u32),
    cancel: &dyn Cancellation,
) -> Result<LucasImportSource, Error> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut raw = Vec::new();
    let mut source = LucasImportSource {
        file: source_name(path),
        imported: 0,
        skipped: 0,
        message: None,
        settings: Vec::new(),
    };
    loop {
        if cancel.is_cancelled() {
            break;
        }
        raw.clear();
        if reader.read_until(b'\n', &mut raw)? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&raw);
        let line = line.trim_end_matches(['\r', '\n']);
        if line.trim().is_empty() {
            continue;
        }
        match parse_gm_line(line).map(|game| append_lucas_game(appender, game)) {
            Some(Ok(true)) => {
                *imported += 1;
                source.imported += 1;
                progress(*imported);
            }
            Some(Ok(false)) | None => source.skipped += 1,
            Some(Err(error)) => return Err(error),
        }
    }
    Ok(source)
}

fn import_source(
    path: &Path,
    appender: &mut Appender<'_>,
    imported: &mut u32,
    progress: &mut impl FnMut(u32),
    cancel: &dyn Cancellation,
) -> Result<LucasImportSource, Error> {
    if is_sqlite_path(path) {
        import_sqlite(path, appender, imported, progress, cancel)
    } else {
        import_text(path, appender, imported, progress, cancel)
    }
}

fn is_sqlite_path(path: &Path) -> bool {
    DatabaseFormat::detect_file(path)
        .map(|format| format == DatabaseFormat::LegacySqlite)
        .unwrap_or(false)
}

/// A value decoded from the pickles in Lucas' `Data` tables.
#[derive(Debug, Clone, PartialEq)]
enum Pickle {
    None,
    Int(i64),
    Bool(bool),
    Str(String),
    Bytes(Vec<u8>),
    List(Vec<Pickle>),
    Tuple(Vec<Pickle>),
    Dict(Vec<(Pickle, Pickle)>),
}

impl Pickle {
    fn get(&self, key: &str) -> Option<&Pickle> {
        match self {
            Pickle::Dict(items) => items.iter().find_map(|(item_key, value)| match item_key {
                Pickle::Str(name) if name == key => Some(value),
                _ => None,
            }),
            _ => None,
        }
    }

    fn as_int(&self) -> Option<i64> {
        match self {
            Pickle::Int(value) => Some(*value),
            Pickle::Bool(value) => Some(*value as i64),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Pickle::Bool(value) => Some(*value),
            _ => None,
        }
    }
}

/// Minimal Python pickle reader for the opcodes Lucas writes (protocol 4:
/// dict/list/tuple/int/bool/str and memoization). Returns None on anything
/// unsupported, so an unknown file is skipped instead of failing the import.
fn unpickle(bytes: &[u8]) -> Option<Pickle> {
    let mut pos = 0usize;
    let mut stack: Vec<Pickle> = Vec::new();
    let mut marks: Vec<usize> = Vec::new();
    let mut memo: HashMap<u32, Pickle> = HashMap::new();
    let mut next_memo = 0u32;

    fn take<'a>(bytes: &'a [u8], pos: &mut usize, len: usize) -> Option<&'a [u8]> {
        let slice = bytes.get(*pos..*pos + len)?;
        *pos += len;
        Some(slice)
    }
    fn take_u32(bytes: &[u8], pos: &mut usize) -> Option<u32> {
        let slice = take(bytes, pos, 4)?;
        Some(u32::from_le_bytes(slice.try_into().ok()?))
    }
    fn take_string(bytes: &[u8], pos: &mut usize, len: usize) -> Option<String> {
        let slice = take(bytes, pos, len)?;
        Some(String::from_utf8_lossy(slice).into_owned())
    }

    loop {
        let op = *bytes.get(pos)?;
        pos += 1;
        match op {
            0x80 => {
                take(bytes, &mut pos, 1)?;
            }
            0x95 => {
                take(bytes, &mut pos, 8)?;
            }
            b'.' => return stack.pop(),
            b'(' => marks.push(stack.len()),
            b'}' => stack.push(Pickle::Dict(Vec::new())),
            b']' => stack.push(Pickle::List(Vec::new())),
            b'N' => stack.push(Pickle::None),
            0x88 => stack.push(Pickle::Bool(true)),
            0x89 => stack.push(Pickle::Bool(false)),
            b'K' => {
                let value = *bytes.get(pos)?;
                pos += 1;
                stack.push(Pickle::Int(i64::from(value)));
            }
            b'M' => {
                let slice = take(bytes, &mut pos, 2)?;
                stack.push(Pickle::Int(i64::from(u16::from_le_bytes(
                    slice.try_into().ok()?,
                ))));
            }
            b'J' => {
                let slice = take(bytes, &mut pos, 4)?;
                stack.push(Pickle::Int(i64::from(i32::from_le_bytes(
                    slice.try_into().ok()?,
                ))));
            }
            b'X' => {
                let len = take_u32(bytes, &mut pos)? as usize;
                stack.push(Pickle::Str(take_string(bytes, &mut pos, len)?));
            }
            0x8C => {
                let len = *bytes.get(pos)? as usize;
                pos += 1;
                stack.push(Pickle::Str(take_string(bytes, &mut pos, len)?));
            }
            b'B' => {
                let len = take_u32(bytes, &mut pos)? as usize;
                stack.push(Pickle::Bytes(take(bytes, &mut pos, len)?.to_vec()));
            }
            b'C' => {
                let len = *bytes.get(pos)? as usize;
                pos += 1;
                stack.push(Pickle::Bytes(take(bytes, &mut pos, len)?.to_vec()));
            }
            b't' => {
                let mark = marks.pop()?;
                let items = stack.split_off(mark);
                stack.push(Pickle::Tuple(items));
            }
            0x85 => {
                let value = stack.pop()?;
                stack.push(Pickle::Tuple(vec![value]));
            }
            0x86 => {
                let second = stack.pop()?;
                let first = stack.pop()?;
                stack.push(Pickle::Tuple(vec![first, second]));
            }
            0x87 => {
                let third = stack.pop()?;
                let second = stack.pop()?;
                let first = stack.pop()?;
                stack.push(Pickle::Tuple(vec![first, second, third]));
            }
            b'a' => {
                let value = stack.pop()?;
                match stack.last_mut()? {
                    Pickle::List(list) => list.push(value),
                    _ => return None,
                }
            }
            b'e' => {
                let mark = marks.pop()?;
                let items = stack.split_off(mark);
                match stack.last_mut()? {
                    Pickle::List(list) => list.extend(items),
                    _ => return None,
                }
            }
            b'u' => {
                let mark = marks.pop()?;
                let items = stack.split_off(mark);
                match stack.last_mut()? {
                    Pickle::Dict(dict) => {
                        let mut items = items.into_iter();
                        while let (Some(key), Some(value)) = (items.next(), items.next()) {
                            dict.push((key, value));
                        }
                    }
                    _ => return None,
                }
            }
            0x94 => {
                memo.insert(next_memo, stack.last()?.clone());
                next_memo += 1;
            }
            b'q' => {
                let index = u32::from(*bytes.get(pos)?);
                pos += 1;
                memo.insert(index, stack.last()?.clone());
                next_memo = index + 1;
            }
            b'r' => {
                let index = take_u32(bytes, &mut pos)?;
                memo.insert(index, stack.last()?.clone());
                next_memo = index + 1;
            }
            b'h' => {
                let index = u32::from(*bytes.get(pos)?);
                pos += 1;
                stack.push(memo.get(&index)?.clone());
            }
            b'j' => {
                let index = take_u32(bytes, &mut pos)?;
                stack.push(memo.get(&index)?.clone());
            }
            _ => return None,
        }
    }
}

fn round_robin_summary(players: i64, settings: &Pickle) -> String {
    let value = |name: &str| settings.get(name).and_then(Pickle::as_int).unwrap_or(0);
    let (journeys, games) = match settings.get("LI_JOURNEYS") {
        Some(Pickle::List(journeys)) => {
            let games = journeys
                .iter()
                .map(|journey| match journey {
                    Pickle::List(matches) => matches.len() as i64,
                    _ => 0,
                })
                .sum();
            (journeys.len() as i64, games)
        }
        _ => (0, 0),
    };
    let weights = (2..=10)
        .map(|n| value(&format!("N{n}")).to_string())
        .collect::<Vec<_>>()
        .join("/");
    format!(
        "{players} players: {journeys} journeys, {games} games; N2..N10={weights}; \
         NUM_PERMUTATION={}; ENDED={}",
        value("NUM_PERMUTATION"),
        settings
            .get("ENDED")
            .and_then(Pickle::as_bool)
            .unwrap_or(false),
    )
}

fn read_round_robin(db: &Sqlite) -> Result<Vec<String>, Error> {
    let mut statement = db
        .prepare("SELECT KEY, VALUE FROM Data")
        .map_err(sqlite_error)?;
    let mut rows = statement.query([]).map_err(sqlite_error)?;
    let mut entries: Vec<(i64, String)> = Vec::new();
    while let Some(row) = rows.next().map_err(sqlite_error)? {
        let key: String = row.get(0).map_err(sqlite_error)?;
        let value: Vec<u8> = row.get(1).map_err(sqlite_error)?;
        let Some(settings) = unpickle(&value) else {
            continue;
        };
        let players: i64 = key.parse().unwrap_or(0);
        entries.push((players, round_robin_summary(players, &settings)));
    }
    entries.sort_by_key(|(players, _)| *players);
    Ok(entries.into_iter().map(|(_, line)| line).collect())
}

/// Port of `import_lucas_databases`: creates the database on first import
/// (`title`/`description` as in v0.3.3) or opens the existing v2 database,
/// streams `.lcdb`/`.gm`/`.xgm`/`.sqlite` sources through one bounded appender,
/// flushes/checkpoints, and reports per-source counts/settings. Cancellation is
/// checked between records; already appended games are flushed before return.
pub fn import_lucas_databases(
    files: &[PathBuf],
    db_path: &Path,
    cancel: &dyn Cancellation,
    mut on_progress: impl FnMut(&ImportProgress),
) -> Result<LucasImportResult> {
    if files.is_empty() || cancel.is_cancelled() {
        return Ok(LucasImportResult::default());
    }

    let mut db = if db_path.exists() {
        Database::open_existing(db_path)?
    } else {
        Database::create(
            db_path,
            "Lucas databases",
            "Imported from Lucas Chess collections",
        )?
    };
    let mut progress = ImportProgress::new(None);
    progress.phase = ImportPhase::Writing;
    let mut result = LucasImportResult::default();

    {
        let mut appender = game_appender(db.connection())?;
        for file in files {
            if cancel.is_cancelled() {
                break;
            }
            let name = source_name(file);
            progress.current_file = Some(name.clone());
            on_progress(&progress);
            let source = import_source(
                file,
                &mut appender,
                &mut result.imported,
                &mut |count| {
                    progress.counts.imported = u64::from(count);
                    if count % 1000 == 0 {
                        on_progress(&progress);
                    }
                },
                cancel,
            )?;
            result.skipped += source.skipped;
            progress.counts.imported = u64::from(result.imported);
            progress.counts.skipped = u64::from(result.skipped);
            result.sources.push(source);
            on_progress(&progress);
            if cancel.is_cancelled() {
                break;
            }
        }
        appender.flush()?;
    }
    db.connection().execute_batch("CHECKPOINT;")?;
    if cancel.is_cancelled() {
        progress.phase = ImportPhase::Cancelled;
    } else {
        progress.finish();
    }
    on_progress(&progress);
    if result.imported > 0 {
        db.clear_caches();
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xpv_decodes_square_pairs_and_promotions() {
        assert_eq!(decode_xpv("FV"), ["e2e4"]);
        assert_eq!(
            decode_xpv("CKph<Cxg;L"),
            ["b2b3", "g7g6", "c1b2", "g8f6", "b1c3"]
        );
        // e7e8 promoted to a queen.
        assert_eq!(decode_xpv("nv2"), ["e7e8q"]);
        assert_eq!(decode_xpv("F!").len(), 0);
    }

    #[test]
    fn real_lucas_records_decode_promotions_to_legal_san() {
        // Real records from the shipped Miniatures.lcdb. The C source
        // (pv_xpv_c) gives 2=q, 3=r, 4=b, 5=n; these records exercise two.
        let queen = LucasGame {
            moves: decode_xpv("EUn^U^xg^gmegpsbpy2k[<il\\yw"),
            ..Default::default()
        };
        assert!(
            queen.moves.contains(&"g7h8q".to_owned()),
            "{:?}",
            queen.moves
        );
        let pgn = queen.to_pgn().expect("queen promotion game is legal");
        assert!(pgn.contains("=Q"), "{pgn}");

        let knight = LucasGame {
            moves: decode_xpv("EUm]DTn^U^]UFNwS<EUNESNG>FG@5A@tXF>u="),
            ..Default::default()
        };
        assert!(
            knight.moves.contains(&"f2g1n".to_owned()),
            "{:?}",
            knight.moves
        );
        let pgn = knight.to_pgn().expect("knight promotion game is legal");
        assert!(pgn.contains("=N"), "{pgn}");
    }

    #[test]
    fn xpv_fen_prefix_sets_the_start_position() {
        let mut game = LucasGame::default();
        // Kings only; e1e2 is legal from this FEN.
        apply_column(
            &mut game,
            "XPV",
            Some("|4k3/8/8/8/8/8/8/4K3 w - - 0 1|>F".into()),
        );
        assert_eq!(game.fen.as_deref(), Some("4k3/8/8/8/8/8/8/4K3 w - - 0 1"));
        assert_eq!(game.moves, ["e1e2"]);
        let pgn = game.to_pgn().expect("game from FEN is legal");
        assert!(pgn.contains("[FEN \"4k3/8/8/8/8/8/8/4K3 w - - 0 1\"]"));
        assert!(pgn.contains("Ke2"), "{pgn}");
    }

    #[test]
    fn fen_column_overrides_the_start_position() {
        let mut game = LucasGame::default();
        apply_column(&mut game, "XPV", Some(">F".into()));
        apply_column(
            &mut game,
            "FEN",
            Some("4k3/8/8/8/8/8/8/4K3 w - - 0 1".into()),
        );
        assert_eq!(game.fen.as_deref(), Some("4k3/8/8/8/8/8/8/4K3 w - - 0 1"));
        let pgn = game.to_pgn().expect("game from FEN is legal");
        assert!(pgn.contains("Ke2"), "{pgn}");
    }

    #[test]
    fn every_games_column_maps_to_a_tag() {
        let mut game = LucasGame::default();
        for (column, value) in [
            ("EVENT", "Test Open"),
            ("ECO", "D27"),
            ("OPENING", "QGA"),
            ("VARIATION", "classical"),
            ("WHITEFIDEID", "24666122"),
            ("BLACKFIDEID", "2270757"),
            ("EVENTDATE", "2013.12.28"),
            ("EVENTTYPE", "rapid"),
            ("WHITETEAM", "Team A"),
            ("BLACKTEAM", "Team B"),
            ("TIMECONTROL", "300+3"),
            ("PLYCOUNT", "26"),
            ("ANNOTATOR", "Someone"),
        ] {
            apply_column(&mut game, column, Some(value.into()));
        }
        assert_eq!(game.tags["ECO"], "D27");
        assert_eq!(game.tags["Opening"], "QGA");
        assert_eq!(game.tags["Variation"], "classical");
        assert_eq!(game.tags["WhiteFideID"], "24666122");
        assert_eq!(game.tags["BlackFideID"], "2270757");
        assert_eq!(game.tags["EventDate"], "2013.12.28");
        assert_eq!(game.tags["EventType"], "rapid");
        assert_eq!(game.tags["WhiteTeam"], "Team A");
        assert_eq!(game.tags["BlackTeam"], "Team B");
        assert_eq!(game.tags["TimeControl"], "300+3");
        assert_eq!(game.tags["PlyCount"], "26");
        assert_eq!(game.tags["Annotator"], "Someone");

        game.moves = vec!["e2e4".into()];
        let pgn = game.to_pgn().unwrap();
        assert!(pgn.contains("[ECO \"D27\"]"), "{pgn}");
        assert!(pgn.contains("[TimeControl \"300+3\"]"), "{pgn}");
    }

    #[test]
    fn gm_line_maps_headers_and_moves() {
        let game = parse_gm_line(
            "Event=Test Open|Site=Paris|Date=2020.01.02|Round=1.2|White=Alice|Black=Bob|\
             WhiteElo=2100|BlackElo=2000|WhiteTitle=IM|Result=1-0||d2d4 e7e6 c2c4 g7g6#",
        )
        .unwrap();
        assert_eq!(game.tags["Event"], "Test Open");
        assert_eq!(game.tags["WhiteElo"], "2100");
        assert_eq!(game.tags["WhiteTitle"], "IM");
        assert_eq!(game.moves, ["d2d4", "e7e6", "c2c4", "g7g6"]);

        let pgn = game.to_pgn().unwrap();
        assert!(pgn.contains("[Event \"Test Open\"]"));
        assert!(pgn.contains("[WhiteElo \"2100\"]"));
        assert!(pgn.contains("1. d4 e6 2. c4 g6 1-0"), "{pgn}");
    }

    #[test]
    fn xgm_line_maps_lucas_training_fields() {
        // Lucas GM training collection: xpv|event|opponent|date|opening|result|color
        let game = parse_gm_line("FV|Test Open|Carlsen, M|2020.01.02|B01|1-0|W").unwrap();
        assert_eq!(game.tags["Event"], "Test Open");
        assert_eq!(game.tags["ECO"], "B01");
        assert_eq!(game.tags["GMPlayer"], "Carlsen, M");
        assert_eq!(game.tags["Date"], "2020.01.02");
        assert_eq!(game.moves, ["e2e4"]);
    }

    #[test]
    fn gm_line_without_moves_is_skipped() {
        assert!(parse_gm_line("Event=Empty|White=A|Black=B").is_none());
        assert!(parse_gm_line("Event=Bad||not-a-move").is_none());
    }

    #[test]
    fn round_robin_pickle_is_parsed() {
        // pickle.dumps({"LI_JOURNEYS": [[(0, 1), (2, 3)], [(1, 0), (3, 2)]],
        //   "N2": 3, "N3".."N10": 0, "NUM_PERMUTATION": 5, "ENDED": True}, protocol=4)
        const FIXTURE: &[u8] = &[
            128, 4, 149, 148, 0, 0, 0, 0, 0, 0, 0, 125, 148, 40, 140, 11, 76, 73, 95, 74, 79, 85,
            82, 78, 69, 89, 83, 148, 93, 148, 40, 93, 148, 40, 75, 0, 75, 1, 134, 148, 75, 2, 75,
            3, 134, 148, 101, 93, 148, 40, 75, 1, 75, 0, 134, 148, 75, 3, 75, 2, 134, 148, 101,
            101, 140, 2, 78, 50, 148, 75, 3, 140, 2, 78, 51, 148, 75, 0, 140, 2, 78, 52, 148, 75,
            0, 140, 2, 78, 53, 148, 75, 0, 140, 2, 78, 54, 148, 75, 0, 140, 2, 78, 55, 148, 75, 0,
            140, 2, 78, 56, 148, 75, 0, 140, 2, 78, 57, 148, 75, 0, 140, 3, 78, 49, 48, 148, 75, 0,
            140, 15, 78, 85, 77, 95, 80, 69, 82, 77, 85, 84, 65, 84, 73, 79, 78, 148, 75, 5, 140,
            5, 69, 78, 68, 69, 68, 148, 136, 117, 46,
        ];
        let settings = unpickle(FIXTURE).expect("fixture is a valid pickle");
        let line = round_robin_summary(8, &settings);
        assert!(line.contains("8 players: 2 journeys, 4 games"), "{line}");
        assert!(line.contains("N2..N10=3/0/0/0/0/0/0/0/0"), "{line}");
        assert!(line.contains("NUM_PERMUTATION=5"), "{line}");
        assert!(line.contains("ENDED=true"), "{line}");
    }

    #[test]
    fn imports_text_and_sqlite_collections_with_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let gm = dir.path().join("collection.gm");
        std::fs::write(
            &gm,
            "Event=Test Open|Site=Paris|Date=2020.01.02|Round=1.2|White=Alice|Black=Bob|\
             WhiteElo=2100|BlackElo=2000|Result=1-0||d2d4 e7e6 c2c4 g7g6#\n",
        )
        .unwrap();
        let db_path = dir.path().join("lucas.duckdb");
        let token = crate::import::CancellationToken::new();
        let result = import_lucas_databases(&[gm.clone()], &db_path, &token, |_| {}).unwrap();
        assert_eq!(result.imported, 1);
        assert_eq!(result.skipped, 0);
        assert_eq!(result.sources.len(), 1);
        let db = Database::open_existing(&db_path).unwrap();
        let info = db.db_info(&db_path).unwrap();
        assert_eq!(info.title, "Lucas databases");
        assert_eq!(info.description, "Imported from Lucas Chess collections");
        let game = db.get_game(0).unwrap().unwrap();
        assert_eq!(game.white, "Alice");
        assert_eq!(game.black, "Bob");
        assert_eq!(game.moves.contains("d4"), true);
        drop(db);

        let cancelled_path = dir.path().join("cancelled.duckdb");
        let cancelled = crate::import::CancellationToken::new();
        cancelled.cancel();
        let result =
            import_lucas_databases(&[gm.clone()], &cancelled_path, &cancelled, |_| {}).unwrap();
        assert_eq!(result.imported, 0);
        assert!(!cancelled_path.exists());

        // SQLite Games collection with XPV + headers.
        let sqlite_path = dir.path().join("lucas.sqlite");
        {
            let sqlite = Sqlite::open(&sqlite_path).unwrap();
            sqlite
                .execute_batch(
                    "CREATE TABLE Games (EVENT TEXT, WHITE TEXT, BLACK TEXT, RESULT TEXT, XPV TEXT);
                     INSERT INTO Games VALUES ('Sqlite Open', 'Carol', 'Dave', '1-0', 'FV');",
                )
                .unwrap();
        }
        let db_path2 = dir.path().join("lucas-sqlite.duckdb");
        let result =
            import_lucas_databases(&[sqlite_path], &db_path2, &token, |_| {}).unwrap();
        assert_eq!(result.imported, 1);
        let db = Database::open_existing(&db_path2).unwrap();
        let game = db.get_game(0).unwrap().unwrap();
        assert_eq!(game.event, "Sqlite Open");
        assert_eq!(game.white, "Carol");
        assert!(game.moves.contains("e4"));
    }
}
