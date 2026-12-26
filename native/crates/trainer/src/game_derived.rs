//! Game-derived drills: game replay, captures/threats, legal-move counting,
//! learn-a-game, staged "mate in 1½" lines and their progress.

use std::collections::BTreeMap;

use chess_core::shakmaty::uci::UciMove;
use chess_core::{GamePosition, Variant};
use serde::{Deserialize, Serialize};

use crate::formats::{GameRecord, HalfMateEntry};
use crate::lines::{MateLineStep, build_mate_line};
use crate::vision::{ThreatStatus, threatened_squares};

pub const LEARN_PLIES: usize = 6;
pub const MEMORIZE_SECONDS: u32 = 10;
pub const GAME_DRILL_STATS_STORAGE_KEY: &str = "wb-game-drill-stats";
pub const HALF_MATE_PROGRESS_STORAGE_KEY: &str = "wb-half-mate-progress";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameStep {
    pub ply: usize,
    pub fen: String,
    pub uci: String,
    pub san: String,
    pub fen_after: String,
}

/// Replays the game from the start, stopping at the first illegal move.
pub fn replay_game(game: &GameRecord, limit: usize) -> Vec<GameStep> {
    let mut pos = GamePosition::start(Variant::Standard);
    let mut steps = Vec::new();
    for uci in game.moves.iter().take(limit) {
        let Ok(mv) = pos.parse_uci(uci) else {
            break;
        };
        if !pos.is_legal(mv) {
            break;
        }
        let fen = pos.to_fen();
        let san = pos.san(mv);
        pos.play_unchecked(mv);
        steps.push(GameStep {
            ply: steps.len(),
            fen,
            uci: uci.clone(),
            san,
            fen_after: pos.to_fen(),
        });
    }
    steps
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TacticalThreat {
    pub square: String,
    pub role: chess_core::Role,
    pub status: ThreatStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TacticalFeatures {
    pub captures: Vec<String>,
    pub threats: Vec<TacticalThreat>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TacticalAnswer {
    pub captures: Vec<String>,
    pub threats: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TacticalAnswerScore {
    pub correct: bool,
    pub missing_captures: Vec<String>,
    pub extra_captures: Vec<String>,
    pub missing_threats: Vec<String>,
    pub extra_threats: Vec<String>,
}

fn clean_capture(san: &str) -> String {
    san.trim()
        .trim_end_matches(['+', '#', '!', '?'])
        .to_lowercase()
}

pub fn tactical_features(fen: &str) -> Option<TacticalFeatures> {
    let pos = GamePosition::from_fen(fen).ok()?;
    let captures: Vec<String> = pos
        .legal_moves()
        .iter()
        .copied()
        .filter(|mv| mv.is_capture())
        .map(|mv| pos.san(mv))
        .collect();
    let threats = threatened_squares(&pos)
        .into_iter()
        .filter(|item| item.color == pos.turn() && item.attackers > 0)
        .map(|item| TacticalThreat {
            square: item.square,
            role: item.role,
            status: item.status,
        })
        .collect();
    Some(TacticalFeatures { captures, threats })
}

fn unique_push(target: &mut Vec<String>, value: String) {
    if !target.iter().any(|existing| existing == &value) {
        target.push(value);
    }
}

pub fn score_tactical_answer(
    expected: &TacticalFeatures,
    answer: &TacticalAnswer,
) -> TacticalAnswerScore {
    let mut expected_captures = Vec::new();
    for capture in &expected.captures {
        unique_push(&mut expected_captures, clean_capture(capture));
    }
    let mut answered_captures = Vec::new();
    for capture in &answer.captures {
        let cleaned = clean_capture(capture);
        if !cleaned.is_empty() {
            unique_push(&mut answered_captures, cleaned);
        }
    }
    let mut expected_threats = Vec::new();
    for threat in &expected.threats {
        unique_push(&mut expected_threats, threat.square.to_lowercase());
    }
    let mut answered_threats = Vec::new();
    for threat in &answer.threats {
        let cleaned = threat.trim().to_lowercase();
        if !cleaned.is_empty() {
            unique_push(&mut answered_threats, cleaned);
        }
    }
    let missing_captures: Vec<String> = expected_captures
        .iter()
        .filter(|san| !answered_captures.contains(san))
        .cloned()
        .collect();
    let extra_captures: Vec<String> = answered_captures
        .iter()
        .filter(|san| !expected_captures.contains(san))
        .cloned()
        .collect();
    let missing_threats: Vec<String> = expected_threats
        .iter()
        .filter(|square| !answered_threats.contains(square))
        .cloned()
        .collect();
    let extra_threats: Vec<String> = answered_threats
        .iter()
        .filter(|square| !expected_threats.contains(square))
        .cloned()
        .collect();
    let correct = missing_captures.is_empty()
        && extra_captures.is_empty()
        && missing_threats.is_empty()
        && extra_threats.is_empty();
    TacticalAnswerScore {
        correct,
        missing_captures,
        extra_captures,
        missing_threats,
        extra_threats,
    }
}

pub fn split_answer_list(text: &str) -> Vec<String> {
    text.split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace())
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn count_legal_moves(fen: &str) -> Option<usize> {
    GamePosition::from_fen(fen)
        .ok()
        .map(|pos| pos.legal_moves().len())
}

pub fn count_game_plies(game: &GameRecord, plies: Option<usize>) -> usize {
    replay_game(game, plies.unwrap_or(usize::MAX)).len()
}

pub fn score_count_answer(expected: usize, answer: i64) -> bool {
    usize::try_from(answer).ok() == Some(expected)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnGameStep {
    pub ply: usize,
    pub fen: String,
    pub uci: String,
    pub san: String,
    pub fen_after: String,
    pub label: String,
}

pub fn build_learn_game(game: &GameRecord, plies: usize) -> Vec<LearnGameStep> {
    replay_game(game, plies)
        .into_iter()
        .map(|step| {
            let number = step.ply / 2 + 1;
            let label = if step.ply % 2 == 0 {
                format!("{number}.")
            } else {
                format!("{number}…")
            };
            LearnGameStep {
                ply: step.ply,
                fen: step.fen,
                uci: step.uci,
                san: step.san,
                fen_after: step.fen_after,
                label,
            }
        })
        .collect()
}

pub fn format_learn_game(steps: &[LearnGameStep]) -> String {
    steps
        .iter()
        .map(|step| format!("{} {}", step.label, step.san))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn is_expected_learn_move(step: &LearnGameStep, uci: &str) -> bool {
    let played = uci.parse::<UciMove>().ok();
    let expected = step.uci.parse::<UciMove>().ok();
    match (played, expected) {
        (
            Some(UciMove::Normal {
                from: pf,
                to: pt,
                promotion: pp,
            }),
            Some(UciMove::Normal {
                from: ef,
                to: et,
                promotion: ep,
            }),
        ) => pf == ef && pt == et && (ep.is_none() || pp == ep),
        _ => false,
    }
}

// ------------------------------------------------------------------ half-mate

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HalfMateStatus {
    Playing,
    Wrong,
    Solved,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HalfMateState {
    pub start_fen: String,
    pub line: Vec<MateLineStep>,
    pub ply: usize,
    pub board_fen: String,
    pub status: HalfMateStatus,
    pub tries: u32,
    pub hint: Option<String>,
}

pub fn is_half_mate_user_turn(state: &HalfMateState) -> bool {
    state.status != HalfMateStatus::Solved && state.ply % 2 == 0
}

pub fn create_half_mate(entry: &HalfMateEntry) -> Option<HalfMateState> {
    let line = build_mate_line(&entry.fen, &entry.moves);
    if GamePosition::from_fen(&entry.fen).is_err() || line.is_empty() {
        return None;
    }
    Some(HalfMateState {
        start_fen: entry.fen.clone(),
        line,
        ply: 0,
        board_fen: entry.fen.clone(),
        status: HalfMateStatus::Playing,
        tries: 0,
        hint: None,
    })
}

pub fn expected_half_mate_move(state: &HalfMateState) -> Option<&MateLineStep> {
    state.line.get(state.ply)
}

pub fn play_half_mate_move(state: &HalfMateState, uci: &str) -> HalfMateState {
    if state.status == HalfMateStatus::Solved {
        return state.clone();
    }
    let Some(expected) = state.line.get(state.ply) else {
        return state.clone();
    };
    let Ok(mut pos) = GamePosition::from_fen(&state.board_fen) else {
        return state.clone();
    };
    let Ok(played) = pos.parse_uci(uci) else {
        let mut next = state.clone();
        next.tries = next.tries.saturating_add(1);
        next.status = HalfMateStatus::Wrong;
        next.hint = None;
        return next;
    };
    if !pos.is_legal(played) || pos.uci(played) != expected.uci {
        let mut next = state.clone();
        next.tries = next.tries.saturating_add(1);
        next.status = HalfMateStatus::Wrong;
        next.hint = None;
        return next;
    }
    pos.play_unchecked(played);
    let mut ply = state.ply + 1;
    if ply < state.line.len() {
        if let Ok(reply) = pos.parse_uci(&state.line[ply].uci)
            && pos.is_legal(reply)
        {
            pos.play_unchecked(reply);
            ply += 1;
        }
    }
    let mut next = state.clone();
    next.ply = ply;
    next.board_fen = pos.to_fen();
    next.status = if ply >= state.line.len() {
        HalfMateStatus::Solved
    } else {
        HalfMateStatus::Playing
    };
    next.hint = None;
    next
}

pub fn half_mate_hint(state: &HalfMateState) -> HalfMateState {
    let Some(expected) = expected_half_mate_move(state) else {
        return state.clone();
    };
    if state.status == HalfMateStatus::Solved {
        return state.clone();
    }
    let mut next = state.clone();
    next.hint = Some(expected.san.clone());
    next.tries = next.tries.saturating_add(1);
    next
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HalfMateRecord {
    pub solved: bool,
    pub tries: u32,
    pub best_time_ms: Option<u64>,
}

pub type HalfMateProgress = BTreeMap<String, HalfMateRecord>;

pub fn half_mate_key(entry: &HalfMateEntry, index: usize) -> String {
    format!("{index}:{}", entry.fen)
}

pub fn record_half_mate_attempt(
    progress: &HalfMateProgress,
    key: &str,
    solved: bool,
    tries: u32,
    elapsed_ms: u64,
) -> HalfMateProgress {
    let mut next = progress.clone();
    let current = next.get(key).cloned().unwrap_or(HalfMateRecord {
        solved: false,
        tries: 0,
        best_time_ms: None,
    });
    let clean = solved && tries == 0 && elapsed_ms > 0;
    let best_time_ms = if clean
        && current
            .best_time_ms
            .is_none_or(|best| elapsed_ms < best)
    {
        Some(elapsed_ms)
    } else {
        current.best_time_ms
    };
    next.insert(
        key.to_owned(),
        HalfMateRecord {
            solved: current.solved || solved,
            tries: current.tries.max(tries),
            best_time_ms,
        },
    );
    next
}

pub fn load_game_drill_stats_json(json: &str) -> GameDrillStats {
    serde_json::from_str::<GameDrillStats>(json).unwrap_or_default()
}

pub fn save_game_drill_stats_json(stats: &GameDrillStats) -> String {
    serde_json::to_string(stats).unwrap_or_else(|_| "{}".to_owned())
}

pub fn load_half_mate_progress_json(json: &str) -> HalfMateProgress {
    serde_json::from_str::<HalfMateProgress>(json).unwrap_or_default()
}

pub fn save_half_mate_progress_json(progress: &HalfMateProgress) -> String {
    serde_json::to_string(progress).unwrap_or_else(|_| "{}".to_owned())
}

// ----------------------------------------------------------- half-mate panel state

pub const HALF_MATE_URLS: [&str; 4] = [
    "/training/mate/mate1.lst",
    "/training/mate/mate2.lst",
    "/training/mate/mate3.lst",
    "/training/mate/mate4.lst",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HalfMateSession {
    pub index: usize,
    pub entry: HalfMateEntry,
    pub state: HalfMateState,
    pub started_at: i64,
}

impl HalfMateSession {
    pub fn new(index: usize, entry: &HalfMateEntry, started_at: i64) -> Option<Self> {
        let state = create_half_mate(entry)?;
        Some(Self {
            index,
            entry: entry.clone(),
            state,
            started_at,
        })
    }

    pub fn play_move(
        &self,
        uci: &str,
        now_ms: i64,
        progress: &HalfMateProgress,
    ) -> (Self, HalfMateProgress) {
        let next = play_half_mate_move(&self.state, uci);
        let mut session = Self {
            index: self.index,
            entry: self.entry.clone(),
            state: next,
            started_at: self.started_at,
        };
        let mut next_progress = progress.clone();
        if session.state.status == HalfMateStatus::Solved {
            let key = half_mate_key(&session.entry, session.index);
            let elapsed_ms = (now_ms - session.started_at).max(0) as u64;
            next_progress = record_half_mate_attempt(
                &next_progress,
                &key,
                true,
                session.state.tries,
                elapsed_ms,
            );
        }
        (session, next_progress)
    }

    pub fn show_hint(&self) -> Self {
        Self {
            index: self.index,
            entry: self.entry.clone(),
            state: half_mate_hint(&self.state),
            started_at: self.started_at,
        }
    }

    /// Saves an unfinished attempt with tries before switching to another
    /// position, matching the panel's `persist(session, false, 0)` hook.
    pub fn persist_before_switch(&self, progress: &HalfMateProgress) -> HalfMateProgress {
        if self.state.status != HalfMateStatus::Solved && self.state.tries > 0 {
            let key = half_mate_key(&self.entry, self.index);
            record_half_mate_attempt(progress, &key, false, self.state.tries, 0)
        } else {
            progress.clone()
        }
    }
}

pub fn first_unsolved_half_mate(
    entries: &[HalfMateEntry],
    progress: &HalfMateProgress,
) -> Option<usize> {
    entries
        .iter()
        .enumerate()
        .position(|(index, entry)| {
            !progress
                .get(&half_mate_key(entry, index))
                .is_some_and(|record| record.solved)
        })
}

// ------------------------------------------------------------------ drill records

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GameDrillId {
    Captures,
    CountMoves,
    Learn,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDrillRecord {
    pub attempts: u32,
    pub errors: u32,
    pub best_time_ms: Option<u64>,
}

pub type GameDrillStats = BTreeMap<GameDrillId, GameDrillRecord>;

pub fn record_game_drill(
    stats: &GameDrillStats,
    id: GameDrillId,
    errors: u32,
    elapsed_ms: u64,
) -> GameDrillStats {
    let mut next = stats.clone();
    let current = next.get(&id).cloned().unwrap_or(GameDrillRecord {
        attempts: 0,
        errors: 0,
        best_time_ms: None,
    });
    let best_time_ms = if errors == 0 && elapsed_ms > 0 {
        Some(match current.best_time_ms {
            Some(best) if best <= elapsed_ms => best,
            _ => elapsed_ms,
        })
    } else {
        current.best_time_ms
    };
    next.insert(
        id,
        GameDrillRecord {
            attempts: current.attempts.saturating_add(1),
            errors: current.errors.saturating_add(errors),
            best_time_ms,
        },
    );
    next
}

// ------------------------------------------------------------------ modal rounds

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureRound {
    pub fen: String,
    pub orientation: chess_core::Color,
    pub features: TacticalFeatures,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountRound {
    pub fen: String,
    pub orientation: chess_core::Color,
    pub expected: usize,
    pub label: String,
}

pub fn game_label(game: &GameRecord) -> String {
    let white = game.headers.get("White").map(String::as_str).unwrap_or("?");
    let black = game.headers.get("Black").map(String::as_str).unwrap_or("?");
    format!("{white} – {black}")
}

pub fn random_game<'a>(
    games: &'a [GameRecord],
    min_moves: usize,
    rng: &mut impl FnMut() -> f64,
) -> Option<&'a GameRecord> {
    let pool: Vec<&GameRecord> = games
        .iter()
        .filter(|game| game.moves.len() >= min_moves)
        .collect();
    if pool.is_empty() {
        return None;
    }
    let roll = rng();
    let roll = if roll.is_finite() { roll.clamp(0.0, 1.0) } else { 0.0 };
    let index = ((roll * pool.len() as f64).floor() as usize).min(pool.len() - 1);
    pool.get(index).copied()
}

pub fn new_capture_round(
    games: &[GameRecord],
    rng: &mut impl FnMut() -> f64,
) -> Option<CaptureRound> {
    for _ in 0..16 {
        let game = random_game(games, 12, rng)?;
        let steps = replay_game(game, 40);
        if steps.len() < 12 {
            continue;
        }
        let min = 8;
        let roll = rng();
        let roll = if roll.is_finite() { roll.clamp(0.0, 1.0) } else { 0.0 };
        let index = min + ((roll * (steps.len() - min) as f64).floor() as usize);
        let Some(step) = steps.get(index.min(steps.len() - 1)) else {
            continue;
        };
        let Some(features) = tactical_features(&step.fen_after) else {
            continue;
        };
        if features.captures.is_empty() && features.threats.is_empty() {
            continue;
        }
        let orientation = GamePosition::from_fen(&step.fen_after)
            .map(|pos| pos.turn())
            .unwrap_or(chess_core::Color::White);
        return Some(CaptureRound {
            fen: step.fen_after.clone(),
            orientation,
            features,
            label: game_label(game),
        });
    }
    None
}

pub fn new_count_round(
    games: &[GameRecord],
    rng: &mut impl FnMut() -> f64,
) -> Option<CountRound> {
    for _ in 0..16 {
        let game = random_game(games, 12, rng)?;
        let steps = replay_game(game, 40);
        if steps.len() < 12 {
            continue;
        }
        let roll = rng();
        let roll = if roll.is_finite() { roll.clamp(0.0, 1.0) } else { 0.0 };
        let index = 8 + ((roll * (steps.len() - 8) as f64).floor() as usize);
        let Some(step) = steps.get(index.min(steps.len() - 1)) else {
            continue;
        };
        let Some(expected) = count_legal_moves(&step.fen_after) else {
            continue;
        };
        if expected < 3 {
            continue;
        }
        let orientation = GamePosition::from_fen(&step.fen_after)
            .map(|pos| pos.turn())
            .unwrap_or(chess_core::Color::White);
        return Some(CountRound {
            fen: step.fen_after.clone(),
            orientation,
            expected,
            label: game_label(game),
        });
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LearnGamePhase {
    Memorize,
    Play,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnGameState {
    pub steps: Vec<LearnGameStep>,
    pub index: usize,
    pub phase: LearnGamePhase,
    pub countdown: u32,
    pub errors: u32,
    pub label: String,
}

pub fn create_learn_game_state(games: &[GameRecord], rng: &mut impl FnMut() -> f64) -> Option<LearnGameState> {
    for _ in 0..16 {
        let game = random_game(games, LEARN_PLIES + 2, rng)?;
        let steps = build_learn_game(game, LEARN_PLIES);
        if steps.len() < 4 {
            continue;
        }
        return Some(LearnGameState {
            steps,
            index: 0,
            phase: LearnGamePhase::Memorize,
            countdown: MEMORIZE_SECONDS,
            errors: 0,
            label: game_label(game),
        });
    }
    None
}

impl LearnGameState {
    pub fn tick(&mut self) {
        if self.phase != LearnGamePhase::Memorize {
            return;
        }
        if self.countdown <= 1 {
            self.countdown = 0;
            self.phase = LearnGamePhase::Play;
        } else {
            self.countdown -= 1;
        }
    }

    pub fn play(&mut self, uci: &str) -> bool {
        if self.phase != LearnGamePhase::Play {
            return false;
        }
        let Some(step) = self.steps.get(self.index) else {
            self.phase = LearnGamePhase::Done;
            return false;
        };
        if is_expected_learn_move(step, uci) {
            if self.index + 1 >= self.steps.len() {
                self.phase = LearnGamePhase::Done;
            } else {
                self.index += 1;
            }
            true
        } else {
            self.errors = self.errors.saturating_add(1);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(moves: &[&str]) -> GameRecord {
        GameRecord {
            headers: BTreeMap::new(),
            moves: moves.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
    const PAWN_FEN: &str = "4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1";
    const MATE_IN_1: &str = "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1";

    #[test]
    fn replay_stops_at_illegal_and_honours_limit() {
        let game = record(&["e2e4", "e7e5", "g1f3"]);
        let steps = replay_game(&game, usize::MAX);
        assert_eq!(steps.iter().map(|s| s.san.as_str()).collect::<Vec<_>>(), vec!["e4", "e5", "Nf3"]);
        assert_eq!(steps[0].fen, START_FEN);
        assert_eq!(steps[2].uci, "g1f3");
        assert_eq!(replay_game(&record(&["e2e4", "e7e5", "e2e4"]), usize::MAX).len(), 2);
        assert_eq!(replay_game(&game, 1).len(), 1);
    }

    #[test]
    fn tactical_features_captures_and_threats() {
        let features = tactical_features(PAWN_FEN).unwrap();
        assert_eq!(features.captures, vec!["exd5"]);
        assert_eq!(features.threats.len(), 1);
        assert_eq!(features.threats[0].square, "e4");
        assert!(tactical_features("not a fen").is_none());

        let expected = features;
        assert!(score_tactical_answer(
            &expected,
            &TacticalAnswer {
                captures: vec!["exd5".into()],
                threats: vec!["e4".into()]
            }
        )
        .correct);
        let partial = score_tactical_answer(
            &expected,
            &TacticalAnswer {
                captures: vec!["Nxf6".into()],
                threats: vec![]
            },
        );
        assert!(!partial.correct);
        assert_eq!(partial.missing_captures, vec!["exd5"]);
        assert_eq!(partial.extra_captures, vec!["nxf6"]);
        assert_eq!(partial.missing_threats, vec!["e4"]);
        assert_eq!(
            split_answer_list(" Nxf6, exd5; e4 "),
            vec!["Nxf6", "exd5", "e4"]
        );
    }

    #[test]
    fn legal_move_counting_and_learn_game() {
        assert_eq!(count_legal_moves(START_FEN), Some(20));
        assert_eq!(count_legal_moves("bad"), None);
        assert_eq!(count_game_plies(&record(&["e2e4", "e7e5"]), None), 2);
        assert_eq!(count_game_plies(&record(&["e2e4", "e7e5"]), Some(1)), 1);
        assert_eq!(count_game_plies(&record(&["e2e4", "e2e4"]), None), 1);
        assert!(score_count_answer(20, 20));
        assert!(!score_count_answer(20, 19));
        assert!(!score_count_answer(20, -1));

        let steps = build_learn_game(&record(&["e2e4", "e7e5", "g1f3"]), 3);
        assert_eq!(
            steps.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(),
            vec!["1.", "1…", "2."]
        );
        assert_eq!(format_learn_game(&steps), "1. e4 1… e5 2. Nf3");
        assert!(is_expected_learn_move(&steps[0], "a2a4") == false);
        let promotion = build_learn_game(
            &record(&["a2a4", "h7h5", "a4a5", "h5h4", "a5a6", "h4h3"]),
            6,
        );
        assert!(is_expected_learn_move(&promotion[0], "a2a4"));
        assert!(is_expected_learn_move(&promotion[0], "a2a3") == false);
        assert!(!is_expected_learn_move(&promotion[0], "nonsense"));
    }

    #[test]
    fn half_mate_state_and_progress() {
        let entry = HalfMateEntry {
            fen: MATE_IN_1.to_owned(),
            moves: vec!["d1d8".to_owned()],
        };
        let mut state = create_half_mate(&entry).unwrap();
        assert!(is_half_mate_user_turn(&state));
        assert_eq!(expected_half_mate_move(&state).unwrap().uci, "d1d8");
        state = play_half_mate_move(&state, "d1d7");
        assert_eq!(state.status, HalfMateStatus::Wrong);
        assert_eq!(state.tries, 1);
        assert_eq!(state.board_fen, MATE_IN_1);
        state = play_half_mate_move(&state, "d1d8");
        assert_eq!(state.status, HalfMateStatus::Solved);

        let mate_in_3 = HalfMateEntry {
            fen:
                "2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38"
                    .to_owned(),
            moves: vec![
                "g4h3".into(),
                "f1e1".into(),
                "h3h1".into(),
                "e1d2".into(),
                "h1c1".into(),
            ],
        };
        let mut state = create_half_mate(&mate_in_3).unwrap();
        state = play_half_mate_move(&state, "g4h3");
        assert_eq!(state.ply, 2);
        assert!(is_half_mate_user_turn(&state));
        state = play_half_mate_move(&state, "h3h1");
        state = play_half_mate_move(&state, "h1c1");
        assert_eq!(state.status, HalfMateStatus::Solved);

        let hinted = half_mate_hint(&create_half_mate(&entry).unwrap());
        assert_eq!(hinted.hint.as_deref(), Some("Rd8#"));
        assert_eq!(hinted.tries, 1);

        let key = half_mate_key(&entry, 0);
        let mut progress = HalfMateProgress::new();
        progress = record_half_mate_attempt(&progress, &key, true, 2, 5000);
        assert_eq!(progress[&key].tries, 2);
        assert!(progress[&key].best_time_ms.is_none());
        progress = record_half_mate_attempt(&progress, &key, true, 0, 4000);
        assert_eq!(progress[&key].best_time_ms, Some(4000));
        progress = record_half_mate_attempt(&progress, &key, true, 0, 6000);
        assert_eq!(progress[&key].best_time_ms, Some(4000));
    }

    #[test]
    fn drill_stats_accumulate_and_keep_best() {
        let mut stats = GameDrillStats::new();
        stats = record_game_drill(&stats, GameDrillId::Captures, 2, 9000);
        assert_eq!(stats[&GameDrillId::Captures].attempts, 1);
        assert_eq!(stats[&GameDrillId::Captures].errors, 2);
        assert!(stats[&GameDrillId::Captures].best_time_ms.is_none());
        stats = record_game_drill(&stats, GameDrillId::Captures, 0, 7000);
        assert_eq!(stats[&GameDrillId::Captures].best_time_ms, Some(7000));
        stats = record_game_drill(&stats, GameDrillId::Captures, 0, 8000);
        assert_eq!(stats[&GameDrillId::Captures].best_time_ms, Some(7000));
    }

    #[test]
    fn learn_game_state_tracks_phase_and_errors() {
        let mut rng = || 0.0;
        let mut state = create_learn_game_state(
            &[record(&[
                "e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6", "b5a4", "g8f6",
            ])],
            &mut rng,
        )
        .unwrap();
        assert_eq!(state.phase, LearnGamePhase::Memorize);
        for _ in 0..MEMORIZE_SECONDS {
            state.tick();
        }
        assert_eq!(state.phase, LearnGamePhase::Play);
        assert!(!state.play("e2e3"));
        assert_eq!(state.errors, 1);
        assert!(state.play("e2e4"));
        assert_eq!(state.index, 1);
    }
    #[test]
    fn half_mate_session_switch_and_solve_progress() {
        let entries = vec![
            HalfMateEntry { fen: MATE_IN_1.to_owned(), moves: vec!["d1d8".to_owned()] },
            HalfMateEntry {
                fen: "2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38".to_owned(),
                moves: vec!["g4h3".into(), "f1e1".into(), "h3h1".into(), "e1d2".into(), "h1c1".into()],
            },
        ];
        let mut progress = HalfMateProgress::new();
        assert_eq!(first_unsolved_half_mate(&entries, &progress), Some(0));
        let mut session = HalfMateSession::new(0, &entries[0], 0).unwrap();
        let (next, next_progress) = session.play_move("d1d7", 100, &progress);
        assert_eq!(next.state.status, HalfMateStatus::Wrong);
        assert_eq!(first_unsolved_half_mate(&entries, &next_progress), Some(0));
        progress = next.persist_before_switch(&next_progress);
        assert_eq!(progress[&half_mate_key(&entries[0], 0)].tries, 1);
        let (solved, solved_progress) = next.play_move("d1d8", 400, &progress);
        assert_eq!(solved.state.status, HalfMateStatus::Solved);
        assert_eq!(solved_progress[&half_mate_key(&entries[0], 0)].solved, true);
        // Not clean (tries > 0), so no best time is recorded.
        assert!(solved_progress[&half_mate_key(&entries[0], 0)].best_time_ms.is_none());
        assert_eq!(first_unsolved_half_mate(&entries, &solved_progress), Some(1));
        session = solved.show_hint();
        assert_eq!(session.state.status, HalfMateStatus::Solved);
        let fresh = HalfMateSession::new(0, &entries[0], 1000).unwrap();
        let (clean, clean_progress) = fresh.play_move("d1d8", 2500, &HalfMateProgress::new());
        assert_eq!(clean.state.status, HalfMateStatus::Solved);
        assert_eq!(clean_progress[&half_mate_key(&entries[0], 0)].best_time_ms, Some(1500));

        let mut remember = create_learn_game_state(
            &[record(&[
                "e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6", "b5a4", "g8f6",
            ])],
            &mut || 0.0,
        )
        .unwrap();
        for _ in 0..MEMORIZE_SECONDS {
            remember.tick();
        }
        assert_eq!(remember.phase, LearnGamePhase::Play);
        assert_eq!(remember.countdown, 0);
    }

}
