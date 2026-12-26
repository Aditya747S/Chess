//! Native training collection and resource readers (Lucas Chess `.fns`,
//! `.ini`, `.lst`, `.mfn`, `.dkv`, `.vis`, `.str`, `tactic0.bm`, `mate.15`,
//! `.xgm`-related manifests). Inputs stay in their original format; the plain
//! text readers are streaming and bounded.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, BufRead};

use chess_core::{GamePosition, Move};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

pub const MAX_FORMAT_LINE_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum FormatError {
    #[error("line {line}: exceeds {max} bytes")]
    LineTooLong { line: usize, max: usize },
    #[error("line {line}: I/O error: {reason}")]
    Io { line: usize, reason: String },
}

impl FormatError {
    pub const fn translation_key(&self) -> &'static str {
        match self {
            Self::LineTooLong { .. } => "Trainer.Error.LineTooLong",
            Self::Io { .. } => "Trainer.Error.Io",
        }
    }
}

#[derive(Clone, Copy)]
enum LineOutcome {
    Eof,
    Line,
    TooLong,
}

fn read_line_bounded<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    max: usize,
) -> io::Result<LineOutcome> {
    out.clear();
    let mut saw_any = false;
    let mut too_long = false;
    loop {
        let (consume, done) = {
            let available = reader.fill_buf()?;
            if available.is_empty() {
                return Ok(if !saw_any {
                    LineOutcome::Eof
                } else if too_long {
                    LineOutcome::TooLong
                } else {
                    LineOutcome::Line
                });
            }
            saw_any = true;
            let newline = available.iter().position(|&byte| byte == b'\n');
            let (chunk_len, consume, done) = match newline {
                Some(position) => (position, position + 1, true),
                None => (available.len(), available.len(), false),
            };
            if !too_long {
                if out.len().saturating_add(chunk_len) > max {
                    too_long = true;
                } else {
                    out.push_str(&String::from_utf8_lossy(&available[..chunk_len]));
                }
            }
            (consume, done)
        };
        reader.consume(consume);
        if done {
            return Ok(if too_long {
                LineOutcome::TooLong
            } else {
                LineOutcome::Line
            });
        }
    }
}

/// Bounded line reader shared by the plain-text collection readers.
pub struct BoundedLines<R: BufRead> {
    reader: R,
    line: String,
    line_no: usize,
    max: usize,
}

impl<R: BufRead> BoundedLines<R> {
    pub fn new(reader: R) -> Self {
        Self::with_max(reader, MAX_FORMAT_LINE_BYTES)
    }

    pub fn with_max(reader: R, max: usize) -> Self {
        Self {
            reader,
            line: String::new(),
            line_no: 0,
            max,
        }
    }

    pub fn line_no(&self) -> usize {
        self.line_no
    }

    /// Reads the next line without its trailing CR/LF. Too-long lines are
    /// consumed and reported as an error; the next call continues in sync.
    pub fn next_line(&mut self) -> Result<Option<&str>, FormatError> {
        self.line_no = self.line_no.saturating_add(1);
        let line_no = self.line_no;
        match read_line_bounded(&mut self.reader, &mut self.line, self.max) {
            Ok(LineOutcome::Eof) => Ok(None),
            Ok(LineOutcome::Line) => Ok(Some(self.line.trim_end_matches(['\r', '\n']))),
            Ok(LineOutcome::TooLong) => Err(FormatError::LineTooLong {
                line: line_no,
                max: self.max,
            }),
            Err(err) => Err(FormatError::Io {
                line: line_no,
                reason: err.to_string(),
            }),
        }
    }
}

/// Completes a placement-only / partial FEN (`w - - 0 1` defaults).
pub fn normalize_fen(fen: &str) -> String {
    let mut parts: Vec<&str> = fen.split_whitespace().collect();
    if parts.is_empty() {
        return String::new();
    }
    let defaults = ["w", "-", "-", "0", "1"];
    while parts.len() < 6 {
        let default = defaults.get(parts.len() - 1).copied().unwrap_or("-");
        parts.push(default);
    }
    parts.truncate(6);
    parts.join(" ")
}

pub fn is_commented_line(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with('#') || line.starts_with(';') || line.starts_with("//")
}

/// Structural FEN check: eight ranks that each add up to eight squares.
pub fn is_fen_like(fen: &str) -> bool {
    let Some(placement) = fen.trim().split_whitespace().next() else {
        return false;
    };
    let ranks: Vec<&str> = placement.split('/').collect();
    if ranks.len() != 8 {
        return false;
    }
    ranks.into_iter().all(|rank| {
        let mut total = 0u32;
        for ch in rank.chars() {
            match ch {
                '1'..='8' => total += ch.to_digit(10).unwrap_or(0),
                'r' | 'n' | 'b' | 'q' | 'k' | 'p' | 'R' | 'N' | 'B' | 'Q' | 'K' | 'P' => {
                    total += 1
                }
                _ => return false,
            }
        }
        total == 8
    })
}

/// Parses a UCI move and checks it is legal in `fen`.
pub fn parse_legal_uci(fen: &str, uci: &str) -> Option<Move> {
    let pos = GamePosition::from_fen(fen).ok()?;
    let mv = pos.parse_uci(uci).ok()?;
    pos.is_legal(mv).then_some(mv)
}

fn flip_turn(fen: &str) -> String {
    let mut parts: Vec<&str> = fen.split_whitespace().collect();
    if parts.len() < 2 {
        return fen.to_owned();
    }
    parts[1] = if parts[1] == "b" { "w" } else { "b" };
    parts.join(" ")
}

fn with_turn_for(fen: &str, uci: &str) -> Option<String> {
    if uci.parse::<chess_core::shakmaty::uci::UciMove>().is_err() {
        return None;
    }
    for candidate in [fen.to_owned(), flip_turn(fen)] {
        if parse_legal_uci(&candidate, uci).is_some() {
            return Some(candidate);
        }
    }
    None
}

// --------------------------------------------------------------------------- .fns

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnsEntry {
    pub fen: String,
    pub label: String,
    pub solution: String,
}

pub fn parse_fns_line(line: &str) -> Option<FnsEntry> {
    let line = line.trim();
    if line.is_empty() || is_commented_line(line) {
        return None;
    }
    let mut parts = line.split('|');
    let fen = normalize_fen(parts.next().unwrap_or(""));
    if fen.is_empty() {
        return None;
    }
    let label = parts.next().unwrap_or("").trim().to_owned();
    let solution = parts.collect::<Vec<_>>().join("|").trim().to_owned();
    Some(FnsEntry {
        fen,
        label,
        solution,
    })
}

/// Streaming `.fns` reader (`FEN|label|solution`).
pub struct FnsReader<R: BufRead> {
    lines: BoundedLines<R>,
}

impl<R: BufRead> FnsReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
        }
    }

    pub fn next_entry(&mut self) -> Option<Result<FnsEntry, FormatError>> {
        loop {
            match self.lines.next_line() {
                Ok(None) => return None,
                Err(err) => return Some(Err(err)),
                Ok(Some(line)) => {
                    if let Some(entry) = parse_fns_line(line) {
                        return Some(Ok(entry));
                    }
                }
            }
        }
    }
}

pub fn parse_fns(text: &str) -> Vec<FnsEntry> {
    let mut reader = FnsReader::new(text.as_bytes());
    let mut entries = Vec::new();
    while let Some(item) = reader.next_entry() {
        if let Ok(entry) = item {
            entries.push(entry);
        }
    }
    entries
}

// --------------------------------------------------------------------------- .ini

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IniEndingEntry {
    pub section: String,
    pub fen: String,
    pub label: String,
    pub moves: Vec<String>,
}

/// Streaming Lucas endgame catalog reader (`[M3]` sections).
pub struct EndingsIniReader<R: BufRead> {
    lines: BoundedLines<R>,
    section: String,
}

impl<R: BufRead> EndingsIniReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
            section: String::new(),
        }
    }

    pub fn next_entry(&mut self) -> Option<Result<IniEndingEntry, FormatError>> {
        loop {
            let line = match self.lines.next_line() {
                Ok(None) => return None,
                Err(err) => return Some(Err(err)),
                Ok(Some(line)) => line.trim(),
            };
            if line.is_empty() || is_commented_line(line) {
                continue;
            }
            if line.len() > 2 && line.starts_with('[') && line.ends_with(']') {
                self.section = line[1..line.len() - 1].trim().to_owned();
                continue;
            }
            let mut parts = line.split('|');
            let fen = normalize_fen(parts.next().unwrap_or(""));
            if fen.is_empty() {
                continue;
            }
            let label = parts.next().unwrap_or("").trim().to_owned();
            let moves = parts
                .next()
                .unwrap_or("")
                .trim()
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            return Some(Ok(IniEndingEntry {
                section: self.section.clone(),
                fen,
                label,
                moves,
            }));
        }
    }
}

pub fn parse_endings_ini(text: &str) -> Vec<IniEndingEntry> {
    let mut reader = EndingsIniReader::new(text.as_bytes());
    let mut entries = Vec::new();
    while let Some(item) = reader.next_entry() {
        if let Ok(entry) = item {
            entries.push(entry);
        }
    }
    entries
}

// --------------------------------------------------------------------------- .lst

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MateSeed {
    pub fen: String,
    pub solution: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Streaming `mate*.lst` reader: `FEN,move|FEN,move|...`, inferring the side
/// to move when the placement-only FEN defaults to the wrong colour.
pub struct MateListReader<R: BufRead> {
    lines: BoundedLines<R>,
    pending: VecDeque<MateSeed>,
}

impl<R: BufRead> MateListReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
            pending: VecDeque::new(),
        }
    }

    pub fn next_seed(&mut self) -> Option<Result<MateSeed, FormatError>> {
        loop {
            if let Some(seed) = self.pending.pop_front() {
                return Some(Ok(seed));
            }
            let line = match self.lines.next_line() {
                Ok(None) => return None,
                Err(err) => return Some(Err(err)),
                Ok(Some(line)) => line.trim(),
            };
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            for segment in line.split('|') {
                let Some((fen_part, move_part)) = segment.split_once(',') else {
                    continue;
                };
                let move_text = move_part.trim();
                if fen_part.trim().is_empty() || move_text.is_empty() {
                    continue;
                }
                let Some(fen) = with_turn_for(&normalize_fen(fen_part.trim()), move_text) else {
                    continue;
                };
                self.pending.push_back(MateSeed {
                    fen,
                    solution: vec![move_text.to_owned()],
                    label: None,
                });
            }
        }
    }
}

pub fn parse_mate_list(text: &str, limit: usize) -> Vec<MateSeed> {
    let mut reader = MateListReader::new(text.as_bytes());
    let mut out = Vec::new();
    while out.len() < limit {
        match reader.next_seed() {
            None => break,
            Some(Ok(seed)) => out.push(seed),
            Some(Err(_)) => break,
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HalfMateEntry {
    pub fen: String,
    pub moves: Vec<String>,
}

/// Streaming half-mate `.lst` reader: `FEN,uci moves|FEN,uci moves`.
pub struct HalfMateListReader<R: BufRead> {
    lines: BoundedLines<R>,
    pending: VecDeque<HalfMateEntry>,
}

impl<R: BufRead> HalfMateListReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
            pending: VecDeque::new(),
        }
    }

    pub fn next_entry(&mut self) -> Option<Result<HalfMateEntry, FormatError>> {
        loop {
            if let Some(entry) = self.pending.pop_front() {
                return Some(Ok(entry));
            }
            let line = match self.lines.next_line() {
                Ok(None) => return None,
                Err(err) => return Some(Err(err)),
                Ok(Some(line)) => line.trim(),
            };
            if line.is_empty() || is_commented_line(line) {
                continue;
            }
            for chunk in line.split('|') {
                let Some(comma) = chunk.find(',') else {
                    continue;
                };
                let fen = normalize_fen(&chunk[..comma]);
                let moves: Vec<String> = chunk[comma + 1..]
                    .trim()
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect();
                if !fen.is_empty() && !moves.is_empty() {
                    self.pending.push_back(HalfMateEntry { fen, moves });
                }
            }
        }
    }
}

pub fn parse_mate_lines(text: &str) -> Vec<HalfMateEntry> {
    let mut reader = HalfMateListReader::new(text.as_bytes());
    let mut out = Vec::new();
    while let Some(item) = reader.next_entry() {
        if let Ok(entry) = item {
            out.push(entry);
        }
    }
    out
}

// --------------------------------------------------------------------------- .mfn

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRecord {
    pub headers: BTreeMap<String, String>,
    pub moves: Vec<String>,
}

pub fn is_uci_token(token: &str) -> bool {
    let bytes = token.as_bytes();
    if bytes.len() != 4 && bytes.len() != 5 {
        return false;
    }
    let file = |b: u8| (b'a'..=b'h').contains(&b);
    let rank = |b: u8| (b'1'..=b'8').contains(&b);
    if !(file(bytes[0]) && rank(bytes[1]) && file(bytes[2]) && rank(bytes[3])) {
        return false;
    }
    bytes.len() == 4 || matches!(bytes[4], b'q' | b'r' | b'b' | b'n')
}

fn parse_mfn_line(line: &str) -> Option<GameRecord> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let mut parts = line.split("||");
    let header_part = parts.next()?;
    let moves_part = parts.next()?;
    let mut headers = BTreeMap::new();
    for field in header_part.split('|') {
        let trimmed = field.trim();
        let Some(space) = trimmed.find(' ') else {
            continue;
        };
        if space == 0 {
            continue;
        }
        headers.insert(
            trimmed[..space].to_owned(),
            trimmed[space + 1..].trim().to_owned(),
        );
    }
    let moves: Vec<String> = moves_part
        .trim()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    if headers.is_empty() || moves.is_empty() {
        return None;
    }
    if !moves.iter().all(|mv| is_uci_token(mv)) {
        return None;
    }
    Some(GameRecord { headers, moves })
}

/// Streaming `.mfn` game reader (`Header value|...||uci moves||number`).
pub struct GamesMfnReader<R: BufRead> {
    lines: BoundedLines<R>,
}

impl<R: BufRead> GamesMfnReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
        }
    }

    pub fn next_game(&mut self) -> Option<Result<GameRecord, FormatError>> {
        loop {
            match self.lines.next_line() {
                Ok(None) => return None,
                Err(err) => return Some(Err(err)),
                Ok(Some(line)) => {
                    if let Some(game) = parse_mfn_line(line) {
                        return Some(Ok(game));
                    }
                }
            }
        }
    }
}

pub fn parse_games_mfn(text: &str) -> Vec<GameRecord> {
    let mut reader = GamesMfnReader::new(text.as_bytes());
    let mut out = Vec::new();
    while let Some(item) = reader.next_game() {
        if let Ok(game) = item {
            out.push(game);
        }
    }
    out
}

// --------------------------------------------------------------------------- .dkv

/// Streaming reader for the Python-style nested FEN lists in `.dkv` files.
pub struct FindAllMovesDkvReader<R: BufRead> {
    reader: R,
    lookahead: Option<u8>,
    started: bool,
    done: bool,
}

impl<R: BufRead> FindAllMovesDkvReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            reader,
            lookahead: None,
            started: false,
            done: false,
        }
    }

    fn next_byte(&mut self) -> Result<Option<u8>, FormatError> {
        if let Some(byte) = self.lookahead.take() {
            return Ok(Some(byte));
        }
        let mut buf = [0u8; 1];
        loop {
            match self.reader.read(&mut buf) {
                Ok(0) => return Ok(None),
                Ok(_) => return Ok(Some(buf[0])),
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) => {
                    return Err(FormatError::Io {
                        line: 0,
                        reason: err.to_string(),
                    });
                }
            }
        }
    }

    fn peek_byte(&mut self) -> Result<Option<u8>, FormatError> {
        if self.lookahead.is_none() {
            self.lookahead = self.next_byte()?;
        }
        Ok(self.lookahead)
    }

    fn skip_ws(&mut self) -> Result<Option<u8>, FormatError> {
        loop {
            match self.peek_byte()? {
                Some(byte) if byte.is_ascii_whitespace() => {
                    self.lookahead = None;
                }
                other => return Ok(other),
            }
        }
    }

    fn read_quoted(&mut self, quote: u8) -> Result<Option<String>, FormatError> {
        let mut bytes = Vec::new();
        loop {
            let Some(byte) = self.next_byte()? else {
                return Ok(None);
            };
            if byte == b'\\' {
                if let Some(escaped) = self.next_byte()? {
                    bytes.push(escaped);
                }
                continue;
            }
            if byte == quote {
                return Ok(Some(String::from_utf8_lossy(&bytes).into_owned()));
            }
            bytes.push(byte);
        }
    }

    /// Next non-empty list of normalized FENs.
    pub fn next_level(&mut self) -> Option<Result<Vec<String>, FormatError>> {
        if self.done {
            return None;
        }
        loop {
            if !self.started {
                match self.skip_ws() {
                    Ok(Some(b'[')) => {
                        self.lookahead = None;
                        self.started = true;
                    }
                    Ok(Some(_)) | Ok(None) => {
                        self.lookahead = None;
                        self.done = true;
                        return None;
                    }
                    Err(err) => {
                        self.done = true;
                        return Some(Err(err));
                    }
                }
                continue;
            }
            match self.skip_ws() {
                Ok(Some(b'[')) => {
                    self.lookahead = None;
                    let mut level = Vec::new();
                    loop {
                        match self.skip_ws() {
                            Ok(Some(b']')) => {
                                self.lookahead = None;
                                break;
                            }
                            Ok(Some(b',')) => self.lookahead = None,
                            Ok(Some(quote @ (b'\'' | b'"'))) => {
                                self.lookahead = None;
                                match self.read_quoted(quote) {
                                    Ok(Some(raw)) => {
                                        let fen = raw.trim();
                                        if is_fen_like(fen) {
                                            level.push(normalize_fen(fen));
                                        }
                                    }
                                    Ok(None) => break,
                                    Err(err) => return Some(Err(err)),
                                }
                            }
                            Ok(Some(_)) => self.lookahead = None,
                            Ok(None) => break,
                            Err(err) => return Some(Err(err)),
                        }
                    }
                    if !level.is_empty() {
                        return Some(Ok(level));
                    }
                }
                Ok(Some(b']')) => {
                    self.lookahead = None;
                    self.done = true;
                    return None;
                }
                Ok(Some(_)) => self.lookahead = None,
                Ok(None) => {
                    self.done = true;
                    return None;
                }
                Err(err) => {
                    self.done = true;
                    return Some(Err(err));
                }
            }
        }
    }
}

pub fn parse_find_all_moves_dkv(text: &str) -> Vec<Vec<String>> {
    let mut reader = FindAllMovesDkvReader::new(text.as_bytes());
    let mut out = Vec::new();
    while let Some(item) = reader.next_level() {
        if let Ok(level) = item {
            out.push(level);
        }
    }
    out
}

// --------------------------------------------------------------------------- .vis

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlancePositionEntry {
    pub label: String,
    pub fens: Vec<String>,
}

pub fn parse_vis_line(line: &str) -> Option<GlancePositionEntry> {
    let line = line.trim();
    if line.is_empty() || is_commented_line(line) {
        return None;
    }
    let mut parts = line.split('|');
    let label = parts.next()?.trim().to_owned();
    let fens: Vec<String> = parts
        .map(str::trim)
        .filter(|part| is_fen_like(part))
        .map(normalize_fen)
        .collect();
    if label.is_empty() || fens.is_empty() {
        return None;
    }
    Some(GlancePositionEntry { label, fens })
}

pub struct BoardAtAGlanceVisReader<R: BufRead> {
    lines: BoundedLines<R>,
}

impl<R: BufRead> BoardAtAGlanceVisReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
        }
    }

    pub fn next_entry(&mut self) -> Option<Result<GlancePositionEntry, FormatError>> {
        loop {
            match self.lines.next_line() {
                Ok(None) => return None,
                Err(err) => return Some(Err(err)),
                Ok(Some(line)) => {
                    if let Some(entry) = parse_vis_line(line) {
                        return Some(Ok(entry));
                    }
                }
            }
        }
    }
}

pub fn parse_board_at_a_glance_vis(text: &str) -> Vec<GlancePositionEntry> {
    let mut reader = BoardAtAGlanceVisReader::new(text.as_bytes());
    let mut out = Vec::new();
    while let Some(item) = reader.next_entry() {
        if let Ok(entry) = item {
            out.push(entry);
        }
    }
    out
}

// --------------------------------------------------------------------------- tactic0.bm

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tactic0Entry {
    pub fen: String,
    pub key_move: String,
    pub continuation: String,
    pub tags: String,
    pub difficulty: String,
}

pub fn parse_tactic0_line(line: &str) -> Option<Tactic0Entry> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let fields: Vec<&str> = line.split('|').collect();
    let fen = fields.first().copied().unwrap_or("").trim();
    let key_move = fields.get(1).copied().unwrap_or("").trim();
    if fen.is_empty() || key_move.is_empty() {
        return None;
    }
    Some(Tactic0Entry {
        fen: fen.to_owned(),
        key_move: key_move.to_owned(),
        continuation: fields.get(2).copied().unwrap_or("").trim().to_owned(),
        tags: fields.get(3).copied().unwrap_or("").trim().to_owned(),
        difficulty: fields.get(4).copied().unwrap_or("").trim().to_owned(),
    })
}

pub struct Tactic0Reader<R: BufRead> {
    lines: BoundedLines<R>,
}

impl<R: BufRead> Tactic0Reader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
        }
    }

    pub fn next_entry(&mut self) -> Option<Result<Tactic0Entry, FormatError>> {
        loop {
            match self.lines.next_line() {
                Ok(None) => return None,
                Err(err) => return Some(Err(err)),
                Ok(Some(line)) => {
                    if let Some(entry) = parse_tactic0_line(line) {
                        return Some(Ok(entry));
                    }
                }
            }
        }
    }
}

// --------------------------------------------------------------------------- mate.15

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mate15Record {
    pub fen: String,
    pub info: String,
    pub key_move: String,
    /// Insertion order is preserved so seeded defense picks match the file.
    pub replies: Vec<(String, String)>,
}

fn read_quoted(text: &str, start: usize) -> Option<(String, usize)> {
    if text.as_bytes().get(start) != Some(&b'\'') {
        return None;
    }
    let mut i = start + 1;
    let mut out = String::new();
    while i < text.len() {
        let ch = text[i..].chars().next()?;
        i += ch.len_utf8();
        if ch == '\'' {
            return Some((out, i));
        }
        out.push(ch);
    }
    None
}

fn skip_dict_ws_comma(text: &str, mut i: usize) -> usize {
    let bytes = text.as_bytes();
    while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
        i += 1;
    }
    i
}

/// Reads `{'e5f4': 'e1g3', ...}` without evaluating Python.
pub fn parse_mate15_dict(raw: &str) -> Option<Vec<(String, String)>> {
    let text = raw.trim();
    if text.len() < 2 || !text.starts_with('{') || !text.ends_with('}') {
        return None;
    }
    let inner = &text[1..text.len() - 1];
    let mut replies: Vec<(String, String)> = Vec::new();
    let mut i = skip_dict_ws_comma(inner, 0);
    while i < inner.len() {
        let (key, next) = read_quoted(inner, i)?;
        if !is_uci_token(&key) {
            return None;
        }
        i = next;
        while i < inner.len() && inner.as_bytes()[i].is_ascii_whitespace() {
            i += 1;
        }
        if inner.as_bytes().get(i) != Some(&b':') {
            return None;
        }
        i += 1;
        while i < inner.len() && inner.as_bytes()[i].is_ascii_whitespace() {
            i += 1;
        }
        let (value, next) = read_quoted(inner, i)?;
        if !is_uci_token(&value) {
            return None;
        }
        i = next;
        if let Some(existing) = replies.iter_mut().find(|(k, _)| *k == key) {
            existing.1 = value;
        } else {
            replies.push((key, value));
        }
        i = skip_dict_ws_comma(inner, i);
    }
    Some(replies)
}

fn parse_mate15_line(line: &str) -> Option<Mate15Record> {
    let line = line.trim();
    if line.is_empty() || is_commented_line(line) {
        return None;
    }
    let parts: Vec<&str> = line.split('|').collect();
    if parts.len() != 4 {
        return None;
    }
    let [fen, info, key_move, dict_text] = [parts[0], parts[1], parts[2], parts[3]];
    if GamePosition::from_fen(fen).is_err() {
        return None;
    }
    let key = parse_legal_uci(fen, key_move)?;
    let replies = parse_mate15_dict(dict_text)?;
    let mut after_key = GamePosition::from_fen(fen).ok()?;
    after_key.play(key).ok()?;
    if replies.is_empty() && !after_key.is_checkmate() {
        return None;
    }
    for (reply, answer) in &replies {
        let reply_move = parse_legal_uci(&after_key.to_fen(), reply)?;
        let mut after_reply = after_key.clone();
        after_reply.play(reply_move).ok()?;
        let answer_move = parse_legal_uci(&after_reply.to_fen(), answer)?;
        after_reply.play(answer_move).ok()?;
        if !after_reply.is_checkmate() {
            return None;
        }
    }
    Some(Mate15Record {
        fen: fen.to_owned(),
        info: info.trim().to_owned(),
        key_move: key_move.trim().to_owned(),
        replies,
    })
}

pub struct Mate15Reader<R: BufRead> {
    lines: BoundedLines<R>,
}

impl<R: BufRead> Mate15Reader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
        }
    }

    pub fn next_record(&mut self) -> Option<Result<Mate15Record, FormatError>> {
        loop {
            match self.lines.next_line() {
                Ok(None) => return None,
                Err(err) => return Some(Err(err)),
                Ok(Some(line)) => {
                    if let Some(record) = parse_mate15_line(line) {
                        return Some(Ok(record));
                    }
                }
            }
        }
    }
}

pub fn parse_mate15(text: &str) -> Vec<Mate15Record> {
    let mut reader = Mate15Reader::new(text.as_bytes());
    let mut out = Vec::new();
    while let Some(item) = reader.next_record() {
        if let Ok(record) = item {
            out.push(record);
        }
    }
    out
}

// --------------------------------------------------------------------------- Everest .str

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EverestGame {
    pub labels: BTreeMap<String, String>,
    pub fen: Option<String>,
    pub moves: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EverestTour {
    pub name: String,
    pub games: Vec<EverestGame>,
}

/// Decodes Lucas' XPV string (`|fen|` prefix optional, two chars per move).
pub fn decode_xpv(xpv: &str) -> (Option<String>, Vec<String>) {
    let mut text = xpv.trim();
    let mut fen = None;
    if let Some(rest) = text.strip_prefix('|') {
        if let Some(end) = rest.find('|') {
            fen = Some(rest[..end].to_owned());
            text = &rest[end + 1..];
        }
    }
    let files = b"abcdefgh";
    let square_at = |code: u32| -> Option<String> {
        if code < 58 {
            return None;
        }
        let square = code - 58;
        if square > 63 {
            return None;
        }
        let file = files[(square % 8) as usize] as char;
        let rank = (square / 8 + 1).to_string();
        Some(format!("{file}{rank}"))
    };
    let bytes = text.as_bytes();
    let mut moves = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let (Some(from), Some(to)) = (
            square_at(u32::from(bytes[i])),
            square_at(u32::from(bytes[i + 1])),
        ) else {
            break;
        };
        let mut uci = format!("{from}{to}");
        i += 2;
        if let Some(&code) = bytes.get(i) {
            let role = match code {
                b'2' => Some('q'),
                b'3' => Some('r'),
                b'4' => Some('b'),
                b'5' => Some('n'),
                _ => None,
            };
            if let Some(role) = role {
                uci.push(role);
                i += 1;
            }
        }
        moves.push(uci);
    }
    (fen, moves)
}

#[derive(Clone, Debug)]
enum PyValue {
    Str(String),
    List(Vec<PyValue>),
    Dict(BTreeMap<String, PyValue>),
    Bool(bool),
    Null,
    Number(f64),
}

struct LiteralParser<'a> {
    text: &'a str,
    index: usize,
}

impl<'a> LiteralParser<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, index: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.index..].chars().next()
    }

    fn next_char(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.index += ch.len_utf8();
        Some(ch)
    }

    fn ws(&mut self) {
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() {
                self.index += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn parse(mut self) -> Option<PyValue> {
        let value = self.value()?;
        self.ws();
        if self.index != self.text.len() {
            return None;
        }
        Some(value)
    }

    fn value(&mut self) -> Option<PyValue> {
        self.ws();
        match self.peek()? {
            '\'' | '"' => self.string(),
            '[' => self.list(),
            '(' => self.tuple(),
            '{' => self.dict(),
            _ => self.atom(),
        }
    }

    fn string(&mut self) -> Option<PyValue> {
        let quote = self.next_char()?;
        let mut out = String::new();
        while let Some(ch) = self.next_char() {
            if ch == quote {
                return Some(PyValue::Str(out));
            }
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            let escaped = self.next_char()?;
            match escaped {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'x' => {
                    let mut hex = String::new();
                    for _ in 0..2 {
                        hex.push(self.next_char()?);
                    }
                    let value = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(value)?);
                }
                'u' => {
                    let mut hex = String::new();
                    for _ in 0..4 {
                        hex.push(self.next_char()?);
                    }
                    let value = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(value)?);
                }
                other => out.push(other),
            }
        }
        None
    }

    fn list(&mut self) -> Option<PyValue> {
        self.next_char()?;
        let mut out = Vec::new();
        loop {
            self.ws();
            match self.peek()? {
                ']' => {
                    self.next_char();
                    return Some(PyValue::List(out));
                }
                _ => out.push(self.value()?),
            }
            self.ws();
            if self.peek() == Some(',') {
                self.next_char();
            }
        }
    }

    fn tuple(&mut self) -> Option<PyValue> {
        self.next_char()?;
        let mut out = Vec::new();
        loop {
            self.ws();
            match self.peek()? {
                ')' => {
                    self.next_char();
                    return Some(PyValue::List(out));
                }
                _ => out.push(self.value()?),
            }
            self.ws();
            if self.peek() == Some(',') {
                self.next_char();
            }
        }
    }

    fn dict(&mut self) -> Option<PyValue> {
        self.next_char()?;
        let mut out = BTreeMap::new();
        loop {
            self.ws();
            match self.peek()? {
                '}' => {
                    self.next_char();
                    return Some(PyValue::Dict(out));
                }
                _ => {
                    let key = self.value()?;
                    self.ws();
                    if self.peek() == Some(':') {
                        self.next_char();
                    }
                    let value = self.value()?;
                    if let PyValue::Str(key) = key {
                        out.insert(key, value);
                    }
                }
            }
            self.ws();
            if self.peek() == Some(',') {
                self.next_char();
            }
        }
    }

    fn atom(&mut self) -> Option<PyValue> {
        let start = self.index;
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() || matches!(ch, ',' | ']' | '}' | ':') {
                break;
            }
            self.index += ch.len_utf8();
        }
        let word = &self.text[start..self.index];
        if word.is_empty() {
            return None;
        }
        Some(match word {
            "True" => PyValue::Bool(true),
            "False" => PyValue::Bool(false),
            "None" => PyValue::Null,
            _ => PyValue::Number(word.parse::<f64>().ok()?),
        })
    }
}

fn as_dict(value: &PyValue) -> Option<&BTreeMap<String, PyValue>> {
    match value {
        PyValue::Dict(map) => Some(map),
        _ => None,
    }
}

fn as_list(value: &PyValue) -> Option<&[PyValue]> {
    match value {
        PyValue::List(items) => Some(items),
        _ => None,
    }
}

fn as_str(value: &PyValue) -> Option<&str> {
    match value {
        PyValue::Str(text) => Some(text),
        _ => None,
    }
}

fn label_map(raw: Option<&PyValue>) -> BTreeMap<String, String> {
    let mut labels = BTreeMap::new();
    let Some(items) = raw.and_then(as_list) else {
        return labels;
    };
    for pair in items {
        let Some(values) = as_list(pair) else {
            continue;
        };
        if values.len() >= 2 {
            let key = match &values[0] {
                PyValue::Str(s) => s.clone(),
                PyValue::Number(n) => n.to_string(),
                PyValue::Bool(b) => b.to_string(),
                _ => continue,
            };
            let value = match &values[1] {
                PyValue::Str(s) => s.clone(),
                PyValue::Number(n) => n.to_string(),
                PyValue::Bool(b) => b.to_string(),
                _ => continue,
            };
            labels.insert(key, value);
        }
    }
    labels
}

pub fn parse_everest_str(text: &str) -> Vec<EverestTour> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let Some(PyValue::List(entries)) = LiteralParser::new(text).parse() else {
        return Vec::new();
    };
    let mut tours = Vec::new();
    for entry in entries {
        let Some(record) = as_dict(&entry) else {
            continue;
        };
        let Some(games_raw) = record.get("GAMES").and_then(as_list) else {
            continue;
        };
        let mut games = Vec::new();
        for raw in games_raw {
            let Some(game) = as_dict(raw) else {
                continue;
            };
            let Some(xpv) = game.get("XPV").and_then(as_str) else {
                continue;
            };
            let labels = label_map(game.get("LABELS"));
            let (decoded_fen, moves) = decode_xpv(xpv);
            if moves.is_empty() {
                continue;
            }
            let fen = decoded_fen.or_else(|| labels.get("FEN").cloned());
            games.push(EverestGame { labels, fen, moves });
        }
        if !games.is_empty() {
            let name = record
                .get("TOURNEY")
                .and_then(as_str)
                .unwrap_or("")
                .to_owned();
            tours.push(EverestTour { name, games });
        }
    }
    tours
}

// --------------------------------------------------------------------------- opening list / gm resources

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningLine {
    pub level: u32,
    pub moves: Vec<String>,
}

pub struct OpeningLinesReader<R: BufRead> {
    lines: BoundedLines<R>,
}

impl<R: BufRead> OpeningLinesReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
        }
    }

    pub fn next_line(&mut self) -> Option<Result<OpeningLine, FormatError>> {
        loop {
            let line = match self.lines.next_line() {
                Ok(None) => return None,
                Err(err) => return Some(Err(err)),
                Ok(Some(line)) => line.trim(),
            };
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split('|');
            let level_text = parts.next().unwrap_or("").trim();
            let moves_text = parts.next().unwrap_or("").trim();
            let Ok(level) = level_text.parse::<u32>() else {
                continue;
            };
            if level < 1 {
                continue;
            }
            let moves: Vec<String> = moves_text
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            if moves.is_empty() {
                continue;
            }
            return Some(Ok(OpeningLine { level, moves }));
        }
    }
}

pub fn parse_opening_lines(text: &str) -> Vec<OpeningLine> {
    let mut reader = OpeningLinesReader::new(text.as_bytes());
    let mut out = Vec::new();
    while let Some(item) = reader.next_line() {
        if let Ok(line) = item {
            out.push(line);
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GmEntry {
    pub gm: String,
    pub name: String,
    pub file_size: u64,
    pub games: u64,
    pub sex: String,
    pub birth_year: Option<i32>,
}

pub fn parse_int_prefix(text: &str) -> Option<i64> {
    let text = text.trim();
    let mut chars = text.chars().peekable();
    let mut sign = 1i64;
    if matches!(chars.peek(), Some('+') | Some('-')) {
        if chars.next() == Some('-') {
            sign = -1;
        }
    }
    let mut digits = String::new();
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            chars.next();
        } else {
            break;
        }
    }
    if digits.is_empty() {
        return None;
    }
    digits.parse::<i64>().ok().map(|value| value * sign)
}

pub fn parse_gm_list(text: &str) -> Vec<GmEntry> {
    let mut reader = GmListReader::new(text.as_bytes());
    let mut out = Vec::new();
    while let Some(item) = reader.next_entry() {
        if let Ok(entry) = item {
            out.push(entry);
        }
    }
    out
}

pub struct GmListReader<R: BufRead> {
    lines: BoundedLines<R>,
}

impl<R: BufRead> GmListReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
        }
    }

    pub fn next_entry(&mut self) -> Option<Result<GmEntry, FormatError>> {
        loop {
            let line = match self.lines.next_line() {
                Ok(None) => return None,
                Err(err) => return Some(Err(err)),
                Ok(Some(line)) => line.trim(),
            };
            if line.is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split('|').map(str::trim).collect();
            let gm = fields.first().copied().unwrap_or("");
            let name = fields.get(1).copied().unwrap_or("");
            let size_text = fields.get(2).copied().unwrap_or("");
            let games_text = fields.get(3).copied().unwrap_or("");
            let sex = fields.get(4).copied().unwrap_or("").to_owned();
            let year_text = fields.get(5).copied().unwrap_or("");
            let file_size = match size_text.parse::<f64>() {
                Ok(value) if value.is_finite() && value > 0.0 => value.floor() as u64,
                _ => continue,
            };
            let games = match games_text.parse::<f64>() {
                Ok(value) if value.is_finite() && value >= 0.0 => value.floor() as u64,
                _ => continue,
            };
            if gm.is_empty() || name.is_empty() {
                continue;
            }
            let birth_year = parse_int_prefix(year_text).and_then(|v| i32::try_from(v).ok());
            return Some(Ok(GmEntry {
                gm: gm.to_owned(),
                name: name.to_owned(),
                file_size,
                games,
                sex,
                birth_year,
            }));
        }
    }
}

pub fn parse_gm_manifest(data: &Value) -> Vec<GmEntry> {
    let Some(gms) = data.get("gms").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for raw in gms {
        let Some(entry) = raw.as_object() else {
            continue;
        };
        let Some(gm) = entry.get("gm").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(name) = entry.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(file_size) = entry.get("fileSize").and_then(Value::as_f64) else {
            continue;
        };
        let Some(games) = entry.get("games").and_then(Value::as_f64) else {
            continue;
        };
        let Some(sex) = entry.get("sex").and_then(Value::as_str) else {
            continue;
        };
        let birth_year = match entry.get("birthYear") {
            None | Some(Value::Null) => None,
            Some(Value::Number(number)) => number.as_f64().map(|v| v.round() as i32),
            Some(_) => continue,
        };
        out.push(GmEntry {
            gm: gm.to_owned(),
            name: name.to_owned(),
            file_size: file_size.max(0.0) as u64,
            games: games.max(0.0) as u64,
            sex: sex.to_owned(),
            birth_year,
        });
    }
    out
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

pub const RESOURCE_DOWNLOADS_URL: &str = "https://lucaschess.pythonanywhere.com/downloads";
pub const GM_LIST_URL: &str =
    "https://lucaschess.pythonanywhere.com/static/gm_mw/_listaGM.txt";
pub const GM_ARCHIVE_BASE_URL: &str =
    "https://lucaschess.pythonanywhere.com/static/gm_mw";
pub const GM_SUBDIR: &str = "gm_mw";
pub const GM_LIST_FILE: &str = "_listaGM.txt";
pub const GM_MANIFEST_URL: &str = "/training/gm-manifest.json";
pub const TRAINING_RESOURCE_FORMATS: [(&str, &str); 10] = [
    (".xgm", "Game collection"),
    (".fns", "Games file"),
    (".dkv", "Opening book"),
    (".mfn", "Move list"),
    (".vis", "Visualization data"),
    (".bm", "Book moves"),
    (".ini", "Settings file"),
    (".bin", "Binary data"),
    (".pgn", "PGN games"),
    (".zip", "ZIP archive"),
];

pub fn gm_archive_url(gm: &str) -> String {
    format!("{GM_ARCHIVE_BASE_URL}/{}.zip", encode_component(gm))
}

pub fn gm_xgm_file_name(gm: &str) -> String {
    format!("{gm}.xgm")
}

pub fn is_gm_installed(expected_size: u64, actual_size: Option<u64>) -> bool {
    actual_size.is_some_and(|size| size == expected_size)
}

pub fn get_resource_extension(file_name: &str) -> Option<String> {
    let dot = file_name.rfind('.')?;
    Some(file_name[dot..].to_ascii_lowercase())
}

/// Locale keys for the v0.3.3 display-only format labels.
pub const TRAINING_RESOURCE_FORMAT_KEYS: [(&str, &str); 10] = [
    (".xgm", "Training.ResourceFormat.Xgm"),
    (".fns", "Training.ResourceFormat.Fns"),
    (".dkv", "Training.ResourceFormat.Dkv"),
    (".mfn", "Training.ResourceFormat.Mfn"),
    (".vis", "Training.ResourceFormat.Vis"),
    (".bm", "Training.ResourceFormat.Bm"),
    (".ini", "Training.ResourceFormat.Ini"),
    (".bin", "Training.ResourceFormat.Bin"),
    (".pgn", "Training.ResourceFormat.Pgn"),
    (".zip", "Training.ResourceFormat.Zip"),
];

pub fn get_resource_format_label(file_name: &str) -> Option<&'static str> {
    let extension = get_resource_extension(file_name)?;
    Some(match extension.as_str() {
        ".xgm" => "Game collection",
        ".fns" => "Games file",
        ".dkv" => "Opening book",
        ".mfn" => "Move list",
        ".vis" => "Visualization data",
        ".bm" => "Book moves",
        ".ini" => "Settings file",
        ".bin" => "Binary data",
        ".pgn" => "PGN games",
        ".zip" => "ZIP archive",
        _ => return None,
    })
}

/// Locale key for a training-resource format label (UI display path).
pub fn get_resource_format_key(file_name: &str) -> Option<&'static str> {
    let extension = get_resource_extension(file_name)?;
    TRAINING_RESOURCE_FORMAT_KEYS
        .iter()
        .find(|(candidate, _)| *candidate == extension)
        .map(|(_, key)| *key)
}

pub const TRAINING_RESOURCE_EXTENSIONS: &[&str] = &[
    ".xgm", ".fns", ".dkv", ".mfn", ".vis", ".bm", ".ini", ".bin", ".pgn", ".zip",
];

pub fn is_supported_training_resource(file_name: &str) -> bool {
    get_resource_format_label(file_name).is_some()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GmGame {
    pub xpv: String,
    pub event: String,
    pub opponent: String,
    pub date: String,
    pub opening: String,
    pub result: String,
    pub color: String,
    pub moves: Vec<String>,
}

pub fn decode_xgm_xpv(xpv: &str) -> Option<Vec<String>> {
    let files = b"abcdefgh";
    let square_name = |index: u32| -> Option<String> {
        if index > 63 {
            return None;
        }
        let file = files[(index % 8) as usize] as char;
        let rank = (index / 8 + 1).to_string();
        Some(format!("{file}{rank}"))
    };
    let bytes = xpv.as_bytes();
    let mut moves = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let from = u32::from(bytes[i]);
        if !(58..=58 + 63).contains(&from) || i + 1 >= bytes.len() {
            return None;
        }
        let to = u32::from(bytes[i + 1]);
        if !(58..=58 + 63).contains(&to) {
            return None;
        }
        let mut mv = format!("{}{}", square_name(from - 58)?, square_name(to - 58)?);
        i += 2;
        if let Some(&code) = bytes.get(i) {
            if code < b':' {
                let role = match code {
                    b'2' => Some('q'),
                    b'3' => Some('r'),
                    b'4' => Some('b'),
                    b'5' => Some('n'),
                    _ => None,
                };
                let role = role?;
                mv.push(role);
                i += 1;
            }
        }
        moves.push(mv);
    }
    Some(moves)
}

pub fn parse_xgm_line(line: &str) -> Option<GmGame> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split('|').collect();
    if parts.len() != 7 {
        return None;
    }
    let moves = decode_xgm_xpv(parts[0])?;
    if moves.is_empty() {
        return None;
    }
    let [xpv, event, opponent, date, opening, result, color] =
        [parts[0], parts[1], parts[2], parts[3], parts[4], parts[5], parts[6]];
    Some(GmGame {
        xpv: xpv.to_owned(),
        event: event.to_owned(),
        opponent: opponent.to_owned(),
        date: date.to_owned(),
        opening: opening.to_owned(),
        result: result.to_owned(),
        color: color.to_owned(),
        moves,
    })
}

pub struct XgmReader<R: BufRead> {
    lines: BoundedLines<R>,
}

impl<R: BufRead> XgmReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            lines: BoundedLines::new(reader),
        }
    }

    pub fn next_game(&mut self) -> Option<Result<GmGame, FormatError>> {
        loop {
            match self.lines.next_line() {
                Ok(None) => return None,
                Err(err) => return Some(Err(err)),
                Ok(Some(line)) => {
                    if let Some(game) = parse_xgm_line(line) {
                        return Some(Ok(game));
                    }
                }
            }
        }
    }
}

pub fn parse_xgm(text: &str) -> Vec<GmGame> {
    let mut reader = XgmReader::new(text.as_bytes());
    let mut out = Vec::new();
    while let Some(item) = reader.next_game() {
        if let Ok(game) = item {
            out.push(game);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_fen_fills_defaults_and_truncates() {
        assert_eq!(
            normalize_fen("8/8/8/8/8/8/8/K6k"),
            "8/8/8/8/8/8/8/K6k w - - 0 1"
        );
        assert_eq!(
            normalize_fen("8/8/8/8/8/8/8/K6k b"),
            "8/8/8/8/8/8/8/K6k b - - 0 1"
        );
        assert_eq!(
            normalize_fen("8/8/8/8/8/8/8/K6k b - - 3 12 extra"),
            "8/8/8/8/8/8/8/K6k b - - 3 12"
        );
        assert_eq!(normalize_fen("   "), "");
    }

    #[test]
    fn fns_keeps_pipes_and_skips_comments() {
        let entries = parse_fns(
            "# comment\n\n8/8/8/8/8/8/8/K6k w|mate in one|Qa1|Qa8\nnot separated by pipe\n",
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].label, "mate in one");
        assert_eq!(entries[0].solution, "Qa1|Qa8");
        assert_eq!(parse_fns("// comment\n; another").len(), 0);
    }

    #[test]
    fn endings_ini_tracks_sections_and_moves() {
        let entries = parse_endings_ini(
            "[BP]\n4B3/8/8/K7/P1k5/8/8/8 w\n[M3]\n2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38|Blackpool; 1988|g4h3 f1e1\n",
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].section, "BP");
        assert_eq!(entries[1].label, "Blackpool; 1988");
        assert_eq!(entries[1].moves, vec!["g4h3", "f1e1"]);
    }

    #[test]
    fn mate_list_infers_turn_and_honours_limit() {
        let seeds = parse_mate_list(
            "6k1/5ppp/8/8/8/8/8/R6K,a1a8|4k3/8/8/8/8/8/1p6/4K3,b2b1q",
            10,
        );
        assert_eq!(seeds.len(), 2);
        assert_eq!(seeds[0].solution, vec!["a1a8"]);
        assert_eq!(seeds[1].fen.split(' ').nth(1), Some("b"));
        assert_eq!(parse_mate_list("6k1/5ppp/8/8/8/8/8/R6K,a1a8|x", 1).len(), 1);
    }

    #[test]
    fn half_mate_list_keeps_full_lines() {
        let entries = parse_mate_lines(
            "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1,d1d8|2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38,g4h3 f1e1 h3h1\nno comma\n",
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].moves, vec!["g4h3", "f1e1", "h3h1"]);
    }

    #[test]
    fn mfn_reader_skips_malformed_and_keeps_headers() {
        let text = "Event Test|White Alpha|Black Beta||e2e4 e7e5 g1f3||3\nBroken\nEvent Bad||e2e4 z9z9||1\nEvent Two|Site Mars|NoValue||d2d4 d7d5||2\n";
        let games = parse_games_mfn(text);
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].headers.get("Event").map(String::as_str), Some("Test"));
        assert_eq!(games[0].moves, vec!["e2e4", "e7e5", "g1f3"]);
        assert_eq!(games[1].headers.get("Site").map(String::as_str), Some("Mars"));
        assert!(!games[1].headers.contains_key("NoValue"));
    }

    #[test]
    fn dkv_reader_handles_nested_lists() {
        let text = "[\n ['8/8/8/8/8/8/8/K6k w - -', \"4k3/8/8/8/8/8/8/4K3 b - - 0 1\"],\n ['not a fen', '7k/8/8/8/8/8/8/K7 w', ''],\n]";
        let levels = parse_find_all_moves_dkv(text);
        assert_eq!(levels.len(), 2);
        assert_eq!(levels[1], vec!["7k/8/8/8/8/8/8/K7 w - - 0 1"]);
        assert!(parse_find_all_moves_dkv("not a list").is_empty());
        assert!(parse_find_all_moves_dkv("junk [[\"8/8/8/8/8/8/8/K6k w - -\"]]").is_empty());
    }

    #[test]
    fn vis_and_tactic0_readers() {
        let entries = parse_board_at_a_glance_vis(
            "Level one|8/8/8/8/8/8/8/K6k w - - 0 1|4k3/8/8/8/8/8/8/4K3 w - - 0 1\n# c\nEmpty||\nSecond|7k/8/8/8/8/8/8/K7 b - - 2 3\n",
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].fens.len(), 2);
        let entry = parse_tactic0_line("FEN|e2e4|1. e4|tag|2").unwrap();
        assert_eq!(entry.key_move, "e2e4");
        assert_eq!(entry.difficulty, "2");
    }

    #[test]
    fn mate15_parses_dicts_and_valid_records() {
        let dict = parse_mate15_dict("{'e5f4': 'e1g3', 'e4e3': 'e1e3'}").unwrap();
        assert_eq!(dict.len(), 2);
        assert_eq!(dict[0].0, "e5f4");
        assert!(parse_mate15_dict("{'e5f4': 12}").is_none());
        assert!(parse_mate15_dict("not a dict").is_none());
        assert_eq!(parse_mate15_dict("{}").unwrap().len(), 0);
        let line = "8/4K1P1/4B3/4k3/4r3/4R3/8/6Q1 w - - 0 1|Shahmat besteciliyi,2006,ABDULLAYEV Elmar|g1e1|{'e5f4': 'e1g3', 'e4e3': 'e1e3', 'e5d4': 'e1c3'}";
        let records = parse_mate15(line);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].key_move, "g1e1");
        assert_eq!(records[0].replies.len(), 3);
        let bad = [
            "# comment",
            "not a fen|info|e2e4|{'e7e5': 'd2d4'}",
            "8/4K1P1/4B3/4k3/4r3/4R3/8/6Q1 w - - 0 1|bad key|g1e9|{'e5f4': 'e1g3'}",
            "8/4K1P1/4B3/4k3/4r3/4R3/8/6Q1 w - - 0 1|illegal key|a1a8|{'e5f4': 'e1g3'}",
            "8/4K1P1/4B3/4k3/4r3/4R3/8/6Q1 w - - 0 1|illegal reply|g1e1|{'a1a2': 'e1g3'}",
            "8/4K1P1/4B3/4k3/4r3/4R3/8/6Q1 w - - 0 1|illegal answer|g1e1|{'e5f4': 'a1a2'}",
            "8/4K1P1/4B3/4k3/4r3/4R3/8/6Q1 w - - 0 1|bad dict|g1e1|{'e5f4' 'e1g3'}",
            "8/4K1P1/4B3/4k3/4r3/4R3/8/6Q1 w - - 0 1|extra|g1e1|{'e5f4': 'e1g3'}|junk",
        ]
        .join("\n");
        assert_eq!(parse_mate15(&bad).len(), 0);
    }

    #[test]
    fn everest_reader_decodes_xpv_and_labels() {
        assert_eq!(decode_xpv("FV").1, vec!["e2e4"]);
        assert_eq!(decode_xpv("nv2").1, vec!["e7e8q"]);
        let sample = "[{'TOURNEY': 'Test Open', 'GAMES': [{'LABELS': [['Event', 'Test Open'], ['White', 'O\\'Neil, Pat'], ['Black', 'Doe, Jane']], 'XPV': 'FVn^@Osd\\n'}, {'LABELS': [['FEN', '4k3/8/8/8/8/8/4P3/4K3 w - - 0 1']], 'XPV': 'FV'}]}]";
        let tours = parse_everest_str(sample);
        assert_eq!(tours.len(), 1);
        assert_eq!(tours[0].name, "Test Open");
        assert_eq!(tours[0].games[0].moves, vec!["e2e4", "e7e5", "g1f3", "b8c6"]);
        assert_eq!(tours[0].games[0].labels.get("White").map(String::as_str), Some("O'Neil, Pat"));
        assert_eq!(tours[0].games[1].fen.as_deref(), Some("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"));
        assert!(parse_everest_str("not a python literal").is_empty());
    }

    #[test]
    fn opening_lines_and_resources_parse() {
        let lines = parse_opening_lines("1|e2e4 e7e5\n2|d2d4\n# comment\nx|a2a3\n1|\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].moves, vec!["e2e4", "e7e5"]);
        let gms = parse_gm_list(
            "Abasov|Abasov, Nijat|118457|500|m|1995\nBadSize|Bad|not-a-number|10|m|1990\n",
        );
        assert_eq!(gms.len(), 1);
        assert_eq!(gms[0].birth_year, Some(1995));
        assert_eq!(get_resource_format_label("book.dkv"), Some("Opening book"));
        assert_eq!(get_resource_format_key("book.dkv"), Some("Training.ResourceFormat.Dkv"));
        assert_eq!(get_resource_format_label("readme.txt"), None);
        assert!(is_supported_training_resource("games.PGN"));
        assert!(is_gm_installed(10, Some(10)));
        assert!(!is_gm_installed(10, None));
    }

    #[test]
    fn xgm_reader_decodes_moves_and_promotions() {
        let line = "CKph<Cxg;L|Test Open|Rival, One|2020.01.01|C20|1-0|W";
        let game = parse_xgm_line(line).unwrap();
        assert_eq!(game.moves, vec!["b2b3", "g7g6", "c1b2", "g8f6", "b1c3"]);
        assert!(parse_xgm_line("F!|E|O|D|A|R|W").is_none());
        assert_eq!(decode_xgm_xpv("nv2").unwrap(), vec!["e7e8q"]);
    }

    #[test]
    fn bounded_reader_reports_long_lines_and_continues() {
        let text = "short\nthis line is much too long\nnext\n";
        let mut reader = BoundedLines::with_max(text.as_bytes(), 10);
        assert_eq!(reader.next_line().unwrap(), Some("short"));
        assert!(matches!(
            reader.next_line(),
            Err(FormatError::LineTooLong { .. })
        ));
        assert_eq!(reader.next_line().unwrap(), Some("next"));
        assert_eq!(reader.next_line().unwrap(), None);
    }
}
