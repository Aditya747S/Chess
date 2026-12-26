//! Opening training: bundled opening catalog, book-driven opponent policy and
//! the resumable "learn moves" session state machine from the controller.

use std::collections::BTreeMap;

use chess_core::{GamePosition, GameTree, Variant};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::repertoire::Side;

pub const OPENING_TRAINING_JSON: &str = include_str!("../data/openingTraining.json");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpponentMode {
    #[default]
    Line,
    Uniform,
    Proportional,
    Top,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningBookEntry {
    pub pgn: String,
    #[serde(default)]
    pub family: Option<String>,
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
    let mut entries = Vec::new();
    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(id) = obj.get("id").and_then(Value::as_i64) else {
            continue;
        };
        let field = |name: &str| obj.get(name).and_then(Value::as_str).unwrap_or("").to_owned();
        entries.push(OpeningTrainingEntry {
            id,
            family: field("family"),
            variation: field("variation"),
            display_name: field("displayName"),
            eco: field("eco"),
            pgn: field("pgn"),
            is_detailed: obj.get("isDetailed").and_then(Value::as_bool).unwrap_or(false),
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

/// The bundled opening book entries (the TS `OPENING_TRAINING_BOOK`).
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
    pub book_id: Option<String>,
    pub opponent_mode: OpponentMode,
    pub strict_top_move: bool,
    pub mandatory_plies: u32,
}

pub const DEFAULT_OPENING_TRAINING_OPTIONS: OpeningTrainingOptions = OpeningTrainingOptions {
    book_id: None,
    opponent_mode: OpponentMode::Line,
    strict_top_move: false,
    mandatory_plies: 0,
};

impl Default for OpeningTrainingOptions {
    fn default() -> Self {
        Self::DEFAULT_OPENING_TRAINING_OPTIONS
    }
}

pub fn tokenize_pgn(pgn: &str) -> Vec<String> {
    tokenize_pgn_tokens(pgn)
}

fn is_move_number(token: &str) -> bool {
    if !token.contains('.') {
        return false;
    }
    let rest = token.trim_end_matches('.');
    !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
}

pub fn tokenize_pgn_tokens(pgn: &str) -> Vec<String> {
    pgn.split_whitespace()
        .filter(|token| !token.is_empty() && !is_move_number(token))
        .map(str::to_owned)
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookCandidate {
    pub san: String,
    pub weight: u32,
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
        let tokens = tokenize_pgn_tokens(&entry.pgn);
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
    out.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.san.cmp(&b.san)));
    out
}

/// The most popular continuation; ties break on SAN deterministically.
pub fn top_book_move(candidates: &[BookCandidate]) -> Option<String> {
    let mut best: Option<&BookCandidate> = None;
    for candidate in candidates {
        let replace = match best {
            None => true,
            Some(current) => {
                candidate.weight > current.weight
                    || (candidate.weight == current.weight && candidate.san < current.san)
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

pub fn compute_position(pgn: &str) -> (String, Vec<String>) {
    let mut pos = GamePosition::start(Variant::Standard);
    let mut sans = Vec::new();
    for token in tokenize_pgn_tokens(pgn) {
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

pub fn main_line_sans(tree: &GameTree) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = GameTree::ROOT;
    loop {
        let Some(&child) = tree.node(current).children.first() else {
            break;
        };
        let node = tree.node(child);
        if !node.san.is_empty() {
            out.push(node.san.to_string());
        }
        current = child;
    }
    out
}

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
    /// opponent's next SAN to append (the UI schedules it after a short delay).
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
            if played.len() >= 1 {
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
                let mut legal = next_san
                    .as_ref()
                    .and_then(|san| pos.parse_san(san).ok());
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
        self.handle_show_move_with_prefix(played, book).0
    }

    /// Computes the revealed move and the board prefix to keep; mirrors the
    /// UI `takeBackToMatched()` + session update in `handleShowMove`.
    pub fn handle_show_move_with_prefix(
        &mut self,
        played: &[String],
        book: &[OpeningBookEntry],
    ) -> (Option<String>, Vec<String>) {
        let (_, first_mismatch) = self.restrict_side(played);
        let index = if self.wrong_move.is_some() {
            self.step
        } else if let Some(index) = first_mismatch {
            index
        } else {
            self.step
        };
        let expected = self.expected_move_at(played, index, book);
        let valid_prefix = self.valid_prefix_after_take_back(played);
        self.wrong_move = None;
        self.revealed_move = expected.clone();
        self.hint_visible = true;
        (expected, valid_prefix)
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

    /// Pure part of the Ctrl+N handler. When `learn_moves` is false the host
    /// should replay the opening line on the board; the session jumps to its end.
    pub fn handle_ctrl_n(&mut self) -> Side {
        let next_side = if self.change_sides {
            self.user_side.other()
        } else {
            self.user_side
        };
        self.user_side = next_side;
        self.step = if self.learn_moves { 0 } else { self.sans.len() };
        self.completed = false;
        self.ignored = false;
        self.wrong_move = None;
        self.revealed_move = None;
        next_side
    }

    pub fn should_replay_line_on_ctrl_n(&self) -> bool {
        !self.learn_moves
    }
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::White => Side::Black,
            Side::Black => Side::White,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<OpeningBookEntry> {
        vec![
            OpeningBookEntry { pgn: "1. e4 e5 2. Nf3".into(), family: Some("Open Game".into()) },
            OpeningBookEntry { pgn: "1. e4 c5 2. Nf3".into(), family: Some("Sicilian".into()) },
            OpeningBookEntry { pgn: "1. e4 c5 2. Nc3".into(), family: Some("Sicilian".into()) },
            OpeningBookEntry { pgn: "1. d4 d5 2. c4".into(), family: Some("Closed Game".into()) },
        ]
    }

    #[test]
    fn tokenization_and_book_candidates() {
        assert_eq!(
            tokenize_pgn_tokens("1. e4 e5 2. Nf3"),
            vec!["e4", "e5", "Nf3"]
        );
        let book = entries();
        let played = vec!["e4".to_owned()];
        let candidates = book_candidates(&book, &played, None);
        assert_eq!(
            candidates,
            vec![
                BookCandidate { san: "c5".into(), weight: 2 },
                BookCandidate { san: "e5".into(), weight: 1 }
            ]
        );
        assert_eq!(
            book_candidates(&book, &played, Some("Sicilian")),
            vec![BookCandidate { san: "c5".into(), weight: 2 }]
        );
        assert!(book_candidates(&book, &["e4", "e5", "Nf3"].map(String::from), None).is_empty());
        assert!(book_candidates(&book, &["a3".into()], None).is_empty());
    }

    #[test]
    fn top_and_choice_policies() {
        assert_eq!(top_book_move(&book_candidates(&entries(), &["e4".into()], None)).as_deref(), Some("c5"));
        assert_eq!(top_book_move(&[]), None);
        assert_eq!(
            top_book_move(&[
                BookCandidate { san: "Nf3".into(), weight: 1 },
                BookCandidate { san: "Nc3".into(), weight: 1 }
            ])
            .as_deref(),
            Some("Nc3")
        );
        let candidates = vec![
            BookCandidate { san: "c5".into(), weight: 3 },
            BookCandidate { san: "e5".into(), weight: 1 },
        ];
        assert!(choose_book_move(&[], OpponentMode::Proportional, &mut || 0.0).is_none());
        assert_eq!(choose_book_move(&candidates, OpponentMode::Top, &mut || 0.99).as_deref(), Some("c5"));
        assert_eq!(choose_book_move(&candidates, OpponentMode::Uniform, &mut || 0.0).as_deref(), Some("c5"));
        assert_eq!(choose_book_move(&candidates, OpponentMode::Uniform, &mut || 0.5).as_deref(), Some("e5"));
        assert_eq!(choose_book_move(&candidates, OpponentMode::Proportional, &mut || 0.0).as_deref(), Some("c5"));
        assert_eq!(choose_book_move(&candidates, OpponentMode::Proportional, &mut || 0.74).as_deref(), Some("c5"));
        assert_eq!(choose_book_move(&candidates, OpponentMode::Proportional, &mut || 0.76).as_deref(), Some("e5"));
        let zero = [
            BookCandidate { san: "a3".into(), weight: 0 },
            BookCandidate { san: "h3".into(), weight: 0 },
        ];
        assert_eq!(choose_book_move(&zero, OpponentMode::Proportional, &mut || 0.0).as_deref(), Some("a3"));
        assert_eq!(choose_book_move(&zero, OpponentMode::Proportional, &mut || 0.9).as_deref(), Some("h3"));
        assert_eq!(choose_book_move(&candidates, OpponentMode::Uniform, &mut || 1.0).as_deref(), Some("e5"));
        assert_eq!(choose_book_move(&candidates, OpponentMode::Uniform, &mut || -1.0).as_deref(), Some("c5"));

        let candidates = book_candidates(&entries(), &["e4".into()], None);
        assert!(is_strict_move_acceptable("c5", &candidates, None));
        assert!(!is_strict_move_acceptable("e5", &candidates, None));
        assert!(is_strict_move_acceptable("a3", &[], None));
        assert!(is_strict_move_acceptable("Nf3", &[], Some("Nf3")));
        assert!(!is_strict_move_acceptable("Nc3", &[], Some("Nf3")));
    }

    #[test]
    fn opening_catalog_filters_computes_positions_and_theme_blitz() {
        let entries = default_opening_training_entries();
        assert_eq!(entries.len(), 150);
        let basic = filter_opening_entries(&entries, false, "");
        assert_eq!(basic.len(), 39);
        assert!(basic.iter().all(|e| !e.is_detailed));
        let all = filter_opening_entries(&entries, true, "");
        assert_eq!(all.len(), 150);
        let matches = filter_opening_entries(&entries, true, "sicilian");
        assert!(matches.iter().all(|e| {
            e.display_name.to_lowercase().contains("sicilian")
                || e.eco.to_lowercase().contains("sicilian")
                || e.pgn.to_lowercase().contains("sicilian")
        }));
        let (fen, sans) = compute_position("1. e4 e5 2. Nf3");
        assert_eq!(sans, vec!["e4", "e5", "Nf3"]);
        assert_eq!(fen.split(' ').count(), 6);
        let options = theme_blitz_options(&entries);
        assert_eq!(options.len(), 39);
        assert!(options[0].label.contains('('));
        assert_eq!(sanitize_theme_blitz_config(ThemeBlitzConfig { minutes: 0, increment: 99, ..ThemeBlitzConfig::default() }).minutes, 1);
    }

    #[test]
    fn session_validates_moves_learns_and_restarts() {
        let entry = OpeningTrainingEntry {
            id: 1,
            family: "Open Game".into(),
            variation: String::new(),
            display_name: "Open Game".into(),
            eco: "C20".into(),
            pgn: "1. e4 e5 2. Nf3".into(),
            is_detailed: false,
        };
        let book = default_opening_book_entries();
        let mut session = OpeningTrainingSession::new(
            &entry,
            vec!["e4".into(), "e5".into(), "Nf3".into()],
            true,
            true,
            Side::White,
        );
        // White plays e4: the effect updates step, then schedules e5 on the
        // next pass (the UI appends it after a short delay).
        assert!(session.sync_played(&["e4".into()], &book, &mut || 0.0).is_none());
        assert_eq!(session.step, 1);
        assert_eq!(
            session.sync_played(&["e4".into()], &book, &mut || 0.0).as_deref(),
            Some("e5")
        );
        assert!(session.sync_played(&["e4".into(), "e5".into()], &book, &mut || 0.0).is_none());
        assert_eq!(session.step, 2);
        session.sync_played(&["e4".into(), "e5".into(), "Nf3".into()], &book, &mut || 0.0);
        assert!(session.completed);
        assert_eq!(session.step, 3);
        let next = session.handle_restart();
        assert_eq!(next, Side::Black);
        assert_eq!(session.step, 0);
        assert!(!session.completed);
        // Deviation opens the coach state.
        let mut dev = OpeningTrainingSession::new(&entry, vec!["e4".into(), "e5".into()], true, false, Side::White);
        dev.sync_played(&["d4".into()], &book, &mut || 0.0);
        assert_eq!(dev.wrong_move.as_deref(), Some("d4"));
        assert_eq!(dev.step, 0);
        let (expected, prefix) = dev.handle_show_move_with_prefix(&["d4".into()], &book);
        assert!(expected.is_some());
        assert!(prefix.is_empty());
        assert!(dev.revealed_move.is_some());
        dev.handle_take_back();
        assert!(dev.wrong_move.is_none());
        dev.handle_ignore();
        assert!(dev.ignored);
        let side = session.handle_ctrl_n();
        assert_eq!(side, Side::White);
        assert_eq!(session.step, 0);
        assert_eq!(opening_training_book().len(), 150);
        assert_eq!(DEFAULT_OPENING_TRAINING_OPTIONS.opponent_mode, OpponentMode::Line);
    }
}
