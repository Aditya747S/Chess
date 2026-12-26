//! Opening training catalog, book opponent policy, learn-moves session state
//! machine and PGN book generator, ported from `src/utils/openingTraining.ts`,
//! `OpeningTrainingModal.tsx`, `OpeningTrainingController.tsx`,
//! `ThemeBlitzModal.tsx` and `scripts/generate-opening-book.mjs` (v0.3.3).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use chess_core::{Color, GamePosition, Position, Variant};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const OPENING_TRAINING_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../trainer/data/openingTraining.json"
));
pub const OPENING_TRAINING_BOOK_PGN_NAME: &str = "opening-training-book.pgn";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpponentMode {
    #[default]
    Line,
    Uniform,
    Proportional,
    Top,
}

impl OpponentMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "line" => Some(OpponentMode::Line),
            "uniform" => Some(OpponentMode::Uniform),
            "proportional" => Some(OpponentMode::Proportional),
            "top" => Some(OpponentMode::Top),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    White,
    Black,
}

impl Side {
    pub const fn color(self) -> Color {
        match self {
            Side::White => Color::White,
            Side::Black => Color::Black,
        }
    }

    pub const fn other(self) -> Side {
        match self {
            Side::White => Side::Black,
            Side::Black => Side::White,
        }
    }

    pub const fn is_user_turn(self, turn: Color) -> bool {
        matches!(
            (self, turn),
            (Side::White, Color::White) | (Side::Black, Color::Black)
        )
    }
}

impl From<Color> for Side {
    fn from(color: Color) -> Self {
        match color {
            Color::White => Side::White,
            Color::Black => Side::Black,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningTrainingEntry {
    pub id: i64,
    pub family: String,
    pub variation: String,
    pub display_name: String,
    pub eco: String,
    pub pgn: String,
    pub is_detailed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningBookEntry {
    pub pgn: String,
    #[serde(default)]
    pub family: Option<String>,
}

impl From<&OpeningTrainingEntry> for OpeningBookEntry {
    fn from(entry: &OpeningTrainingEntry) -> Self {
        Self {
            pgn: entry.pgn.clone(),
            family: Some(entry.family.clone()),
        }
    }
}

pub fn parse_opening_training_entries(raw: &Value) -> Vec<OpeningTrainingEntry> {
    let Some(items) = raw.as_array() else {
        return Vec::new();
    };
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(id) = obj.get("id").and_then(Value::as_i64) else {
            continue;
        };
        let field = |name: &str| {
            obj.get(name)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        entries.push(OpeningTrainingEntry {
            id,
            family: field("family"),
            variation: field("variation"),
            display_name: field("displayName"),
            eco: field("eco"),
            pgn: field("pgn"),
            is_detailed: obj
                .get("isDetailed")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    entries
}

pub fn parse_opening_training_book(json: &str) -> Vec<OpeningTrainingEntry> {
    serde_json::from_str::<Value>(json)
        .map(|raw| parse_opening_training_entries(&raw))
        .unwrap_or_default()
}

pub fn default_opening_training_entries() -> Vec<OpeningTrainingEntry> {
    parse_opening_training_book(OPENING_TRAINING_JSON)
}

pub fn default_opening_book_entries() -> Vec<OpeningBookEntry> {
    default_opening_training_entries()
        .iter()
        .map(OpeningBookEntry::from)
        .collect()
}

/// The bundled book used by `OPENING_TRAINING_BOOK` in `openingTraining.ts`.
pub fn opening_training_book() -> Vec<OpeningBookEntry> {
    default_opening_book_entries()
}

pub fn filter_opening_entries<'a>(
    entries: &'a [OpeningTrainingEntry],
    detailed: bool,
    query: &str,
) -> Vec<&'a OpeningTrainingEntry> {
    let needle = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|item| {
            if !detailed && item.is_detailed {
                return false;
            }
            if needle.is_empty() {
                return true;
            }
            item.display_name.to_lowercase().contains(&needle)
                || item.eco.to_lowercase().contains(&needle)
                || item.pgn.to_lowercase().contains(&needle)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeBlitzOption {
    pub value: String,
    pub label: String,
}

/// `openingTrainingData.slice(0, 39).map(...)` from ThemeBlitzModal.
pub fn theme_blitz_options(entries: &[OpeningTrainingEntry]) -> Vec<ThemeBlitzOption> {
    entries
        .iter()
        .take(39)
        .map(|entry| ThemeBlitzOption {
            value: entry.pgn.clone(),
            label: format!("{} ({})", entry.family, entry.eco),
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeBlitzConfig {
    pub name: String,
    pub pgn: String,
    pub minutes: u32,
    pub increment: u32,
    pub side: Side,
}

impl Default for ThemeBlitzConfig {
    fn default() -> Self {
        Self {
            name: "Theme Blitz".to_owned(),
            pgn: "1. e4 e5".to_owned(),
            minutes: 3,
            increment: 2,
            side: Side::White,
        }
    }
}

pub fn sanitize_theme_blitz_config(mut config: ThemeBlitzConfig) -> ThemeBlitzConfig {
    config.minutes = config.minutes.clamp(1, 60);
    config.increment = config.increment.min(30);
    config
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningTrainingOptions {
    /// null/None = the whole bundled book; Some(family) scopes to one family.
    pub book_id: Option<String>,
    pub opponent_mode: OpponentMode,
    pub strict_top_move: bool,
    pub mandatory_plies: u32,
}

impl Default for OpeningTrainingOptions {
    fn default() -> Self {
        DEFAULT_OPENING_TRAINING_OPTIONS
    }
}

pub const DEFAULT_OPENING_TRAINING_OPTIONS: OpeningTrainingOptions = OpeningTrainingOptions {
    book_id: None,
    opponent_mode: OpponentMode::Line,
    strict_top_move: false,
    mandatory_plies: 0,
};

fn is_move_number(token: &str) -> bool {
    // `/^\d+\.+$/`: one or more digits followed by one or more dots.
    let bytes = token.as_bytes();
    if bytes.is_empty() || bytes[0].is_ascii_digit() == false {
        return false;
    }
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i < bytes.len() && bytes[i..].iter().all(|byte| *byte == b'.')
}

/// `pgn.split(/\s+/).filter(token => token && !/^\d+\.+$/.test(token))`.
pub fn tokenize_pgn(pgn: &str) -> Vec<String> {
    pgn.split_whitespace()
        .filter(|token| !token.is_empty() && !is_move_number(token))
        .map(str::to_owned)
        .collect()
}

/// Alias kept close to the trainer/session naming.
pub fn tokenize_pgn_tokens(pgn: &str) -> Vec<String> {
    tokenize_pgn(pgn)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookCandidate {
    pub san: String,
    pub weight: u32,
}

/// Approximation of `String.prototype.localeCompare` for SAN tokens (letters,
/// digits and promotion/check marks): case-insensitive first, original tie.
pub(crate) fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// Weighted continuations after `played_sans`, most popular first.
pub fn book_candidates(
    entries: &[OpeningBookEntry],
    played_sans: &[String],
    book_id: Option<&str>,
) -> Vec<BookCandidate> {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for entry in entries {
        if let Some(book_id) = book_id
            && entry.family.as_deref() != Some(book_id)
        {
            continue;
        }
        let tokens = tokenize_pgn(&entry.pgn);
        if tokens.len() <= played_sans.len() {
            continue;
        }
        if !played_sans
            .iter()
            .enumerate()
            .all(|(index, san)| tokens.get(index) == Some(san))
        {
            continue;
        }
        let san = tokens[played_sans.len()].clone();
        *counts.entry(san).or_default() += 1;
    }
    let mut out: Vec<BookCandidate> = counts
        .into_iter()
        .map(|(san, weight)| BookCandidate { san, weight })
        .collect();
    out.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| locale_compare(&a.san, &b.san)));
    out
}

/// The most popular continuation; ties break on SAN so it is deterministic.
pub fn top_book_move(candidates: &[BookCandidate]) -> Option<String> {
    let mut best: Option<&BookCandidate> = None;
    for candidate in candidates {
        let replace = match best {
            None => true,
            Some(current) => {
                candidate.weight > current.weight
                    || (candidate.weight == current.weight
                        && locale_compare(&candidate.san, &current.san).is_lt())
            }
        };
        if replace {
            best = Some(candidate);
        }
    }
    best.map(|candidate| candidate.san.clone())
}

fn clamp_roll(value: f64) -> f64 {
    if !value.is_finite() || value <= 0.0 {
        0.0
    } else if value >= 1.0 {
        0.999_999_999
    } else {
        value
    }
}

/// Pick the opponent's next move from the book continuation candidates.
pub fn choose_book_move(
    candidates: &[BookCandidate],
    mode: OpponentMode,
    rng: &mut impl FnMut() -> f64,
) -> Option<String> {
    if candidates.is_empty() {
        return None;
    }
    if mode == OpponentMode::Top {
        return top_book_move(candidates);
    }
    if mode == OpponentMode::Uniform {
        let roll = clamp_roll(rng());
        let index = ((roll * candidates.len() as f64).floor() as usize)
            .min(candidates.len() - 1);
        return candidates.get(index).map(|candidate| candidate.san.clone());
    }
    let weighted: Vec<&BookCandidate> = candidates
        .iter()
        .filter(|candidate| candidate.weight > 0)
        .collect();
    let pool: Vec<&BookCandidate> = if weighted.is_empty() {
        candidates.iter().collect()
    } else {
        weighted
    };
    let total: u64 = pool.iter().map(|candidate| u64::from(candidate.weight)).sum();
    if total == 0 {
        let roll = clamp_roll(rng());
        let index = ((roll * pool.len() as f64).floor() as usize).min(pool.len() - 1);
        return pool.get(index).map(|candidate| candidate.san.clone());
    }
    let mut roll = clamp_roll(rng()) * total as f64;
    for candidate in &pool {
        roll -= f64::from(candidate.weight);
        if roll < 0.0 {
            return Some(candidate.san.clone());
        }
    }
    pool.last().map(|candidate| candidate.san.clone())
}

/// Strict mode: the played move must be the most popular book continuation.
pub fn is_strict_move_acceptable(
    played_san: &str,
    candidates: &[BookCandidate],
    fallback_san: Option<&str>,
) -> bool {
    match top_book_move(candidates).as_deref().or(fallback_san) {
        None => true,
        Some(top) => top == played_san,
    }
}

/// Computes final position and legal SAN prefix for an opening line.
pub fn compute_position(pgn: &str) -> (String, Vec<String>) {
    let mut pos = GamePosition::start(Variant::Standard);
    let mut sans = Vec::new();
    for token in tokenize_pgn(pgn) {
        let Ok(mv) = pos.parse_san(&token) else {
            break;
        };
        if !pos.is_legal(mv) {
            break;
        }
        pos.play_unchecked(mv);
        sans.push(token);
    }
    (pos.to_fen(), sans)
}

/// Plays SAN tokens from the standard initial position, stopping at the first
/// illegal token (the controller replay behavior).
pub fn position_after_sans(sans: &[String]) -> GamePosition {
    let mut pos = GamePosition::start(Variant::Standard);
    for san in sans {
        let Ok(mv) = pos.parse_san(san) else {
            break;
        };
        if !pos.is_legal(mv) {
            break;
        }
        pos.play_unchecked(mv);
    }
    pos
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningTrainingSession {
    pub name: String,
    pub eco: String,
    pub pgn: String,
    pub sans: Vec<String>,
    pub learn_moves: bool,
    pub change_sides: bool,
    pub user_side: Side,
    pub step: usize,
    pub hint_visible: bool,
    pub ignored: bool,
    pub completed: bool,
    pub wrong_move: Option<String>,
    pub revealed_move: Option<String>,
    #[serde(default)]
    pub book_id: Option<String>,
    #[serde(default)]
    pub opponent_mode: OpponentMode,
    #[serde(default)]
    pub strict_top_move: bool,
    #[serde(default)]
    pub mandatory_plies: u32,
    #[serde(default)]
    pub options_applied: bool,
}

impl OpeningTrainingSession {
    pub fn new(
        entry: &OpeningTrainingEntry,
        sans: Vec<String>,
        learn_moves: bool,
        change_sides: bool,
        user_side: Side,
    ) -> Self {
        Self {
            name: entry.display_name.clone(),
            eco: entry.eco.clone(),
            pgn: entry.pgn.clone(),
            sans,
            learn_moves,
            change_sides,
            user_side,
            step: 0,
            hint_visible: false,
            ignored: false,
            completed: false,
            wrong_move: None,
            revealed_move: None,
            book_id: None,
            opponent_mode: OpponentMode::Line,
            strict_top_move: false,
            mandatory_plies: 0,
            options_applied: false,
        }
    }

    pub fn apply_training_options(&mut self, options: &OpeningTrainingOptions) {
        if self.options_applied {
            return;
        }
        self.options_applied = true;
        if self.book_id.is_none() {
            self.book_id = options.book_id.clone();
        }
        if self.opponent_mode == OpponentMode::Line {
            self.opponent_mode = options.opponent_mode;
        }
        self.strict_top_move |= options.strict_top_move;
        if self.mandatory_plies == 0 {
            self.mandatory_plies = options.mandatory_plies;
        }
    }

    pub fn restrict_side(&self, played: &[String]) -> (usize, Option<usize>) {
        let mut matched = 0usize;
        while matched < played.len()
            && matched < self.sans.len()
            && played[matched] == self.sans[matched]
        {
            matched += 1;
        }
        let first_mismatch = if matched < played.len() && matched < self.sans.len() {
            Some(matched)
        } else {
            None
        };
        (matched, first_mismatch)
    }

    pub fn options(&self) -> OpeningTrainingOptions {
        OpeningTrainingOptions {
            book_id: self.book_id.clone(),
            opponent_mode: self.opponent_mode,
            strict_top_move: self.strict_top_move,
            mandatory_plies: self.mandatory_plies,
        }
    }

    /// Whether the training UI should be active (learn moves and not ignored).
    pub fn active(&self) -> bool {
        self.learn_moves && !self.ignored
    }

    /// Mirrors the controller effect: updates the session and returns the
    /// opponent's next SAN to append.
    pub fn sync_played(
        &mut self,
        played: &[String],
        book: &[OpeningBookEntry],
        rng: &mut impl FnMut() -> f64,
    ) -> Option<String> {
        if !self.active() {
            return None;
        }
        let mandatory = (self.mandatory_plies as usize).min(self.sans.len());
        if mandatory > 0 && played.len() < mandatory {
            let mismatch = played
                .iter()
                .enumerate()
                .find(|(index, san)| self.sans.get(*index) != Some(*san))
                .map(|(index, _)| index);
            if let Some(index) = mismatch {
                let wrong = played.get(index).cloned().unwrap_or_default();
                if self.wrong_move.as_deref() != Some(wrong.as_str()) || self.step != index {
                    self.step = index;
                    self.wrong_move = Some(wrong);
                    self.revealed_move = None;
                    self.completed = false;
                }
                return None;
            }
            let next_san = self.sans.get(played.len())?;
            let pos = position_after_sans(played);
            if pos.parse_san(next_san).is_ok() {
                return Some(next_san.clone());
            }
            return None;
        }
        let mode = self.opponent_mode;
        let book_driven = mode != OpponentMode::Line || self.strict_top_move;
        if book_driven {
            if self.wrong_move.is_some() {
                return None;
            }
            if !played.is_empty() {
                let last_index = played.len() - 1;
                if last_index >= mandatory {
                    let before = position_after_sans(&played[..last_index]);
                    if before.turn() == self.user_side.color() {
                        let candidates =
                            book_candidates(book, &played[..last_index], self.book_id.as_deref());
                        let line_san = self.sans.get(last_index).map(String::as_str);
                        let played_san = played[last_index].as_str();
                        let acceptable = if self.strict_top_move {
                            is_strict_move_acceptable(played_san, &candidates, line_san)
                        } else {
                            line_san == Some(played_san)
                                || candidates.iter().any(|c| c.san == played_san)
                        };
                        if !acceptable {
                            self.step = last_index;
                            self.wrong_move = Some(played_san.to_owned());
                            self.revealed_move = None;
                            self.completed = false;
                            return None;
                        }
                    }
                }
            }
            if played.len() >= self.sans.len() {
                if !self.completed
                    || self.step != self.sans.len()
                    || self.revealed_move.is_some()
                {
                    self.step = self.sans.len();
                    self.completed = true;
                    self.wrong_move = None;
                    self.revealed_move = None;
                }
                return None;
            }
            if self.step != played.len() || self.completed {
                self.step = played.len();
                self.wrong_move = None;
                self.completed = false;
                self.revealed_move = None;
                return None;
            }
            let pos = position_after_sans(played);
            if pos.turn() != self.user_side.color() {
                let candidates = book_candidates(book, played, self.book_id.as_deref());
                let line_san = self.sans.get(played.len()).cloned();
                let mut next_san = if mode == OpponentMode::Line {
                    line_san.clone()
                } else {
                    choose_book_move(&candidates, mode, rng).or_else(|| line_san.clone())
                };
                let mut legal = next_san.as_ref().and_then(|san| pos.parse_san(san).ok());
                if legal.is_none() {
                    let fallback = choose_book_move(&candidates, OpponentMode::Top, rng);
                    if let Some(fallback) = fallback
                        && pos.parse_san(&fallback).is_ok()
                    {
                        legal = Some(pos.parse_san(&fallback).unwrap());
                        next_san = Some(fallback);
                    }
                }
                if legal.is_some() {
                    return next_san;
                }
            }
            return None;
        }
        let (_, first_mismatch) = self.restrict_side(played);
        if let Some(index) = first_mismatch {
            let wrong = played.get(index).cloned().unwrap_or_default();
            if self.wrong_move.as_deref() != Some(wrong.as_str()) || self.step != index {
                self.step = index;
                self.wrong_move = Some(wrong);
                self.revealed_move = None;
                self.completed = false;
            }
            return None;
        }
        if played.len() >= self.sans.len() && !self.sans.is_empty() {
            if !self.completed
                || self.step != self.sans.len()
                || self.revealed_move.is_some()
            {
                self.step = self.sans.len();
                self.completed = true;
                self.wrong_move = None;
                self.revealed_move = None;
            }
            return None;
        }
        let step_changed = self.step != played.len();
        if step_changed || self.wrong_move.is_some() || self.completed {
            self.step = played.len();
            self.wrong_move = None;
            self.completed = false;
            if step_changed {
                self.revealed_move = None;
            }
            return None;
        }
        let pos = position_after_sans(played);
        if pos.turn() != self.user_side.color() && played.len() < self.sans.len() {
            let next_san = self.sans.get(played.len())?;
            if pos.parse_san(next_san).is_ok() {
                return Some(next_san.clone());
            }
        }
        None
    }

    pub fn valid_prefix_after_take_back(&self, played: &[String]) -> Vec<String> {
        let cut = if self.wrong_move.is_some() {
            self.step.min(played.len())
        } else {
            played.len()
        };
        played[..cut].to_vec()
    }

    pub fn handle_take_back(&mut self) {
        self.wrong_move = None;
        self.revealed_move = None;
    }

    pub fn expected_move_at(
        &self,
        played: &[String],
        index: usize,
        book: &[OpeningBookEntry],
    ) -> Option<String> {
        let line_san = self.sans.get(index).cloned();
        if !self.strict_top_move && self.opponent_mode == OpponentMode::Line {
            return line_san;
        }
        let prefix = played.get(..index).unwrap_or(played);
        let candidates = book_candidates(book, prefix, self.book_id.as_deref());
        let top = top_book_move(&candidates);
        if self.strict_top_move {
            return top.or(line_san);
        }
        if line_san
            .as_ref()
            .is_some_and(|san| candidates.iter().any(|c| c.san == *san))
        {
            line_san
        } else {
            top.or(line_san)
        }
    }

    pub fn handle_show_move(
        &mut self,
        played: &[String],
        book: &[OpeningBookEntry],
    ) -> Option<String> {
        let (_, first_mismatch) = self.restrict_side(played);
        let index = if self.wrong_move.is_some() {
            self.step
        } else if let Some(index) = first_mismatch {
            index
        } else {
            self.step
        };
        let expected = self.expected_move_at(played, index, book);
        // The UI takes back to the matched prefix before revealing.
        let _ = first_mismatch;
        self.wrong_move = None;
        self.revealed_move = expected.clone();
        self.hint_visible = true;
        expected
    }

    pub fn handle_ignore(&mut self) {
        self.ignored = true;
        self.wrong_move = None;
        self.revealed_move = None;
    }

    pub fn handle_restart(&mut self) -> Side {
        let next_side = if self.change_sides {
            self.user_side.other()
        } else {
            self.user_side
        };
        self.user_side = next_side;
        self.step = 0;
        self.completed = false;
        self.ignored = false;
        self.wrong_move = None;
        self.revealed_move = None;
        next_side
    }

    /// Ctrl+N reload: resets; when `!learn_moves` and `!replay_line` the
    /// controller leaves the step at the end of the line.
    pub fn handle_ctrl_n(&mut self, replay_line: bool) -> Side {
        let next_side = if self.change_sides {
            self.user_side.other()
        } else {
            self.user_side
        };
        self.user_side = next_side;
        self.step = if !replay_line || self.learn_moves {
            0
        } else {
            self.sans.len()
        };
        self.completed = false;
        self.ignored = false;
        self.wrong_move = None;
        self.revealed_move = None;
        next_side
    }
}

// ------------------------------------------------------------------ PGN book generator

fn tag(name: &str, value: &str) -> String {
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("[{name} \"{escaped}\"]")
}

/// Exact output of `scripts/generate-opening-book.mjs` (without writing).
pub fn opening_training_book_pgn(entries: &[OpeningTrainingEntry]) -> String {
    let games: Vec<String> = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let opening = if !entry.display_name.is_empty() {
                entry.display_name.as_str()
            } else {
                entry.family.as_str()
            };
            [
                tag("Event", "Opening Training Book"),
                tag("Site", "Chess"),
                tag("Game", &(index + 1).to_string()),
                tag("ECO", &entry.eco),
                tag("Opening", opening),
                tag("Result", "*"),
                String::new(),
                format!("{} *", entry.pgn),
                String::new(),
            ]
            .join("\n")
        })
        .collect();
    games.join("\n")
}

/// Writes the generated opening-training PGN book (create parent directories
/// like the script's `mkdir(dirname, { recursive: true })`).
pub fn write_opening_training_book_pgn(
    entries: &[OpeningTrainingEntry],
    output_path: &Path,
) -> std::io::Result<()> {
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(output_path, opening_training_book_pgn(entries))
}

/// Convenience wrapper from bundled JSON to the generated PGN resource.
pub fn write_default_opening_training_book_pgn(output_path: &Path) -> std::io::Result<()> {
    write_opening_training_book_pgn(&default_opening_training_entries(), output_path)
}

/// Book-scope selection from the modal: `family` uses the selected family,
/// `all` uses `None`.
pub fn book_scope_id(entry: &OpeningTrainingEntry, family_scope: bool) -> Option<String> {
    family_scope.then(|| entry.family.clone())
}

/// Payload assembled by `OpeningTrainingModal.handleConfirm`.
pub fn modal_start_payload(
    entry: OpeningTrainingEntry,
    learn_moves: bool,
    change_sides: bool,
    detailed: bool,
    family_scope: bool,
    opponent_mode: OpponentMode,
    strict_top_move: bool,
    mandatory_plies: u32,
) -> OpeningTrainingStart {
    let (fen, sans) = compute_position(&entry.pgn);
    let book_id = book_scope_id(&entry, family_scope);
    let mandatory_plies = mandatory_plies.min(sans.len() as u32);
    OpeningTrainingStart {
        options: OpeningTrainingOptions {
            book_id: book_id.clone(),
            opponent_mode,
            strict_top_move,
            mandatory_plies,
        },
        entry,
        learn_moves,
        change_sides,
        detailed,
        sans,
        fen,
        book_id,
        opponent_mode,
        strict_top_move,
        mandatory_plies,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpeningTrainingStart {
    pub entry: OpeningTrainingEntry,
    pub learn_moves: bool,
    pub change_sides: bool,
    pub detailed: bool,
    pub sans: Vec<String>,
    pub fen: String,
    pub book_id: Option<String>,
    pub opponent_mode: OpponentMode,
    pub strict_top_move: bool,
    pub mandatory_plies: u32,
    pub options: OpeningTrainingOptions,
}

/// Shared decoded opening training data (cheap clones via `Arc`).
#[derive(Clone, Debug)]
pub struct OpeningTrainingCatalog {
    entries: Arc<Vec<OpeningTrainingEntry>>,
    book: Arc<Vec<OpeningBookEntry>>,
}

impl Default for OpeningTrainingCatalog {
    fn default() -> Self {
        Self::bundled()
    }
}

impl OpeningTrainingCatalog {
    pub fn bundled() -> Self {
        let entries = Arc::new(default_opening_training_entries());
        let book = Arc::new(entries.iter().map(OpeningBookEntry::from).collect());
        Self { entries, book }
    }

    pub fn from_entries(entries: Vec<OpeningTrainingEntry>) -> Self {
        let book = Arc::new(entries.iter().map(OpeningBookEntry::from).collect());
        Self {
            entries: Arc::new(entries),
            book,
        }
    }

    pub fn entries(&self) -> &[OpeningTrainingEntry] {
        &self.entries
    }

    pub fn book(&self) -> &[OpeningBookEntry] {
        &self.book
    }

    pub fn find(&self, id: i64) -> Option<&OpeningTrainingEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionLine {
    pub fen: String,
    pub sans: Vec<String>,
}

pub fn entry_position(entry: &OpeningTrainingEntry) -> PositionLine {
    let (fen, sans) = compute_position(&entry.pgn);
    PositionLine { fen, sans }
}

/// Parses `1.e4` style token numbers without a separating space (unlike the
/// modal's `tokenizePgn` regex this is only used by the helper above).
pub fn strip_move_numbers(pgn: &str) -> Vec<String> {
    pgn.split_whitespace()
        .filter_map(|token| {
            let trimmed = token.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<OpeningBookEntry> {
        vec![
            OpeningBookEntry {
                pgn: "1. e4 e5 2. Nf3".to_owned(),
                family: Some("Open Game".to_owned()),
            },
            OpeningBookEntry {
                pgn: "1. e4 c5 2. Nf3".to_owned(),
                family: Some("Sicilian".to_owned()),
            },
            OpeningBookEntry {
                pgn: "1. e4 c5 2. Nc3".to_owned(),
                family: Some("Sicilian".to_owned()),
            },
            OpeningBookEntry {
                pgn: "1. d4 d5 2. c4".to_owned(),
                family: Some("Closed Game".to_owned()),
            },
        ]
    }

    #[test]
    fn tokenization_and_book_candidates_match_ts() {
        assert_eq!(tokenize_pgn("1. e4 e5 2. Nf3"), vec!["e4".to_owned(), "e5".to_owned(), "Nf3".to_owned()]);
        assert_eq!(tokenize_pgn("1... e4"), vec!["e4".to_owned()]);
        let book = entries();
        let played = vec!["e4".to_owned()];
        let candidates = book_candidates(&book, &played, None);
        assert_eq!(
            candidates,
            vec![
                BookCandidate { san: "c5".to_owned(), weight: 2 },
                BookCandidate { san: "e5".to_owned(), weight: 1 }
            ]
        );
        assert_eq!(
            book_candidates(&book, &played, Some("Sicilian")),
            vec![BookCandidate { san: "c5".to_owned(), weight: 2 }]
        );
        assert!(book_candidates(&book, &["e4", "e5", "Nf3"].map(String::from), None).is_empty());
        assert!(book_candidates(&book, &["a3".to_owned()], None).is_empty());
    }

    #[test]
    fn top_and_choice_policies_match_ts() {
        assert_eq!(
            top_book_move(&book_candidates(&entries(), &["e4".to_owned()], None)).as_deref(),
            Some("c5")
        );
        assert_eq!(top_book_move(&[]), None);
        assert_eq!(
            top_book_move(&[
                BookCandidate { san: "Nf3".to_owned(), weight: 1 },
                BookCandidate { san: "Nc3".to_owned(), weight: 1 }
            ])
            .as_deref(),
            Some("Nc3")
        );
        let candidates = vec![
            BookCandidate { san: "c5".to_owned(), weight: 3 },
            BookCandidate { san: "e5".to_owned(), weight: 1 },
        ];
        assert!(choose_book_move(&[], OpponentMode::Proportional, &mut || 0.0).is_none());
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Top, &mut || 0.99).as_deref(),
            Some("c5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Uniform, &mut || 0.0).as_deref(),
            Some("c5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Uniform, &mut || 0.5).as_deref(),
            Some("e5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Proportional, &mut || 0.74).as_deref(),
            Some("c5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Proportional, &mut || 0.76).as_deref(),
            Some("e5")
        );
        let zero = [
            BookCandidate { san: "a3".to_owned(), weight: 0 },
            BookCandidate { san: "h3".to_owned(), weight: 0 },
        ];
        assert_eq!(
            choose_book_move(&zero, OpponentMode::Proportional, &mut || 0.0).as_deref(),
            Some("a3")
        );
        assert_eq!(
            choose_book_move(&zero, OpponentMode::Proportional, &mut || 0.9).as_deref(),
            Some("h3")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Uniform, &mut || 1.0).as_deref(),
            Some("e5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Uniform, &mut || -1.0).as_deref(),
            Some("c5")
        );

        let candidates = book_candidates(&entries(), &["e4".to_owned()], None);
        assert!(is_strict_move_acceptable("c5", &candidates, None));
        assert!(!is_strict_move_acceptable("e5", &candidates, None));
        assert!(is_strict_move_acceptable("a3", &[], None));
        assert!(is_strict_move_acceptable("Nf3", &[], Some("Nf3")));
        assert!(!is_strict_move_acceptable("Nc3", &[], Some("Nf3")));

        let mut sequence = [0.1, 0.9].into_iter();
        let mut rng = || sequence.next().unwrap_or(0.0);
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Proportional, &mut rng).as_deref(),
            Some("c5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Proportional, &mut rng).as_deref(),
            Some("e5")
        );
    }

    #[test]
    fn catalog_filters_positions_theme_blitz_and_pgn_writer() {
        let entries = default_opening_training_entries();
        assert_eq!(entries.len(), 150);
        let basic = filter_opening_entries(&entries, false, "");
        assert_eq!(basic.len(), 39);
        assert!(basic.iter().all(|entry| !entry.is_detailed));
        let all = filter_opening_entries(&entries, true, "");
        assert_eq!(all.len(), 150);
        let matches = filter_opening_entries(&entries, true, "sicilian");
        assert!(matches.iter().all(|entry| {
            entry.display_name.to_lowercase().contains("sicilian")
                || entry.eco.to_lowercase().contains("sicilian")
                || entry.pgn.to_lowercase().contains("sicilian")
        }));
        let (fen, sans) = compute_position("1. e4 e5 2. Nf3");
        assert_eq!(sans, vec!["e4".to_owned(), "e5".to_owned(), "Nf3".to_owned()]);
        assert_eq!(fen.split(' ').count(), 6);
        let options = theme_blitz_options(&entries);
        assert_eq!(options.len(), 39);
        assert!(options[0].label.contains('('));
        assert_eq!(
            sanitize_theme_blitz_config(ThemeBlitzConfig {
                minutes: 0,
                increment: 99,
                ..ThemeBlitzConfig::default()
            })
            .minutes,
            1
        );
        let pgn = opening_training_book_pgn(&entries);
        assert!(pgn.contains("[Event \"Opening Training Book\"]"));
        assert!(pgn.contains("[Game \"1\"]"));
        assert!(pgn.contains("[ECO \"B02\"]"));
        assert!(pgn.contains("1. e4 Nf6 *"));
        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join("nested/book.pgn");
        write_opening_training_book_pgn(&entries[..2], &output).unwrap();
        let written = std::fs::read_to_string(&output).unwrap();
        assert!(written.starts_with("[Event \"Opening Training Book\"]"));
        assert_eq!(written.matches("[Event").count(), 2);
    }

    #[test]
    fn session_validates_moves_learns_and_restarts() {
        let entry = OpeningTrainingEntry {
            id: 1,
            family: "Open Game".to_owned(),
            variation: String::new(),
            display_name: "Open Game".to_owned(),
            eco: "C20".to_owned(),
            pgn: "1. e4 e5 2. Nf3".to_owned(),
            is_detailed: false,
        };
        let book = default_opening_book_entries();
        let mut session = OpeningTrainingSession::new(
            &entry,
            vec!["e4".to_owned(), "e5".to_owned(), "Nf3".to_owned()],
            true,
            true,
            Side::White,
        );
        assert_eq!(
            session.sync_played(&["e4".to_owned()], &book, &mut || 0.0).as_deref(),
            Some("e5")
        );
        assert_eq!(session.step, 1);
        session.sync_played(
            &["e4".to_owned(), "e5".to_owned(), "Nf3".to_owned()],
            &book,
            &mut || 0.0,
        );
        assert!(session.completed);
        assert_eq!(session.step, 3);
        let next = session.handle_restart();
        assert_eq!(next, Side::Black);
        assert_eq!(session.step, 0);
        assert!(!session.completed);

        let mut dev = OpeningTrainingSession::new(
            &entry,
            vec!["e4".to_owned(), "e5".to_owned()],
            true,
            false,
            Side::White,
        );
        dev.sync_played(&["d4".to_owned()], &book, &mut || 0.0);
        assert_eq!(dev.wrong_move.as_deref(), Some("d4"));
        assert_eq!(dev.step, 0);
        dev.handle_take_back();
        assert!(dev.wrong_move.is_none());
        assert_eq!(dev.valid_prefix_after_take_back(&["e4".to_owned()]), vec!["e4".to_owned()]);
        dev.handle_ignore();
        assert!(dev.ignored);
        assert!(!dev.active());
    }

    #[test]
    fn training_entry_and_options_serialization_round_trip() {
        let entry = default_opening_training_entries()[0].clone();
        let json = serde_json::to_string(&entry).unwrap();
        assert!(json.contains("\"displayName\""));
        assert!(json.contains("\"isDetailed\""));
        let back: OpeningTrainingEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(back, entry);
        let options = OpeningTrainingOptions {
            book_id: Some("Sicilian".to_owned()),
            opponent_mode: OpponentMode::Proportional,
            strict_top_move: true,
            mandatory_plies: 2,
        };
        let json = serde_json::to_string(&options).unwrap();
        assert!(json.contains("\"bookId\""));
        assert_eq!(serde_json::from_str::<OpeningTrainingOptions>(&json).unwrap(), options);
        assert_eq!(DEFAULT_OPENING_TRAINING_OPTIONS, OpeningTrainingOptions::default());
    }

    #[test]
    fn modal_payload_and_session_mandatory_and_book_modes() {
        let entry = default_opening_training_entries()[0].clone();
        let start = modal_start_payload(
            entry.clone(),
            true,
            false,
            false,
            true,
            OpponentMode::Top,
            true,
            999,
        );
        assert_eq!(start.book_id.as_deref(), Some(entry.family.as_str()));
        assert_eq!(start.mandatory_plies as usize, start.sans.len());
        assert_eq!(start.options.opponent_mode, OpponentMode::Top);
        let mut session = OpeningTrainingSession::new(
            &entry,
            start.sans.clone(),
            true,
            false,
            Side::White,
        );
        session.apply_training_options(&start.options);
        session.apply_training_options(&OpeningTrainingOptions {
            mandatory_plies: 1,
            ..OpeningTrainingOptions::default()
        });
        assert_eq!(session.mandatory_plies, start.mandatory_plies);
        let mut options = session.options();
        options.opponent_mode = OpponentMode::Top;
        assert_eq!(session.options().opponent_mode, OpponentMode::Top);
    }
}
