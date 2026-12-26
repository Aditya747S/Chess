//! Lichess-format puzzles, streaming CSV parsing, filters, solving and rating.

use std::io::BufRead;
use std::sync::Arc;

use chess_core::{Color, GamePosition, Move, Square, Variant};
use serde::{Deserialize, Serialize};

use crate::leaks::MistakeHook;

/// Where a puzzle came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PuzzleSource {
    Lichess {
        #[serde(default)]
        game_url: Arc<str>,
    },
    MyGame {
        database: Arc<str>,
        game_id: i64,
        ply: u32,
    },
}

/// One puzzle. As on Lichess, `moves[0]` is the opponent's setup move and the
/// user plays every other move from `moves[1]` on (UCI).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Puzzle {
    pub id: Arc<str>,
    pub fen: Arc<str>,
    pub moves: Vec<Arc<str>>,
    pub rating: Option<u32>,
    #[serde(default)]
    pub rating_dev: u32,
    #[serde(default)]
    pub popularity: i32,
    #[serde(default)]
    pub plays: u32,
    #[serde(default)]
    pub themes: Vec<Arc<str>>,
    #[serde(default)]
    pub openings: Vec<Arc<str>>,
    #[serde(default)]
    pub variant: Variant,
    pub source: PuzzleSource,
}

/// Lichess themes players filter by, in the filter's order.
pub const THEMES: &[&str] = &[
    "mateIn1",
    "mateIn2",
    "mateIn3",
    "mate",
    "fork",
    "pin",
    "skewer",
    "discoveredAttack",
    "doubleCheck",
    "sacrifice",
    "deflection",
    "attraction",
    "clearance",
    "interference",
    "intermezzo",
    "quietMove",
    "defensiveMove",
    "zugzwang",
    "trappedPiece",
    "hangingPiece",
    "capturingDefender",
    "xRayAttack",
    "exposedKing",
    "kingsideAttack",
    "queensideAttack",
    "backRankMate",
    "smotheredMate",
    "promotion",
    "underPromotion",
    "advancedPawn",
    "enPassant",
    "castling",
    "opening",
    "middlegame",
    "endgame",
    "pawnEndgame",
    "rookEndgame",
    "bishopEndgame",
    "knightEndgame",
    "queenEndgame",
    "oneMove",
    "short",
    "long",
    "veryLong",
    "crushing",
    "advantage",
    "equality",
];

#[derive(Debug, thiserror::Error)]
pub enum PuzzleCsvError {
    #[error("line {line}: expected a puzzle record (missing field {field})")]
    MissingField { line: usize, field: &'static str },
    #[error("line {line}: invalid puzzle: {reason}")]
    Invalid { line: usize, reason: String },
    #[error("line {line}: line exceeds {max} bytes")]
    LineTooLong { line: usize, max: usize },
    #[error("line {line}: I/O error: {reason}")]
    Io { line: usize, reason: String },
}

impl PuzzleCsvError {
    pub const fn translation_key(&self) -> &'static str {
        match self {
            Self::MissingField { .. } => "Trainer.Error.PuzzleMissingField",
            Self::Invalid { .. } => "Trainer.Error.PuzzleInvalid",
            Self::LineTooLong { .. } => "Trainer.Error.LineTooLong",
            Self::Io { .. } => "Trainer.Error.Io",
        }
    }
}

impl Puzzle {
    /// Parses one Lichess CSV record:
    /// `PuzzleId,FEN,Moves,Rating,RatingDeviation,Popularity,NbPlays,Themes,GameUrl,OpeningTags`.
    /// Returns `None` for headers, blank lines and malformed records.
    pub fn from_lichess_csv(line: &str) -> Option<Self> {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("PuzzleId") || trimmed.starts_with('#') {
            return None;
        }
        parse_lichess_line(line, 0).ok()
    }

    /// Builds an unrated puzzle from one of the user's games. The caller
    /// supplies the setup/solution moves in Lichess order.
    pub fn personal<F, I, S>(
        database: impl Into<Arc<str>>,
        game_id: i64,
        ply: u32,
        fen: F,
        moves: I,
        rating: Option<u32>,
    ) -> Self
    where
        F: Into<Arc<str>>,
        I: IntoIterator<Item = S>,
        S: Into<Arc<str>>,
    {
        let fen: Arc<str> = fen.into();
        let variant = Variant::from_fen(&fen).unwrap_or(Variant::Standard);
        let moves: Vec<Arc<str>> = moves.into_iter().map(Into::into).collect();
        Self {
            id: Arc::from(format!("game:{game_id}:{ply}")),
            fen,
            moves,
            rating,
            rating_dev: 0,
            popularity: 0,
            plays: 0,
            themes: Vec::new(),
            openings: Vec::new(),
            variant,
            source: PuzzleSource::MyGame {
                database: database.into(),
                game_id,
                ply,
            },
        }
    }

    /// Creates a personal puzzle hook from a leak/mistake. `moves` is the
    /// Lichess-ordered setup and solution line from `fen`.
    pub fn from_mistake_hook<F, I, S>(
        database: impl Into<Arc<str>>,
        game_id: i64,
        ply: u32,
        hook: &MistakeHook,
        fen: F,
        moves: I,
    ) -> Self
    where
        F: Into<Arc<str>>,
        I: IntoIterator<Item = S>,
        S: Into<Arc<str>>,
    {
        // The caller supplies the setup/solution line; the hook supplies the
        // source position and evidence for selecting it.
        let _ = hook;
        Self::personal(database, game_id, ply, fen, moves, None)
    }

    /// Builds a puzzle from a DuckDB puzzle-row (`db::models::Puzzle` fields).
    ///
    /// Mapping (DB row -> trainer puzzle):
    /// - `id` -> string id
    /// - `fen` -> FEN (variant inferred from FEN when possible)
    /// - `moves` -> space-separated UCI moves in Lichess order (setup move first)
    /// - `rating` / `rating_deviation` / `popularity` / `nb_plays` copied verbatim
    /// - `themes` come from the puzzle DB theme join (pass an empty list when unknown)
    /// - source is `Lichess` with an empty game URL (the row does not carry one)
    pub fn from_db_row(
        id: i64,
        fen: impl Into<Arc<str>>,
        moves: &str,
        rating: i32,
        rating_deviation: i32,
        popularity: i32,
        nb_plays: i32,
        themes: impl IntoIterator<Item = impl Into<Arc<str>>>,
    ) -> Self {
        let fen: Arc<str> = fen.into();
        let variant = Variant::from_fen(&fen).unwrap_or(Variant::Standard);
        let moves: Vec<Arc<str>> = moves.split_whitespace().map(Arc::<str>::from).collect();
        Self {
            id: Arc::from(id.to_string()),
            fen,
            moves,
            rating: Some(rating.max(0) as u32),
            rating_dev: rating_deviation.max(0) as u32,
            popularity,
            plays: nb_plays.max(0) as u32,
            themes: themes.into_iter().map(Into::into).collect(),
            openings: Vec::new(),
            variant,
            source: PuzzleSource::Lichess {
                game_url: Arc::from(""),
            },
        }
    }

    /// The side the user plays: the one that does not make the setup move.
    pub fn user_color(&self) -> Option<Color> {
        parse_position(&self.fen, self.variant)
            .map(|pos| pos.turn().other())
    }
}

fn parse_position(fen: &str, variant: Variant) -> Option<GamePosition> {
    GamePosition::from_fen_variant(fen, variant)
        .or_else(|_| GamePosition::from_fen(fen))
        .ok()
}

fn parse_lichess_line(line: &str, line_no: usize) -> Result<Puzzle, PuzzleCsvError> {
    let line = line.trim_end_matches(['\r', '\n']);
    let mut fields = line.split(',');
    let id = fields
        .next()
        .ok_or(PuzzleCsvError::MissingField {
            line: line_no,
            field: "PuzzleId",
        })?
        .trim();
    let fen = fields
        .next()
        .ok_or(PuzzleCsvError::MissingField {
            line: line_no,
            field: "FEN",
        })?
        .trim();
    let moves_text = fields
        .next()
        .ok_or(PuzzleCsvError::MissingField {
            line: line_no,
            field: "Moves",
        })?
        .trim();
    let rating_text = fields
        .next()
        .ok_or(PuzzleCsvError::MissingField {
            line: line_no,
            field: "Rating",
        })?
        .trim();
    let rating: u32 = rating_text.parse().map_err(|_| PuzzleCsvError::Invalid {
        line: line_no,
        reason: format!("invalid rating: {rating_text}"),
    })?;
    let rating_dev = fields
        .next()
        .unwrap_or_default()
        .trim()
        .parse()
        .unwrap_or(0);
    let popularity = fields
        .next()
        .unwrap_or_default()
        .trim()
        .parse()
        .unwrap_or(0);
    let plays = fields
        .next()
        .unwrap_or_default()
        .trim()
        .parse()
        .unwrap_or(0);
    let themes = fields.next().unwrap_or_default();
    let game_url = fields.next().unwrap_or_default().trim();
    let openings = fields.next().unwrap_or_default();
    let moves: Vec<Arc<str>> = moves_text
        .split_whitespace()
        .map(Arc::<str>::from)
        .collect();
    if id.is_empty() || fen.is_empty() || moves.len() < 2 {
        return Err(PuzzleCsvError::Invalid {
            line: line_no,
            reason: "missing id, fen or solution moves".to_owned(),
        });
    }
    let variant = Variant::from_fen(fen).unwrap_or(Variant::Standard);
    Ok(Puzzle {
        id: Arc::from(id),
        fen: Arc::from(fen),
        moves,
        rating: Some(rating),
        rating_dev,
        popularity,
        plays,
        themes: words(themes),
        openings: words(openings),
        variant,
        source: PuzzleSource::Lichess {
            game_url: Arc::from(game_url),
        },
    })
}

fn words(text: &str) -> Vec<Arc<str>> {
    text.split_whitespace().map(Arc::<str>::from).collect()
}

/// Filters applied while streaming puzzles, matching the puzzle page's theme
/// and rating range controls.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PuzzleFilter {
    /// Every listed theme must be present.
    pub themes_all: Vec<Arc<str>>,
    /// At least one listed theme must be present (if non-empty).
    pub themes_any: Vec<Arc<str>>,
    /// None of the listed themes may be present.
    pub themes_none: Vec<Arc<str>>,
    pub min_rating: Option<u32>,
    pub max_rating: Option<u32>,
    pub min_plays: Option<u32>,
    pub max_plays: Option<u32>,
    pub variant: Option<Variant>,
}

impl PuzzleFilter {
    pub fn matches(&self, puzzle: &Puzzle) -> bool {
        let has_theme = |wanted: &Arc<str>| {
            puzzle
                .themes
                .iter()
                .any(|theme| &**theme == &**wanted)
        };
        if !self.themes_all.iter().all(|wanted| has_theme(wanted)) {
            return false;
        }
        if !self.themes_any.is_empty() && !self.themes_any.iter().any(|wanted| has_theme(wanted)) {
            return false;
        }
        if self.themes_none.iter().any(|wanted| has_theme(wanted)) {
            return false;
        }
        if self.min_rating.is_some() || self.max_rating.is_some() {
            let Some(rating) = puzzle.rating else {
                return false;
            };
            if self.min_rating.is_some_and(|min| rating < min) {
                return false;
            }
            if self.max_rating.is_some_and(|max| rating > max) {
                return false;
            }
        }
        if self.min_plays.is_some_and(|min| puzzle.plays < min) {
            return false;
        }
        if self.max_plays.is_some_and(|max| puzzle.plays > max) {
            return false;
        }
        if let Some(variant) = self.variant
            && puzzle.variant != variant
        {
            return false;
        }
        true
    }
}

const MAX_CSV_LINE_BYTES: usize = 64 * 1024;

/// Streaming Lichess CSV reader: one bounded line at a time, no collection.
pub struct LichessCsvReader<R: BufRead> {
    reader: R,
    line: String,
    line_no: usize,
}

enum LineOutcome {
    Eof,
    Line,
    TooLong,
}

fn read_line_bounded<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    max: usize,
) -> std::io::Result<LineOutcome> {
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
                    let chunk = &available[..chunk_len];
                    out.push_str(&String::from_utf8_lossy(chunk));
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

impl<R: BufRead> LichessCsvReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            reader,
            line: String::new(),
            line_no: 0,
        }
    }

    /// Next non-header, non-blank record. Malformed rows yield an error.
    pub fn next_record(&mut self) -> Option<Result<Puzzle, PuzzleCsvError>> {
        loop {
            self.line_no = self.line_no.saturating_add(1);
            let line_no = self.line_no;
            match read_line_bounded(&mut self.reader, &mut self.line, MAX_CSV_LINE_BYTES) {
                Ok(LineOutcome::Eof) => return None,
                Ok(LineOutcome::TooLong) => {
                    return Some(Err(PuzzleCsvError::LineTooLong {
                        line: line_no,
                        max: MAX_CSV_LINE_BYTES,
                    }));
                }
                Err(err) => {
                    return Some(Err(PuzzleCsvError::Io {
                        line: line_no,
                        reason: err.to_string(),
                    }));
                }
                Ok(LineOutcome::Line) => {
                    let line = self.line.trim_end_matches(['\r', '\n']);
                    let trimmed = line.trim();
                    if trimmed.is_empty()
                        || trimmed.starts_with("PuzzleId")
                        || trimmed.starts_with('#')
                    {
                        continue;
                    }
                    return Some(parse_lichess_line(line, line_no));
                }
            }
        }
    }

    /// Streams the next puzzle matching `filter`, skipping other rows.
    pub fn next_matching(
        &mut self,
        filter: &PuzzleFilter,
    ) -> Option<Result<Puzzle, PuzzleCsvError>> {
        loop {
            match self.next_record()? {
                Ok(puzzle) if filter.matches(&puzzle) => return Some(Ok(puzzle)),
                Ok(_) => continue,
                Err(err) => return Some(Err(err)),
            }
        }
    }

    pub fn into_iter_puzzles(self) -> LichessCsvIter<R> {
        LichessCsvIter { reader: self }
    }
}

/// Iterator form of [`LichessCsvReader`].
pub struct LichessCsvIter<R: BufRead> {
    reader: LichessCsvReader<R>,
}

impl<R: BufRead> Iterator for LichessCsvIter<R> {
    type Item = Result<Puzzle, PuzzleCsvError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.reader.next_record()
    }
}

/// Convenience constructor for a streaming CSV iterator.
pub fn read_lichess_csv<R: BufRead>(reader: R) -> LichessCsvIter<R> {
    LichessCsvReader::new(reader).into_iter_puzzles()
}

/// Result of a user move in a puzzle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Right, and the opponent answers with `reply`.
    Correct { reply: Move },
    /// Right, and that was the last move: the puzzle is solved.
    Solved,
    /// Not the solution. The position is unchanged for another try.
    Wrong,
}

/// Stateful solver for one puzzle, variant-aware.
#[derive(Clone, Debug)]
pub struct Solver {
    position: GamePosition,
    moves: Vec<Move>,
    next: usize,
}

impl Solver {
    pub fn new(puzzle: &Puzzle) -> Option<Self> {
        let start = parse_position(&puzzle.fen, puzzle.variant)?;
        let mut position = start.clone();
        let mut moves = Vec::with_capacity(puzzle.moves.len());
        for uci in &puzzle.moves {
            let mv = position.parse_uci(uci).ok()?;
            position.play(mv).ok()?;
            moves.push(mv);
        }
        if moves.len() < 2 {
            return None;
        }
        Some(Self {
            position: start,
            moves,
            next: 0,
        })
    }

    /// Plays the opponent's setup move; no-op after the first call.
    pub fn setup(&mut self) -> Option<Move> {
        if self.next != 0 {
            return None;
        }
        let mv = self.moves[0];
        self.position.play_unchecked(mv);
        self.next = 1;
        Some(mv)
    }

    pub fn position(&self) -> &GamePosition {
        &self.position
    }

    pub fn is_solved(&self) -> bool {
        self.next >= self.moves.len()
    }

    pub fn expected(&self) -> Option<Move> {
        (self.next > 0).then(|| self.moves.get(self.next).copied())?
    }

    /// Square of the piece to move, for a hint (None for drops).
    pub fn hint(&self) -> Option<Square> {
        self.expected()?.from()
    }

    /// Checks the user's move. Any move giving checkmate counts, as on Lichess.
    pub fn play(&mut self, mv: Move) -> Step {
        let Some(expected) = self.expected() else {
            return Step::Wrong;
        };
        if !self.position.is_legal(mv) {
            return Step::Wrong;
        }
        let mut after = self.position.clone();
        after.play_unchecked(mv);
        if mv != expected && !after.is_checkmate() {
            return Step::Wrong;
        }
        self.position = after;
        self.next += 1;
        if mv != expected || self.is_solved() {
            self.next = self.moves.len();
            return Step::Solved;
        }
        let reply = self.moves[self.next];
        self.position.play_unchecked(reply);
        self.next += 1;
        if self.is_solved() {
            Step::Solved
        } else {
            Step::Correct { reply }
        }
    }

    pub fn play_uci(&mut self, uci: &str) -> Step {
        let Ok(mv) = self.position.parse_uci(uci) else {
            return Step::Wrong;
        };
        self.play(mv)
    }

    /// Plays the expected move and reply, as Show solution does.
    pub fn reveal_step(&mut self) -> Vec<Move> {
        let Some(expected) = self.expected() else {
            return Vec::new();
        };
        match self.play(expected) {
            Step::Correct { reply } => vec![expected, reply],
            _ => vec![expected],
        }
    }
}

/// Glicko-2 rating, as Lichess uses for puzzles.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PuzzleRating {
    pub rating: f64,
    pub deviation: f64,
    pub volatility: f64,
}

impl Default for PuzzleRating {
    fn default() -> Self {
        Self {
            rating: 1500.0,
            deviation: 350.0,
            volatility: 0.06,
        }
    }
}

const GLICKO_SCALE: f64 = 173.7178;
const TAU: f64 = 0.75;
const MIN_DEVIATION: f64 = 45.0;
const MAX_DEVIATION: f64 = 350.0;

impl PuzzleRating {
    /// Rating after one puzzle solved or failed.
    pub fn after(self, puzzle_rating: f64, puzzle_deviation: f64, solved: bool) -> Self {
        let score = if solved { 1.0 } else { 0.0 };
        let mut next = self.rated_period(&[(puzzle_rating, puzzle_deviation, score)]);
        next.deviation = next.deviation.clamp(MIN_DEVIATION, MAX_DEVIATION);
        next
    }

    fn rated_period(self, results: &[(f64, f64, f64)]) -> Self {
        let mu = (self.rating - 1500.0) / GLICKO_SCALE;
        let phi = self.deviation / GLICKO_SCALE;
        let g = |phi_j: f64| 1.0 / (1.0 + 3.0 * phi_j * phi_j / std::f64::consts::PI.powi(2)).sqrt();
        let expected = |mu_j: f64, phi_j: f64| 1.0 / (1.0 + (-g(phi_j) * (mu - mu_j)).exp());
        let mut v_inv = 0.0;
        let mut delta_sum = 0.0;
        for &(rating, deviation, score) in results {
            let (mu_j, phi_j) = ((rating - 1500.0) / GLICKO_SCALE, deviation / GLICKO_SCALE);
            let e = expected(mu_j, phi_j);
            v_inv += g(phi_j).powi(2) * e * (1.0 - e);
            delta_sum += g(phi_j) * (score - e);
        }
        let v = 1.0 / v_inv;
        let delta = v * delta_sum;
        let sigma = self.new_volatility(phi, v, delta);
        let phi_star = (phi * phi + sigma * sigma).sqrt();
        let phi_new = 1.0 / (1.0 / (phi_star * phi_star) + 1.0 / v).sqrt();
        let mu_new = mu + phi_new * phi_new * delta_sum;
        Self {
            rating: mu_new * GLICKO_SCALE + 1500.0,
            deviation: phi_new * GLICKO_SCALE,
            volatility: sigma,
        }
    }

    fn new_volatility(self, phi: f64, v: f64, delta: f64) -> f64 {
        let a = (self.volatility * self.volatility).ln();
        let f = |x: f64| {
            let ex = x.exp();
            let d = phi * phi + v + ex;
            ex * (delta * delta - d + ex) / (2.0 * d * d) - (x - a) / (TAU * TAU)
        };
        let mut big_a = a;
        let mut big_b = if delta * delta > phi * phi + v {
            (delta * delta - phi * phi - v).ln()
        } else {
            let mut k = 1.0;
            while f(a - k * TAU) < 0.0 {
                k += 1.0;
            }
            a - k * TAU
        };
        let (mut f_a, mut f_b) = (f(big_a), f(big_b));
        let mut rounds = 0;
        while (big_b - big_a).abs() > 1e-6 && rounds < 100 {
            let c = big_a + (big_a - big_b) * f_a / (f_b - f_a);
            let f_c = f(c);
            if f_c * f_b <= 0.0 {
                big_a = big_b;
                f_a = f_b;
            } else {
                f_a /= 2.0;
            }
            big_b = c;
            f_b = f_c;
            rounds += 1;
        }
        (big_a / 2.0).exp()
    }
}

/// Completion state of one puzzle in a session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Completion {
    Correct,
    Incorrect,
    #[default]
    Incomplete,
}

/// Per-puzzle session result.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PuzzleResult {
    pub completion: Completion,
    pub time_spent_ms: Option<u64>,
    /// True once the solution line (or an alternative mate) finished.
    #[serde(default)]
    pub done: bool,
}

/// Session counters matching the puzzle page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PuzzleStats {
    pub correct: u32,
    pub incorrect: u32,
    pub streak: u32,
    pub best_streak: u32,
}

/// Outcome of a move in a [`PuzzleSession`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PuzzlePlay {
    Wrong,
    Correct,
    Solved,
}

/// Resumable puzzle batch: queue, current cursor, per-puzzle results and stats.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PuzzleSession {
    pub puzzles: Vec<Puzzle>,
    pub current: usize,
    pub results: Vec<PuzzleResult>,
    /// Next expected user move index in `puzzles[current].moves`.
    pub next_move: usize,
    pub started_at_ms: i64,
    pub current_started_at_ms: i64,
    pub stats: PuzzleStats,
}

impl PuzzleSession {
    pub fn new(puzzles: Vec<Puzzle>, now_ms: i64) -> Self {
        let results = vec![PuzzleResult::default(); puzzles.len()];
        let next_move = puzzles
            .first()
            .map(|puzzle| if puzzle.moves.len() >= 2 { 1 } else { 0 })
            .unwrap_or(0);
        Self {
            puzzles,
            current: 0,
            results,
            next_move,
            started_at_ms: now_ms,
            current_started_at_ms: now_ms,
            stats: PuzzleStats::default(),
        }
    }

    pub fn current_puzzle(&self) -> Option<&Puzzle> {
        self.puzzles.get(self.current)
    }

    pub fn current_result(&self) -> Option<&PuzzleResult> {
        self.results.get(self.current)
    }

    pub fn is_current_done(&self) -> bool {
        self.results.get(self.current).is_some_and(|result| result.done)
    }

    pub fn is_complete(&self) -> bool {
        !self.puzzles.is_empty() && self.results.iter().all(|result| result.done)
    }

    /// UCI move the user should play now.
    pub fn expected_uci(&self) -> Option<&str> {
        let puzzle = self.current_puzzle()?;
        puzzle.moves.get(self.next_move).map(Arc::as_ref)
    }

    /// FEN after the setup and any already-played solution moves.
    pub fn current_fen(&self) -> Option<String> {
        let puzzle = self.current_puzzle()?;
        let (position, _) = replay_to_move(puzzle, self.next_move)?;
        Some(position.to_fen())
    }

    /// Plays a user move in the current puzzle. Wrong moves leave the
    /// position unchanged so the user can try again; completion is sticky.
    pub fn play_uci(&mut self, uci: &str, now_ms: i64) -> PuzzlePlay {
        let Some(puzzle) = self.puzzles.get(self.current) else {
            return PuzzlePlay::Wrong;
        };
        if self.is_current_done() {
            return PuzzlePlay::Wrong;
        }
        let moves_len = puzzle.moves.len();
        let expected_uci = match puzzle.moves.get(self.next_move) {
            Some(uci) => Arc::clone(uci),
            None => return PuzzlePlay::Wrong,
        };
        let Some((position, _)) = replay_to_move(puzzle, self.next_move) else {
            return PuzzlePlay::Wrong;
        };
        let Ok(expected_mv) = position.parse_uci(&expected_uci) else {
            return PuzzlePlay::Wrong;
        };
        let Ok(mv) = position.parse_uci(uci) else {
            self.mark_wrong(now_ms);
            return PuzzlePlay::Wrong;
        };
        if !position.is_legal(mv) {
            self.mark_wrong(now_ms);
            return PuzzlePlay::Wrong;
        }
        let mut after = position.clone();
        after.play_unchecked(mv);
        let alternative_mate = mv != expected_mv;
        if alternative_mate && !after.is_checkmate() {
            self.mark_wrong(now_ms);
            return PuzzlePlay::Wrong;
        }
        let is_last_user_move = self.next_move + 1 >= moves_len;
        if alternative_mate || is_last_user_move {
            self.finish_current(now_ms, true);
            return PuzzlePlay::Solved;
        }
        // Opponent reply (index next_move + 1), then the user's next move.
        let next_move = self.next_move + 2;
        if next_move > moves_len {
            self.finish_current(now_ms, true);
            return PuzzlePlay::Solved;
        }
        self.next_move = next_move;
        if next_move >= moves_len {
            self.finish_current(now_ms, true);
            PuzzlePlay::Solved
        } else {
            PuzzlePlay::Correct
        }
    }

    fn mark_wrong(&mut self, _now_ms: i64) {
        let mut first_wrong = false;
        if let Some(result) = self.results.get_mut(self.current)
            && result.completion == Completion::Incomplete
        {
            result.completion = Completion::Incorrect;
            first_wrong = true;
        }
        if first_wrong {
            self.stats.incorrect = self.stats.incorrect.saturating_add(1);
            self.stats.streak = 0;
        }
    }

    fn finish_current(&mut self, now_ms: i64, solved: bool) {
        if !solved {
            return;
        }
        let mut clean_solve = false;
        if let Some(result) = self.results.get_mut(self.current) {
            let elapsed = now_ms.saturating_sub(self.current_started_at_ms).max(0) as u64;
            result.time_spent_ms = Some(elapsed);
            result.done = true;
            if result.completion == Completion::Incomplete {
                result.completion = Completion::Correct;
                clean_solve = true;
            }
        }
        if clean_solve {
            self.stats.correct = self.stats.correct.saturating_add(1);
            self.stats.streak = self.stats.streak.saturating_add(1);
            self.stats.best_streak = self.stats.best_streak.max(self.stats.streak);
        }
    }

    /// Advances to the next puzzle. Fails before the current puzzle is done.
    pub fn next(&mut self, now_ms: i64) -> bool {
        if !self.is_current_done() || self.current + 1 >= self.puzzles.len() {
            return false;
        }
        self.current += 1;
        self.next_move = if self.puzzles[self.current].moves.len() >= 2 {
            1
        } else {
            0
        };
        self.current_started_at_ms = now_ms;
        true
    }

    /// Gives up on the current puzzle and advances.
    pub fn skip(&mut self, now_ms: i64) -> bool {
        if self.is_current_done() {
            return self.next(now_ms);
        }
        self.mark_wrong(now_ms);
        self.finish_current(now_ms, true);
        self.next(now_ms)
    }
}

fn replay_to_move(puzzle: &Puzzle, move_count: usize) -> Option<(GamePosition, Vec<Move>)> {
    let mut position = parse_position(&puzzle.fen, puzzle.variant)?;
    let mut moves = Vec::with_capacity(move_count.min(puzzle.moves.len()));
    for uci in puzzle.moves.iter().take(move_count) {
        let mv = position.parse_uci(uci).ok()?;
        position.play(mv).ok()?;
        moves.push(mv);
    }
    Some((position, moves))
}

/// Case-insensitive match against installed puzzle database titles, ignoring
/// a `.duckdb` or `.db3` suffix on either side (from `puzzles.ts`).
pub fn normalize_puzzle_database_title(title: &str) -> String {
    let lower = title.trim().to_lowercase();
    for suffix in [".duckdb", ".db3"] {
        if let Some(stripped) = lower.strip_suffix(suffix) {
            return stripped.to_owned();
        }
    }
    lower
}

pub fn is_puzzle_database_installed(titles: &[String], title: &str) -> bool {
    let wanted = normalize_puzzle_database_title(title);
    titles
        .iter()
        .any(|candidate| normalize_puzzle_database_title(candidate) == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = "00sHx,q3k1nr/1pp1nQpp/3p4/1P2p3/4P3/B1PP1b2/B5PP/5K2 b k - 0 17,e8d7 a2e6 d7d8 f7f8,1760,80,83,72,mate mateIn2 middlegame short,https://lichess.org/yyznGmXs/black#34,Italian_Game Italian_Game_Classical_Variation";

    fn puzzle() -> Puzzle {
        Puzzle::from_lichess_csv(LINE).unwrap()
    }

    fn mv(solver: &Solver, uci: &str) -> Move {
        solver.position().parse_uci(uci).unwrap()
    }

    #[test]
    fn reads_a_csv_line_and_skips_header_and_junk() {
        let puzzle = puzzle();
        assert_eq!(puzzle.id.as_ref(), "00sHx");
        assert_eq!(puzzle.moves.len(), 4);
        assert_eq!(puzzle.rating, Some(1760));
        assert_eq!(puzzle.rating_dev, 80);
        assert_eq!(puzzle.popularity, 83);
        assert_eq!(puzzle.plays, 72);
        assert_eq!(
            puzzle.themes.iter().map(|theme| &**theme).collect::<Vec<_>>(),
            vec!["mate", "mateIn2", "middlegame", "short"]
        );
        assert_eq!(puzzle.openings.len(), 2);
        assert_eq!(puzzle.user_color(), Some(Color::White));
        assert_eq!(puzzle.variant, Variant::Standard);
        assert!(Puzzle::from_lichess_csv(
            "PuzzleId,FEN,Moves,Rating,RatingDeviation,Popularity,NbPlays,Themes,GameUrl,OpeningTags"
        )
        .is_none());
        assert!(Puzzle::from_lichess_csv("").is_none());
        assert!(Puzzle::from_lichess_csv("x,fen,e2e4,1500").is_none());
    }

    #[test]
    fn streaming_reader_skips_header_and_filters() {
        let csv = format!(
            "PuzzleId,FEN,Moves,Rating,RatingDeviation,Popularity,NbPlays,Themes,GameUrl,OpeningTags\n{}\n{}\n\n",
            LINE,
            "second,q3k1nr/1pp1nQpp/3p4/1P2p3/4P3/B1PP1b2/B5PP/5K2 b k - 0 17,e8d7 a2e6 d7d8 f7f8,900,80,10,5,fork short,https://example.org,Opening"
        );
        let reader = LichessCsvReader::new(csv.as_bytes());
        let all: Vec<Puzzle> = reader.into_iter_puzzles().map(Result::unwrap).collect();
        assert_eq!(all.len(), 2);

        let filter = PuzzleFilter {
            themes_any: vec![Arc::from("mateIn2")],
            min_rating: Some(1500),
            max_rating: Some(2000),
            ..Default::default()
        };
        let mut reader = LichessCsvReader::new(csv.as_bytes());
        let first = reader.next_matching(&filter).unwrap().unwrap();
        assert_eq!(first.id.as_ref(), "00sHx");
        assert!(reader.next_matching(&filter).is_none());

        let filter = PuzzleFilter {
            themes_none: vec![Arc::from("fork")],
            ..Default::default()
        };
        let count = LichessCsvReader::new(csv.as_bytes())
            .into_iter_puzzles()
            .filter_map(Result::ok)
            .filter(|p| filter.matches(p))
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn streaming_reader_reports_malformed_and_long_lines() {
        let csv = "PuzzleId,FEN,Moves,Rating,RatingDeviation,Popularity,NbPlays,Themes,GameUrl,OpeningTags\nnot,a,valid,row\n";
        let mut reader = LichessCsvReader::new(csv.as_bytes());
        let err = reader.next_record().unwrap().unwrap_err();
        assert!(matches!(err, PuzzleCsvError::Invalid { line: 2, .. }));

        let long = format!("{}\n{}\n", "PuzzleId", "x".repeat(MAX_CSV_LINE_BYTES + 10));
        let mut reader = LichessCsvReader::new(long.as_bytes());
        let err = reader.next_record().unwrap().unwrap_err();
        assert!(matches!(err, PuzzleCsvError::LineTooLong { line: 2, .. }));
    }

    #[test]
    fn filter_checks_rating_and_variants() {
        let puzzle = puzzle();
        assert!(PuzzleFilter::default().matches(&puzzle));
        assert!(!PuzzleFilter {
            min_rating: Some(2000),
            ..Default::default()
        }
        .matches(&puzzle));
        assert!(!PuzzleFilter {
            themes_all: vec![Arc::from("endgame")],
            ..Default::default()
        }
        .matches(&puzzle));
        assert!(!PuzzleFilter {
            variant: Some(Variant::Chess960),
            ..Default::default()
        }
        .matches(&puzzle));
        let mut personal = puzzle.clone();
        personal.rating = None;
        assert!(!PuzzleFilter {
            max_rating: Some(2000),
            ..Default::default()
        }
        .matches(&personal));
    }

    #[test]
    fn solves_move_by_move() {
        let mut solver = Solver::new(&puzzle()).unwrap();
        assert!(solver.expected().is_none());
        solver.setup().unwrap();
        assert_eq!(solver.hint(), Some(Square::A2));
        let wrong = mv(&solver, "f7g7");
        assert_eq!(solver.play(wrong), Step::Wrong);
        let right = mv(&solver, "a2e6");
        assert!(matches!(solver.play(right), Step::Correct { .. }));
        let mate = mv(&solver, "f7f8");
        assert_eq!(solver.play(mate), Step::Solved);
        assert!(solver.is_solved());
    }

    #[test]
    fn accepts_another_mate() {
        let puzzle = Puzzle {
            moves: vec![Arc::from("a2c3"), Arc::from("a1a8")],
            fen: Arc::from("6k1/5ppp/8/8/8/8/n7/RR4K1 b - - 0 1"),
            ..puzzle()
        };
        let mut solver = Solver::new(&puzzle).unwrap();
        solver.setup();
        let other = mv(&solver, "b1b8");
        assert_eq!(solver.play(other), Step::Solved);
    }

    #[test]
    fn shows_the_solution_step_by_step() {
        let mut solver = Solver::new(&puzzle()).unwrap();
        solver.setup();
        assert_eq!(solver.reveal_step().len(), 2);
        assert_eq!(solver.reveal_step().len(), 1);
        assert!(solver.is_solved());
        assert!(solver.reveal_step().is_empty());
    }

    #[test]
    fn rejects_illegal_puzzles() {
        let bad = Puzzle {
            moves: vec![Arc::from("e2e4"), Arc::from("e7e5")],
            ..puzzle()
        };
        assert!(Solver::new(&bad).is_none());
    }

    #[test]
    fn variant_puzzle_solver_handles_crazyhouse_drops() {
        let puzzle = Puzzle::personal(
            "db",
            1,
            4,
            "4k3/8/8/8/8/8/8/4K3[Q] b - - 0 1",
            ["e8d7", "Q@a1"],
            None,
        );
        assert_eq!(puzzle.variant, Variant::Crazyhouse);
        let mut solver = Solver::new(&puzzle).unwrap();
        assert!(solver.setup().is_some());
        assert_eq!(solver.play_uci("Q@a1"), Step::Solved);
    }

    #[test]
    fn session_solves_wrong_and_resumes() {
        let a = puzzle();
        let mut session = PuzzleSession::new(vec![a.clone(), a], 1_000);
        assert_eq!(session.expected_uci(), Some("a2e6"));
        assert!(session.current_fen().is_some());
        assert_eq!(session.play_uci("f7g7", 2_000), PuzzlePlay::Wrong);
        assert_eq!(
            session.current_result().unwrap().completion,
            Completion::Incorrect
        );
        assert_eq!(session.stats.incorrect, 1);
        // Same wrong move does not inflate counters.
        assert_eq!(session.play_uci("f7g7", 2_500), PuzzlePlay::Wrong);
        assert_eq!(session.stats.incorrect, 1);
        assert_eq!(session.play_uci("a2e6", 3_000), PuzzlePlay::Correct);
        assert_eq!(session.play_uci("f7f8", 4_000), PuzzlePlay::Solved);
        assert_eq!(session.current_result().unwrap().time_spent_ms, Some(3_000));
        assert!(session.current_result().unwrap().done);
        assert!(session.next(5_000));
        assert_eq!(session.current, 1);
        assert_eq!(session.play_uci("a2e6", 6_000), PuzzlePlay::Correct);
        assert_eq!(session.play_uci("f7f8", 7_000), PuzzlePlay::Solved);
        assert!(session.is_complete());
        assert_eq!(session.stats.correct, 1);
        assert_eq!(session.stats.best_streak, 1);

        let restored: PuzzleSession =
            serde_json::from_str(&serde_json::to_string(&session).unwrap()).unwrap();
        assert_eq!(restored.current, 1);
        assert!(restored.is_complete());
        assert_eq!(restored.puzzles[0].id, session.puzzles[0].id);
    }

    #[test]
    fn clean_solve_marks_correct_and_streak() {
        let mut session = PuzzleSession::new(vec![puzzle()], 0);
        assert_eq!(session.play_uci("nonsense", 1), PuzzlePlay::Wrong);
        assert_eq!(session.stats.incorrect, 1);
        // A fresh session solved cleanly records correct.
        let mut clean = PuzzleSession::new(vec![puzzle()], 0);
        assert_eq!(clean.play_uci("a2e6", 10), PuzzlePlay::Correct);
        assert_eq!(clean.play_uci("f7f8", 20), PuzzlePlay::Solved);
        assert_eq!(clean.current_result().unwrap().completion, Completion::Correct);
        assert_eq!(clean.stats.correct, 1);
        assert_eq!(clean.stats.streak, 1);
    }

    #[test]
    fn personal_puzzle_from_hook_records_source() {
        let hook = MistakeHook {
            fen_before: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQkq - 0 1".into(),
            position_key: crate::repertoire::PositionKey::from_position(
                &GamePosition::start(Variant::Standard),
            ),
            user_side: crate::repertoire::Side::White,
            played_san: "Nc3".into(),
            prepared_san: Some("Nf3".into()),
            games: 2,
            score: 0.5,
        };
        let puzzle = Puzzle::from_mistake_hook(
            "games.duckdb",
            42,
            3,
            &hook,
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            ["e2e4", "e7e5"],
        );
        assert!(matches!(
            puzzle.source,
            PuzzleSource::MyGame {
                game_id: 42,
                ply: 3,
                ..
            }
        ));
        assert_eq!(puzzle.id.as_ref(), "game:42:3");
        assert_eq!(puzzle.rating, None);
    }

    #[test]
    fn glicko2_matches_the_paper() {
        let player = PuzzleRating {
            rating: 1500.0,
            deviation: 200.0,
            volatility: 0.06,
        };
        let next = player.rated_period(&[
            (1400.0, 30.0, 1.0),
            (1550.0, 100.0, 0.0),
            (1700.0, 300.0, 0.0),
        ]);
        assert!((next.rating - 1464.06).abs() < 0.1, "{}", next.rating);
        assert!((next.deviation - 151.52).abs() < 0.1, "{}", next.deviation);
    }

    #[test]
    fn solving_raises_and_failing_lowers_the_rating() {
        let start = PuzzleRating::default();
        assert!(start.after(1500.0, 80.0, true).rating > 1500.0);
        assert!(start.after(1500.0, 80.0, false).rating < 1500.0);
        let settled = PuzzleRating {
            rating: 1800.0,
            deviation: 45.0,
            volatility: 0.06,
        };
        assert!(settled.after(1800.0, 80.0, true).deviation >= MIN_DEVIATION);
    }
    #[test]
    fn puzzle_database_installed_matches_extensions_case_insensitively() {
        let titles = vec![
            "Lichess Puzzles 2026.duckdb".to_owned(),
            "Lichess Puzzles 2027".to_owned(),
        ];
        assert!(is_puzzle_database_installed(&titles, "Lichess Puzzles 2026"));
        assert!(is_puzzle_database_installed(&titles, "Lichess Puzzles 2027.DUCKDB"));
        assert!(is_puzzle_database_installed(&titles, "lichess puzzles 2027.db3"));
        assert!(!is_puzzle_database_installed(&titles, "Other"));
        assert!(is_puzzle_database_installed(&[], "Lichess") == false);
    }

}
