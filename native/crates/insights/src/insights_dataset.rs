//! Rust fast path for the Insights tab.
//!
//! The whole per-move and per-game aggregation runs here in one pass and the
//! result is returned as JSON. That keeps the heavy maths off the JS thread and
//! avoids shipping every parsed ply over the Tauri bridge.

use std::collections::{HashMap, HashSet};

use chess_core::{Color, GamePosition, Position, Role, Variant};
use db::{NormalizedGame, Outcome};
use serde::Serialize;
use serde_json::{json, Value};

use crate::insights::{
    accuracy, build_rating_curve, classify_by_win_chance_drop, cp_loss, normalized_cp,
    parse_insight_game_parts, resolve_mate_zero, resolve_variant, win_chance, InsightPly,
    InsightRatingGame, InsightRatingPoint, InsightScore,
};

const MIN_CONTRAST_SAMPLES: usize = 3;
const MAX_OBSERVATIONS_PER_SIDE: usize = 3;
const BOOTSTRAP_ITERATIONS: usize = 120;
/// Fewer evaluated moves than this are too noisy to describe a game.
const MIN_ANALYSIS_MOVES: u32 = 5;

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.iter().sum::<f64>() / values.len() as f64
}

fn sample_variance(values: &[f64], average: f64) -> f64 {
    if values.len() < 2 {
        return 0.0;
    }
    values
        .iter()
        .map(|value| (value - average).powi(2))
        .sum::<f64>()
        / (values.len() - 1) as f64
}

fn phase_key(ply: u32) -> &'static str {
    if ply <= 24 {
        "opening"
    } else if ply <= 60 {
        "middlegame"
    } else {
        "endgame"
    }
}

fn phase_index(phase: &str) -> usize {
    match phase {
        "opening" => 0,
        "middlegame" => 1,
        _ => 2,
    }
}

fn phase_index_for_ply(ply: u32) -> usize {
    phase_index(phase_key(ply))
}

#[derive(Clone, Copy, Default)]
struct PhaseAcc {
    accuracy_sum: f64,
    acpl_sum: f64,
    count: u32,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct PhaseAccuracy {
    accuracy: Option<f64>,
    acpl: Option<f64>,
    move_count: u32,
}

fn finalize_phase(acc: PhaseAcc) -> PhaseAccuracy {
    if acc.count == 0 {
        return PhaseAccuracy {
            accuracy: None,
            acpl: None,
            move_count: 0,
        };
    }
    PhaseAccuracy {
        accuracy: Some(round1(acc.accuracy_sum / acc.count as f64)),
        acpl: Some(round1(acc.acpl_sum / acc.count as f64)),
        move_count: acc.count,
    }
}

#[derive(Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Counts {
    brilliant: u32,
    good: u32,
    interesting: u32,
    inaccuracy: u32,
    mistake: u32,
    blunder: u32,
    miss: u32,
}

impl Counts {
    fn add(&mut self, quality: Option<&str>) {
        match quality {
            Some("brilliant") => self.brilliant += 1,
            Some("good") => self.good += 1,
            Some("interesting") => self.interesting += 1,
            Some("inaccuracy") => self.inaccuracy += 1,
            Some("mistake") => self.mistake += 1,
            Some("blunder") => self.blunder += 1,
            Some("miss") => self.miss += 1,
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Default, Serialize)]
struct SideRecord {
    wins: u32,
    draws: u32,
    losses: u32,
}

fn record_score_pct(record: SideRecord) -> f64 {
    let decided = record.wins + record.draws + record.losses;
    if decided == 0 {
        0.0
    } else {
        round1(((record.wins as f64 + record.draws as f64 * 0.5) / decided as f64) * 100.0)
    }
}

#[derive(Clone, Serialize)]
struct PhaseValues {
    opening: Option<f64>,
    middlegame: Option<f64>,
    endgame: Option<f64>,
}

fn phase_values(
    phases: &[PhaseAccuracy; 3],
    field: fn(&PhaseAccuracy) -> Option<f64>,
) -> PhaseValues {
    PhaseValues {
        opening: field(&phases[0]),
        middlegame: field(&phases[1]),
        endgame: field(&phases[2]),
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    index: u32,
    date: String,
    color: String,
    speed: String,
    termination: String,
    opening: Option<String>,
    first_move: Option<String>,
    opponent_elo: Option<i32>,
    outcome: Option<String>,
    accuracy: Option<f64>,
    acpl: Option<f64>,
    blunders: u32,
    mistakes: u32,
    misses: u32,
    fast_share: Option<f64>,
    peak_win_chance: Option<f64>,
    final_win_chance: Option<f64>,
    worst_loss_cp: f64,
    phase_accuracy: PhaseValues,
    phase_acpl: PhaseValues,
    plies: u32,
    player_elo: Option<i32>,
    opponent_accuracy: Option<f64>,
    opponent_acpl: Option<f64>,
    accuracy_diff: Option<f64>,
    expected_score: Option<f64>,
    player_errors: u32,
    opponent_errors: u32,
    avg_clock_diff_pct: Option<f64>,
    min_clock_pct: Option<f64>,
    final_clock: Option<f64>,
    avg_spent: Option<f64>,
    moves_below_30_pct: u32,
    moves_below_10_pct: u32,
    clock_at_20_pct: Option<f64>,
    clock_at_30_pct: Option<f64>,
    clock_at_40_pct: Option<f64>,
    weekday: Option<u32>,
    hour: Option<u32>,
    event: Option<String>,
    site: Option<String>,
    round: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GameTrendPoint {
    index: u32,
    date: String,
    opponent: String,
    color: String,
    accuracy: f64,
    acpl: f64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TrendStat {
    label: String,
    slope: f64,
    unit: String,
    r2: f64,
    t: f64,
    samples: usize,
}

fn linear_trend(label: &str, unit: &str, points: &[(f64, f64)]) -> Option<TrendStat> {
    let n = points.len();
    if n < MIN_CONTRAST_SAMPLES {
        return None;
    }
    let mean_x = mean(&points.iter().map(|point| point.0).collect::<Vec<_>>());
    let mean_y = mean(&points.iter().map(|point| point.1).collect::<Vec<_>>());
    let mut sxx = 0.0;
    let mut sxy = 0.0;
    let mut syy = 0.0;
    for (x, y) in points {
        sxx += (x - mean_x).powi(2);
        sxy += (x - mean_x) * (y - mean_y);
        syy += (y - mean_y).powi(2);
    }
    if !(sxx > 0.0) {
        return None;
    }
    let slope = sxy / sxx;
    let r2 = if syy > 0.0 {
        (sxy * sxy) / (sxx * syy)
    } else {
        0.0
    };
    let residual = (syy - slope * sxy).max(0.0);
    let se = if n > 2 {
        (residual / (n - 2) as f64 / sxx).sqrt()
    } else {
        0.0
    };
    Some(TrendStat {
        label: label.to_string(),
        unit: unit.to_string(),
        slope: round3(slope),
        r2: round3(r2),
        t: if se > 0.0 {
            (slope / se * 100.0).round() / 100.0
        } else {
            0.0
        },
        samples: n,
    })
}

struct Mulberry32 {
    state: u32,
}

impl Mulberry32 {
    fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    fn next(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6d2b79f5);
        let mut t = self.state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}

fn resample_mean(values: &[f64], random: &mut Mulberry32) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0;
    for _ in 0..values.len() {
        let index = (random.next() * values.len() as f64).floor() as usize;
        sum += values[index.min(values.len() - 1)];
    }
    sum / values.len() as f64
}

fn bootstrap_difference(slice: &[f64], rest: &[f64]) -> (f64, f64) {
    let mut random = Mulberry32::new(0x5eed);
    let mut diffs = Vec::with_capacity(BOOTSTRAP_ITERATIONS);
    for _ in 0..BOOTSTRAP_ITERATIONS {
        diffs.push(resample_mean(slice, &mut random) - resample_mean(rest, &mut random));
    }
    diffs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    (
        diffs[(0.025 * BOOTSTRAP_ITERATIONS as f64).floor() as usize],
        diffs[(0.975 * BOOTSTRAP_ITERATIONS as f64).floor() as usize - 1],
    )
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Observation {
    text: String,
    effect: f64,
    significance: f64,
    ci_low: f64,
    ci_high: f64,
}

fn contrast_observation(
    label: &str,
    slice: &[f64],
    rest: &[f64],
    format: fn(f64) -> String,
    higher_is_better: bool,
) -> Option<Observation> {
    if slice.len() < MIN_CONTRAST_SAMPLES || rest.len() < MIN_CONTRAST_SAMPLES {
        return None;
    }
    let slice_mean = mean(slice);
    let rest_mean = mean(rest);
    let pooled = (((slice.len() - 1) as f64 * sample_variance(slice, slice_mean)
        + (rest.len() - 1) as f64 * sample_variance(rest, rest_mean))
        / (slice.len() + rest.len() - 2) as f64)
        .sqrt();
    if !(pooled > 0.0) {
        return None;
    }
    let effect = ((slice_mean - rest_mean) / pooled) * if higher_is_better { 1.0 } else { -1.0 };
    let significance =
        effect * ((slice.len() * rest.len()) as f64 / (slice.len() + rest.len()) as f64).sqrt();
    let (ci_low, ci_high) = bootstrap_difference(slice, rest);
    Some(Observation {
        text: format!(
            "{}: {} vs {} in your other games · 95% CI {}…{}",
            label,
            format(slice_mean),
            format(rest_mean),
            format(ci_low),
            format(ci_high)
        ),
        effect,
        significance,
        ci_low,
        ci_high,
    })
}

fn accuracy_format(value: f64) -> String {
    format!("{}%", round1(value))
}

fn number_format(value: f64) -> String {
    format!("{}", round1(value))
}

fn share_format(value: f64) -> String {
    format!("{}%", (value * 100.0).round())
}

#[derive(Default)]
struct PieceAcc {
    moves: u32,
    cp_loss_sum: f64,
    losses: Vec<f64>,
    inaccuracies: u32,
    mistakes: u32,
    blunders: u32,
}

#[derive(Default)]
struct PiecePhaseAcc {
    acc_sum: f64,
    acpl_sum: f64,
    count: u32,
    errors: u32,
}

#[derive(Default)]
struct ColorPhaseAcc {
    acc_sum: f64,
    acpl_sum: f64,
    count: u32,
}

#[derive(Default, Clone)]
struct EvalAcc {
    acc_sum: f64,
    acpl_sum: f64,
    count: u32,
    errors: u32,
}

#[derive(Default)]
struct SquareAcc {
    moves: u32,
    errors: u32,
    loss_sum: f64,
}

#[derive(Default)]
struct MoveRecord {
    games: u32,
    wins: u32,
    draws: u32,
    losses: u32,
}

#[derive(Default)]
struct OpeningAcc {
    eco: Option<String>,
    name: Option<String>,
    games: u32,
    wins: u32,
    draws: u32,
    losses: u32,
    analyzed_games: u32,
    acc_sum: f64,
}

#[derive(Default)]
struct TranspositionAcc {
    games: u32,
    openings: HashSet<String>,
    wins: u32,
    draws: u32,
    losses: u32,
}

#[derive(Default)]
struct HeadToHeadAcc {
    games: u32,
    wins: u32,
    draws: u32,
    losses: u32,
    acc_sum: f64,
    acc_games: u32,
    last_date: Option<String>,
}

#[derive(Default)]
struct OpeningBandAcc {
    opening: String,
    band: String,
    games: u32,
    score: f64,
    acc_sum: f64,
    acc_games: u32,
}

#[derive(Default)]
struct SideSummary {
    accuracy: Option<f64>,
    acpl: Option<f64>,
    counts: Counts,
    phases: [PhaseAccuracy; 3],
    avg_win_chance: Option<f64>,
}

fn side_summary(plies: &[InsightPly], color: &str) -> SideSummary {
    let mut counts = Counts::default();
    let mut phases = [PhaseAcc::default(); 3];
    let mut acc_sum = 0.0;
    let mut acpl_sum = 0.0;
    let mut moves = 0u32;
    let mut win_sum = 0.0;
    let mut win_count = 0u32;

    for ply in plies.iter().filter(|ply| ply.color == color) {
        counts.add(ply.quality.as_deref());
        if let (Some(acc), Some(loss)) = (ply.accuracy, ply.cp_loss) {
            let phase = phase_index(&ply.phase);
            acc_sum += acc;
            acpl_sum += loss;
            moves += 1;
            phases[phase].accuracy_sum += acc;
            phases[phase].acpl_sum += loss;
            phases[phase].count += 1;
        }
        if let Some(chance) = ply.win_chance_after {
            win_sum += chance;
            win_count += 1;
        }
    }

    SideSummary {
        accuracy: if moves > 0 {
            Some(round1(acc_sum / moves as f64))
        } else {
            None
        },
        acpl: if moves > 0 {
            Some(round1(acpl_sum / moves as f64))
        } else {
            None
        },
        counts,
        phases: [
            finalize_phase(phases[0]),
            finalize_phase(phases[1]),
            finalize_phase(phases[2]),
        ],
        avg_win_chance: if win_count >= MIN_ANALYSIS_MOVES {
            Some(win_sum / win_count as f64)
        } else {
            None
        },
    }
}

fn clock_summary(plies: &[InsightPly]) -> (f64, u32, u32, Option<f64>, Option<f64>) {
    let mut white_prev: Option<f64> = None;
    let mut black_prev: Option<f64> = None;
    let mut final_white = None;
    let mut final_black = None;
    let mut spent_sum = 0.0;
    let mut spent_count = 0u32;
    let mut fast_moves = 0u32;

    for ply in plies {
        let Some(clock) = ply.clock_sec else { continue };
        if clock < 10.0 {
            fast_moves += 1;
        }
        let prev = if ply.color == "white" {
            white_prev
        } else {
            black_prev
        };
        if let Some(prev) = prev {
            let spent = prev - clock;
            if (0.0..600.0).contains(&spent) {
                spent_sum += spent;
                spent_count += 1;
            }
        }
        if ply.color == "white" {
            white_prev = Some(clock);
            final_white = Some(clock);
        } else {
            black_prev = Some(clock);
            final_black = Some(clock);
        }
    }
    (spent_sum, spent_count, fast_moves, final_white, final_black)
}

fn variant_name(game: &NormalizedGame) -> String {
    game.other
        .as_ref()
        .and_then(|other| other.get("Variant").or_else(|| other.get("variant")))
        .cloned()
        .unwrap_or_else(|| "Standard".to_string())
}

fn speed_from_text(text: &str) -> Option<&'static str> {
    if text.contains("correspondence") {
        Some("correspondence")
    } else if text.contains("bullet") {
        Some("bullet")
    } else if text.contains("blitz") {
        Some("blitz")
    } else if text.contains("rapid") {
        Some("rapid")
    } else if text.contains("classical") {
        Some("classical")
    } else {
        None
    }
}

fn speed_from_seconds(base: f64, increment: f64) -> &'static str {
    let estimated = base.max(0.0) + increment.max(0.0) * 40.0;
    if estimated < 180.0 {
        "bullet"
    } else if estimated < 480.0 {
        "blitz"
    } else if estimated < 1500.0 {
        "rapid"
    } else {
        "classical"
    }
}

fn game_speed(game: &NormalizedGame) -> String {
    let event = game.event.to_lowercase();
    if let Some(speed) = speed_from_text(&event) {
        return speed.to_string();
    }
    let tc = game
        .time_control
        .clone()
        .or_else(|| {
            game.other
                .as_ref()
                .and_then(|other| other.get("TimeControl").cloned())
        })
        .unwrap_or_default();
    let tc = tc.trim();
    if !tc.is_empty() && tc != "-" {
        let last = tc.split(':').last().unwrap_or(tc);
        let mut parts = last.split('+');
        let base: f64 = parts.next().unwrap_or("0").parse().unwrap_or(0.0);
        let increment: f64 = parts.next().unwrap_or("0").parse().unwrap_or(0.0);
        if base > 0.0 {
            return speed_from_seconds(base, increment).to_string();
        }
    }
    "unknown".to_string()
}

fn header_value(game: &NormalizedGame, keys: &[&str]) -> Option<String> {
    if let Some(other) = &game.other {
        for key in keys {
            if let Some(value) = other.get(*key) {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    for line in game.moves.lines() {
        let line = line.trim();
        let Some(inner) = line.strip_prefix('[') else {
            continue;
        };
        let Some((key, rest)) = inner.split_once(' ') else {
            continue;
        };
        if !keys.iter().any(|wanted| key.eq_ignore_ascii_case(*wanted)) {
            continue;
        }
        let value = rest.trim().trim_end_matches(']').trim().trim_matches('"');
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

fn opening_label(game: &NormalizedGame) -> Option<(String, Option<String>, Option<String>)> {
    let eco = header_value(game, &["ECO", "eco"]);
    let name = header_value(game, &["Opening", "opening"]);
    if eco.is_none() && name.is_none() {
        return None;
    }
    let key = match (&eco, &name) {
        (Some(eco), Some(name)) => format!("{eco}: {name}"),
        (None, Some(name)) => name.clone(),
        (Some(eco), None) => eco.clone(),
        (None, None) => unreachable!(),
    };
    Some((key, eco, name))
}

fn classify_termination(game: &NormalizedGame) -> String {
    let raw = game
        .other
        .as_ref()
        .and_then(|other| {
            other
                .get("Termination")
                .or_else(|| other.get("termination"))
                .or_else(|| other.get("Status"))
        })
        .map(|value| value.trim().to_lowercase())
        .unwrap_or_default();
    if raw.contains("time") || raw.contains("forfeit") {
        "Time forfeit"
    } else if raw.contains("resign") {
        "Resignation"
    } else if raw.contains("mate") {
        "Checkmate"
    } else if raw.contains("abandon") {
        "Abandoned"
    } else if raw.contains("stalemate") {
        "Stalemate"
    } else if raw.contains("insufficient") {
        "Insufficient material"
    } else if raw.contains("repetition") {
        "Repetition"
    } else if raw.contains("agreement") {
        "Draw agreement"
    } else if raw.contains("fifty") || raw.contains("50-move") {
        "50-move rule"
    } else if raw.contains("draw") {
        "Draw"
    } else if raw.contains("normal") {
        "Normal finish"
    } else {
        match game.result {
            Outcome::Draw => "Draw",
            Outcome::WhiteWin | Outcome::BlackWin => "Decisive (unknown)",
            Outcome::Unknown => "Unknown",
        }
    }
    .to_string()
}

fn performance_rating(opponent_avg_elo: f64, score_pct: f64) -> i32 {
    let p = (score_pct / 100.0).clamp(0.001, 0.999);
    let dp = (400.0 * (p / (1.0 - p)).log10()).clamp(-800.0, 800.0);
    (opponent_avg_elo + dp).round() as i32
}

fn endgame_type_of(position: &GamePosition) -> String {
    let board = position.board();
    let mut white = Vec::new();
    let mut black = Vec::new();
    let mut pawns = 0;
    for (color, pieces) in [(Color::White, &mut white), (Color::Black, &mut black)] {
        pawns += (board.by_color(color) & board.by_role(Role::Pawn)).count();
        for (role, letter) in [
            (Role::Queen, "Q"),
            (Role::Rook, "R"),
            (Role::Bishop, "B"),
            (Role::Knight, "N"),
        ] {
            let count = (board.by_color(color) & board.by_role(role)).count();
            for _ in 0..count {
                pieces.push(letter);
            }
        }
    }
    if white.is_empty() && black.is_empty() {
        return if pawns > 0 {
            "Pawn ending".to_string()
        } else {
            "Bare kings".to_string()
        };
    }
    white.sort();
    black.sort();
    let side = |pieces: Vec<&str>| {
        if pieces.is_empty() {
            "K".to_string()
        } else {
            format!("K{}", pieces.join(""))
        }
    };
    format!("{} vs {}", side(white), side(black))
}

fn rating_slot_resolver(samples: &[Sample]) -> Box<dyn Fn(Option<i32>) -> Option<String>> {
    let mut sorted: Vec<i32> = samples
        .iter()
        .filter_map(|sample| sample.opponent_elo)
        .collect();
    sorted.sort_unstable();
    if sorted.is_empty() {
        return Box::new(|_| None);
    }
    let count = sorted.len().min(4);
    let edges: Vec<i32> = (0..=count)
        .map(|i| sorted[(sorted.len() * i / count).min(sorted.len() - 1)])
        .collect();
    let mut ranges: Vec<(String, i32)> = Vec::new();
    for i in 0..count {
        let min = edges[i];
        let max = edges[i + 1];
        let label = if min == max {
            format!("{min}")
        } else {
            format!("{min}–{max}")
        };
        if ranges.last().map(|range| range.0.as_str()) == Some(label.as_str()) {
            continue;
        }
        ranges.push((label, max));
    }
    Box::new(move |elo| {
        let elo = elo?;
        Some(
            ranges
                .iter()
                .find(|range| elo <= range.1)
                .map(|range| range.0.clone())
                .unwrap_or_else(|| {
                    ranges
                        .last()
                        .map(|range| range.0.clone())
                        .unwrap_or_default()
                }),
        )
    })
}

/// AnalysisIndexes.lb_levels: Lucas' label for a summary index value.
fn lucas_level(value: f64) -> &'static str {
    if value < 0.0 {
        "Extremely low"
    } else if value < 5.0 {
        "Very low"
    } else if value < 15.0 {
        "Low"
    } else if value < 35.0 {
        "Moderate"
    } else if value < 55.0 {
        "High"
    } else if value < 85.0 {
        "Very high"
    } else {
        "Extreme"
    }
}

fn profile_tone(score: f64) -> &'static str {
    if score >= 75.0 {
        "success"
    } else if score >= 55.0 {
        "accent"
    } else if score >= 35.0 {
        "neutral"
    } else if score >= 18.0 {
        "warn"
    } else {
        "danger"
    }
}

fn mean_of(values: &[Option<f64>]) -> Option<f64> {
    let present: Vec<f64> = values.iter().flatten().copied().collect();
    if present.is_empty() {
        None
    } else {
        Some(present.iter().sum::<f64>() / present.len() as f64)
    }
}

#[derive(Default)]
struct EngineProfileInput {
    indices: [Option<f64>; 9],
    move_elo: Option<f64>,
    elo_factor: Option<f64>,
    best_match_pct: Option<f64>,
    classes: HashMap<String, u32>,
}

/// Combines the stored indices into signals and a style; the raw values stay
/// out of the UI.
fn engine_profile(input: &EngineProfileInput) -> Value {
    let idx = |index: usize| input.indices.get(index).copied().flatten();
    let sharpness = mean_of(&[idx(0), idx(2)]);
    let activity = mean_of(&[idx(3), idx(1)]);
    let trading = idx(4);
    let imbalance = idx(7);
    let initiative = idx(5);
    let stage = idx(8);
    let precision = input
        .move_elo
        .map(|elo| ((elo - 200.0) / 3100.0 * 100.0).clamp(0.0, 100.0));
    let consistency = input
        .elo_factor
        .map(|factor| (100.0 - (factor - 1.0) / 11.0 * 100.0).clamp(0.0, 100.0));

    let mut stats: Vec<Value> = Vec::new();
    let mut style_candidates: Vec<(&'static str, f64)> = Vec::new();
    let mut push = |key: &'static str, label: &str, score: Option<f64>, hint: &str| {
        let Some(score) = score else { return };
        let bounded = score.clamp(0.0, 100.0);
        let tone = if matches!(key, "trading" | "imbalance") {
            "neutral"
        } else {
            profile_tone(bounded)
        };
        stats.push(json!({
            "key": key,
            "label": label,
            "level": lucas_level(bounded),
            "score": round1(bounded),
            "hint": hint,
            "tone": tone,
        }));
        style_candidates.push((key, bounded));
    };
    push("sharpness", "Sharpness", sharpness, "How forcing and double-edged your positions get.");
    push("activity", "Piece activity", activity, "How much your pieces were doing, and how many good moves existed.");
    push("trading", "Trading tendency", trading, "How quickly you exchange material.");
    push("imbalance", "Imbalance handling", imbalance, "How often you play with lopsided or unusual material.");
    push("initiative", "Initiative", initiative, "The winning chances you kept building.");
    push("stage", "Endgame depth", stage, "How far into the endgame your analysis went.");
    push("precision", "Move precision", precision, "Average Elo of your moves, from the engine gap.");
    push("consistency", "Consistency", consistency, "How rarely one move dragged the average down.");
    push("agreement", "Engine agreement", input.best_match_pct, "Share of moves that matched the engine's first choice.");

    let style_key = style_candidates
        .iter()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|entry| entry.0);
    let style = style_key.map(|key| {
        let (label, hint) = match key {
            "sharpness" => ("Tactical calculator", "You steer into forcing, double-edged positions and calculate your way through them."),
            "activity" => ("Piece-play builder", "You get your pieces working: many options, high activity, clean coordination."),
            "trading" => ("Simplifier", "You trade material early and head for clean, reduced positions."),
            "imbalance" => ("Imbalance specialist", "You are comfortable in lopsided material positions with unusual piece mixes."),
            _ => ("Precise technician", "Your moves stay close to the engine's first choice, even in sharp positions."),
        };
        json!({ "key": key, "label": label, "hint": hint })
    });

    let error = ["blunder", "mistake", "inaccuracy"]
        .iter()
        .map(|key| (*key, input.classes.get(*key).copied().unwrap_or(0)))
        .max_by_key(|entry| entry.1)
        .filter(|entry| entry.1 > 0)
        .map(|(key, count)| {
            let label = match key {
                "blunder" => "Blunder-prone",
                "mistake" => "Costly mistakes",
                _ => "Small slips",
            };
            json!({ "key": key, "label": label, "count": count })
        });

    let error_hint = error.as_ref().and_then(|value| value["key"].as_str()).map(|key| match key {
        "blunder" => "A few moves swing whole games; slow down before forcing lines.",
        "mistake" => "Mistakes decide your games more than blunders do.",
        _ => "Mostly inaccuracies: the plan is right, the details drift.",
    });
    let style_label = style.as_ref().and_then(|value| value["label"].as_str());
    let headline = match (style_label, error_hint) {
        (Some(label), Some(hint)) => Some(format!("{label}. {hint}")),
        (Some(label), None) => Some(label.to_string()),
        _ => None,
    };

    json!({
        "stats": stats,
        "style": style.unwrap_or(Value::Null),
        "errorProfile": error.unwrap_or(Value::Null),
        "headline": headline,
    })
}

fn compute_player_insights_generic<'a, I>(games: I, player_name: &str) -> Value
where
    I: IntoIterator<Item = &'a NormalizedGame>,
{
    let target = player_name.trim().to_lowercase();

    let mut move_counts = Counts::default();
    let mut phase_acc = [PhaseAcc::default(); 3];

    let mut total_games = 0u32;
    let mut wins = 0u32;
    let mut draws = 0u32;
    let mut losses = 0u32;
    let mut analyzed_games = 0u32;
    let mut game_trend: Vec<GameTrendPoint> = Vec::new();
    let mut white_games = 0u32;
    let mut black_games = 0u32;
    let mut white_analyzed = 0u32;
    let mut black_analyzed = 0u32;
    let mut white_acc_sum = 0.0;
    let mut black_acc_sum = 0.0;
    let mut white_acpl_sum = 0.0;
    let mut black_acpl_sum = 0.0;
    let mut game_samples: Vec<Sample> = Vec::new();
    let mut rating_games: Vec<InsightRatingGame> = Vec::new();

    let mut piece_acc: HashMap<String, PieceAcc> = HashMap::new();
    let mut clock_samples: Vec<(f64, f64, bool)> = Vec::new();
    let mut clock_accuracy_samples: Vec<(f64, bool, f64)> = Vec::new();
    let mut think_samples: Vec<(f64, f64)> = Vec::new();
    let mut pressure_samples: Vec<(f64, bool, f64)> = Vec::new();
    let mut move_samples: Vec<(u32, u32, String, f64, Option<f64>, String, bool)> = Vec::new();
    let mut square_acc: HashMap<String, SquareAcc> = HashMap::new();
    let mut transposition_map: HashMap<String, TranspositionAcc> = HashMap::new();
    let mut piece_phase_acc: HashMap<String, PiecePhaseAcc> = HashMap::new();
    let mut eval_state_acc = [EvalAcc::default(), EvalAcc::default(), EvalAcc::default()];
    let mut color_phase_acc: HashMap<String, ColorPhaseAcc> = HashMap::new();
    let mut head_to_head_map: HashMap<String, HeadToHeadAcc> = HashMap::new();
    let mut endgame_map: HashMap<String, MoveRecord> = HashMap::new();
    let mut phase_time_acc = [(0.0f64, 0u32), (0.0f64, 0u32), (0.0f64, 0u32)];
    let mut after_error_moves = 0u32;
    let mut after_error_errors = 0u32;
    let mut after_good_moves = 0u32;
    let mut after_good_errors = 0u32;

    let mut white_record = SideRecord::default();
    let mut black_record = SideRecord::default();
    let mut outcomes: Vec<&'static str> = Vec::new();
    let mut termination_map: HashMap<String, u32> = HashMap::new();
    let mut opponent_elo_sum = 0i64;
    let mut opponent_elo_count = 0u32;
    let mut time_spent_sum = 0.0;
    let mut time_move_count = 0u32;
    let mut time_fast_moves = 0u32;
    let mut final_white_sum = 0.0;
    let mut final_white_count = 0u32;
    let mut final_black_sum = 0.0;
    let mut final_black_count = 0u32;
    let mut speed_map: HashMap<String, SideRecord> = HashMap::new();
    let mut first_move_map: HashMap<String, MoveRecord> = HashMap::new();
    let mut move_patterns = [0u32; 5]; // captures, checks, mates, castles, promotions
    let mut length_sum = 0u32;
    let mut length_count = 0u32;
    let mut win_ply_sum = 0u32;
    let mut win_ply_count = 0u32;
    let mut loss_ply_sum = 0u32;
    let mut loss_ply_count = 0u32;
    let mut white_opp_sum = 0i64;
    let mut white_opp_count = 0u32;
    let mut black_opp_sum = 0i64;
    let mut black_opp_count = 0u32;
    let mut opening_map: HashMap<String, OpeningAcc> = HashMap::new();
    let mut engine_analyzed = 0u32;
    let mut engine_depth_sum = 0u64;
    let mut engine_max_depth = 0u32;
    let mut engine_nodes_sum = 0u64;
    let mut engine_nodes_count = 0u32;
    let mut engine_nps_sum = 0u64;
    let mut engine_nps_count = 0u32;
    let mut engine_multipv_sum = 0u64;
    let mut engine_multipv_count = 0u32;
    let mut engine_best_match = 0u32;
    let mut engine_wdl_sum = [0.0f64; 3];
    let mut engine_counts: HashMap<String, u32> = HashMap::new();
    let mut engine_wdl_engine_sum = [0.0f64; 3];
    let mut engine_move_elo_sum = 0f64;
    let mut engine_move_elo_count = 0u32;
    let mut engine_elo_factor_sum = 0f64;
    let mut engine_elo_factor_count = 0u32;
    let mut engine_class_counts: HashMap<String, u32> = HashMap::new();
    let mut engine_index_sum = [0.0f64; 9];
    let mut engine_index_count = [0u32; 9];

    for game in games {
        let is_white = game.white.trim().to_lowercase() == target;
        let is_black = game.black.trim().to_lowercase() == target;
        if !is_white && !is_black {
            continue;
        }
        if is_white && is_black {
            continue;
        }

        let color = if is_white { Color::White } else { Color::Black };
        let color_name = if is_white { "white" } else { "black" };
        let speed = game_speed(game);
        total_games += 1;
        if is_white {
            white_games += 1;
        } else {
            black_games += 1;
        }

        let outcome: Option<&'static str> = match game.result {
            Outcome::WhiteWin => Some(if is_white { "win" } else { "loss" }),
            Outcome::BlackWin => Some(if is_black { "win" } else { "loss" }),
            Outcome::Draw => Some("draw"),
            Outcome::Unknown => None,
        };
        match outcome {
            Some("win") => wins += 1,
            Some("draw") => draws += 1,
            Some("loss") => losses += 1,
            _ => {}
        }
        if let Some(outcome) = outcome {
            outcomes.push(outcome);
            let record = if is_white {
                &mut white_record
            } else {
                &mut black_record
            };
            match outcome {
                "win" => record.wins += 1,
                "draw" => record.draws += 1,
                _ => record.losses += 1,
            }
            let speed_record = speed_map.entry(speed.clone()).or_default();
            match outcome {
                "win" => speed_record.wins += 1,
                "draw" => speed_record.draws += 1,
                _ => speed_record.losses += 1,
            }
        }

        let opponent_elo = if is_white {
            game.black_elo
        } else {
            game.white_elo
        };
        if let Some(elo) = opponent_elo.filter(|elo| *elo > 0) {
            opponent_elo_sum += elo as i64;
            opponent_elo_count += 1;
            if is_white {
                white_opp_sum += elo as i64;
                white_opp_count += 1;
            } else {
                black_opp_sum += elo as i64;
                black_opp_count += 1;
            }
        }

        let termination = classify_termination(game);
        *termination_map.entry(termination.clone()).or_default() += 1;

        let variant_label = variant_name(game);
        let variant = resolve_variant(Some(&variant_label));
        let parsed = parse_insight_game_parts(
            game.id as i64,
            &game.moves,
            &game.fen,
            Some(&variant_label),
        );
        let plies = parsed.plies;
        let summary = side_summary(&plies, color_name);
        let opponent_color_name = if is_white { "black" } else { "white" };
        let opponent_summary = side_summary(&plies, opponent_color_name);
        let (clock_spent, clock_moves, fast_moves, final_white, final_black) =
            clock_summary(&plies);

        let game_score = match outcome {
            Some("win") => Some(1.0),
            Some("draw") => Some(0.5),
            Some("loss") => Some(0.0),
            _ => None,
        };
        let player_elo = if is_white {
            game.white_elo
        } else {
            game.black_elo
        };
        if let (Some(score), Some(opponent_elo)) = (game_score, opponent_elo.filter(|elo| *elo > 0))
        {
            rating_games.push(InsightRatingGame {
                index: rating_games.len() as u32,
                date: game.date.clone().unwrap_or_default(),
                opponent_elo: opponent_elo as f64,
                score,
                eval_score: summary.avg_win_chance.map(|chance| chance / 100.0),
                accuracy: summary.accuracy,
                player_elo: player_elo.filter(|elo| *elo > 0).map(|elo| elo as f64),
            });
        }

        move_counts.brilliant += summary.counts.brilliant;
        move_counts.good += summary.counts.good;
        move_counts.interesting += summary.counts.interesting;
        move_counts.inaccuracy += summary.counts.inaccuracy;
        move_counts.mistake += summary.counts.mistake;
        move_counts.blunder += summary.counts.blunder;
        move_counts.miss += summary.counts.miss;

        time_spent_sum += clock_spent;
        time_move_count += clock_moves;
        time_fast_moves += fast_moves;
        if let Some(clock) = final_white {
            final_white_sum += clock;
            final_white_count += 1;
        }
        if let Some(clock) = final_black {
            final_black_sum += clock;
            final_black_count += 1;
        }

        let game_length = game.ply_count.unwrap_or(plies.len() as i32).max(0) as u32;
        if game_length > 0 {
            length_sum += game_length;
            length_count += 1;
            match outcome {
                Some("win") => {
                    win_ply_sum += game_length;
                    win_ply_count += 1;
                }
                Some("loss") => {
                    loss_ply_sum += game_length;
                    loss_ply_count += 1;
                }
                _ => {}
            }
        }

        for ply in &plies {
            if ply.color != color_name {
                continue;
            }
            let san = &ply.san;
            if san.contains('x') {
                move_patterns[0] += 1;
            }
            if san.ends_with('#') {
                move_patterns[2] += 1;
            } else if san.ends_with('+') {
                move_patterns[1] += 1;
            }
            if san.starts_with("O-O") {
                move_patterns[3] += 1;
            }
            if san.contains('=') {
                move_patterns[4] += 1;
            }
            if let Some(depth) = ply.depth {
                engine_analyzed += 1;
                engine_depth_sum += depth as u64;
                engine_max_depth = engine_max_depth.max(depth);
            }
            if let Some(nodes) = ply.nodes {
                engine_nodes_sum += nodes;
                engine_nodes_count += 1;
            }
            if let Some(nps) = ply.nps {
                engine_nps_sum += nps;
                engine_nps_count += 1;
            }
            if let Some(multipv) = ply.multipv {
                engine_multipv_sum += multipv as u64;
                engine_multipv_count += 1;
            }
            // Only count matches on analyzed plies, so the percentage cannot
            // exceed 100 when a comment has a best move but no depth.
            if ply.depth.is_some() {
                if let Some(best) = &ply.best_san {
                    if best.trim() == san.trim() {
                        engine_best_match += 1;
                    }
                }
            }
            if let Some(wdl) = ply.wdl.as_ref() {
                for (total, value) in engine_wdl_sum.iter_mut().zip(wdl.iter()) {
                    *total += *value;
                }
            }
            if let Some(engine) = &ply.engine {
                *engine_counts.entry(engine.clone()).or_default() += 1;
            }
            for (index, value) in [
                ply.indices.complexity,
                ply.indices.efficient_mobility,
                ply.indices.narrowness,
                ply.indices.pieces_activity,
                ply.indices.exchange_tendency,
                ply.indices.win_probability,
                ply.indices.positional_pressure,
                ply.indices.material_asymmetry,
                ply.indices.game_stage,
            ]
            .into_iter()
            .enumerate()
            {
                if let Some(value) = value {
                    engine_index_sum[index] += value;
                    engine_index_count[index] += 1;
                }
            }
            if let Some(class) = &ply.class {
                *engine_class_counts.entry(class.clone()).or_default() += 1;
            }
            if let Some(elo) = ply.move_elo {
                engine_move_elo_sum += elo as f64;
                engine_move_elo_count += 1;
            }
            if let Some(factor) = ply.elo_factor {
                engine_elo_factor_sum += factor as f64;
                engine_elo_factor_count += 1;
            }
            if let Some(wdl) = &ply.wdl_engine {
                for (total, value) in engine_wdl_engine_sum.iter_mut().zip(wdl) {
                    *total += *value;
                }
            }
        }

        let mut replay = GamePosition::from_fen_variant(&game.fen, variant).ok();
        let mut position_key_at_ply8: Option<String> = None;
        if let Some(position) = replay.as_mut() {
            for ply in &plies {
                if position.play_san(&ply.san).is_ok() && ply.ply == 8 {
                    position_key_at_ply8 = Some(position.position_key());
                }
            }
        }

        let mut prev_eval: Option<InsightScore> = None;
        let mut peak_win_chance: Option<f64> = None;
        let mut final_win_chance: Option<f64> = None;
        let mut worst_loss_cp = 0.0f64;
        let mut prev_move_error: Option<bool> = None;
        let mut prev_white_clock: Option<f64> = None;
        let mut prev_black_clock: Option<f64> = None;
        // Normalize clocks by the starting time so pressure is comparable across
        // time controls. Falls back to the largest clock seen in the game.
        let base_clock = starting_clock(game);
        let max_white_clock = plies
            .iter()
            .filter(|ply| ply.color == "white")
            .filter_map(|ply| ply.clock_sec)
            .fold(0.0f64, f64::max);
        let max_black_clock = plies
            .iter()
            .filter(|ply| ply.color == "black")
            .filter_map(|ply| ply.clock_sec)
            .fold(0.0f64, f64::max);
        let player_start = base_clock.unwrap_or(if is_white {
            max_white_clock
        } else {
            max_black_clock
        });
        let opponent_start = base_clock.unwrap_or(if is_white {
            max_black_clock
        } else {
            max_white_clock
        });
        let mut min_clock_pct: Option<f64> = None;
        let mut moves_below_30_pct = 0u32;
        let mut moves_below_10_pct = 0u32;
        let mut clock_diff_sum = 0.0;
        let mut clock_diff_count = 0u32;
        let mut clock_at_20_pct = None;
        let mut clock_at_30_pct = None;
        let mut clock_at_40_pct = None;

        for ply in &plies {
            let ply_color = if ply.color == "white" {
                Color::White
            } else {
                Color::Black
            };
            let eval_after = ply
                .eval_after
                .clone()
                .map(|score| resolve_mate_zero(score, ply_color));

            if ply.color == color_name {
                if let (Some(before), Some(after)) = (&prev_eval, &eval_after) {
                    let loss = ply.cp_loss.unwrap_or_else(|| cp_loss(before, after, color));
                    let quality = classify_by_win_chance_drop(before, after, color);
                    let chance = ply
                        .win_chance_after
                        .unwrap_or_else(|| win_chance(normalized_cp(after, color)));
                    peak_win_chance = Some(peak_win_chance.map_or(chance, |peak| peak.max(chance)));
                    final_win_chance = Some(chance);
                    worst_loss_cp = worst_loss_cp.max(loss);

                    let role = if ply.piece.is_empty() {
                        "pawn".to_string()
                    } else {
                        ply.piece.clone()
                    };
                    let entry = piece_acc.entry(role.clone()).or_default();
                    entry.moves += 1;
                    entry.cp_loss_sum += loss;
                    entry.losses.push(loss);
                    match quality {
                        Some("inaccuracy") => entry.inaccuracies += 1,
                        Some("mistake") => entry.mistakes += 1,
                        Some("blunder") => entry.blunders += 1,
                        _ => {}
                    }

                    let is_error = matches!(quality, Some("mistake" | "blunder"));
                    let move_accuracy = ply
                        .accuracy
                        .unwrap_or_else(|| accuracy(before, after, color));
                    let phase = phase_index_for_ply(ply.ply);

                    let piece_phase = piece_phase_acc
                        .entry(format!("{}|{}", role, phase_key(ply.ply)))
                        .or_default();
                    piece_phase.acc_sum += move_accuracy;
                    piece_phase.acpl_sum += loss;
                    piece_phase.count += 1;
                    if is_error {
                        piece_phase.errors += 1;
                    }

                    let win_before = win_chance(normalized_cp(before, color));
                    let eval_state = if win_before >= 65.0 {
                        0
                    } else if win_before <= 35.0 {
                        2
                    } else {
                        1
                    };
                    eval_state_acc[eval_state].acc_sum += move_accuracy;
                    eval_state_acc[eval_state].acpl_sum += loss;
                    eval_state_acc[eval_state].count += 1;
                    if is_error {
                        eval_state_acc[eval_state].errors += 1;
                    }

                    let color_phase = color_phase_acc
                        .entry(format!("{}|{}", color_name, phase_key(ply.ply)))
                        .or_default();
                    color_phase.acc_sum += move_accuracy;
                    color_phase.acpl_sum += loss;
                    color_phase.count += 1;

                    if let Some(prev_error) = prev_move_error {
                        if prev_error {
                            after_error_moves += 1;
                            if is_error {
                                after_error_errors += 1;
                            }
                        } else {
                            after_good_moves += 1;
                            if is_error {
                                after_good_errors += 1;
                            }
                        }
                    }
                    prev_move_error = Some(is_error);

                    let prev_clock = if is_white {
                        prev_white_clock
                    } else {
                        prev_black_clock
                    };
                    let opponent_clock = if is_white {
                        prev_black_clock
                    } else {
                        prev_white_clock
                    };
                    if let Some(clock) = ply.clock_sec {
                        let clock_pct = clock_percent(player_start, clock);
                        min_clock_pct =
                            Some(min_clock_pct.map_or(clock_pct, |min| min.min(clock_pct)));
                        if clock_pct < 30.0 {
                            moves_below_30_pct += 1;
                        }
                        if clock_pct < 10.0 {
                            moves_below_10_pct += 1;
                        }
                        if let Some(opponent) = opponent_clock {
                            clock_diff_sum += clock_pct - clock_percent(opponent_start, opponent);
                            clock_diff_count += 1;
                            pressure_samples.push((
                                clock_percent(opponent_start, opponent),
                                is_error,
                                move_accuracy,
                            ));
                        }
                        match (ply.ply + 1) / 2 {
                            20 => clock_at_20_pct = Some(clock_pct),
                            30 => clock_at_30_pct = Some(clock_pct),
                            40 => clock_at_40_pct = Some(clock_pct),
                            _ => {}
                        }
                    }
                    if let (Some(clock), Some(prev)) = (ply.clock_sec, prev_clock) {
                        let spent = prev - clock;
                        if (0.0..600.0).contains(&spent) {
                            phase_time_acc[phase].0 += spent;
                            phase_time_acc[phase].1 += 1;
                            think_samples.push((spent, loss));
                        }
                    }
                    if let Some(clock) = ply.clock_sec {
                        if is_white {
                            prev_white_clock = Some(clock);
                        } else {
                            prev_black_clock = Some(clock);
                        }
                    }

                    move_samples.push((
                        game_samples.len() as u32,
                        (ply.ply + 1) / 2,
                        phase_key(ply.ply).to_string(),
                        loss,
                        ply.clock_sec,
                        role.clone(),
                        is_error,
                    ));
                    if let Some(square) = &ply.to_square {
                        let stat = square_acc.entry(square.clone()).or_default();
                        stat.moves += 1;
                        stat.loss_sum += loss;
                        if is_error {
                            stat.errors += 1;
                        }
                    }
                    if let Some(clock) = ply.clock_sec {
                        let clock_pct = clock_percent(player_start, clock);
                        clock_samples.push((clock_pct, loss, is_error));
                        clock_accuracy_samples.push((clock_pct, is_error, move_accuracy));
                    }
                }
            }
            if ply.color != color_name {
                if let Some(clock) = ply.clock_sec {
                    if ply.color == "white" {
                        prev_white_clock = Some(clock);
                    } else {
                        prev_black_clock = Some(clock);
                    }
                }
            }
            prev_eval = eval_after;
        }

        if let Some(position) = &replay {
            let endgame = endgame_type_of(position);
            let record = endgame_map.entry(endgame).or_default();
            record.games += 1;
            match outcome {
                Some("win") => record.wins += 1,
                Some("draw") => record.draws += 1,
                Some("loss") => record.losses += 1,
                _ => {}
            }
        }

        let first_ply = plies.iter().find(|ply| ply.color == color_name);
        if let Some(first) = first_ply {
            let entry = first_move_map.entry(first.san.clone()).or_default();
            entry.games += 1;
            match outcome {
                Some("win") => entry.wins += 1,
                Some("draw") => entry.draws += 1,
                Some("loss") => entry.losses += 1,
                _ => {}
            }
        }

        let is_analyzed = summary.accuracy.is_some() && summary.acpl.is_some();
        if let (true, Some(side_accuracy), Some(side_acpl)) =
            (is_analyzed, summary.accuracy, summary.acpl)
        {
            analyzed_games += 1;
            game_trend.push(GameTrendPoint {
                index: game_trend.len() as u32 + 1,
                date: game.date.clone().unwrap_or_default(),
                opponent: if is_white {
                    if game.black.is_empty() {
                        "?".to_string()
                    } else {
                        game.black.clone()
                    }
                } else if game.white.is_empty() {
                    "?".to_string()
                } else {
                    game.white.clone()
                },
                color: if is_white { "W" } else { "B" }.to_string(),
                accuracy: side_accuracy,
                acpl: side_acpl,
            });
            if is_white {
                white_analyzed += 1;
                white_acc_sum += side_accuracy;
                white_acpl_sum += side_acpl;
            } else {
                black_analyzed += 1;
                black_acc_sum += side_accuracy;
                black_acpl_sum += side_acpl;
            }
            for phase in 0..3 {
                if let (Some(acc), Some(acpl)) =
                    (summary.phases[phase].accuracy, summary.phases[phase].acpl)
                {
                    phase_acc[phase].accuracy_sum += acc * summary.phases[phase].move_count as f64;
                    phase_acc[phase].acpl_sum += acpl * summary.phases[phase].move_count as f64;
                    phase_acc[phase].count += summary.phases[phase].move_count;
                }
            }
        }

        let opponent_name = if is_white { &game.black } else { &game.white };
        let opponent_name = opponent_name.trim();
        if !opponent_name.is_empty() {
            let entry = head_to_head_map
                .entry(opponent_name.to_string())
                .or_default();
            entry.games += 1;
            match outcome {
                Some("win") => entry.wins += 1,
                Some("draw") => entry.draws += 1,
                Some("loss") => entry.losses += 1,
                _ => {}
            }
            if let (true, Some(side_accuracy)) = (is_analyzed, summary.accuracy) {
                entry.acc_sum += side_accuracy;
                entry.acc_games += 1;
            }
            if let Some(date) = &game.date {
                if entry.last_date.as_ref().map_or(true, |last| date > last) {
                    entry.last_date = Some(date.clone());
                }
            }
        }

        let opening = opening_label(game);
        if let Some((key, eco, name)) = &opening {
            let acc = opening_map
                .entry(key.clone())
                .or_insert_with(|| OpeningAcc {
                    eco: eco.clone(),
                    name: name.clone(),
                    ..Default::default()
                });
            acc.games += 1;
            match outcome {
                Some("win") => acc.wins += 1,
                Some("draw") => acc.draws += 1,
                Some("loss") => acc.losses += 1,
                _ => {}
            }
            if let (true, Some(side_accuracy)) = (is_analyzed, summary.accuracy) {
                acc.analyzed_games += 1;
                acc.acc_sum += side_accuracy;
            }
        }

        if let Some(key) = position_key_at_ply8 {
            let cluster = transposition_map.entry(key).or_default();
            cluster.games += 1;
            cluster.openings.insert(
                opening
                    .as_ref()
                    .map(|o| o.0.clone())
                    .unwrap_or_else(|| "Unlabeled".to_string()),
            );
            match outcome {
                Some("win") => cluster.wins += 1,
                Some("draw") => cluster.draws += 1,
                Some("loss") => cluster.losses += 1,
                _ => {}
            }
        }

        game_samples.push(Sample {
            index: game_samples.len() as u32,
            date: game.date.clone().unwrap_or_default(),
            color: color_name.to_string(),
            speed,
            termination,
            opening: opening.as_ref().map(|o| o.0.clone()),
            first_move: first_ply.map(|ply| ply.san.clone()),
            opponent_elo: opponent_elo.filter(|elo| *elo > 0),
            outcome: outcome.map(str::to_string),
            accuracy: if is_analyzed { summary.accuracy } else { None },
            acpl: if is_analyzed { summary.acpl } else { None },
            blunders: summary.counts.blunder,
            mistakes: summary.counts.mistake,
            misses: summary.counts.miss,
            fast_share: if clock_moves > 0 {
                Some(fast_moves as f64 / clock_moves as f64)
            } else {
                None
            },
            peak_win_chance: peak_win_chance.map(round1),
            final_win_chance: final_win_chance.map(round1),
            worst_loss_cp: round1(worst_loss_cp),
            phase_accuracy: phase_values(&summary.phases, |phase| phase.accuracy),
            phase_acpl: phase_values(&summary.phases, |phase| phase.acpl),
            plies: plies.len() as u32,
            player_elo: player_elo.filter(|elo| *elo > 0),
            opponent_accuracy: opponent_summary.accuracy,
            opponent_acpl: opponent_summary.acpl,
            accuracy_diff: match (summary.accuracy, opponent_summary.accuracy) {
                (Some(player), Some(opponent)) => Some(round1(player - opponent)),
                _ => None,
            },
            expected_score: match (player_elo, opponent_elo) {
                (Some(player), Some(opponent)) if player > 0 && opponent > 0 => {
                    Some(round3(expected_score(player as f64, opponent as f64)))
                }
                _ => None,
            },
            player_errors: summary.counts.mistake + summary.counts.blunder + summary.counts.miss,
            opponent_errors: opponent_summary.counts.mistake
                + opponent_summary.counts.blunder
                + opponent_summary.counts.miss,
            avg_clock_diff_pct: if clock_diff_count > 0 {
                Some(round1(clock_diff_sum / clock_diff_count as f64))
            } else {
                None
            },
            min_clock_pct: min_clock_pct.map(round1),
            final_clock: (if is_white { final_white } else { final_black }).map(round1),
            avg_spent: if clock_moves > 0 {
                Some(round1(clock_spent / clock_moves as f64))
            } else {
                None
            },
            moves_below_30_pct,
            moves_below_10_pct,
            clock_at_20_pct: clock_at_20_pct.map(round1),
            clock_at_30_pct: clock_at_30_pct.map(round1),
            clock_at_40_pct: clock_at_40_pct.map(round1),
            weekday: date_weekday(game.date.as_deref()),
            hour: date_hour(game.time.as_deref()),
            event: non_empty(&game.event),
            site: non_empty(&game.site),
            round: game.round.as_deref().and_then(non_empty),
        });
    }

    let decided = wins + draws + losses;
    let score_pct = if decided > 0 {
        round1(((wins as f64 + draws as f64 * 0.5) / decided as f64) * 100.0)
    } else {
        0.0
    };

    let avg_accuracy = if analyzed_games > 0 {
        Some(round1(
            (white_acc_sum + black_acc_sum) / analyzed_games as f64,
        ))
    } else {
        None
    };
    let white_accuracy = if white_analyzed > 0 {
        Some(round1(white_acc_sum / white_analyzed as f64))
    } else {
        None
    };
    let black_accuracy = if black_analyzed > 0 {
        Some(round1(black_acc_sum / black_analyzed as f64))
    } else {
        None
    };
    let avg_acpl = if analyzed_games > 0 {
        Some(round1(
            (white_acpl_sum + black_acpl_sum) / analyzed_games as f64,
        ))
    } else {
        None
    };
    let white_acpl = if white_analyzed > 0 {
        Some(round1(white_acpl_sum / white_analyzed as f64))
    } else {
        None
    };
    let black_acpl = if black_analyzed > 0 {
        Some(round1(black_acpl_sum / black_analyzed as f64))
    } else {
        None
    };

    let avg_opponent_elo = if opponent_elo_count > 0 {
        Some((opponent_elo_sum as f64 / opponent_elo_count as f64).round() as i32)
    } else {
        None
    };
    let performance = if decided > 0 {
        avg_opponent_elo.map(|elo| performance_rating(elo as f64, score_pct))
    } else {
        None
    };

    let mut longest_win_streak = 0i32;
    let mut longest_loss_streak = 0i32;
    let mut streak_run = 0i32;
    for outcome in outcomes.iter().rev() {
        match *outcome {
            "win" => {
                streak_run = if streak_run > 0 { streak_run + 1 } else { 1 };
                longest_win_streak = longest_win_streak.max(streak_run);
            }
            "loss" => {
                streak_run = if streak_run < 0 { streak_run - 1 } else { -1 };
                longest_loss_streak = longest_loss_streak.max(-streak_run);
            }
            _ => streak_run = 0,
        }
    }
    let mut current_streak = 0i32;
    for outcome in outcomes.iter().rev() {
        if *outcome == "draw" {
            break;
        }
        if current_streak == 0 {
            current_streak = if *outcome == "win" { 1 } else { -1 };
        } else if current_streak > 0 && *outcome == "win" {
            current_streak += 1;
        } else if current_streak < 0 && *outcome == "loss" {
            current_streak -= 1;
        } else {
            break;
        }
    }

    let mut terminations: Vec<(String, u32)> = termination_map.into_iter().collect();
    terminations.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let terminations_json: Vec<Value> = terminations
        .into_iter()
        .map(|(key, count)| json!({ "key": key, "count": count }))
        .collect();

    let time_management: Value = if time_move_count > 0 {
        json!({
            "moves": time_move_count,
            "avgMoveSeconds": round1(time_spent_sum / time_move_count as f64),
            "fastMoves": time_fast_moves,
            "finalWhiteSec": if final_white_count > 0 { json!((final_white_sum / final_white_count as f64).round() as i32) } else { Value::Null },
            "finalBlackSec": if final_black_count > 0 { json!((final_black_sum / final_black_count as f64).round() as i32) } else { Value::Null },
        })
    } else {
        Value::Null
    };

    let white_performance = if white_opp_count > 0
        && white_record.wins + white_record.draws + white_record.losses > 0
    {
        Some(performance_rating(
            (white_opp_sum as f64 / white_opp_count as f64).round(),
            record_score_pct(white_record),
        ))
    } else {
        None
    };
    let black_performance = if black_opp_count > 0
        && black_record.wins + black_record.draws + black_record.losses > 0
    {
        Some(performance_rating(
            (black_opp_sum as f64 / black_opp_count as f64).round(),
            record_score_pct(black_record),
        ))
    } else {
        None
    };

    let mut speed_rows: Vec<(String, SideRecord)> = speed_map.into_iter().collect();
    speed_rows.sort_by(|a, b| {
        let total = |record: &SideRecord| record.wins + record.draws + record.losses;
        total(&b.1).cmp(&total(&a.1)).then_with(|| a.0.cmp(&b.0))
    });
    let speed_records: Vec<Value> = speed_rows
        .into_iter()
        .map(|(speed, record)| json!({ "speed": speed, "record": record }))
        .collect();

    let mut first_move_rows: Vec<(String, MoveRecord)> = first_move_map.into_iter().collect();
    first_move_rows.sort_by(|a, b| {
        let score = |entry: &MoveRecord| {
            let decided = entry.wins + entry.draws + entry.losses;
            if decided > 0 {
                round1(((entry.wins as f64 + entry.draws as f64 * 0.5) / decided as f64) * 100.0)
            } else {
                0.0
            }
        };
        b.1.games.cmp(&a.1.games).then_with(|| {
            score(&b.1)
                .partial_cmp(&score(&a.1))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    let first_moves: Vec<Value> = first_move_rows
        .into_iter()
        .map(|(key, entry)| {
            let decided = entry.wins + entry.draws + entry.losses;
            json!({
                "move": key,
                "games": entry.games,
                "wins": entry.wins,
                "draws": entry.draws,
                "losses": entry.losses,
                "scorePct": if decided > 0 { round1(((entry.wins as f64 + entry.draws as f64 * 0.5) / decided as f64) * 100.0) } else { 0.0 },
            })
        })
        .collect();

    let game_length: Value = if length_count > 0 {
        json!({
            "avgPlies": (length_sum as f64 / length_count as f64).round() as u32,
            "avgWinPlies": if win_ply_count > 0 { json!((win_ply_sum as f64 / win_ply_count as f64).round() as u32) } else { Value::Null },
            "avgLossPlies": if loss_ply_count > 0 { json!((loss_ply_sum as f64 / loss_ply_count as f64).round() as u32) } else { Value::Null },
        })
    } else {
        Value::Null
    };

    let phases = json!({
        "opening": finalize_phase(phase_acc[0]),
        "middlegame": finalize_phase(phase_acc[1]),
        "endgame": finalize_phase(phase_acc[2]),
    });
    let phases_opening_accuracy = finalize_phase(phase_acc[0]).accuracy;
    let phases_middlegame_accuracy = finalize_phase(phase_acc[1]).accuracy;
    let phases_endgame_accuracy = finalize_phase(phase_acc[2]).accuracy;

    #[derive(Clone)]
    struct OpeningRow {
        key: String,
        eco: Option<String>,
        name: Option<String>,
        games: u32,
        wins: u32,
        draws: u32,
        losses: u32,
        score_pct: f64,
        analyzed_games: u32,
        avg_accuracy: Option<f64>,
    }
    let mut opening_rows: Vec<OpeningRow> = opening_map
        .into_iter()
        .map(|(key, opening)| {
            let decided = opening.wins + opening.draws + opening.losses;
            OpeningRow {
                key,
                eco: opening.eco,
                name: opening.name,
                games: opening.games,
                wins: opening.wins,
                draws: opening.draws,
                losses: opening.losses,
                score_pct: if decided > 0 {
                    round1(
                        ((opening.wins as f64 + opening.draws as f64 * 0.5) / decided as f64)
                            * 100.0,
                    )
                } else {
                    0.0
                },
                analyzed_games: opening.analyzed_games,
                avg_accuracy: if opening.analyzed_games > 0 {
                    Some(round1(opening.acc_sum / opening.analyzed_games as f64))
                } else {
                    None
                },
            }
        })
        .collect();
    opening_rows.sort_by(|a, b| {
        b.games.cmp(&a.games).then_with(|| {
            b.score_pct
                .partial_cmp(&a.score_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    let opening_json = |opening: &OpeningRow| {
        json!({
            "key": opening.key,
            "eco": opening.eco,
            "name": opening.name,
            "games": opening.games,
            "wins": opening.wins,
            "draws": opening.draws,
            "losses": opening.losses,
            "scorePct": opening.score_pct,
            "analyzedGames": opening.analyzed_games,
            "avgAccuracy": opening.avg_accuracy,
        })
    };
    let openings: Vec<Value> = opening_rows
        .iter()
        .map(|opening| opening_json(opening))
        .collect();
    let frequent: Vec<&OpeningRow> = opening_rows
        .iter()
        .filter(|opening| opening.games >= 2)
        .collect();
    let ranking_pool: Vec<&OpeningRow> = if frequent.len() >= 2 {
        frequent
    } else {
        opening_rows.iter().collect()
    };
    let mut best_pool = ranking_pool.clone();
    best_pool.sort_by(|a, b| {
        b.score_pct
            .partial_cmp(&a.score_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                (b.avg_accuracy.unwrap_or(-1.0))
                    .partial_cmp(&(a.avg_accuracy.unwrap_or(-1.0)))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| b.games.cmp(&a.games))
    });
    let best_openings: Vec<Value> = best_pool
        .iter()
        .take(3)
        .map(|opening| opening_json(opening))
        .collect();
    let mut worst_pool = ranking_pool;
    worst_pool.sort_by(|a, b| {
        a.score_pct
            .partial_cmp(&b.score_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                (a.avg_accuracy.unwrap_or(101.0))
                    .partial_cmp(&(b.avg_accuracy.unwrap_or(101.0)))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| b.games.cmp(&a.games))
    });
    let worst_openings: Vec<Value> = worst_pool
        .iter()
        .take(3)
        .map(|opening| opening_json(opening))
        .collect();

    let rating = build_rating_curve(&rating_games);
    let rating_curve = rating.curve;
    let estimated_rating = rating.estimated_rating;

    let analyzed_samples: Vec<&Sample> = game_samples
        .iter()
        .filter(|sample| sample.accuracy.is_some())
        .collect();

    let mut trends: Vec<TrendStat> = Vec::new();
    let accuracy_points: Vec<(f64, f64)> = analyzed_samples
        .iter()
        .map(|sample| (sample.index as f64, sample.accuracy.unwrap()))
        .collect();
    if let Some(trend) = linear_trend("Accuracy over games", "pts/game", &accuracy_points) {
        trends.push(trend);
    }
    let accuracy_rating_points: Vec<(f64, f64)> = analyzed_samples
        .iter()
        .filter_map(|sample| {
            sample
                .opponent_elo
                .map(|elo| (elo as f64 / 100.0, sample.accuracy.unwrap()))
        })
        .collect();
    if let Some(trend) = linear_trend(
        "Accuracy vs opponent rating",
        "pts/100 Elo",
        &accuracy_rating_points,
    ) {
        trends.push(trend);
    }
    let clock_points: Vec<(f64, f64)> = clock_samples
        .iter()
        .map(|sample| (sample.0, sample.1))
        .collect();
    if let Some(trend) = linear_trend("Centipawn loss vs clock", "cp/%", &clock_points) {
        trends.push(trend);
    }
    let score_rating_points: Vec<(f64, f64)> = game_samples
        .iter()
        .filter_map(|sample| {
            let outcome = sample.outcome.as_deref()?;
            let elo = sample.opponent_elo?;
            Some((
                elo as f64 / 100.0,
                if outcome == "win" {
                    1.0
                } else if outcome == "draw" {
                    0.5
                } else {
                    0.0
                },
            ))
        })
        .collect();
    if let Some(trend) = linear_trend(
        "Score vs opponent rating",
        "score/100 Elo",
        &score_rating_points,
    ) {
        trends.push(trend);
    }
    trends.sort_by(|a, b| {
        b.t.abs()
            .partial_cmp(&a.t.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut piece_errors: Vec<Value> = piece_acc
        .iter()
        .map(|(role, entry)| {
            json!({
                "role": role,
                "moves": entry.moves,
                "inaccuracies": entry.inaccuracies,
                "mistakes": entry.mistakes,
                "blunders": entry.blunders,
                "avgLossCp": if entry.moves > 0 { round1(entry.cp_loss_sum / entry.moves as f64) } else { 0.0 },
            })
        })
        .collect();
    piece_errors.sort_by(|a, b| {
        b.get("moves")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .cmp(&a.get("moves").and_then(Value::as_u64).unwrap_or(0))
    });

    let (time_pressure, lowest_losses, rest_losses) = build_time_pressure(&clock_samples);
    let move_timeline = build_move_timeline(&move_samples);

    let mut square_errors: Vec<Value> = square_acc
        .into_iter()
        .map(|(square, stat)| {
            json!({
                "square": square,
                "moves": stat.moves,
                "errors": stat.errors,
                "avgLossCp": if stat.moves > 0 { round1(stat.loss_sum / stat.moves as f64) } else { 0.0 },
            })
        })
        .collect();
    square_errors.sort_by(|a, b| {
        let loss = |value: &Value| {
            value
                .get("avgLossCp")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        let errors = |value: &Value| value.get("errors").and_then(Value::as_u64).unwrap_or(0);
        loss(b)
            .partial_cmp(&loss(a))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| errors(b).cmp(&errors(a)))
    });

    let mut transposition_rows: Vec<(String, TranspositionAcc)> = transposition_map
        .into_iter()
        .filter(|(_, cluster)| cluster.openings.len() > 1 && cluster.games > 1)
        .collect();
    transposition_rows.sort_by(|a, b| b.1.games.cmp(&a.1.games));
    let transpositions: Vec<Value> = transposition_rows
        .into_iter()
        .take(10)
        .map(|(key, cluster)| {
            let decided = cluster.wins + cluster.draws + cluster.losses;
            let mut openings: Vec<String> = cluster.openings.into_iter().collect();
            openings.sort();
            openings.truncate(5);
            json!({
                "key": key,
                "games": cluster.games,
                "openings": openings,
                "scorePct": if decided > 0 { round1(((cluster.wins as f64 + cluster.draws as f64 * 0.5) / decided as f64) * 100.0) } else { 0.0 },
            })
        })
        .collect();

    let mut piece_phases: Vec<Value> = piece_phase_acc
        .into_iter()
        .map(|(key, entry)| {
            let mut parts = key.split('|');
            let piece = parts.next().unwrap_or("pawn");
            let phase = parts.next().unwrap_or("opening");
            json!({
                "piece": piece,
                "phase": phase,
                "moves": entry.count,
                "accuracy": if entry.count > 0 { json!(round1(entry.acc_sum / entry.count as f64)) } else { Value::Null },
                "acpl": if entry.count > 0 { json!(round1(entry.acpl_sum / entry.count as f64)) } else { Value::Null },
                "errorRate": if entry.count > 0 { round1((entry.errors as f64 / entry.count as f64) * 100.0) } else { 0.0 },
            })
        })
        .collect();
    piece_phases.sort_by(|a, b| {
        let piece = |value: &Value| {
            value
                .get("piece")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let phase = |value: &Value| {
            value
                .get("phase")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        piece(a)
            .cmp(&piece(b))
            .then_with(|| phase_index(&phase(a)).cmp(&phase_index(&phase(b))))
    });

    let eval_states: Vec<Value> = ["winning", "equal", "losing"]
        .iter()
        .enumerate()
        .map(|(index, state)| {
            let entry = &eval_state_acc[index];
            json!({
                "state": state,
                "moves": entry.count,
                "accuracy": if entry.count > 0 { json!(round1(entry.acc_sum / entry.count as f64)) } else { Value::Null },
                "acpl": if entry.count > 0 { json!(round1(entry.acpl_sum / entry.count as f64)) } else { Value::Null },
                "errorRate": if entry.count > 0 { round1((entry.errors as f64 / entry.count as f64) * 100.0) } else { 0.0 },
            })
        })
        .collect();

    let mut color_phases: Vec<Value> = color_phase_acc
        .into_iter()
        .map(|(key, entry)| {
            let mut parts = key.split('|');
            let color = parts.next().unwrap_or("white");
            let phase = parts.next().unwrap_or("opening");
            json!({
                "color": color,
                "phase": phase,
                "moves": entry.count,
                "accuracy": if entry.count > 0 { json!(round1(entry.acc_sum / entry.count as f64)) } else { Value::Null },
                "acpl": if entry.count > 0 { json!(round1(entry.acpl_sum / entry.count as f64)) } else { Value::Null },
            })
        })
        .collect();
    color_phases.sort_by(|a, b| {
        let color = |value: &Value| {
            value
                .get("color")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let phase = |value: &Value| {
            value
                .get("phase")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        color(a)
            .cmp(&color(b))
            .then_with(|| phase_index(&phase(a)).cmp(&phase_index(&phase(b))))
    });

    let rating_band_of = rating_slot_resolver(&game_samples);
    let mut rating_band_map: HashMap<String, (u32, f64, f64, u32, f64, u32)> = HashMap::new();
    for sample in &game_samples {
        let Some(band) = rating_band_of(sample.opponent_elo) else {
            continue;
        };
        let entry = rating_band_map.entry(band).or_default();
        entry.0 += 1;
        if let Some(outcome) = &sample.outcome {
            entry.1 += if outcome == "win" {
                1.0
            } else if outcome == "draw" {
                0.5
            } else {
                0.0
            };
        }
        if let Some(accuracy) = sample.accuracy {
            entry.2 += accuracy;
            entry.3 += 1;
        }
        if let Some(acpl) = sample.acpl {
            entry.4 += acpl;
            entry.5 += 1;
        }
    }
    let mut rating_bands: Vec<Value> = rating_band_map
        .into_iter()
        .map(|(band, entry)| {
            json!({
                "band": band,
                "games": entry.0,
                "analyzedGames": entry.3,
                "scorePct": if entry.0 > 0 { round1((entry.1 / entry.0 as f64) * 100.0) } else { 0.0 },
                "accuracy": if entry.3 > 0 { json!(round1(entry.2 / entry.3 as f64)) } else { Value::Null },
                "acpl": if entry.5 > 0 { json!(round1(entry.4 / entry.5 as f64)) } else { Value::Null },
            })
        })
        .collect();
    rating_bands.sort_by(|a, b| {
        let low = |value: &Value| {
            value
                .get("band")
                .and_then(Value::as_str)
                .unwrap_or("0")
                .split('–')
                .next()
                .unwrap_or("0")
                .parse::<f64>()
                .unwrap_or(0.0)
        };
        low(a)
            .partial_cmp(&low(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let by_result: Vec<Value> = ["win", "draw", "loss"]
        .iter()
        .map(|result| {
            let items: Vec<&Sample> = game_samples
                .iter()
                .filter(|sample| sample.outcome.as_deref() == Some(*result))
                .collect();
            let accuracies: Vec<f64> = items.iter().filter_map(|sample| sample.accuracy).collect();
            let acpls: Vec<f64> = items.iter().filter_map(|sample| sample.acpl).collect();
            json!({
                "result": result,
                "games": items.len(),
                "accuracy": if accuracies.is_empty() { Value::Null } else { json!(round1(mean(&accuracies))) },
                "acpl": if acpls.is_empty() { Value::Null } else { json!(round1(mean(&acpls))) },
            })
        })
        .collect();

    let mut chronological: Vec<&Sample> = game_samples.iter().collect();
    chronological.reverse();
    let mut after_win = Vec::new();
    let mut after_draw = Vec::new();
    let mut after_loss = Vec::new();
    for pair in chronological.windows(2) {
        let previous = pair[0];
        let current = pair[1];
        let Some(outcome) = previous.outcome.as_deref() else {
            continue;
        };
        let Some(accuracy) = current.accuracy else {
            continue;
        };
        match outcome {
            "win" => after_win.push(accuracy),
            "draw" => after_draw.push(accuracy),
            _ => after_loss.push(accuracy),
        }
    }
    let tilt_accuracy = json!({
        "afterWin": if after_win.is_empty() { Value::Null } else { json!(round1(mean(&after_win))) },
        "afterDraw": if after_draw.is_empty() { Value::Null } else { json!(round1(mean(&after_draw))) },
        "afterLoss": if after_loss.is_empty() { Value::Null } else { json!(round1(mean(&after_loss))) },
    });

    let error_clustering = json!({
        "afterError": if after_error_moves > 0 { json!(round1((after_error_errors as f64 / after_error_moves as f64) * 100.0)) } else { Value::Null },
        "afterGood": if after_good_moves > 0 { json!(round1((after_good_errors as f64 / after_good_moves as f64) * 100.0)) } else { Value::Null },
    });

    let phase_times: Vec<Value> = (0..3)
        .filter(|index| phase_time_acc[*index].1 > 0)
        .map(|index| {
            let phase = ["opening", "middlegame", "endgame"][index];
            json!({
                "phase": phase,
                "moves": phase_time_acc[index].1,
                "avgSeconds": round1(phase_time_acc[index].0 / phase_time_acc[index].1 as f64),
            })
        })
        .collect();

    let mut endgame_rows: Vec<(String, MoveRecord)> = endgame_map.into_iter().collect();
    endgame_rows.sort_by(|a, b| b.1.games.cmp(&a.1.games));
    let endgame_types: Vec<Value> = endgame_rows
        .into_iter()
        .take(8)
        .map(|(kind, record)| {
            let decided = record.wins + record.draws + record.losses;
            json!({
                "type": kind,
                "games": record.games,
                "wins": record.wins,
                "draws": record.draws,
                "losses": record.losses,
                "scorePct": if decided > 0 { round1(((record.wins as f64 + record.draws as f64 * 0.5) / decided as f64) * 100.0) } else { 0.0 },
            })
        })
        .collect();

    let mut head_rows: Vec<(String, HeadToHeadAcc)> = head_to_head_map.into_iter().collect();
    head_rows.sort_by(|a, b| {
        let score = |entry: &HeadToHeadAcc| {
            let decided = entry.wins + entry.draws + entry.losses;
            if decided > 0 {
                round1(((entry.wins as f64 + entry.draws as f64 * 0.5) / decided as f64) * 100.0)
            } else {
                0.0
            }
        };
        b.1.games.cmp(&a.1.games).then_with(|| {
            score(&b.1)
                .partial_cmp(&score(&a.1))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    let head_to_head: Vec<Value> = head_rows
        .into_iter()
        .take(10)
        .map(|(opponent, entry)| {
            let decided = entry.wins + entry.draws + entry.losses;
            json!({
                "opponent": opponent,
                "games": entry.games,
                "wins": entry.wins,
                "draws": entry.draws,
                "losses": entry.losses,
                "scorePct": if decided > 0 { round1(((entry.wins as f64 + entry.draws as f64 * 0.5) / decided as f64) * 100.0) } else { 0.0 },
                "accuracy": if entry.acc_games > 0 { json!(round1(entry.acc_sum / entry.acc_games as f64)) } else { Value::Null },
                "lastDate": entry.last_date,
            })
        })
        .collect();

    let mut opening_band_map: HashMap<String, OpeningBandAcc> = HashMap::new();
    for sample in &game_samples {
        let (Some(opening), Some(elo)) = (&sample.opening, sample.opponent_elo) else {
            continue;
        };
        let Some(band) = rating_band_of(Some(elo)) else {
            continue;
        };
        let key = format!("{opening}|{band}");
        let entry = opening_band_map
            .entry(key)
            .or_insert_with(|| OpeningBandAcc {
                opening: opening.clone(),
                band,
                ..Default::default()
            });
        entry.games += 1;
        if let Some(outcome) = &sample.outcome {
            entry.score += if outcome == "win" {
                1.0
            } else if outcome == "draw" {
                0.5
            } else {
                0.0
            };
        }
        if let Some(accuracy) = sample.accuracy {
            entry.acc_sum += accuracy;
            entry.acc_games += 1;
        }
    }
    let mut opening_rating: Vec<OpeningBandAcc> = opening_band_map
        .into_values()
        .filter(|entry| entry.games >= 2)
        .collect();
    opening_rating.sort_by(|a, b| b.games.cmp(&a.games));
    let opening_rating: Vec<Value> = opening_rating
        .into_iter()
        .take(12)
        .map(|entry| {
            json!({
                "opening": entry.opening,
                "band": entry.band,
                "games": entry.games,
                "scorePct": round1((entry.score / entry.games as f64) * 100.0),
                "accuracy": if entry.acc_games > 0 { json!(round1(entry.acc_sum / entry.acc_games as f64)) } else { Value::Null },
            })
        })
        .collect();

    let mut winning_games = 0u32;
    let mut won_winning = 0u32;
    let mut losing_games = 0u32;
    let mut saved_losing = 0u32;
    for sample in &game_samples {
        if let Some(peak) = sample.peak_win_chance {
            if peak >= 70.0 {
                winning_games += 1;
                if sample.outcome.as_deref() == Some("win") {
                    won_winning += 1;
                }
            }
        }
        if let Some(final_chance) = sample.final_win_chance {
            if final_chance <= 30.0 {
                losing_games += 1;
                if sample.outcome.as_deref() != Some("loss") {
                    saved_losing += 1;
                }
            }
        }
    }
    let conversion = json!({
        "winningGames": winning_games,
        "wonWinning": won_winning,
        "losingGames": losing_games,
        "savedLosing": saved_losing,
    });

    let clamp100 = |value: f64| value.round().clamp(0.0, 100.0);
    let accuracy_values: Vec<f64> = analyzed_samples
        .iter()
        .map(|sample| sample.accuracy.unwrap())
        .collect();
    let accuracy_spread = if accuracy_values.len() >= 2 {
        sample_variance(&accuracy_values, mean(&accuracy_values)).sqrt()
    } else {
        0.0
    };
    let total_tagged: u32 = move_counts.brilliant
        + move_counts.good
        + move_counts.interesting
        + move_counts.inaccuracy
        + move_counts.mistake
        + move_counts.blunder
        + move_counts.miss;
    let clean_share = if total_tagged > 0 {
        Some(
            ((move_counts.good + move_counts.brilliant + move_counts.interesting) as f64
                / total_tagged as f64)
                * 100.0,
        )
    } else {
        None
    };
    let overall_loss = if move_samples.is_empty() {
        None
    } else {
        Some(mean(
            &move_samples
                .iter()
                .map(|sample| sample.3)
                .collect::<Vec<_>>(),
        ))
    };
    let lowest_clock_loss = time_pressure
        .first()
        .and_then(|bucket| bucket.get("avgLossCp").and_then(Value::as_f64));
    let time_management_score = match (lowest_clock_loss, overall_loss) {
        (Some(clock_loss), Some(overall)) => {
            Some(clamp100(100.0 - (clock_loss - overall).max(0.0) * 2.0))
        }
        _ => None,
    };
    let conversion_score = if winning_games > 0 {
        Some((won_winning as f64 / winning_games as f64) * 100.0)
    } else {
        None
    };

    let mut radar: Vec<Value> = Vec::new();
    let radar_entries = [
        ("opening", phases_opening_accuracy.unwrap_or(0.0)),
        ("middlegame", phases_middlegame_accuracy.unwrap_or(0.0)),
        ("endgame", phases_endgame_accuracy.unwrap_or(0.0)),
        ("tactics", clean_share.unwrap_or(0.0)),
        ("timeManagement", time_management_score.unwrap_or(0.0)),
        ("consistency", clamp100(100.0 - accuracy_spread * 4.0)),
        ("conversion", conversion_score.unwrap_or(0.0)),
    ];
    for (skill, value) in radar_entries {
        if value > 0.0 {
            radar.push(json!({ "skill": skill, "value": value }));
        }
    }

    let mut archetypes: Vec<&str> = Vec::new();
    if conversion_score.map_or(false, |score| score >= 70.0) {
        archetypes.push("converter");
    }
    if accuracy_spread > 7.0 {
        archetypes.push("streaky");
    }
    if phases_endgame_accuracy.unwrap_or(0.0) > phases_opening_accuracy.unwrap_or(0.0) + 5.0 {
        archetypes.push("endgameGrinder");
    }
    if phases_opening_accuracy.unwrap_or(0.0) > phases_endgame_accuracy.unwrap_or(0.0) + 5.0 {
        archetypes.push("openingExpert");
    }
    if time_management_score.map_or(false, |score| score < 50.0) {
        archetypes.push("timeScrambler");
    }
    if losing_games >= 3 && saved_losing as f64 / losing_games as f64 >= 0.5 {
        archetypes.push("clutchDefender");
    }

    let mut activity_map: HashMap<String, u32> = HashMap::new();
    for sample in &game_samples {
        if let Some(month) = activity_month(&sample.date) {
            *activity_map.entry(month).or_default() += 1;
        }
    }
    let mut activity: Vec<(String, u32)> = activity_map.into_iter().collect();
    activity.sort_by(|a, b| a.0.cmp(&b.0));
    let activity_json: Vec<Value> = activity
        .into_iter()
        .map(|(month, games)| json!({ "month": month, "games": games }))
        .collect();

    let mut observations: Vec<Observation> = Vec::new();
    struct Metric {
        label: &'static str,
        value: fn(&Sample) -> Option<f64>,
        format: fn(f64) -> String,
        higher_is_better: bool,
    }
    let metrics = [
        Metric {
            label: "Accuracy",
            value: |sample| sample.accuracy,
            format: accuracy_format,
            higher_is_better: true,
        },
        Metric {
            label: "Average centipawn loss",
            value: |sample| sample.acpl,
            format: number_format,
            higher_is_better: false,
        },
        Metric {
            label: "Blunders per game",
            value: |sample| Some(sample.blunders as f64),
            format: number_format,
            higher_is_better: false,
        },
        Metric {
            label: "Mistakes per game",
            value: |sample| Some(sample.mistakes as f64),
            format: number_format,
            higher_is_better: false,
        },
        Metric {
            label: "Missed wins per game",
            value: |sample| Some(sample.misses as f64),
            format: number_format,
            higher_is_better: false,
        },
        Metric {
            label: "Fast-move share",
            value: |sample| sample.fast_share,
            format: share_format,
            higher_is_better: false,
        },
        Metric {
            label: "Score",
            value: |sample| {
                sample.outcome.as_deref().map(|outcome| {
                    if outcome == "win" {
                        1.0
                    } else if outcome == "draw" {
                        0.5
                    } else {
                        0.0
                    }
                })
            },
            format: share_format,
            higher_is_better: true,
        },
    ];

    let mut elo_values: Vec<i32> = game_samples
        .iter()
        .filter_map(|sample| sample.opponent_elo)
        .collect();
    elo_values.sort_unstable();
    let median_elo = if elo_values.is_empty() {
        None
    } else {
        Some(elo_values[elo_values.len() / 2])
    };
    let midpoint = (game_samples.len() as f64 / 2.0).ceil() as usize;
    let total_samples = game_samples.len();

    let groupings: Vec<Box<dyn Fn(&Sample) -> Option<String>>> = vec![
        Box::new(|sample| {
            Some(
                if sample.color == "white" {
                    "White"
                } else {
                    "Black"
                }
                .to_string(),
            )
        }),
        Box::new(|sample| {
            if sample.speed != "unknown" {
                Some(sample.speed.clone())
            } else {
                None
            }
        }),
        Box::new(|sample| Some(sample.termination.clone())),
        Box::new(|sample| sample.opening.clone()),
        Box::new(|sample| sample.first_move.clone()),
        Box::new(move |sample| {
            let elo = sample.opponent_elo?;
            let median = median_elo?;
            Some(
                if elo >= median {
                    "Stronger opponents"
                } else {
                    "Weaker opponents"
                }
                .to_string(),
            )
        }),
        Box::new(move |sample| {
            if total_samples < 6 {
                return None;
            }
            Some(
                if (sample.index as usize) < midpoint {
                    "Earlier games"
                } else {
                    "Recent games"
                }
                .to_string(),
            )
        }),
    ];

    for grouping in &groupings {
        let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, sample) in game_samples.iter().enumerate() {
            if let Some(key) = grouping(sample) {
                groups.entry(key).or_default().push(index);
            }
        }
        if groups.len() < 2 {
            continue;
        }
        let group_names: Vec<String> = groups.keys().cloned().collect();
        for name in &group_names {
            let members = &groups[name.as_str()];
            for metric in &metrics {
                let slice: Vec<f64> = members
                    .iter()
                    .filter_map(|index| (metric.value)(&game_samples[*index]))
                    .collect();
                let rest: Vec<f64> = groups
                    .iter()
                    .filter(|(other, _)| *other != name)
                    .flat_map(|(_, indices)| indices.iter())
                    .filter_map(|index| (metric.value)(&game_samples[*index]))
                    .collect();
                if let Some(observation) = contrast_observation(
                    &format!("{} ({})", metric.label, name),
                    &slice,
                    &rest,
                    metric.format,
                    metric.higher_is_better,
                ) {
                    observations.push(observation);
                }
            }
        }
    }

    for (index, phase) in ["opening", "middlegame", "endgame"].iter().enumerate() {
        let values: Vec<f64> = game_samples
            .iter()
            .filter_map(|sample| match index {
                0 => sample.phase_accuracy.opening,
                1 => sample.phase_accuracy.middlegame,
                _ => sample.phase_accuracy.endgame,
            })
            .collect();
        let rest: Vec<f64> = (0..3)
            .filter(|other| other != &index)
            .flat_map(|other| {
                game_samples.iter().filter_map(move |sample| match other {
                    0 => sample.phase_accuracy.opening,
                    1 => sample.phase_accuracy.middlegame,
                    _ => sample.phase_accuracy.endgame,
                })
            })
            .collect();
        if let Some(observation) = contrast_observation(
            &format!("{} accuracy", ["Opening", "Middlegame", "Endgame"][index]),
            &values,
            &rest,
            accuracy_format,
            true,
        ) {
            observations.push(observation);
        }
        let _ = phase;
    }

    for (role, entry) in &piece_acc {
        let rest: Vec<f64> = piece_acc
            .iter()
            .filter(|(other, _)| *other != role)
            .flat_map(|(_, item)| item.losses.iter().copied())
            .collect();
        if let Some(observation) = contrast_observation(
            &format!("Average centipawn loss ({role})"),
            &entry.losses,
            &rest,
            number_format,
            false,
        ) {
            observations.push(observation);
        }
    }

    if let Some(observation) = contrast_observation(
        "Average centipawn loss (Lowest clock quartile)",
        &lowest_losses,
        &rest_losses,
        number_format,
        false,
    ) {
        observations.push(observation);
    }

    observations.sort_by(|a, b| {
        b.significance
            .abs()
            .partial_cmp(&a.significance.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut strength_observations: Vec<&Observation> = observations
        .iter()
        .filter(|observation| observation.effect > 0.0)
        .collect();
    strength_observations.sort_by(|a, b| {
        b.significance
            .partial_cmp(&a.significance)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let strengths: Vec<String> = strength_observations
        .into_iter()
        .take(MAX_OBSERVATIONS_PER_SIDE)
        .map(|observation| observation.text.clone())
        .collect();
    let mut weakness_observations: Vec<&Observation> = observations
        .iter()
        .filter(|observation| observation.effect < 0.0)
        .collect();
    weakness_observations.sort_by(|a, b| {
        a.significance
            .partial_cmp(&b.significance)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let weaknesses: Vec<String> = weakness_observations
        .into_iter()
        .take(MAX_OBSERVATIONS_PER_SIDE)
        .map(|observation| observation.text.clone())
        .collect();

    game_trend.reverse();
    for (index, point) in game_trend.iter_mut().enumerate() {
        point.index = index as u32 + 1;
    }

    let opponent_analysis = build_opponent_analysis(&game_samples);
    let rating_analytics = build_rating_analytics(&game_samples, &rating_curve);
    let clock_analytics = build_clock_analytics(
        &game_samples,
        &clock_accuracy_samples,
        &think_samples,
        &pressure_samples,
        total_games,
    );
    let time_metadata = build_time_metadata(&game_samples);
    let event_analytics = build_event_analytics(&game_samples);
    let opening_colors = build_opening_colors(&game_samples);
    let phase_outcomes = build_phase_outcomes(&game_samples);

    let mut engine_list: Vec<(String, u32)> = engine_counts.into_iter().collect();
    engine_list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let engine_names: Vec<Value> = engine_list
        .into_iter()
        .take(8)
        .map(|(name, moves)| json!({ "name": name, "moves": moves }))
        .collect();
    let wdl_total: f64 = engine_wdl_sum.iter().sum();
    let wdl_engine_total: f64 = engine_wdl_engine_sum.iter().sum();
    let index_avg = |index: usize| -> Value {
        if engine_index_count[index] > 0 {
            json!(round1(
                engine_index_sum[index] / engine_index_count[index] as f64
            ))
        } else {
            Value::Null
        }
    };
    let index_mean = |index: usize| -> Option<f64> {
        if engine_index_count[index] > 0 {
            Some(engine_index_sum[index] / engine_index_count[index] as f64)
        } else {
            None
        }
    };
    let engine_profile_json = engine_profile(&EngineProfileInput {
        indices: [
            index_mean(0),
            index_mean(1),
            index_mean(2),
            index_mean(3),
            index_mean(4),
            index_mean(5),
            index_mean(6),
            index_mean(7),
            index_mean(8),
        ],
        move_elo: (engine_move_elo_count > 0)
            .then(|| engine_move_elo_sum / engine_move_elo_count as f64),
        elo_factor: (engine_elo_factor_count > 0)
            .then(|| engine_elo_factor_sum / engine_elo_factor_count as f64),
        best_match_pct: (engine_analyzed > 0)
            .then(|| engine_best_match as f64 / engine_analyzed as f64 * 100.0),
        classes: engine_class_counts.clone(),
    });
    let engine_analysis = json!({
        "analyzedMoves": engine_analyzed,
        "avgDepth": if engine_analyzed > 0 {
            json!(round1(engine_depth_sum as f64 / engine_analyzed as f64))
        } else {
            Value::Null
        },
        "maxDepth": if engine_max_depth > 0 {
            json!(engine_max_depth)
        } else {
            Value::Null
        },
        "avgNodes": if engine_nodes_count > 0 {
            json!((engine_nodes_sum as f64 / engine_nodes_count as f64).round())
        } else {
            Value::Null
        },
        "avgNps": if engine_nps_count > 0 {
            json!(round1(engine_nps_sum as f64 / engine_nps_count as f64))
        } else {
            Value::Null
        },
        "totalNodes": if engine_nodes_count > 0 {
            json!(engine_nodes_sum)
        } else {
            Value::Null
        },
        "avgMultiPv": if engine_multipv_count > 0 {
            json!(round1(engine_multipv_sum as f64 / engine_multipv_count as f64))
        } else {
            Value::Null
        },
        "bestMoveMatchPct": if engine_analyzed > 0 {
            json!(round1(engine_best_match as f64 / engine_analyzed as f64 * 100.0))
        } else {
            Value::Null
        },
        "wdl": if wdl_total > 0.0 {
            json!({
                "win": round1(engine_wdl_sum[0] / wdl_total * 100.0),
                "draw": round1(engine_wdl_sum[1] / wdl_total * 100.0),
                "loss": round1(engine_wdl_sum[2] / wdl_total * 100.0),
            })
        } else {
            Value::Null
        },
        "wdlEngine": if wdl_engine_total > 0.0 {
            json!({
                "win": round1(engine_wdl_engine_sum[0] / wdl_engine_total * 100.0),
                "draw": round1(engine_wdl_engine_sum[1] / wdl_engine_total * 100.0),
                "loss": round1(engine_wdl_engine_sum[2] / wdl_engine_total * 100.0),
            })
        } else {
            Value::Null
        },
        "avgMoveElo": if engine_move_elo_count > 0 {
            json!(round1(engine_move_elo_sum / engine_move_elo_count as f64))
        } else {
            Value::Null
        },
        "avgEloFactor": if engine_elo_factor_count > 0 {
            json!(round1(engine_elo_factor_sum / engine_elo_factor_count as f64))
        } else {
            Value::Null
        },
        "classes": engine_class_counts,
        "indices": {
            "complexity": index_avg(0),
            "efficientMobility": index_avg(1),
            "narrowness": index_avg(2),
            "piecesActivity": index_avg(3),
            "exchangeTendency": index_avg(4),
            "winProbability": index_avg(5),
            "positionalPressure": index_avg(6),
            "materialAsymmetry": index_avg(7),
            "gameStage": index_avg(8),
        },
        "engines": engine_names,
    });

    let output = json!({
        "player": player_name,
        "games": total_games,
        "wins": wins,
        "draws": draws,
        "losses": losses,
        "scorePct": score_pct,
        "analyzedGames": analyzed_games,
        "gameTrend": game_trend,
        "whiteGames": white_games,
        "blackGames": black_games,
        "whiteAnalyzedGames": white_analyzed,
        "blackAnalyzedGames": black_analyzed,
        "avgAccuracy": avg_accuracy,
        "whiteAccuracy": white_accuracy,
        "blackAccuracy": black_accuracy,
        "avgAcpl": avg_acpl,
        "whiteAcpl": white_acpl,
        "blackAcpl": black_acpl,
        "moveCounts": move_counts,
        "phases": phases,
        "whiteRecord": white_record,
        "blackRecord": black_record,
        "avgOpponentElo": avg_opponent_elo,
        "performanceRating": performance,
        "longestWinStreak": longest_win_streak,
        "longestLossStreak": longest_loss_streak,
        "currentStreak": current_streak,
        "terminations": terminations_json,
        "timeManagement": time_management,
        "whitePerformance": white_performance,
        "blackPerformance": black_performance,
        "speedRecords": speed_records,
        "movePatterns": {
            "captures": move_patterns[0],
            "checks": move_patterns[1],
            "mates": move_patterns[2],
            "castles": move_patterns[3],
            "promotions": move_patterns[4],
        },
        "firstMoves": first_moves,
        "gameLength": game_length,
        "openings": openings,
        "bestOpenings": best_openings,
        "worstOpenings": worst_openings,
        "ratingCurve": rating_curve,
        "estimatedRating": estimated_rating,
        "pieceErrors": piece_errors,
        "timePressure": time_pressure,
        "moveTimeline": move_timeline,
        "squareErrors": square_errors,
        "transpositions": transpositions,
        "trends": trends,
        "samples": game_samples,
        "piecePhases": piece_phases,
        "colorPhases": color_phases,
        "ratingBands": rating_bands,
        "byResult": by_result,
        "evalStates": eval_states,
        "errorClustering": error_clustering,
        "tiltAccuracy": tilt_accuracy,
        "endgameTypes": endgame_types,
        "headToHead": head_to_head,
        "openingRating": opening_rating,
        "phaseTimes": phase_times,
        "conversion": conversion,
        "radar": radar,
        "archetypes": archetypes,
        "activity": activity_json,
        "opponentAnalysis": opponent_analysis,
        "ratingAnalytics": rating_analytics,
        "clockAnalytics": clock_analytics,
        "timeMetadata": time_metadata,
        "eventAnalytics": event_analytics,
        "openingColors": opening_colors,
        "phaseOutcomes": phase_outcomes,
        "strengths": strengths,
        "engineAnalysis": engine_analysis,
        "engineProfile": engine_profile_json,
        "weaknesses": weaknesses,
    });
    output
}

/// Streaming fold over games: accepts any iterator of borrowed games and keeps
/// only per-game samples and compact aggregates, never a second game list.
pub fn compute_player_insights_iter<'a, I>(games: I, player_name: &str) -> Value
where
    I: IntoIterator<Item = &'a NormalizedGame>,
{
    compute_player_insights_generic(games, player_name)
}

pub fn compute_player_insights_value(games: &[NormalizedGame], player_name: &str) -> Value {
    compute_player_insights_generic(games.iter(), player_name)
}

pub fn compute_player_insights(games: Vec<NormalizedGame>, player_name: String) -> String {
    compute_player_insights_value(&games, &player_name).to_string()
}

/// JSON string matching the v0.3.3 `compute_insights` command output.
pub fn compute_insights(games: Vec<NormalizedGame>, player_name: String) -> String {
    compute_player_insights(games, player_name)
}

pub fn compute_insights_value(games: &[NormalizedGame], player_name: &str) -> Value {
    compute_player_insights_value(games, player_name)
}

fn build_opponent_analysis(samples: &[Sample]) -> Value {
    let mut analyzed = 0u32;
    let mut accuracy_sum = 0.0;
    let mut acpl_sum = 0.0;
    let mut acpl_count = 0u32;
    let mut diff_sum = 0.0;
    let mut diff_count = 0u32;
    let mut better = (0u32, 0.0f64);
    let mut worse = (0u32, 0.0f64);
    let mut conversion: HashMap<&'static str, (u32, f64)> = HashMap::new();
    let mut quick_losses: HashMap<String, u32> = HashMap::new();
    let mut player_errors = 0u32;
    let mut opponent_errors = 0u32;
    let mut fewer = (0u32, 0.0f64);
    let mut more = (0u32, 0.0f64);

    for sample in samples {
        if let Some(accuracy) = sample.opponent_accuracy {
            analyzed += 1;
            accuracy_sum += accuracy;
        }
        if let Some(acpl) = sample.opponent_acpl {
            acpl_sum += acpl;
            acpl_count += 1;
        }
        if let (Some(diff), Some(score)) =
            (sample.accuracy_diff, score_of(sample.outcome.as_deref()))
        {
            diff_sum += diff;
            diff_count += 1;
            if diff > 2.0 {
                better.0 += 1;
                better.1 += score;
            } else if diff < -2.0 {
                worse.0 += 1;
                worse.1 += score;
            }
            let bucket = if diff > 10.0 {
                "muchBetter"
            } else if diff > 2.0 {
                "better"
            } else if diff < -10.0 {
                "muchWorse"
            } else if diff < -2.0 {
                "worse"
            } else {
                "even"
            };
            let entry = conversion.entry(bucket).or_insert((0, 0.0));
            entry.0 += 1;
            entry.1 += score;
        }
        if sample.outcome.as_deref() == Some("loss") && sample.plies <= 40 {
            let opening = sample
                .opening
                .clone()
                .unwrap_or_else(|| "Unlabeled".to_string());
            *quick_losses.entry(opening).or_default() += 1;
        }
        player_errors += sample.player_errors;
        opponent_errors += sample.opponent_errors;
        if let Some(score) = score_of(sample.outcome.as_deref()) {
            if sample.player_errors < sample.opponent_errors {
                fewer.0 += 1;
                fewer.1 += score;
            } else if sample.player_errors > sample.opponent_errors {
                more.0 += 1;
                more.1 += score;
            }
        }
    }

    let conversion_json: Vec<Value> = ["muchBetter", "better", "even", "worse", "muchWorse"]
        .iter()
        .filter_map(|bucket| {
            let (games, score) = *conversion.get(*bucket)?;
            Some(json!({
                "bucket": bucket,
                "games": games,
                "scorePct": score_percent(score, games),
            }))
        })
        .collect();

    let mut quick_loss_rows: Vec<(String, u32)> = quick_losses.into_iter().collect();
    quick_loss_rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let quick_losses_json: Vec<Value> = quick_loss_rows
        .into_iter()
        .take(6)
        .map(|(opening, games)| json!({ "opening": opening, "games": games }))
        .collect();

    json!({
        "games": analyzed,
        "accuracy": (analyzed > 0).then(|| round1(accuracy_sum / analyzed as f64)),
        "acpl": (acpl_count > 0).then(|| round1(acpl_sum / acpl_count as f64)),
        "accuracyDiff": (diff_count > 0).then(|| round1(diff_sum / diff_count as f64)),
        "betterAccuracy": {
            "games": better.0,
            "scorePct": score_percent(better.1, better.0),
        },
        "worseAccuracy": {
            "games": worse.0,
            "scorePct": score_percent(worse.1, worse.0),
        },
        "conversion": conversion_json,
        "quickLosses": quick_losses_json,
        "errors": {
            "player": player_errors,
            "opponent": opponent_errors,
            "fewerGames": fewer.0,
            "fewerScorePct": score_percent(fewer.1, fewer.0),
            "moreGames": more.0,
            "moreScorePct": score_percent(more.1, more.0),
        },
    })
}

fn build_rating_analytics(samples: &[Sample], curve: &[InsightRatingPoint]) -> Value {
    // Bins by rating gap (opponent - player), 100 Elo wide.
    let mut bins: HashMap<i32, (u32, f64, f64, [u32; 3])> = HashMap::new();
    let mut brier_sum = 0.0;
    let mut brier_count = 0u32;
    let mut expected_sum = 0.0;
    let mut actual_sum = 0.0;

    for sample in samples {
        let (Some(score), Some(expected)) =
            (score_of(sample.outcome.as_deref()), sample.expected_score)
        else {
            continue;
        };
        let (Some(player), Some(opponent)) = (sample.player_elo, sample.opponent_elo) else {
            continue;
        };
        let gap = opponent as f64 - player as f64;
        let bin = ((gap / 100.0).floor() as i32).clamp(-4, 4) * 100;
        let entry = bins.entry(bin).or_insert((0, 0.0, 0.0, [0, 0, 0]));
        entry.0 += 1;
        entry.1 += expected;
        entry.2 += score;
        match sample.outcome.as_deref() {
            Some("win") => entry.3[0] += 1,
            Some("draw") => entry.3[1] += 1,
            _ => entry.3[2] += 1,
        }
        brier_sum += (score - expected).powi(2);
        brier_count += 1;
        expected_sum += expected;
        actual_sum += score;
    }

    let mut bin_rows: Vec<(i32, (u32, f64, f64, [u32; 3]))> = bins.into_iter().collect();
    bin_rows.sort_by_key(|(bin, _)| *bin);
    let calibration: Vec<Value> = bin_rows
        .iter()
        .map(|(bin, (games, expected, actual, wdl))| {
            json!({
                "label": format!("{:+}…{:+}", bin, bin + 100),
                "games": games,
                "expectedPct": round1(expected / *games as f64 * 100.0),
                "actualPct": round1(actual / *games as f64 * 100.0),
                "wins": wdl[0],
                "draws": wdl[1],
                "losses": wdl[2],
            })
        })
        .collect();

    let mut peak: Option<&InsightRatingPoint> = None;
    let mut trough: Option<&InsightRatingPoint> = None;
    let mut running_max = f64::MIN;
    let mut drawdown = 0.0f64;
    let mut perf_sum = 0.0;
    let mut perf_count = 0u32;
    for point in curve {
        let perf = point.rolling_performance as f64;
        if peak.map_or(true, |best| perf > best.rolling_performance as f64) {
            peak = Some(point);
        }
        if trough.map_or(true, |worst| perf < worst.rolling_performance as f64) {
            trough = Some(point);
        }
        running_max = running_max.max(perf);
        drawdown = drawdown.max(running_max - perf);
        perf_sum += perf;
        perf_count += 1;
    }
    let perf_mean = if perf_count > 0 {
        perf_sum / perf_count as f64
    } else {
        0.0
    };
    let volatility = if curve.len() > 1 {
        (curve
            .iter()
            .map(|point| (point.rolling_performance as f64 - perf_mean).powi(2))
            .sum::<f64>()
            / (curve.len() - 1) as f64)
            .sqrt()
    } else {
        0.0
    };

    let eval_scores: Vec<f64> = curve.iter().filter_map(|point| point.eval_score).collect();
    let eval_opponents: Vec<f64> = curve
        .iter()
        .filter(|point| point.eval_score.is_some())
        .map(|point| point.opponent_elo)
        .collect();
    let eval_performance = if !eval_scores.is_empty() {
        Some(performance_from_score(mean(&eval_opponents), mean(&eval_scores)).round() as i32)
    } else {
        None
    };

    let window = |point: Option<&InsightRatingPoint>| {
        point.map(|point| {
            json!({
                "index": point.index,
                "date": point.date,
                "performance": point.rolling_performance,
            })
        })
    };

    json!({
        "calibration": calibration,
        "brier": (brier_count > 0).then(|| round3(brier_sum / brier_count as f64)),
        "gamesWithExpected": brier_count,
        "expectedPct": score_percent(expected_sum, brier_count),
        "actualPct": score_percent(actual_sum, brier_count),
        "scoreVsExpected": (brier_count > 0)
            .then(|| round1((actual_sum - expected_sum) / brier_count as f64 * 100.0)),
        "peakWindow": window(peak),
        "troughWindow": window(trough),
        "volatility": round1(volatility),
        "maxDrawdown": round1(drawdown),
        "evalPerformance": eval_performance,
    })
}

fn build_clock_analytics(
    samples: &[Sample],
    clock_samples: &[(f64, bool, f64)],
    think_samples: &[(f64, f64)],
    pressure_samples: &[(f64, bool, f64)],
    total_games: u32,
) -> Value {
    let bucket_of = |clock: f64| -> &'static str {
        if clock < 10.0 {
            "<10%"
        } else if clock < 30.0 {
            "10–30%"
        } else if clock < 60.0 {
            "30–60%"
        } else if clock < 90.0 {
            "60–90%"
        } else {
            "90%+"
        }
    };
    let order = ["<10%", "10–30%", "30–60%", "60–90%", "90%+"];
    let mut buckets: HashMap<&'static str, (u32, f64, u32)> = HashMap::new();
    for (clock, is_error, accuracy) in clock_samples {
        let entry = buckets.entry(bucket_of(*clock)).or_default();
        entry.0 += 1;
        entry.1 += accuracy;
        if *is_error {
            entry.2 += 1;
        }
    }
    let buckets_json: Vec<Value> = order
        .iter()
        .filter_map(|label| {
            let (moves, accuracy, errors) = *buckets.get(*label)?;
            Some(json!({
                "label": label,
                "moves": moves,
                "accuracy": round1(accuracy / moves as f64),
                "errorRate": round1(errors as f64 / moves as f64 * 100.0),
            }))
        })
        .collect();

    let think = if think_samples.len() >= 6 {
        let mut spent: Vec<f64> = think_samples.iter().map(|sample| sample.0).collect();
        spent.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let median = spent[spent.len() / 2];
        let mut long = (0u32, 0.0f64);
        let mut short = (0u32, 0.0f64);
        for (seconds, loss) in think_samples {
            if *seconds >= median {
                long.0 += 1;
                long.1 += loss;
            } else {
                short.0 += 1;
                short.1 += loss;
            }
        }
        json!({
            "medianSeconds": round1(median),
            "longThinkLoss": (long.0 > 0).then(|| round1(long.1 / long.0 as f64)),
            "longThinkMoves": long.0,
            "shortThinkLoss": (short.0 > 0).then(|| round1(short.1 / short.0 as f64)),
            "shortThinkMoves": short.0,
        })
    } else {
        Value::Null
    };

    let mut under_30 = (0u32, 0.0f64, 0u32);
    let mut under_10 = (0u32, 0.0f64, 0u32);
    for (clock, is_error, accuracy) in pressure_samples {
        if *clock < 30.0 {
            under_30.0 += 1;
            under_30.1 += accuracy;
            if *is_error {
                under_30.2 += 1;
            }
        }
        if *clock < 10.0 {
            under_10.0 += 1;
            under_10.1 += accuracy;
            if *is_error {
                under_10.2 += 1;
            }
        }
    }
    let pressure = |(moves, accuracy, errors): (u32, f64, u32)| {
        json!({
            "moves": moves,
            "accuracy": (moves > 0).then(|| round1(accuracy / moves as f64)),
            "errorRate": (moves > 0).then(|| round1(errors as f64 / moves as f64 * 100.0)),
        })
    };

    let mut milestones = [([0.0f64; 3], [0u32; 3]); 3];
    for sample in samples {
        for (index, value) in [
            sample.clock_at_20_pct,
            sample.clock_at_30_pct,
            sample.clock_at_40_pct,
        ]
        .iter()
        .enumerate()
        {
            let Some(clock) = value else { continue };
            let slot = match sample.outcome.as_deref() {
                Some("win") => 0,
                Some("draw") => 1,
                Some("loss") => 2,
                _ => continue,
            };
            milestones[index].0[slot] += clock;
            milestones[index].1[slot] += 1;
        }
    }
    let milestone_json: Vec<Value> = [20u32, 30, 40]
        .iter()
        .enumerate()
        .map(|(index, move_number)| {
            let (sums, counts) = milestones[index];
            let average =
                |slot: usize| (counts[slot] > 0).then(|| round1(sums[slot] / counts[slot] as f64));
            json!({
                "move": move_number,
                "win": average(0),
                "draw": average(1),
                "loss": average(2),
            })
        })
        .collect();

    let mut final_by_result = [(0.0f64, 0u32); 3];
    for sample in samples {
        let Some(clock) = sample.final_clock else {
            continue;
        };
        let slot = match sample.outcome.as_deref() {
            Some("win") => 0,
            Some("draw") => 1,
            Some("loss") => 2,
            _ => continue,
        };
        final_by_result[slot].0 += clock;
        final_by_result[slot].1 += 1;
    }
    let final_average = |slot: usize| {
        (final_by_result[slot].1 > 0)
            .then(|| round1(final_by_result[slot].0 / final_by_result[slot].1 as f64))
    };

    let clock_games = samples
        .iter()
        .filter(|sample| sample.final_clock.is_some())
        .count() as u32;
    let min_values: Vec<f64> = samples
        .iter()
        .filter_map(|sample| sample.min_clock_pct)
        .collect();
    let diffs: Vec<f64> = samples
        .iter()
        .filter_map(|sample| sample.avg_clock_diff_pct)
        .collect();
    let spent: Vec<f64> = samples
        .iter()
        .filter_map(|sample| sample.avg_spent)
        .collect();
    let flags = samples
        .iter()
        .filter(|sample| {
            sample.outcome.as_deref() == Some("loss")
                && sample.final_clock.map_or(false, |clock| clock <= 1.0)
        })
        .count();

    json!({
        "gamesWithClock": clock_games,
        "totalGames": total_games,
        "avgClockDiffPct": (!diffs.is_empty()).then(|| round1(mean(&diffs))),
        "avgMinClockPct": (!min_values.is_empty()).then(|| round1(mean(&min_values))),
        "avgSecondsPerMove": (!spent.is_empty()).then(|| round1(mean(&spent))),
        "movesBelow30Pct": samples.iter().map(|sample| sample.moves_below_30_pct).sum::<u32>(),
        "movesBelow10Pct": samples.iter().map(|sample| sample.moves_below_10_pct).sum::<u32>(),
        "flagLosses": flags,
        "accuracyByClock": buckets_json,
        "thinkTime": think,
        "opponentPressure": {
            "under30": pressure(under_30),
            "under10": pressure(under_10),
        },
        "timeAtMove": milestone_json,
        "finalClock": {
            "win": final_average(0),
            "draw": final_average(1),
            "loss": final_average(2),
        },
    })
}

fn build_time_metadata(samples: &[Sample]) -> Value {
    let mut weekdays = [(0u32, 0.0f64, 0u32, 0.0f64, 0u32); 7];
    let mut hours = [(0u32, 0.0f64, 0u32, 0.0f64, 0u32); 4];
    for sample in samples {
        let score = score_of(sample.outcome.as_deref());
        if let Some(weekday) = sample.weekday.filter(|day| *day < 7) {
            let entry = &mut weekdays[weekday as usize];
            entry.0 += 1;
            if let Some(score) = score {
                entry.1 += score;
                entry.2 += 1;
            }
            if let Some(accuracy) = sample.accuracy {
                entry.3 += accuracy;
                entry.4 += 1;
            }
        }
        if let Some(hour) = sample.hour.filter(|hour| *hour < 24) {
            let entry = &mut hours[(hour / 6) as usize];
            entry.0 += 1;
            if let Some(score) = score {
                entry.1 += score;
                entry.2 += 1;
            }
            if let Some(accuracy) = sample.accuracy {
                entry.3 += accuracy;
                entry.4 += 1;
            }
        }
    }
    let row = |label: Value, entry: &(u32, f64, u32, f64, u32)| {
        json!({
            "label": label,
            "games": entry.0,
            "scorePct": score_percent(entry.1, entry.2),
            "accuracy": (entry.4 > 0).then(|| round1(entry.3 / entry.4 as f64)),
        })
    };
    let weekday_json: Vec<Value> = weekdays
        .iter()
        .enumerate()
        .map(|(index, entry)| row(json!(index), entry))
        .collect();
    let hour_json: Vec<Value> = hours
        .iter()
        .enumerate()
        .map(|(index, entry)| row(json!(format!("{}–{}", index * 6, index * 6 + 5)), entry))
        .collect();
    json!({ "weekdays": weekday_json, "hours": hour_json })
}

#[derive(Default)]
struct GroupAcc {
    games: u32,
    score_sum: f64,
    score_games: u32,
    accuracy_sum: f64,
    accuracy_games: u32,
    opponent_sum: f64,
    opponent_count: u32,
}

impl GroupAcc {
    fn add(&mut self, sample: &Sample) {
        self.games += 1;
        if let Some(score) = score_of(sample.outcome.as_deref()) {
            self.score_sum += score;
            self.score_games += 1;
        }
        if let Some(accuracy) = sample.accuracy {
            self.accuracy_sum += accuracy;
            self.accuracy_games += 1;
        }
        if let Some(elo) = sample.opponent_elo {
            self.opponent_sum += elo as f64;
            self.opponent_count += 1;
        }
    }
}

fn group_json(label: Value, acc: &GroupAcc) -> Value {
    let score = if acc.score_games > 0 {
        acc.score_sum / acc.score_games as f64
    } else {
        0.5
    };
    json!({
        "label": label,
        "games": acc.games,
        "scorePct": score_percent(acc.score_sum, acc.score_games),
        "accuracy": (acc.accuracy_games > 0)
            .then(|| round1(acc.accuracy_sum / acc.accuracy_games as f64)),
        "avgOpponentElo": (acc.opponent_count > 0)
            .then(|| (acc.opponent_sum / acc.opponent_count as f64).round() as i32),
        "performance": (acc.opponent_count > 0 && acc.score_games > 0).then(|| {
            performance_from_score(acc.opponent_sum / acc.opponent_count as f64, score).round()
                as i32
        }),
    })
}

fn group_rows(map: HashMap<String, GroupAcc>, min_games: u32, limit: usize) -> Vec<Value> {
    let mut rows: Vec<(String, GroupAcc)> = map
        .into_iter()
        .filter(|(_, acc)| acc.games >= min_games)
        .collect();
    rows.sort_by(|a, b| b.1.games.cmp(&a.1.games).then_with(|| a.0.cmp(&b.0)));
    rows.into_iter()
        .take(limit)
        .map(|(label, acc)| group_json(json!(label), &acc))
        .collect()
}

fn round_number(round: &str) -> Option<u32> {
    let digits = round
        .trim()
        .split(|character: char| !character.is_ascii_digit())
        .find(|part| !part.is_empty())?;
    let value = digits.parse::<u32>().ok()?;
    (1..=100).contains(&value).then_some(value)
}

fn build_event_analytics(samples: &[Sample]) -> Value {
    let mut events: HashMap<String, GroupAcc> = HashMap::new();
    let mut sites: HashMap<String, GroupAcc> = HashMap::new();
    let mut rounds: HashMap<u32, GroupAcc> = HashMap::new();
    for sample in samples {
        if let Some(event) = &sample.event {
            events.entry(event.clone()).or_default().add(sample);
        }
        if let Some(site) = &sample.site {
            sites.entry(site.clone()).or_default().add(sample);
        }
        if let Some(round) = sample.round.as_deref().and_then(round_number) {
            rounds.entry(round).or_default().add(sample);
        }
    }
    let mut round_rows: Vec<(u32, GroupAcc)> = rounds.into_iter().collect();
    round_rows.sort_by_key(|(round, _)| *round);
    let rounds_json: Vec<Value> = round_rows
        .into_iter()
        .map(|(round, acc)| group_json(json!(round), &acc))
        .collect();
    json!({
        "events": group_rows(events, 2, 8),
        "sites": group_rows(sites, 2, 8),
        "rounds": rounds_json,
    })
}

fn build_opening_colors(samples: &[Sample]) -> Vec<Value> {
    let mut map: HashMap<(String, String), (u32, f64, u32, f64, u32)> = HashMap::new();
    for sample in samples {
        let Some(opening) = &sample.opening else {
            continue;
        };
        let entry = map
            .entry((opening.clone(), sample.color.clone()))
            .or_default();
        entry.0 += 1;
        if let Some(score) = score_of(sample.outcome.as_deref()) {
            entry.1 += score;
            entry.2 += 1;
        }
        if let Some(accuracy) = sample.accuracy {
            entry.3 += accuracy;
            entry.4 += 1;
        }
    }
    let mut rows: Vec<((String, String), (u32, f64, u32, f64, u32))> =
        map.into_iter().filter(|(_, entry)| entry.0 >= 2).collect();
    rows.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then_with(|| a.0 .0.cmp(&b.0 .0)));
    rows.into_iter()
        .take(12)
        .map(|((opening, color), entry)| {
            json!({
                "opening": opening,
                "color": color,
                "games": entry.0,
                "scorePct": score_percent(entry.1, entry.2),
                "accuracy": (entry.4 > 0).then(|| round1(entry.3 / entry.4 as f64)),
            })
        })
        .collect()
}

fn build_phase_outcomes(samples: &[Sample]) -> Vec<Value> {
    let phases = ["opening", "middlegame", "endgame"];
    let outcomes = ["win", "draw", "loss"];
    let mut sums: HashMap<(&'static str, &'static str), (f64, u32)> = HashMap::new();
    for sample in samples {
        let Some(outcome) = sample
            .outcome
            .as_deref()
            .and_then(|outcome| outcomes.iter().find(|item| **item == outcome).copied())
        else {
            continue;
        };
        for phase in phases {
            let value = match phase {
                "opening" => sample.phase_accuracy.opening,
                "middlegame" => sample.phase_accuracy.middlegame,
                _ => sample.phase_accuracy.endgame,
            };
            if let Some(value) = value {
                let entry = sums.entry((outcome, phase)).or_default();
                entry.0 += value;
                entry.1 += 1;
            }
        }
    }
    let mut rows = Vec::new();
    for outcome in outcomes {
        for phase in phases {
            if let Some((sum, count)) = sums.get(&(outcome, phase)) {
                if *count > 0 {
                    rows.push(json!({
                        "outcome": outcome,
                        "phase": phase,
                        "accuracy": round1(sum / *count as f64),
                        "games": *count,
                    }));
                }
            }
        }
    }
    rows
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn parse_calendar_date(date: &str) -> Option<(i64, u32, u32)> {
    let mut parts = date.split('.');
    let year = parts.next()?.parse::<i64>().ok()?;
    let month = parts.next()?.parse::<u32>().ok()?;
    let day = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    Some((year, month, day))
}

/// Days since 1970-01-01 (Howard Hinnant's civil calendar algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = (month as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn weekday_from_monday(year: i64, month: u32, day: u32) -> u32 {
    // 1970-01-01 was a Thursday; Monday = 0.
    ((days_from_civil(year, month, day) + 3).rem_euclid(7)) as u32
}

fn activity_month(date: &str) -> Option<String> {
    let mut parts = date.split('.');
    let year = parts.next()?;
    let month = parts.next()?;
    let day = parts.next()?;
    let valid = year.len() == 4
        && month.len() == 2
        && day.len() == 2
        && year.chars().all(|c| c.is_ascii_digit())
        && month.chars().all(|c| c.is_ascii_digit())
        && day.chars().all(|c| c.is_ascii_digit())
        && (1..=12).contains(&month.parse::<u32>().ok()?)
        && (1..=31).contains(&day.parse::<u32>().ok()?)
        && parse_calendar_date(date).is_some();
    valid.then(|| format!("{year}.{month}"))
}

/// Base seconds of a PGN time control: "300+0", "40/7200:1800", "180+2".
fn parse_start_clock(time_control: &str) -> Option<f64> {
    let time_control = time_control.trim();
    if time_control.is_empty() || time_control == "-" || time_control == "?" {
        return None;
    }
    let first = time_control.split(':').next()?;
    let base = first.rsplit('/').next().unwrap_or(first);
    let seconds = base.split('+').next()?.trim().parse::<f64>().ok()?;
    (seconds > 0.0).then_some(seconds)
}

/// Starting clock for a game, from the TimeControl header or the stored field.
fn starting_clock(game: &NormalizedGame) -> Option<f64> {
    game.time_control
        .as_deref()
        .and_then(parse_start_clock)
        .or_else(|| {
            header_value(game, &["TimeControl", "timeControl"])
                .and_then(|value| parse_start_clock(&value))
        })
}

/// Remaining time as a percentage of the starting clock, so time pressure is
/// comparable between bullet and classical games.
fn clock_percent(start: f64, clock: f64) -> f64 {
    if start > 0.0 {
        (clock / start * 100.0).clamp(0.0, 100.0)
    } else {
        clock
    }
}

fn non_empty(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty() && value != "?").then(|| value.to_string())
}

fn score_of(outcome: Option<&str>) -> Option<f64> {
    match outcome {
        Some("win") => Some(1.0),
        Some("draw") => Some(0.5),
        Some("loss") => Some(0.0),
        _ => None,
    }
}

fn score_percent(score_sum: f64, games: u32) -> Option<f64> {
    (games > 0).then(|| round1(score_sum / games as f64 * 100.0))
}

fn expected_score(player_elo: f64, opponent_elo: f64) -> f64 {
    1.0 / (1.0 + 10f64.powf((opponent_elo - player_elo) / 400.0))
}

/// Elo performance from a score in 0..1; clamped so 0% and 100% stay finite.
fn performance_from_score(opponent_elo: f64, score: f64) -> f64 {
    let score = score.clamp(0.01, 0.99);
    opponent_elo + 400.0 * (score / (1.0 - score)).log10()
}

fn date_weekday(date: Option<&str>) -> Option<u32> {
    let date = date?;
    let (year, month, day) = parse_calendar_date(date)?;
    Some(weekday_from_monday(year, month, day))
}

fn date_hour(time: Option<&str>) -> Option<u32> {
    let time = time?.trim();
    let hour = time.split(':').next()?.parse::<u32>().ok()?;
    (hour < 24).then_some(hour)
}

fn build_time_pressure(samples: &[(f64, f64, bool)]) -> (Vec<Value>, Vec<f64>, Vec<f64>) {
    if samples.len() < MIN_CONTRAST_SAMPLES * 2 {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let quantile =
        |q: f64| sorted[((sorted.len() as f64 * q).floor() as usize).min(sorted.len() - 1)].0;
    let edges = [quantile(0.25), quantile(0.5), quantile(0.75)];
    let names = [
        "Lowest clock quartile",
        "Low clock quartile",
        "Medium clock quartile",
        "High clock quartile",
    ];
    let mut buckets = Vec::new();
    let mut lowest = Vec::new();
    let mut rest = Vec::new();
    let mut min = f64::NEG_INFINITY;
    for (index, max) in edges.iter().copied().chain([f64::INFINITY]).enumerate() {
        let items: Vec<&(f64, f64, bool)> = samples
            .iter()
            .filter(|sample| sample.0 > min && sample.0 <= max)
            .collect();
        min = max;
        if items.is_empty() {
            continue;
        }
        if index == 0 {
            lowest.extend(items.iter().map(|item| item.1));
        } else {
            rest.extend(items.iter().map(|item| item.1));
        }
        buckets.push(json!({
            "bucket": names[index],
            "maxClockPct": if max.is_finite() { max.round() as i32 } else { sorted.last().unwrap().0.round() as i32 },
            "moves": items.len(),
            "avgLossCp": round1(items.iter().map(|item| item.1).sum::<f64>() / items.len() as f64),
            "errorRate": round1((items.iter().filter(|item| item.2).count() as f64 / items.len() as f64) * 100.0),
        }));
    }
    (buckets, lowest, rest)
}

fn build_move_timeline(
    samples: &[(u32, u32, String, f64, Option<f64>, String, bool)],
) -> Vec<Value> {
    let mut buckets: HashMap<u32, Vec<&(u32, u32, String, f64, Option<f64>, String, bool)>> =
        HashMap::new();
    for sample in samples {
        let start = ((sample.1.saturating_sub(1)) / 10) * 10 + 1;
        buckets.entry(start).or_default().push(sample);
    }
    let mut keys: Vec<u32> = buckets.keys().copied().collect();
    keys.sort_unstable();
    keys.into_iter()
        .map(|start| {
            let items = &buckets[&start];
            json!({
                "bucket": format!("{}-{}", start, start + 9),
                "moves": items.len(),
                "avgLossCp": round1(mean(&items.iter().map(|item| item.3).collect::<Vec<_>>())),
                "errorRate": round1((items.iter().filter(|item| item.6).count() as f64 / items.len() as f64) * 100.0),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_a_player_game() {
        let game = NormalizedGame {
            id: 1,
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into(),
            event: "Test event".into(),
            site: String::new(),
            date: Some("2024.01.01".into()),
            time: None,
            round: None,
            white: "Alice".into(),
            white_elo: Some(2000),
            black: "Bob".into(),
            black_elo: Some(1900),
            result: Outcome::WhiteWin,
            ply_count: Some(2),
            moves: "1. e4 {[%eval 0.2]} e5 {[%eval 0.1]} 1-0".into(),
            time_control: Some("300+0".into()),
            other: None,
        };
        let json = compute_player_insights(vec![game], "Alice".into());
        let value: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["player"].as_str(), Some("Alice"));
        assert_eq!(value["games"].as_u64(), Some(1));
        assert_eq!(value["wins"].as_u64(), Some(1));
        assert!(value["ratingCurve"].is_array());
        assert!(value["opponentAnalysis"].is_object());
        assert!(value["ratingAnalytics"]["calibration"].is_array());
        assert!(value["clockAnalytics"].is_object());
        assert!(value["timeMetadata"]["weekdays"].is_array());
        assert!(value["eventAnalytics"]["events"].is_array());
        assert!(value["openingColors"].is_array());
        assert!(value["phaseOutcomes"].is_array());
    }

    #[test]
    fn aggregates_engine_metadata_for_the_player() {
        let game = NormalizedGame {
            id: 1,
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into(),
            event: "Test event".into(),
            site: String::new(),
            date: Some("2024.01.01".into()),
            time: None,
            round: None,
            white: "Alice".into(),
            white_elo: Some(2000),
            black: "Bob".into(),
            black_elo: Some(1900),
            result: Outcome::WhiteWin,
            ply_count: Some(2),
            moves: "1. e4 {[%eval 0.2] [%wbDepth 20] [%wbNodes 1000] [%wbNps 500] [%wbMultiPv 2] [%wbEngine Stockfish 17] [%wbBestSan e4] [%wbWdl 400,300,300] [%wbWdlEngine 500,300,200] [%wbClass mistake] [%wbEloFactor 6] [%wbMoveElo 1800] [%wbComplexity 12.5] [%wbNarrowness 4.25]} e5 {[%eval 0.1] [%wbDepth 18]} 1-0".into(),
            time_control: Some("300+0".into()),
            other: None,
        };
        let json = compute_player_insights(vec![game], "Alice".into());
        let value: Value = serde_json::from_str(&json).unwrap();
        let engine = &value["engineAnalysis"];
        // Only Alice's (White's) plies count, so the depth 18 reply is ignored.
        assert_eq!(engine["analyzedMoves"].as_u64(), Some(1));
        assert_eq!(engine["avgDepth"].as_f64(), Some(20.0));
        assert_eq!(engine["maxDepth"].as_u64(), Some(20));
        assert_eq!(engine["totalNodes"].as_u64(), Some(1000));
        assert_eq!(engine["avgNps"].as_f64(), Some(500.0));
        assert_eq!(engine["avgMultiPv"].as_f64(), Some(2.0));
        assert_eq!(engine["bestMoveMatchPct"].as_f64(), Some(100.0));
        assert_eq!(engine["wdl"]["win"].as_f64(), Some(40.0));
        assert_eq!(engine["wdl"]["draw"].as_f64(), Some(30.0));
        assert_eq!(engine["wdlEngine"]["win"].as_f64(), Some(50.0));
        assert_eq!(engine["avgMoveElo"].as_f64(), Some(1800.0));
        assert_eq!(engine["avgEloFactor"].as_f64(), Some(6.0));
        assert_eq!(engine["classes"]["mistake"].as_u64(), Some(1));
        assert_eq!(engine["indices"]["complexity"].as_f64(), Some(12.5));
        assert_eq!(engine["indices"]["narrowness"].as_f64(), Some(4.25));
        assert!(engine["indices"]["gameStage"].is_null());
        assert_eq!(engine["engines"][0]["name"].as_str(), Some("Stockfish 17"));
    }

    #[test]
    fn derives_a_profile_from_engine_metadata() {
        let input = EngineProfileInput {
            indices: [Some(50.0); 9],
            move_elo: Some(1800.0),
            elo_factor: Some(6.0),
            best_match_pct: Some(62.0),
            classes: HashMap::from([
                ("mistake".to_string(), 9u32),
                ("blunder".to_string(), 2),
            ]),
        };
        let value = engine_profile(&input);
        assert_eq!(value["stats"][0]["level"].as_str(), Some("High"));
        assert_eq!(value["errorProfile"]["key"].as_str(), Some("mistake"));
        assert!(value["style"]["label"].is_string());
        assert!(value["headline"].as_str().unwrap().contains('.'));

        let empty = engine_profile(&EngineProfileInput::default());
        assert!(empty["stats"].as_array().unwrap().is_empty());
        assert!(empty["style"].is_null());
    }

    #[test]
    fn normalizes_clocks_by_the_starting_time() {
        assert_eq!(parse_start_clock("300+0"), Some(300.0));
        assert_eq!(parse_start_clock("180+2"), Some(180.0));
        assert_eq!(parse_start_clock("40/7200:1800"), Some(7200.0));
        assert_eq!(parse_start_clock("-"), None);
        assert_eq!(clock_percent(300.0, 75.0), 25.0);
    }
}
