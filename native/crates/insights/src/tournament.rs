//! Tournament scheduling and simulation ported from v0.3.3
//! `src/utils/tournament.ts`: round-robin, knockout, Swiss and custom runs,
//! standings/tie-breaks, byes and tournament opening/handicap FENs.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::dataset_analysis::{variant_from_label, variant_key};

pub const SWISS_BYE: &str = "__bye__";
const ROUND_ROBIN_BYE: &str = "__BYE__";

pub const DEFAULT_TIE_BREAKS: [TournamentTieBreak; 4] = [
    TournamentTieBreak::Buchholz,
    TournamentTieBreak::SonnebornBerger,
    TournamentTieBreak::DirectEncounter,
    TournamentTieBreak::Wins,
];
pub const DEFAULT_BYE_POINTS: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TournamentPoints {
    pub win: f64,
    pub draw: f64,
    pub loss: f64,
}

impl TournamentPoints {
    pub const STANDARD: Self = Self {
        win: 1.0,
        draw: 0.5,
        loss: 0.0,
    };
}

impl Default for TournamentPoints {
    fn default() -> Self {
        Self::STANDARD
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TournamentFormat {
    RoundRobin,
    Knockout,
    Custom,
    Swiss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TournamentDrawPath {
    NextGame,
    Armageddon,
    Draw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TournamentTieBreak {
    Buchholz,
    SonnebornBerger,
    DirectEncounter,
    Wins,
    Progressive,
    GamesBlack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TournamentRemove {
    None,
    WhitePawn,
    BlackPawn,
    WhiteKnight,
    BlackKnight,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TournamentGameRule {
    #[serde(default = "default_variant")]
    pub variant: String,
    #[serde(default = "default_remove")]
    pub remove: TournamentRemove,
    pub white_minutes: f64,
    pub black_minutes: f64,
    pub increment: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_fen: Option<String>,
}

fn default_variant() -> String {
    "standard".to_string()
}

fn default_remove() -> TournamentRemove {
    TournamentRemove::None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PairingResult {
    #[serde(rename = "1-0")]
    WhiteWin,
    #[serde(rename = "0-1")]
    BlackWin,
    #[serde(rename = "1/2-1/2")]
    Draw,
    #[serde(rename = "*")]
    Pending,
}

impl PairingResult {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WhiteWin => "1-0",
            Self::BlackWin => "0-1",
            Self::Draw => "1/2-1/2",
            Self::Pending => "*",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TournamentPairing {
    pub round: u32,
    pub board: u32,
    pub white: String,
    pub black: String,
    pub result: PairingResult,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum GameResult {
    WhiteWins {
        #[serde(default)]
        reason: String,
    },
    BlackWins {
        #[serde(default)]
        reason: String,
    },
    Draw {
        #[serde(default)]
        reason: String,
    },
}

impl GameResult {
    pub fn pairing_result(&self) -> PairingResult {
        match self {
            Self::WhiteWins { .. } => PairingResult::WhiteWin,
            Self::BlackWins { .. } => PairingResult::BlackWin,
            Self::Draw { .. } => PairingResult::Draw,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TournamentPlan {
    pub format: TournamentFormat,
    pub engines: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human_players: Option<Vec<String>>,
    pub double_round: bool,
    pub pairings: Vec<TournamentPairing>,
    pub game_rules: Vec<TournamentGameRule>,
    pub draw_path: TournamentDrawPath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<TournamentPoints>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tie_breaks: Option<Vec<TournamentTieBreak>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bye_points: Option<f64>,
}

impl TournamentPlan {
    pub fn active_points(&self) -> TournamentPoints {
        self.points.unwrap_or_default()
    }

    pub fn active_bye_points(&self) -> f64 {
        self.bye_points.unwrap_or_else(|| self.active_points().win)
    }

    pub fn active_tie_breaks(&self) -> Vec<TournamentTieBreak> {
        self.tie_breaks.clone().unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TournamentScheduledGame {
    pub pairing: TournamentPairing,
    pub rule: TournamentGameRule,
    pub initial_fen: String,
    pub is_tiebreak: bool,
    pub game_number: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TournamentRun {
    pub id: String,
    pub tab_id: String,
    pub active_game_id: String,
    pub dir_path: Option<String>,
    pub plan: TournamentPlan,
    pub rule_fens: Vec<String>,
    pub pairings: Vec<TournamentPairing>,
    pub round_entrants: Vec<String>,
    pub round_bye: Option<String>,
    pub round_winners: Vec<String>,
    pub pairing_index: u32,
    pub game_index: u32,
    pub is_tiebreak: bool,
    pub current_pairing_results: Vec<TournamentPairing>,
    pub completed_games: Vec<TournamentPairing>,
    pub completed: bool,
    pub winner: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TournamentStanding {
    pub engine: String,
    pub played: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    pub points: f64,
    pub score_pct: f64,
    pub buchholz: f64,
    pub sonneborn_berger: f64,
    pub direct_encounter: f64,
    pub progressive: f64,
    pub games_black: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StandingsOptions {
    pub tie_breaks: Option<Vec<TournamentTieBreak>>,
    pub bye_points: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwissRound {
    pub pairings: Vec<TournamentPairing>,
    pub bye: Option<String>,
    pub standings: Vec<TournamentStanding>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum TournamentError {
    #[error("A tournament needs at least two engines.")]
    TooFewEngines,
    #[error("A tournament needs at least one game rule.")]
    NoGameRules,
    #[error("The tournament has no playable pairings.")]
    NoPairings,
    #[error("Every tournament pairing must use two different selected engines.")]
    InvalidPairing,
    #[error("Cannot apply tournament handicap: {piece} is missing from its starting rank.")]
    MissingHandicapPiece { piece: char },
    #[error("Tournament pairing is missing while advancing the run.")]
    MissingPairing,
}

impl TournamentError {
    pub const fn translation_key(&self) -> &'static str {
        match self {
            Self::TooFewEngines => "Insights.Tournament.Error.TooFewEngines",
            Self::NoGameRules => "Insights.Tournament.Error.NoGameRules",
            Self::NoPairings => "Insights.Tournament.Error.NoPairings",
            Self::InvalidPairing => "Insights.Tournament.Error.InvalidPairing",
            Self::MissingHandicapPiece { .. } => {
                "Insights.Tournament.Error.MissingHandicapPiece"
            }
            Self::MissingPairing => "Insights.Tournament.Error.MissingPairing",
        }
    }
}

// ------------------------------------------------------------------- FENs

fn remove_starting_piece(fen: &str, remove: TournamentRemove) -> Result<String, TournamentError> {
    if remove == TournamentRemove::None {
        return Ok(fen.to_string());
    }
    let mut parts = fen.split(' ');
    let placement = parts.next().unwrap_or("");
    let other: Vec<&str> = parts.collect();
    let mut ranks: Vec<String> = placement.split('/').map(str::to_string).collect();
    let (rank, piece) = match remove {
        TournamentRemove::WhitePawn => (6usize, 'P'),
        TournamentRemove::BlackPawn => (1usize, 'p'),
        TournamentRemove::WhiteKnight => (7usize, 'N'),
        TournamentRemove::BlackKnight => (0usize, 'n'),
        TournamentRemove::None => unreachable!(),
    };
    let Some(rank_str) = ranks.get(rank) else {
        return Err(TournamentError::MissingHandicapPiece { piece });
    };
    let mut squares: Vec<Option<char>> = Vec::new();
    for token in rank_str.chars() {
        if let Some(digit) = token.to_digit(10) {
            for _ in 0..digit {
                squares.push(None);
            }
        } else {
            squares.push(Some(token));
        }
    }
    let Some(index) = squares.iter().position(|square| *square == Some(piece)) else {
        return Err(TournamentError::MissingHandicapPiece { piece });
    };
    squares[index] = None;
    let mut compressed = String::new();
    let mut empty = 0usize;
    for square in squares {
        if let Some(piece) = square {
            if empty > 0 {
                compressed.push_str(&empty.to_string());
                empty = 0;
            }
            compressed.push(piece);
        } else {
            empty += 1;
        }
    }
    if empty > 0 {
        compressed.push_str(&empty.to_string());
    }
    ranks[rank] = compressed;
    let mut result = ranks.join("/");
    for field in other {
        result.push(' ');
        result.push_str(field);
    }
    Ok(result)
}

pub fn create_tournament_initial_fen(rule: &TournamentGameRule) -> Result<String, TournamentError> {
    let key = variant_key(Some(&rule.variant));
    let variant = variant_from_label(Some(&rule.variant));
    let start_fen = variant.start_fen();
    if key == "standard" {
        if let Some(opening) = &rule.opening_fen {
            let fen = opening.trim();
            let fields: Vec<&str> = fen.split_whitespace().collect();
            if fields.len() >= 6 {
                return Ok(fen.to_string());
            }
            return Ok(format!("{} 0 1", fields.iter().take(4).copied().collect::<Vec<_>>().join(" ")));
        }
    }
    if key != "standard" && key != "chess960" {
        return Ok(start_fen);
    }
    remove_starting_piece(&start_fen, rule.remove)
}

// -------------------------------------------------------------- operators

fn js_round1(value: f64) -> f64 {
    ((value * 10.0 + 0.5).floor()) / 10.0
}

fn score_pct(points: f64, played: u32) -> f64 {
    if played == 0 {
        0.0
    } else {
        ((points / played as f64 * 1000.0).round()) / 10.0
    }
}

fn match_score(results: &[TournamentPairing], armageddon_draw: bool) -> (f64, f64) {
    let mut white = 0.0;
    let mut black = 0.0;
    let last = results.len().saturating_sub(1);
    for (index, pairing) in results.iter().enumerate() {
        let is_armageddon = armageddon_draw && index == last && results.len() > 0;
        match pairing.result {
            PairingResult::WhiteWin => white += 1.0,
            PairingResult::BlackWin => black += 1.0,
            PairingResult::Draw if is_armageddon => black += 1.0,
            PairingResult::Draw => {
                white += 0.5;
                black += 0.5;
            }
            PairingResult::Pending => {}
        }
    }
    (white, black)
}

fn swiss_bye_pairing(round: u32, player: &str, board: u32) -> TournamentPairing {
    TournamentPairing {
        round,
        board,
        white: player.to_string(),
        black: SWISS_BYE.to_string(),
        result: PairingResult::WhiteWin,
    }
}

pub fn default_swiss_rounds(players: usize) -> u32 {
    let count = players.max(1) as f64;
    (count.log2().ceil() as u32).max(1)
}

pub fn swiss_round_count(plan: &TournamentPlan) -> u32 {
    plan.rounds
        .unwrap_or_else(|| default_swiss_rounds(plan.engines.len()))
        .max(1)
}

pub fn generate_knockout_round(entrants: &[String], round: u32) -> Vec<TournamentPairing> {
    if entrants.len() < 2 {
        return Vec::new();
    }
    let mut seeds: Vec<String> = entrants.to_vec();
    let mut pairings = Vec::new();
    let mut board = 1u32;
    if seeds.len() % 2 == 1 {
        seeds.remove(0);
    }
    while seeds.len() >= 2 {
        let white = seeds.remove(0);
        let black = seeds.pop().expect("length >= 2");
        pairings.push(TournamentPairing {
            round,
            board,
            white,
            black,
            result: PairingResult::Pending,
        });
        board += 1;
    }
    pairings
}

/// Generates a balanced round-robin schedule using the circle method.
pub fn generate_round_robin_schedule(
    engines: &[String],
    double_round: bool,
) -> Vec<TournamentPairing> {
    let mut seen = HashSet::new();
    let mut list = Vec::new();
    for engine in engines {
        let trimmed = engine.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_string()) {
            list.push(trimmed.to_string());
        }
    }
    if list.len() < 2 {
        return Vec::new();
    }
    if list.len() % 2 == 1 {
        list.push(ROUND_ROBIN_BYE.to_string());
    }
    let n = list.len();
    let rounds = (n - 1) as u32;
    let mut pairings = Vec::new();
    let mut rot = list.clone();
    for round in 0..rounds {
        let mut board = 1u32;
        for i in 0..n / 2 {
            let a = &rot[i];
            let b = &rot[n - 1 - i];
            if a == ROUND_ROBIN_BYE || b == ROUND_ROBIN_BYE {
                continue;
            }
            let flip = round % 2 == 1 && i == 0;
            pairings.push(TournamentPairing {
                round: round + 1,
                board,
                white: if flip { b.clone() } else { a.clone() },
                black: if flip { a.clone() } else { b.clone() },
                result: PairingResult::Pending,
            });
            board += 1;
        }
        let last = rot.pop().expect("non-empty rotation");
        rot.insert(1, last);
    }
    if double_round {
        let first_leg = pairings.len();
        for i in 0..first_leg {
            let pairing = pairings[i].clone();
            pairings.push(TournamentPairing {
                round: pairing.round + rounds,
                board: pairing.board,
                white: pairing.black,
                black: pairing.white,
                result: PairingResult::Pending,
            });
        }
    }
    pairings
}

// -------------------------------------------------------------- standings

fn standing_tie_value(standing: &TournamentStanding, tie_break: TournamentTieBreak) -> f64 {
    match tie_break {
        TournamentTieBreak::Buchholz => standing.buchholz,
        TournamentTieBreak::SonnebornBerger => standing.sonneborn_berger,
        TournamentTieBreak::DirectEncounter => standing.direct_encounter,
        TournamentTieBreak::Wins => standing.wins as f64,
        TournamentTieBreak::Progressive => standing.progressive,
        TournamentTieBreak::GamesBlack => standing.games_black as f64,
    }
}

pub fn compute_standings(
    engines: &[String],
    pairings: &[TournamentPairing],
    points: TournamentPoints,
    options: &StandingsOptions,
) -> Vec<TournamentStanding> {
    let tie_breaks: &[TournamentTieBreak] = options.tie_breaks.as_deref().unwrap_or(&[]);
    let bye_points = options.bye_points.unwrap_or(points.win);
    let mut map: HashMap<String, TournamentStanding> = HashMap::new();
    let mut engine_order: Vec<String> = Vec::new();
    for engine in engines {
        if !map.contains_key(engine) {
            engine_order.push(engine.clone());
        }
        map.insert(
            engine.clone(),
            TournamentStanding {
                engine: engine.clone(),
                played: 0,
                wins: 0,
                draws: 0,
                losses: 0,
                points: 0.0,
                score_pct: 0.0,
                buchholz: 0.0,
                sonneborn_berger: 0.0,
                direct_encounter: 0.0,
                progressive: 0.0,
                games_black: 0,
            },
        );
    }
    let mut by_round: HashMap<String, Vec<(u32, f64)>> = HashMap::new();

    for pairing in pairings {
        if pairing.result == PairingResult::Pending {
            continue;
        }
        let has_white = map.contains_key(&pairing.white);
        if !has_white {
            continue;
        }
        if pairing.black == SWISS_BYE {
            if let Some(w) = map.get_mut(&pairing.white) {
                w.played += 1;
                w.wins += 1;
                w.points += bye_points;
            }
            by_round
                .entry(pairing.white.clone())
                .or_default()
                .push((pairing.round, bye_points));
            continue;
        }
        if !map.contains_key(&pairing.black) {
            continue;
        }
        if let Some(w) = map.get_mut(&pairing.white) {
            w.played += 1;
            match pairing.result {
                PairingResult::WhiteWin => {
                    w.wins += 1;
                    w.points += points.win;
                }
                PairingResult::BlackWin => {
                    w.losses += 1;
                    w.points += points.loss;
                }
                PairingResult::Draw => {
                    w.draws += 1;
                    w.points += points.draw;
                }
                PairingResult::Pending => {}
            }
        }
        if let Some(b) = map.get_mut(&pairing.black) {
            b.played += 1;
            match pairing.result {
                PairingResult::WhiteWin => {
                    b.losses += 1;
                    b.points += points.loss;
                }
                PairingResult::BlackWin => {
                    b.wins += 1;
                    b.points += points.win;
                }
                PairingResult::Draw => {
                    b.draws += 1;
                    b.points += points.draw;
                }
                PairingResult::Pending => {}
            }
            b.games_black += 1;
        }
        match pairing.result {
            PairingResult::WhiteWin => {
                by_round.entry(pairing.white.clone()).or_default().push((pairing.round, points.win));
                by_round.entry(pairing.black.clone()).or_default().push((pairing.round, points.loss));
            }
            PairingResult::BlackWin => {
                by_round.entry(pairing.white.clone()).or_default().push((pairing.round, points.loss));
                by_round.entry(pairing.black.clone()).or_default().push((pairing.round, points.win));
            }
            PairingResult::Draw => {
                by_round.entry(pairing.white.clone()).or_default().push((pairing.round, points.draw));
                by_round.entry(pairing.black.clone()).or_default().push((pairing.round, points.draw));
            }
            PairingResult::Pending => {}
        }
    }

    fn points_of(map: &HashMap<String, TournamentStanding>, name: &str) -> f64 {
        map.get(name).map(|standing| standing.points).unwrap_or(0.0)
    }
    for pairing in pairings {
        if pairing.result == PairingResult::Pending || pairing.black == SWISS_BYE {
            continue;
        }
        if !map.contains_key(&pairing.white) || !map.contains_key(&pairing.black) {
            continue;
        }
        let white_points = points_of(&map, &pairing.white);
        let black_points = points_of(&map, &pairing.black);
        if let Some(w) = map.get_mut(&pairing.white) {
            w.buchholz += black_points;
            match pairing.result {
                PairingResult::WhiteWin => {
                    w.sonneborn_berger += black_points;
                    w.direct_encounter += 1.0;
                }
                PairingResult::BlackWin => {}
                PairingResult::Draw => {
                    w.sonneborn_berger += black_points / 2.0;
                    w.direct_encounter += 0.5;
                }
                PairingResult::Pending => {}
            }
        }
        if let Some(b) = map.get_mut(&pairing.black) {
            b.buchholz += white_points;
            match pairing.result {
                PairingResult::WhiteWin => {}
                PairingResult::BlackWin => {
                    b.sonneborn_berger += white_points;
                    b.direct_encounter += 1.0;
                }
                PairingResult::Draw => {
                    b.sonneborn_berger += white_points / 2.0;
                    b.direct_encounter += 0.5;
                }
                PairingResult::Pending => {}
            }
        }
    }
    for (name, mut rounds) in by_round {
        if let Some(standing) = map.get_mut(&name) {
            rounds.sort_by_key(|(round, _)| *round);
            let mut total = 0.0;
            for (_, value) in rounds {
                total += value;
                standing.progressive += total;
            }
        }
    }

    let mut out: Vec<TournamentStanding> = map
        .into_values()
        .map(|mut standing| {
            standing.score_pct = score_pct(standing.points, standing.played);
            standing
        })
        .collect();
    out.sort_by(|a, b| {
        if b.points != a.points {
            return b
                .points
                .partial_cmp(&a.points)
                .unwrap_or(Ordering::Equal);
        }
        for tie_break in tie_breaks {
            let diff = standing_tie_value(b, *tie_break) - standing_tie_value(a, *tie_break);
            if diff != 0.0 {
                return if diff > 0.0 { Ordering::Greater } else { Ordering::Less };
            }
        }
        a.engine
            .to_lowercase()
            .cmp(&b.engine.to_lowercase())
            .then_with(|| a.engine.cmp(&b.engine))
    });
    let _ = engine_order;
    let _ = js_round1;
    out
}

// ----------------------------------------------------------------- swiss

#[derive(Clone, Copy, Debug, Default)]
struct SwissColorRecord {
    white: i32,
    black: i32,
    last: Option<char>,
}

fn prefer_swiss_white(
    colors: &HashMap<String, SwissColorRecord>,
    seed: &HashMap<String, usize>,
    a: &str,
    b: &str,
) -> bool {
    let ca = colors.get(a).copied().unwrap_or_default();
    let cb = colors.get(b).copied().unwrap_or_default();
    let diff_a = ca.white - ca.black;
    let diff_b = cb.white - cb.black;
    if diff_a != diff_b {
        return diff_a < diff_b;
    }
    if ca.last != cb.last {
        if ca.last == Some('b') {
            return true;
        }
        if cb.last == Some('b') {
            return false;
        }
    }
    let seed_a = seed.get(a).copied().unwrap_or(0);
    let seed_b = seed.get(b).copied().unwrap_or(0);
    seed_a <= seed_b
}

fn find_swiss_pairs(
    remaining: &[String],
    has_played: &dyn Fn(&str, &str) -> bool,
    budget: &mut i32,
) -> Option<Vec<(String, String)>> {
    if remaining.is_empty() {
        return Some(Vec::new());
    }
    let left = *budget;
    *budget -= 1;
    if left <= 0 {
        return None;
    }
    let first = &remaining[0];
    let rest = &remaining[1..];
    for i in 0..rest.len() {
        if has_played(first, &rest[i]) {
            continue;
        }
        let mut remaining_next: Vec<String> = Vec::with_capacity(rest.len() - 1);
        for (index, player) in rest.iter().enumerate() {
            if index != i {
                remaining_next.push(player.clone());
            }
        }
        if let Some(mut tail) = find_swiss_pairs(&remaining_next, has_played, budget) {
            let mut pairs = vec![(first.clone(), rest[i].clone())];
            pairs.append(&mut tail);
            return Some(pairs);
        }
    }
    None
}

fn greedy_swiss_pairs(
    remaining: &[String],
    has_played: &dyn Fn(&str, &str) -> bool,
) -> Vec<(String, String)> {
    let mut pool: Vec<String> = remaining.to_vec();
    let mut pairs = Vec::new();
    while pool.len() >= 2 {
        let first = pool.remove(0);
        let index = pool
            .iter()
            .position(|opponent| !has_played(&first, opponent))
            .unwrap_or(0);
        let opponent = pool.remove(index);
        pairs.push((first, opponent));
    }
    pairs
}

pub fn generate_swiss_round(
    engines: &[String],
    completed_games: &[TournamentPairing],
    round: u32,
    points: TournamentPoints,
    options: &StandingsOptions,
) -> SwissRound {
    let mut players: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for engine in engines {
        if engine.is_empty() {
            continue;
        }
        if seen.insert(engine.clone()) {
            players.push(engine.clone());
        }
    }
    let standings = compute_standings(&players, completed_games, points, options);
    let order: Vec<String> = standings.iter().map(|standing| standing.engine.clone()).collect();
    let seed: HashMap<String, usize> = players
        .iter()
        .enumerate()
        .map(|(index, engine)| (engine.clone(), index))
        .collect();
    let mut played: HashMap<String, HashSet<String>> = players
        .iter()
        .map(|engine| (engine.clone(), HashSet::new()))
        .collect();
    let mut colors: HashMap<String, SwissColorRecord> = players
        .iter()
        .map(|engine| (engine.clone(), SwissColorRecord::default()))
        .collect();
    let mut byes: HashMap<String, u32> = players.iter().map(|engine| (engine.clone(), 0)).collect();

    for game in completed_games {
        if game.result == PairingResult::Pending {
            continue;
        }
        if game.black == SWISS_BYE {
            *byes.entry(game.white.clone()).or_insert(0) += 1;
            continue;
        }
        if !colors.contains_key(&game.white) || !colors.contains_key(&game.black) {
            continue;
        }
        if let Some(white) = colors.get_mut(&game.white) {
            white.white += 1;
            white.last = Some('w');
        }
        if let Some(black) = colors.get_mut(&game.black) {
            black.black += 1;
            black.last = Some('b');
        }
        if let Some(set) = played.get_mut(&game.white) {
            set.insert(game.black.clone());
        }
        if let Some(set) = played.get_mut(&game.black) {
            set.insert(game.white.clone());
        }
    }

    let mut pool = order;
    let mut bye: Option<String> = None;
    if pool.len() % 2 == 1 {
        let lowest_first: Vec<String> = pool.iter().rev().cloned().collect();
        let fewest = lowest_first
            .iter()
            .map(|engine| byes.get(engine).copied().unwrap_or(0))
            .min()
            .unwrap_or(0);
        let chosen = lowest_first
            .iter()
            .find(|engine| byes.get(*engine).copied().unwrap_or(0) == fewest)
            .cloned()
            .or_else(|| lowest_first.first().cloned());
        if let Some(chosen) = chosen {
            if let Some(index) = pool.iter().position(|engine| engine == &chosen) {
                pool.remove(index);
            }
            bye = Some(chosen);
        }
    }

    let has_played = |a: &str, b: &str| played.get(a).is_some_and(|set| set.contains(b));
    let mut budget = 5000i32;
    let pairs = find_swiss_pairs(&pool, &has_played, &mut budget)
        .unwrap_or_else(|| greedy_swiss_pairs(&pool, &has_played));
    let pairings = pairs
        .into_iter()
        .enumerate()
        .map(|(index, (a, b))| {
            let a_is_white = prefer_swiss_white(&colors, &seed, &a, &b);
            let (white, black) = if a_is_white { (a, b) } else { (b, a) };
            TournamentPairing {
                round,
                board: index as u32 + 1,
                white,
                black,
                result: PairingResult::Pending,
            }
        })
        .collect();
    SwissRound {
        pairings,
        bye,
        standings,
    }
}

// ------------------------------------------------------------------- runs

pub fn create_tournament_run(
    plan: TournamentPlan,
    tab_id: &str,
    active_game_id: &str,
    id: &str,
    dir_path: Option<String>,
) -> Result<TournamentRun, TournamentError> {
    if plan.engines.len() < 2 {
        return Err(TournamentError::TooFewEngines);
    }
    if plan.game_rules.is_empty() {
        return Err(TournamentError::NoGameRules);
    }
    let points = plan.active_points();
    let options = StandingsOptions {
        tie_breaks: plan.tie_breaks.clone(),
        bye_points: plan.bye_points,
    };
    let swiss_round = if plan.format == TournamentFormat::Swiss {
        Some(generate_swiss_round(&plan.engines, &[], 1, points, &options))
    } else {
        None
    };
    let pairings = if plan.format == TournamentFormat::Knockout {
        generate_knockout_round(&plan.engines, 1)
    } else {
        swiss_round
            .as_ref()
            .map(|round| round.pairings.clone())
            .unwrap_or_else(|| plan.pairings.clone())
    };
    if pairings.is_empty() {
        return Err(TournamentError::NoPairings);
    }
    let entrants: HashSet<String> = plan.engines.iter().cloned().collect();
    if pairings.iter().any(|pairing| {
        pairing.white == pairing.black
            || !entrants.contains(&pairing.white)
            || !entrants.contains(&pairing.black)
    }) {
        return Err(TournamentError::InvalidPairing);
    }
    let knockout_bye = if swiss_round.is_none()
        && plan.format == TournamentFormat::Knockout
        && plan.engines.len() % 2 == 1
    {
        plan.engines.first().cloned()
    } else {
        None
    };
    let rule_fens: Vec<String> = plan
        .game_rules
        .iter()
        .map(create_tournament_initial_fen)
        .collect::<Result<_, _>>()?;
    let round_bye = swiss_round
        .as_ref()
        .and_then(|round| round.bye.clone())
        .or_else(|| knockout_bye.clone());
    let completed_games = if let Some(bye) = swiss_round.as_ref().and_then(|round| round.bye.clone()) {
        vec![swiss_bye_pairing(1, &bye, pairings.len() as u32 + 1)]
    } else if let Some(bye) = knockout_bye {
        vec![swiss_bye_pairing(1, &bye, pairings.len() as u32 + 1)]
    } else {
        Vec::new()
    };
    let round_entrants = plan.engines.clone();
    Ok(TournamentRun {
        id: id.to_string(),
        tab_id: tab_id.to_string(),
        active_game_id: active_game_id.to_string(),
        dir_path,
        plan,
        rule_fens,
        pairings,
        round_entrants,
        round_bye,
        round_winners: Vec::new(),
        pairing_index: 0,
        game_index: 0,
        is_tiebreak: false,
        current_pairing_results: Vec::new(),
        completed_games,
        completed: false,
        winner: None,
    })
}

pub fn get_current_tournament_game(run: &TournamentRun) -> Option<TournamentScheduledGame> {
    if run.completed {
        return None;
    }
    let pairing = run.pairings.get(run.pairing_index as usize)?.clone();
    let rules_len = run.plan.game_rules.len();
    if rules_len == 0 {
        return None;
    }
    let rule_index = if run.is_tiebreak {
        if run.plan.draw_path == TournamentDrawPath::Armageddon {
            rules_len - 1
        } else {
            ((run.game_index as usize) + 1) % rules_len
        }
    } else {
        run.game_index as usize
    };
    let rule = run.plan.game_rules.get(rule_index)?.clone();
    let initial_fen = run.rule_fens.get(rule_index)?.clone();
    Some(TournamentScheduledGame {
        pairing,
        rule,
        initial_fen,
        is_tiebreak: run.is_tiebreak,
        game_number: if run.is_tiebreak {
            rules_len as u32 + 1
        } else {
            run.game_index + 1
        },
    })
}

fn complete_swiss_pairing(
    run: &TournamentRun,
    completed_games: Vec<TournamentPairing>,
) -> TournamentRun {
    let next_pairing_index = run.pairing_index + 1;
    let base = TournamentRun {
        completed_games: completed_games.clone(),
        game_index: 0,
        is_tiebreak: false,
        current_pairing_results: Vec::new(),
        ..run.clone()
    };
    if next_pairing_index < run.pairings.len() as u32 {
        return TournamentRun {
            pairing_index: next_pairing_index,
            ..base
        };
    }
    let current_round = run
        .pairings
        .last()
        .map(|pairing| pairing.round)
        .unwrap_or(1);
    let total_rounds = swiss_round_count(&run.plan);
    let points = run.plan.active_points();
    let options = StandingsOptions {
        tie_breaks: run.plan.tie_breaks.clone(),
        bye_points: run.plan.bye_points,
    };
    if current_round >= total_rounds {
        let standings = compute_standings(&run.plan.engines, &completed_games, points, &options);
        return TournamentRun {
            pairing_index: next_pairing_index,
            completed: true,
            winner: standings.first().map(|standing| standing.engine.clone()),
            ..base
        };
    }
    let round = current_round + 1;
    let next = generate_swiss_round(&run.plan.engines, &completed_games, round, points, &options);
    if next.pairings.is_empty() {
        let standings = compute_standings(&run.plan.engines, &completed_games, points, &options);
        return TournamentRun {
            pairing_index: next_pairing_index,
            completed: true,
            winner: standings.first().map(|standing| standing.engine.clone()),
            ..base
        };
    }
    TournamentRun {
        pairings: next.pairings,
        round_entrants: run.plan.engines.clone(),
        round_bye: next.bye,
        round_winners: Vec::new(),
        pairing_index: 0,
        ..base
    }
}

fn complete_pairing(run: &TournamentRun, completed_games: Vec<TournamentPairing>) -> TournamentRun {
    if run.plan.format == TournamentFormat::Swiss {
        return complete_swiss_pairing(run, completed_games);
    }
    if run.plan.format != TournamentFormat::Knockout {
        let next_pairing_index = run.pairing_index + 1;
        let completed = next_pairing_index >= run.pairings.len() as u32;
        let standings = if completed {
            compute_standings(
                &run.plan.engines,
                &completed_games,
                run.plan.active_points(),
                &StandingsOptions {
                    tie_breaks: run.plan.tie_breaks.clone(),
                    bye_points: run.plan.bye_points,
                },
            )
        } else {
            Vec::new()
        };
        return TournamentRun {
            completed_games,
            pairing_index: next_pairing_index,
            game_index: 0,
            is_tiebreak: false,
            current_pairing_results: Vec::new(),
            completed,
            winner: if completed {
                standings.first().map(|standing| standing.engine.clone())
            } else {
                run.winner.clone()
            },
            ..run.clone()
        };
    }

    let Some(pairing) = run.pairings.get(run.pairing_index as usize).cloned() else {
        return run.clone();
    };
    let armageddon_draw =
        run.is_tiebreak && run.plan.draw_path == TournamentDrawPath::Armageddon;
    let (white_score, black_score) = match_score(&run.current_pairing_results, armageddon_draw);
    let seed_order: HashMap<String, usize> = run
        .plan
        .engines
        .iter()
        .enumerate()
        .map(|(index, engine)| (engine.clone(), index))
        .collect();
    let winner = if white_score == black_score {
        let white_seed = seed_order.get(&pairing.white).copied().unwrap_or(usize::MAX);
        let black_seed = seed_order.get(&pairing.black).copied().unwrap_or(usize::MAX);
        if white_seed <= black_seed {
            pairing.white.clone()
        } else {
            pairing.black.clone()
        }
    } else if white_score > black_score {
        pairing.white.clone()
    } else {
        pairing.black.clone()
    };
    let mut round_winners = run.round_winners.clone();
    round_winners.push(winner);
    let next_pairing_index = run.pairing_index + 1;
    if next_pairing_index < run.pairings.len() as u32 {
        return TournamentRun {
            completed_games,
            round_winners,
            pairing_index: next_pairing_index,
            game_index: 0,
            is_tiebreak: false,
            current_pairing_results: Vec::new(),
            ..run.clone()
        };
    }
    let mut next_round_entrants: Vec<String> = Vec::new();
    if let Some(bye) = &run.round_bye {
        next_round_entrants.push(bye.clone());
    }
    next_round_entrants.extend(round_winners.iter().cloned());
    if next_round_entrants.len() <= 1 {
        return TournamentRun {
            completed_games,
            round_winners,
            completed: true,
            winner: next_round_entrants.first().cloned(),
            ..run.clone()
        };
    }
    let round = run
        .pairings
        .last()
        .map(|pairing| pairing.round)
        .unwrap_or(0)
        + 1;
    let pairings = generate_knockout_round(&next_round_entrants, round);
    if pairings.is_empty() {
        return TournamentRun {
            completed_games,
            round_winners,
            completed: true,
            winner: next_round_entrants.first().cloned(),
            ..run.clone()
        };
    }
    let next_bye = if next_round_entrants.len() % 2 == 1 {
        next_round_entrants.first().cloned()
    } else {
        None
    };
    let mut next_completed = completed_games;
    if let Some(bye) = &next_bye {
        next_completed.push(swiss_bye_pairing(
            round,
            bye,
            next_completed.len() as u32 + 1,
        ));
    }
    TournamentRun {
        completed_games: next_completed,
        pairings,
        round_entrants: next_round_entrants,
        round_bye: next_bye,
        round_winners: Vec::new(),
        pairing_index: 0,
        game_index: 0,
        is_tiebreak: false,
        current_pairing_results: Vec::new(),
        ..run.clone()
    }
}

pub fn advance_tournament_run(
    run: &TournamentRun,
    result: &GameResult,
) -> Result<TournamentRun, TournamentError> {
    if run.completed {
        return Ok(run.clone());
    }
    let Some(current) = run.pairings.get(run.pairing_index as usize).cloned() else {
        return Err(TournamentError::MissingPairing);
    };
    let pairing_result = result.pairing_result();
    let mut completed_games = run.completed_games.clone();
    completed_games.push(TournamentPairing {
        board: completed_games.len() as u32 + 1,
        result: pairing_result,
        ..current.clone()
    });
    let mut current_pairing_results = run.current_pairing_results.clone();
    current_pairing_results.push(TournamentPairing {
        result: pairing_result,
        ..current
    });
    if !run.is_tiebreak && run.game_index + 1 < run.plan.game_rules.len() as u32 {
        return Ok(TournamentRun {
            completed_games,
            current_pairing_results,
            game_index: run.game_index + 1,
            ..run.clone()
        });
    }
    if !run.is_tiebreak
        && run.plan.format == TournamentFormat::Knockout
        && run.plan.draw_path != TournamentDrawPath::Draw
    {
        let (white_score, black_score) = match_score(&current_pairing_results, false);
        if white_score == black_score {
            return Ok(TournamentRun {
                completed_games,
                current_pairing_results,
                is_tiebreak: true,
                ..run.clone()
            });
        }
    }
    let mut next = run.clone();
    next.current_pairing_results = current_pairing_results;
    Ok(complete_pairing(&next, completed_games))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairing(round: u32, board: u32, white: &str, black: &str, result: PairingResult) -> TournamentPairing {
        TournamentPairing {
            round,
            board,
            white: white.into(),
            black: black.into(),
            result,
        }
    }

    fn swiss_plan(engines: &[&str], rounds: u32) -> TournamentPlan {
        TournamentPlan {
            format: TournamentFormat::Swiss,
            engines: engines.iter().map(|e| e.to_string()).collect(),
            human_players: None,
            double_round: false,
            pairings: Vec::new(),
            game_rules: vec![TournamentGameRule {
                variant: "standard".into(),
                remove: TournamentRemove::None,
                white_minutes: 3.0,
                black_minutes: 3.0,
                increment: 0.0,
                opening_fen: None,
            }],
            draw_path: TournamentDrawPath::Draw,
            rounds: Some(rounds),
            points: None,
            tie_breaks: None,
            bye_points: None,
        }
    }

    #[test]
    fn round_robin_schedule_and_double_round() {
        let engines = vec!["A".into(), "B".into(), "C".into()];
        let single = generate_round_robin_schedule(&engines, false);
        assert_eq!(single.len(), 3);
        let double = generate_round_robin_schedule(&engines, true);
        assert_eq!(double.len(), 6);
        assert!(double.iter().any(|p| p.round == 4));
    }

    #[test]
    fn swiss_pairing_bye_repeats_colors_and_standings() {
        let players: Vec<String> = ["A", "B", "C", "D", "E"].iter().map(|s| s.to_string()).collect();
        let first = generate_swiss_round(&players, &[], 1, TournamentPoints::default(), &StandingsOptions::default());
        assert_eq!(first.bye.as_deref(), Some("E"));
        assert_eq!(first.pairings.len(), 2);
        let second = generate_swiss_round(
            &players,
            &[pairing(1, 3, "E", SWISS_BYE, PairingResult::WhiteWin)],
            2,
            TournamentPoints::default(),
            &StandingsOptions::default(),
        );
        assert_eq!(second.bye.as_deref(), Some("D"));

        let six: Vec<String> = ["A", "B", "C", "D", "E", "F"].iter().map(|s| s.to_string()).collect();
        let history = vec![
            pairing(1, 1, "A", "B", PairingResult::WhiteWin),
            pairing(1, 2, "C", "D", PairingResult::WhiteWin),
            pairing(1, 3, "E", "F", PairingResult::WhiteWin),
        ];
        let next = generate_swiss_round(&six, &history, 2, TournamentPoints::default(), &StandingsOptions::default());
        assert_eq!(next.pairings.len(), 3);
        let played: HashSet<String> = history
            .iter()
            .map(|g| [g.white.clone(), g.black.clone()].join(":"))
            .collect();
        for game in &next.pairings {
            let key = [game.white.clone(), game.black.clone()].join(":");
            assert!(!played.contains(&key));
        }
        let color_next = generate_swiss_round(
            &["A".into(), "B".into()],
            &[pairing(1, 1, "A", "B", PairingResult::WhiteWin)],
            2,
            TournamentPoints::default(),
            &StandingsOptions::default(),
        );
        assert_eq!(color_next.pairings[0].white, "B");

        let games = vec![
            pairing(1, 1, "A", "B", PairingResult::WhiteWin),
            pairing(1, 2, "C", "D", PairingResult::Draw),
            pairing(1, 3, "E", SWISS_BYE, PairingResult::WhiteWin),
        ];
        let engines = vec!["A".into(), "B".into(), "C".into(), "D".into(), "E".into()];
        let standings = compute_standings(&engines, &games, TournamentPoints::default(), &StandingsOptions::default());
        assert_eq!(
            standings.iter().map(|s| s.engine.as_str()).collect::<Vec<_>>(),
            vec!["A", "E", "C", "D", "B"]
        );
        let custom = compute_standings(
            &engines,
            &games,
            TournamentPoints { win: 3.0, draw: 1.0, loss: 0.0 },
            &StandingsOptions::default(),
        );
        assert_eq!(custom[0].points, 3.0);
        assert_eq!(custom[2].points, 1.0);
    }

    #[test]
    fn swiss_tournament_run_is_deterministic_and_completes() {
        let plan = swiss_plan(&["A", "B", "C", "D", "E", "F"], 3);
        let mut run = create_tournament_run(plan, "tab", "game-1", "run", None).unwrap();
        let mut played = HashSet::new();
        let results = [
            GameResult::WhiteWins { reason: "checkmate".into() },
            GameResult::BlackWins { reason: "checkmate".into() },
            GameResult::Draw { reason: "agreement".into() },
        ];
        for _round in 1..=3 {
            assert_eq!(run.pairings.len(), 3);
            let round_pairings = run.pairings.clone();
            for (index, game) in round_pairings.iter().enumerate() {
                let key = {
                    let mut names = vec![game.white.clone(), game.black.clone()];
                    names.sort();
                    names.join(":")
                };
                assert!(!played.contains(&key));
                played.insert(key);
                run = advance_tournament_run(&run, &results[index % 3]).unwrap();
            }
        }
        assert!(run.completed);
        assert_eq!(run.completed_games.len(), 9);
        let standings = compute_standings(
            &run.plan.engines,
            &run.completed_games,
            TournamentPoints::default(),
            &StandingsOptions::default(),
        );
        assert_eq!(run.winner.as_deref(), standings.first().map(|s| s.engine.as_str()));
        assert!(standings.iter().all(|s| s.played == 3));
    }

    #[test]
    fn swiss_first_round_bye_is_recorded() {
        let plan = swiss_plan(&["A", "B", "C"], 1);
        let run = create_tournament_run(plan, "tab", "game-1", "run", None).unwrap();
        assert_eq!(run.round_bye.as_deref(), Some("C"));
        assert_eq!(run.completed_games.len(), 1);
        assert_eq!(run.completed_games[0].black, SWISS_BYE);
        assert_eq!(run.completed_games[0].white, "C");
    }

    #[test]
    fn tournament_opening_and_handicap_fens() {
        let rule = TournamentGameRule {
            variant: "standard".into(),
            remove: TournamentRemove::None,
            white_minutes: 3.0,
            black_minutes: 3.0,
            increment: 2.0,
            opening_fen: Some("r1bq1rk1/2p1bppp/p7/1p1nn3/8/1BP5/PP1P1PPP/RNBQR1K1 w - -".into()),
        };
        assert_eq!(
            create_tournament_initial_fen(&rule).unwrap(),
            "r1bq1rk1/2p1bppp/p7/1p1nn3/8/1BP5/PP1P1PPP/RNBQR1K1 w - - 0 1"
        );
        let complete = "r2q1rk1/2p1bppp/p1np1n2/1p6/3pP1b1/1BP1BN2/PP3PPP/RN1QR1K1 w - - 0 14";
        let rule2 = TournamentGameRule { opening_fen: Some(complete.into()), ..rule.clone() };
        assert_eq!(create_tournament_initial_fen(&rule2).unwrap(), complete);
        let atomic = TournamentGameRule { variant: "atomic".into(), ..rule.clone() };
        assert!(!create_tournament_initial_fen(&atomic).unwrap().contains("r1bq1rk1"));
        let handicap = TournamentGameRule {
            variant: "standard".into(),
            remove: TournamentRemove::WhitePawn,
            white_minutes: 3.0,
            black_minutes: 3.0,
            increment: 0.0,
            opening_fen: None,
        };
        let missing = create_tournament_initial_fen(&handicap);
        assert!(missing.is_ok());
        assert!(!missing.unwrap().contains("PPPPPPPP"));
    }

    #[test]
    fn knockout_round_tiebreak_and_advance() {
        // Missing tournament handicap piece variant: remove a piece from a rank without it.
        let err = remove_starting_piece("4k3/8/8/8/8/8/8/4K3 w - - 0 1", TournamentRemove::WhitePawn);
        assert!(matches!(err, Err(TournamentError::MissingHandicapPiece { piece: 'P' })));

        let plan = TournamentPlan {
            format: TournamentFormat::Knockout,
            engines: vec!["A".into(), "B".into(), "C".into(), "D".into()],
            human_players: None,
            double_round: false,
            pairings: Vec::new(),
            game_rules: vec![TournamentGameRule {
                variant: "standard".into(),
                remove: TournamentRemove::None,
                white_minutes: 1.0,
                black_minutes: 1.0,
                increment: 0.0,
                opening_fen: None,
            }],
            draw_path: TournamentDrawPath::Armageddon,
            rounds: None,
            points: None,
            tie_breaks: None,
            bye_points: None,
        };
        let mut run = create_tournament_run(plan, "tab", "game-1", "run", None).unwrap();
        assert_eq!(run.pairings.len(), 2);
        run = advance_tournament_run(&run, &GameResult::Draw { reason: "agreement".into() }).unwrap();
        assert!(run.is_tiebreak);
        let game = get_current_tournament_game(&run).unwrap();
        assert_eq!(game.game_number, 2);
        assert_eq!(game.rule.white_minutes, 1.0);
        run = advance_tournament_run(&run, &GameResult::Draw { reason: "agreement".into() }).unwrap();
        // armageddon draw goes to black; A-D match complete, next match is B-C
        assert!(!run.completed);
        assert_eq!(run.current_pairing_results.len(), 0);
        let game2 = get_current_tournament_game(&run).unwrap();
        assert_eq!(game2.pairing.round, 1);
        // Finish remaining matches.
        let mut guard = 0;
        while !run.completed && guard < 20 {
            run = advance_tournament_run(&run, &GameResult::WhiteWins { reason: "checkmate".into() }).unwrap();
            guard += 1;
        }
        assert!(run.completed);
        assert!(run.winner.is_some());
    }


    #[test]
    fn validation_errors_match_source_messages() {
        let plan = TournamentPlan {
            format: TournamentFormat::Swiss,
            engines: vec!["A".into()],
            human_players: None,
            double_round: false,
            pairings: Vec::new(),
            game_rules: Vec::new(),
            draw_path: TournamentDrawPath::Draw,
            rounds: None,
            points: None,
            tie_breaks: None,
            bye_points: None,
        };
        assert_eq!(
            create_tournament_run(plan.clone(), "t", "g", "r", None),
            Err(TournamentError::TooFewEngines)
        );
        let mut two = plan;
        two.engines = vec!["A".into(), "B".into()];
        assert_eq!(
            create_tournament_run(two.clone(), "t", "g", "r", None),
            Err(TournamentError::NoGameRules)
        );
        two.game_rules.push(TournamentGameRule {
            variant: "standard".into(),
            remove: TournamentRemove::None,
            white_minutes: 1.0,
            black_minutes: 1.0,
            increment: 0.0,
            opening_fen: None,
        });
        two.pairings = vec![TournamentPairing {
            round: 1,
            board: 1,
            white: "A".into(),
            black: "A".into(),
            result: PairingResult::Pending,
        }];
        two.format = TournamentFormat::Custom;
        assert_eq!(
            create_tournament_run(two, "t", "g", "r", None),
            Err(TournamentError::InvalidPairing)
        );
        let mut run = create_tournament_run(
            {
                let mut p = TournamentPlan {
                    format: TournamentFormat::Custom,
                    engines: vec!["A".into(), "B".into()],
                    human_players: None,
                    double_round: false,
                    pairings: vec![TournamentPairing {
                        round: 1,
                        board: 1,
                        white: "A".into(),
                        black: "B".into(),
                        result: PairingResult::Pending,
                    }],
                    game_rules: vec![TournamentGameRule {
                        variant: "standard".into(),
                        remove: TournamentRemove::None,
                        white_minutes: 1.0,
                        black_minutes: 1.0,
                        increment: 0.0,
                        opening_fen: None,
                    }],
                    draw_path: TournamentDrawPath::Draw,
                    rounds: None,
                    points: None,
                    tie_breaks: None,
                    bye_points: None,
                };
                p
            },
            "t",
            "g",
            "r",
            None,
        )
        .unwrap();
        run.completed = false;
        run.pairings.clear();
        assert_eq!(
            advance_tournament_run(&run, &GameResult::Draw { reason: "agreement".into() }),
            Err(TournamentError::MissingPairing)
        );
    }

    #[test]
    fn round_robin_run_completes_with_custom_points() {
        let engines: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
        let plan = TournamentPlan {
            format: TournamentFormat::RoundRobin,
            engines: engines.clone(),
            human_players: None,
            double_round: true,
            pairings: generate_round_robin_schedule(&engines, true),
            game_rules: vec![TournamentGameRule {
                variant: "standard".into(),
                remove: TournamentRemove::None,
                white_minutes: 1.0,
                black_minutes: 1.0,
                increment: 0.0,
                opening_fen: None,
            }],
            draw_path: TournamentDrawPath::Draw,
            rounds: None,
            points: Some(TournamentPoints { win: 3.0, draw: 1.0, loss: 0.0 }),
            tie_breaks: Some(DEFAULT_TIE_BREAKS.to_vec()),
            bye_points: None,
        };
        let mut run = create_tournament_run(plan, "tab", "game-1", "run", None).unwrap();
        while !run.completed {
            run = advance_tournament_run(&run, &GameResult::WhiteWins { reason: "checkmate".into() }).unwrap();
        }
        assert_eq!(run.completed_games.len(), 6);
        let standings = compute_standings(
            &engines,
            &run.completed_games,
            TournamentPoints { win: 3.0, draw: 1.0, loss: 0.0 },
            &StandingsOptions::default(),
        );
        assert_eq!(run.winner.as_deref(), Some(standings[0].engine.as_str()));
    }
}
