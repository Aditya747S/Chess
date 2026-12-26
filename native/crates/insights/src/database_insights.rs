//! Player insights helpers ported from v0.3.3 `src/utils/databaseInsights.ts`.
//!
//! The heavy aggregation lives in [`crate::insights_dataset`] (the v0.3.3
//! Rust fast path). This module keeps the TypeScript-only helpers: date
//! parsing, mainline annotation parsing/accuracy, account detection, opening
//! labels, termination buckets, chart grouping, and translation-key tables.
//! No UI strings are embedded for translation keys; labels are returned as
//! data exactly like the source.

use std::collections::HashMap;

use chess_core::Color;
use db::{NormalizedGame, Outcome};
use serde::{Deserialize, Serialize};

use crate::insights::{resolve_mate_zero as resolve_score_mate_zero, InsightScore};

pub const INITIAL_CP: i32 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MoveQualityKey {
    Brilliant,
    Good,
    Interesting,
    Inaccuracy,
    Mistake,
    Blunder,
    Miss,
}

impl MoveQualityKey {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Brilliant => "brilliant",
            Self::Good => "good",
            Self::Interesting => "interesting",
            Self::Inaccuracy => "inaccuracy",
            Self::Mistake => "mistake",
            Self::Blunder => "blunder",
            Self::Miss => "miss",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "brilliant" => Self::Brilliant,
            "good" => Self::Good,
            "interesting" => Self::Interesting,
            "inaccuracy" => Self::Inaccuracy,
            "mistake" => Self::Mistake,
            "blunder" => Self::Blunder,
            "miss" => Self::Miss,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveQualityCounts {
    pub brilliant: u32,
    pub good: u32,
    pub interesting: u32,
    pub inaccuracy: u32,
    pub mistake: u32,
    pub blunder: u32,
    pub miss: u32,
}

impl MoveQualityCounts {
    pub fn add(&mut self, quality: Option<&str>) {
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

    pub fn add_key(&mut self, quality: Option<MoveQualityKey>) {
        self.add(quality.map(MoveQualityKey::as_str));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideRecord {
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
}

impl SideRecord {
    pub fn decided(self) -> u32 {
        self.wins + self.draws + self.losses
    }

    pub fn score_pct(self) -> f64 {
        let decided = self.decided();
        if decided == 0 {
            0.0
        } else {
            round1(((self.wins as f64 + self.draws as f64 * 0.5) / decided as f64) * 100.0)
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhaseAccuracy {
    pub accuracy: Option<f64>,
    pub acpl: Option<f64>,
    pub move_count: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GamePhaseAccuracy {
    pub opening: PhaseAccuracy,
    pub middlegame: PhaseAccuracy,
    pub endgame: PhaseAccuracy,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameAccuracySummary {
    pub white_accuracy: Option<f64>,
    pub black_accuracy: Option<f64>,
    pub white_acpl: Option<f64>,
    pub black_acpl: Option<f64>,
    pub white_avg_win_chance: Option<f64>,
    pub black_avg_win_chance: Option<f64>,
    pub eval_count: u32,
    pub white_counts: MoveQualityCounts,
    pub black_counts: MoveQualityCounts,
    pub white_phases: GamePhaseAccuracy,
    pub black_phases: GamePhaseAccuracy,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedPly {
    pub ply: u32,
    pub color: String,
    pub san: String,
    pub eval_after: Option<InsightScore>,
    pub quality: Option<MoveQualityKey>,
    pub clock_sec: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminationStat {
    pub key: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeManagementStats {
    pub moves: u32,
    pub avg_move_seconds: f64,
    pub fast_moves: u32,
    pub final_white_sec: Option<i32>,
    pub final_black_sec: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedPerformance {
    pub speed: String,
    pub record: SideRecord,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovePatterns {
    pub captures: u32,
    pub checks: u32,
    pub mates: u32,
    pub castles: u32,
    pub promotions: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirstMoveStat {
    pub r#move: String,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    pub score_pct: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameLengthStats {
    pub avg_plies: u32,
    pub avg_win_plies: Option<u32>,
    pub avg_loss_plies: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningPerformance {
    pub key: String,
    pub eco: Option<String>,
    pub name: Option<String>,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    pub score_pct: f64,
    pub analyzed_games: u32,
    pub avg_accuracy: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DetectedAccount {
    pub player: String,
    pub platform: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendStat {
    pub label: String,
    pub slope: f64,
    pub unit: String,
    pub r2: f64,
    pub t: f64,
    pub samples: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PhaseValues {
    pub opening: Option<f64>,
    pub middlegame: Option<f64>,
    pub endgame: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsightSample {
    pub index: u32,
    pub date: String,
    pub color: String,
    pub speed: String,
    pub termination: String,
    pub opening: Option<String>,
    pub first_move: Option<String>,
    pub opponent_elo: Option<i32>,
    pub outcome: Option<String>,
    pub accuracy: Option<f64>,
    pub acpl: Option<f64>,
    pub blunders: u32,
    pub mistakes: u32,
    pub misses: u32,
    pub fast_share: Option<f64>,
    pub peak_win_chance: Option<f64>,
    pub final_win_chance: Option<f64>,
    pub worst_loss_cp: f64,
    pub phase_accuracy: PhaseValues,
    pub phase_acpl: PhaseValues,
    pub plies: Option<u32>,
    pub player_elo: Option<i32>,
    pub opponent_accuracy: Option<f64>,
    pub opponent_acpl: Option<f64>,
    pub accuracy_diff: Option<f64>,
    pub expected_score: Option<f64>,
    pub player_errors: Option<u32>,
    pub opponent_errors: Option<u32>,
    pub avg_clock_diff_pct: Option<f64>,
    pub min_clock_pct: Option<f64>,
    pub final_clock: Option<f64>,
    pub avg_spent: Option<f64>,
    pub moves_below_30_pct: Option<u32>,
    pub moves_below_10_pct: Option<u32>,
    pub clock_at_20_pct: Option<f64>,
    pub clock_at_30_pct: Option<f64>,
    pub clock_at_40_pct: Option<f64>,
    pub weekday: Option<u32>,
    pub hour: Option<u32>,
    pub event: Option<String>,
    pub site: Option<String>,
    pub round: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerCount {
    pub name: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningLabel {
    pub eco: Option<String>,
    pub name: Option<String>,
    pub key: String,
}

// ------------------------------------------------------------------ dates

const DAY_MS: i64 = 86_400_000;

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = (month as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

fn parse_insights_date_parts(date: &str) -> Option<(i64, u32, u32)> {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'.' || bytes[7] != b'.' {
        return None;
    }
    if !(0..4).all(|i| bytes[i].is_ascii_digit())
        || !(5..7).all(|i| bytes[i].is_ascii_digit())
        || !(8..10).all(|i| bytes[i].is_ascii_digit())
    {
        return None;
    }
    let year = date[0..4].parse::<i64>().ok()?;
    let month = date[5..7].parse::<u32>().ok()?;
    let day = date[8..10].parse::<u32>().ok()?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    Some((year, month, day))
}

/// TS `parseInsightsDate`: UTC milliseconds for a valid `YYYY.MM.DD` date.
pub fn parse_insights_date(date: &str) -> Option<i64> {
    let (year, month, day) = parse_insights_date_parts(date)?;
    Some(days_from_civil(year, month, day) * DAY_MS)
}

/// TS `formatInsightsDate`: UTC `YYYY.MM.DD` from milliseconds.
pub fn format_insights_date(ms: i64) -> String {
    let days = ms.div_euclid(DAY_MS);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}.{month:02}.{day:02}")
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}

#[allow(dead_code)]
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

// ----------------------------------------------------------- annotations

fn nag_to_quality(token: &str) -> Option<MoveQualityKey> {
    Some(match token {
        "$3" | "!!" => MoveQualityKey::Brilliant,
        "$1" | "!" => MoveQualityKey::Good,
        "$5" | "!?" => MoveQualityKey::Interesting,
        "$6" | "?!" => MoveQualityKey::Inaccuracy,
        "$2" | "?" => MoveQualityKey::Mistake,
        "$4" | "??" => MoveQualityKey::Blunder,
        _ => return None,
    })
}

fn parse_eval_tag(comment: &str) -> Option<InsightScore> {
    let lower = comment.to_ascii_lowercase();
    let start = lower.find("[%eval")? + "[%eval".len();
    let rest = comment[start..].trim_start();
    let token = rest
        .split(|c: char| c.is_whitespace() || c == ']' || c == '}')
        .next()?;
    let raw = token.split(',').next()?.trim();
    if raw.is_empty() {
        return None;
    }
    let (sign, digits) = match raw.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, raw.strip_prefix('+').unwrap_or(raw)),
    };
    let mate = digits
        .strip_prefix('#')
        .or_else(|| digits.strip_prefix('M'))
        .or_else(|| digits.strip_prefix('m'));
    if let Some(mate) = mate {
        let value: i32 = mate.parse().ok()?;
        if value == 0 {
            return Some(InsightScore {
                score_type: "mate".to_string(),
                value: 0,
            });
        }
        let signed = if value < 0 { value } else { value * sign };
        return Some(InsightScore {
            score_type: "mate".to_string(),
            value: signed,
        });
    }
    let pawns: f64 = raw.parse().ok()?;
    if !pawns.is_finite() {
        return None;
    }
    Some(InsightScore {
        score_type: "cp".to_string(),
        value: (pawns * 100.0).round() as i32,
    })
}

fn parse_clock_tag(comment: &str) -> Option<f64> {
    let lower = comment.to_ascii_lowercase();
    let start = lower.find("[%clk")? + "[%clk".len();
    let end = comment[start..].find(']')? + start;
    let mut parts = comment[start..end].trim().split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    if !hours.is_finite() || !minutes.is_finite() || !seconds.is_finite() {
        return None;
    }
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

fn is_result_token(token: &str) -> bool {
    matches!(token, "1-0" | "0-1" | "1/2-1/2" | "*")
}

fn split_san_quality(token: &str) -> (String, Option<MoveQualityKey>) {
    for suffix in ["!!", "??", "!?", "?!", "!", "?"] {
        if let Some(san) = token.strip_suffix(suffix) {
            if !san.is_empty() {
                return (san.to_string(), nag_to_quality(suffix));
            }
        }
    }
    (token.to_string(), None)
}

fn only_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

/// TS `parseMainlineAnnotations`: mainline plies, `[%eval ...]`, clocks and NAGs.
pub fn parse_mainline_annotations(moves_pgn: &str) -> Vec<ParsedPly> {
    if moves_pgn.trim().is_empty() {
        return Vec::new();
    }
    let mut plies: Vec<ParsedPly> = Vec::new();
    let mut next_color = "white";
    let mut variation_depth = 0usize;
    let bytes = moves_pgn.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let ch = bytes[i] as char;
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '{' {
            let end = moves_pgn[i + 1..].find('}').map(|offset| i + 1 + offset);
            let comment = match end {
                Some(end) => &moves_pgn[i + 1..end],
                None => &moves_pgn[i + 1..],
            };
            if variation_depth == 0 {
                if let Some(last) = plies.last_mut() {
                    if let Some(score) = parse_eval_tag(comment) {
                        last.eval_after = Some(score);
                    }
                    if let Some(clock) = parse_clock_tag(comment) {
                        last.clock_sec = Some(clock);
                    }
                }
            }
            i = end.map(|end| end + 1).unwrap_or(len);
            continue;
        }
        if ch == '(' {
            variation_depth += 1;
            i += 1;
            continue;
        }
        if ch == ')' {
            variation_depth = variation_depth.saturating_sub(1);
            i += 1;
            continue;
        }
        if variation_depth > 0 {
            i += 1;
            continue;
        }
        if ch == ';' {
            i = moves_pgn[i..]
                .find('\n')
                .map(|offset| i + offset + 1)
                .unwrap_or(len);
            continue;
        }
        if ch == '[' {
            i = moves_pgn[i..]
                .find(']')
                .map(|offset| i + offset + 1)
                .unwrap_or(len);
            continue;
        }

        let start = i;
        while i < len
            && !matches!(
                bytes[i] as char,
                ' ' | '\t' | '\n' | '\r' | '{' | '}' | '(' | ')' | '[' | ']' | ';'
            )
        {
            i += 1;
        }
        let token = &moves_pgn[start..i];
        if token.is_empty() || is_result_token(token) {
            continue;
        }
        if let Some(number) = token.strip_suffix("...") {
            if only_digits(number) {
                next_color = "black";
                continue;
            }
        }
        if let Some(number) = token.strip_suffix('.') {
            if only_digits(number) {
                next_color = "white";
                continue;
            }
        }
        let mut move_token = token;
        if let Some(dot) = token.find("...") {
            if only_digits(&token[..dot]) {
                next_color = "black";
                move_token = &token[dot + 3..];
            }
        } else if let Some(dot) = token.find('.') {
            if only_digits(&token[..dot]) {
                next_color = "white";
                move_token = &token[dot + 1..];
            }
        }
        if move_token.starts_with('$') {
            if let Some(last) = plies.last_mut() {
                if last.quality.is_none() {
                    last.quality = nag_to_quality(move_token);
                }
            }
            continue;
        }
        if is_result_token(move_token) || move_token == "..." {
            continue;
        }
        let (san, quality) = split_san_quality(move_token);
        if san.is_empty() {
            continue;
        }
        plies.push(ParsedPly {
            ply: plies.len() as u32 + 1,
            color: next_color.to_string(),
            san,
            eval_after: None,
            quality,
            clock_sec: None,
        });
        next_color = if next_color == "white" { "black" } else { "white" };
    }
    plies
}

fn color_of(color: &str) -> Color {
    if color == "white" {
        Color::White
    } else {
        Color::Black
    }
}

fn resolve_mate_zero_frontend(score: InsightScore, color: Color) -> InsightScore {
    resolve_score_mate_zero(score, color)
}

fn normalized_cp_frontend(score: &InsightScore, color: Color) -> f64 {
    let mut cp = score.value as f64;
    if color == Color::Black {
        cp = -cp;
    }
    if score.score_type == "mate" {
        cp = 1000.0 * cp.signum();
    }
    cp.clamp(-1000.0, 1000.0)
}

fn win_chance(centipawns: f64) -> f64 {
    50.0 + 50.0 * (2.0 / (1.0 + (-0.00368208 * centipawns).exp()) - 1.0)
}

fn accuracy_frontend(prev: &InsightScore, next: &InsightScore, color: Color) -> f64 {
    let prev_cp = normalized_cp_frontend(prev, color);
    let next_cp = normalized_cp_frontend(next, color);
    (103.1668 * (-0.04354 * (win_chance(prev_cp) - win_chance(next_cp))).exp() - 3.1669 + 1.0)
        .clamp(0.0, 100.0)
}

fn cp_loss_frontend(prev: &InsightScore, next: &InsightScore, color: Color) -> f64 {
    (normalized_cp_frontend(prev, color) - normalized_cp_frontend(next, color)).max(0.0)
}

fn classify_by_drop(prev: &InsightScore, next: &InsightScore, color: Color) -> Option<MoveQualityKey> {
    let drop = win_chance(normalized_cp_frontend(prev, color))
        - win_chance(normalized_cp_frontend(next, color));
    if drop > 20.0 {
        Some(MoveQualityKey::Blunder)
    } else if drop > 10.0 {
        Some(MoveQualityKey::Mistake)
    } else if drop > 5.0 {
        Some(MoveQualityKey::Inaccuracy)
    } else {
        None
    }
}

fn phase_key_for_ply(ply: u32) -> &'static str {
    if ply <= 24 {
        "opening"
    } else if ply <= 60 {
        "middlegame"
    } else {
        "endgame"
    }
}

fn finalize_phase(sum: f64, acpl_sum: f64, count: u32) -> PhaseAccuracy {
    if count == 0 {
        PhaseAccuracy {
            accuracy: None,
            acpl: None,
            move_count: 0,
        }
    } else {
        PhaseAccuracy {
            accuracy: Some(round1(sum / count as f64)),
            acpl: Some(round1(acpl_sum / count as f64)),
            move_count: count,
        }
    }
}

fn compute_accuracy_from_plies(plies: &[ParsedPly]) -> GameAccuracySummary {
    let mut white_counts = MoveQualityCounts::default();
    let mut black_counts = MoveQualityCounts::default();
    let mut white_phase = [(0.0f64, 0.0f64, 0u32); 3];
    let mut black_phase = [(0.0f64, 0.0f64, 0u32); 3];
    let mut eval_count = 0u32;
    let mut white_acc = 0.0;
    let mut white_acpl = 0.0;
    let mut white_moves = 0u32;
    let mut white_win = 0.0;
    let mut white_win_moves = 0u32;
    let mut black_acc = 0.0;
    let mut black_acpl = 0.0;
    let mut black_moves = 0u32;
    let mut black_win = 0.0;
    let mut black_win_moves = 0u32;
    let mut prev_eval: Option<InsightScore> = None;

    for (idx, ply) in plies.iter().enumerate() {
        let color = color_of(&ply.color);
        let phase_index = match phase_key_for_ply(ply.ply) {
            "opening" => 0,
            "middlegame" => 1,
            _ => 2,
        };
        let eval_after = ply
            .eval_after
            .clone()
            .map(|score| resolve_mate_zero_frontend(score, color));
        if let Some(after) = &eval_after {
            eval_count += 1;
            let chance = win_chance(normalized_cp_frontend(after, color));
            if color == Color::White {
                white_win += chance;
                white_win_moves += 1;
            } else {
                black_win += chance;
                black_win_moves += 1;
            }
        }
        let eval_before = match &prev_eval {
            Some(prev) => Some(prev.clone()),
            None if idx == 0 && eval_after.is_some() => Some(InsightScore {
                score_type: "cp".to_string(),
                value: INITIAL_CP,
            }),
            None => None,
        };
        let mut move_quality = ply.quality;
        if let (Some(before), Some(after)) = (&eval_before, &eval_after) {
            let acc = accuracy_frontend(before, after, color);
            let loss = cp_loss_frontend(before, after, color);
            if color == Color::White {
                white_acc += acc;
                white_acpl += loss;
                white_moves += 1;
            } else {
                black_acc += acc;
                black_acpl += loss;
                black_moves += 1;
            }
            let phase_acc = if color == Color::White {
                &mut white_phase[phase_index]
            } else {
                &mut black_phase[phase_index]
            };
            phase_acc.0 += acc;
            phase_acc.1 += loss;
            phase_acc.2 += 1;
            let before_chance = win_chance(normalized_cp_frontend(before, color));
            let after_chance = win_chance(normalized_cp_frontend(after, color));
            let can_relabel = move_quality.is_none()
                || matches!(
                    move_quality,
                    Some(
                        MoveQualityKey::Inaccuracy
                            | MoveQualityKey::Mistake
                            | MoveQualityKey::Blunder
                    )
                );
            if can_relabel && before_chance >= 70.0 && after_chance < 50.0 {
                move_quality = Some(MoveQualityKey::Miss);
            } else if move_quality.is_none() {
                move_quality = classify_by_drop(before, after, color);
            }
        }
        if color == Color::White {
            white_counts.add_key(move_quality);
        } else {
            black_counts.add_key(move_quality);
        }
        prev_eval = eval_after;
    }

    GameAccuracySummary {
        white_accuracy: (white_moves > 0).then(|| round1(white_acc / white_moves as f64)),
        black_accuracy: (black_moves > 0).then(|| round1(black_acc / black_moves as f64)),
        white_acpl: (white_moves > 0).then(|| round1(white_acpl / white_moves as f64)),
        black_acpl: (black_moves > 0).then(|| round1(black_acpl / black_moves as f64)),
        white_avg_win_chance: (white_win_moves >= 5)
            .then(|| round1(white_win / white_win_moves as f64)),
        black_avg_win_chance: (black_win_moves >= 5)
            .then(|| round1(black_win / black_win_moves as f64)),
        eval_count,
        white_counts,
        black_counts,
        white_phases: GamePhaseAccuracy {
            opening: finalize_phase(white_phase[0].0, white_phase[0].1, white_phase[0].2),
            middlegame: finalize_phase(white_phase[1].0, white_phase[1].1, white_phase[1].2),
            endgame: finalize_phase(white_phase[2].0, white_phase[2].1, white_phase[2].2),
        },
        black_phases: GamePhaseAccuracy {
            opening: finalize_phase(black_phase[0].0, black_phase[0].1, black_phase[0].2),
            middlegame: finalize_phase(black_phase[1].0, black_phase[1].1, black_phase[1].2),
            endgame: finalize_phase(black_phase[2].0, black_phase[2].1, black_phase[2].2),
        },
    }
}

pub fn compute_game_accuracy(moves_pgn: &str) -> GameAccuracySummary {
    compute_accuracy_from_plies(&parse_mainline_annotations(moves_pgn))
}

// --------------------------------------------------------------- headers

fn get_header_value(game: &NormalizedGame, keys: &[&str]) -> Option<String> {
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
    if !game.moves.is_empty() {
        for key in keys {
            let lower_moves = game.moves.to_ascii_lowercase();
            let needle = format!("[{}", key.to_ascii_lowercase());
            let mut from = 0usize;
            while let Some(found) = lower_moves[from..].find(needle.as_str()) {
                let after = from + found + needle.len();
                let rest = &game.moves[after..];
                if rest.starts_with(|c: char| c.is_whitespace()) {
                    let value_start = rest.trim_start();
                    if let Some(quoted) = value_start.strip_prefix('"') {
                        if let Some(end) = quoted.find('"') {
                            let value = quoted[..end].trim();
                            if !value.is_empty() {
                                return Some(value.to_string());
                            }
                        }
                    }
                }
                from = after;
            }
        }
    }
    None
}

pub fn get_opening_label(game: &NormalizedGame) -> Option<OpeningLabel> {
    let eco = get_header_value(game, &["ECO", "eco"]);
    let name = get_header_value(game, &["Opening", "opening"]);
    if eco.is_none() && name.is_none() {
        return None;
    }
    let key = match (&eco, &name) {
        (Some(eco), Some(name)) => format!("{eco}: {name}"),
        (None, Some(name)) => name.clone(),
        (Some(eco), None) => eco.clone(),
        (None, None) => unreachable!(),
    };
    Some(OpeningLabel { eco, name, key })
}

pub fn list_players_from_games(games: &[NormalizedGame]) -> Vec<PlayerCount> {
    // Preserve first-seen display casing and insertion order; BTreeMap keeps
    // deterministic iteration for equal counts.
    let mut counts: HashMap<String, (String, u32)> = HashMap::new();
    for game in games {
        for raw in [&game.white, &game.black] {
            let name = raw.trim();
            if name.is_empty() || name == "?" {
                continue;
            }
            let key = name.to_lowercase();
            counts
                .entry(key)
                .and_modify(|entry| entry.1 += 1)
                .or_insert_with(|| (name.to_string(), 1));
        }
    }
    let mut rows: Vec<PlayerCount> = counts
        .into_values()
        .map(|(name, count)| PlayerCount { name, count })
        .collect();
    rows.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    rows
}

fn without_extension(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    for suffix in [".pgn", ".sqlite", ".db3", ".db"] {
        if lower.ends_with(suffix) {
            return &name[..name.len() - suffix.len()];
        }
    }
    name
}

pub fn detect_account_player(
    db_title: Option<&str>,
    db_file: Option<&str>,
    games: &[NormalizedGame],
) -> Option<DetectedAccount> {
    let combined = format!(
        "{} {}",
        db_title.unwrap_or(""),
        db_file.unwrap_or("")
    )
    .to_lowercase();
    let platform = if combined.contains("lichess") {
        "lichess"
    } else if combined.contains("chesscom") || combined.contains("chess.com") {
        "chesscom"
    } else {
        return None;
    };
    if games.is_empty() {
        return None;
    }
    let raw_base = db_title.or(db_file).unwrap_or("");
    let base = without_extension(raw_base.rsplit(['/', '\\']).next().unwrap_or(raw_base));
    let lower_base = base.to_lowercase();
    let candidate = ["lichess", "chess.com", "chesscom"]
        .iter()
        .find_map(|suffix| {
            let needle = format!("{}", suffix);
            let idx = lower_base.rfind(needle.as_str())?;
            let rest = &base[..idx];
            let trimmed = rest.trim_end_matches(|c: char| c == '_' || c == '-' || c.is_whitespace());
            if trimmed.len() == rest.len() {
                return None;
            }
            let candidate = trimmed.trim();
            if candidate.is_empty() {
                None
            } else {
                Some(candidate.to_lowercase())
            }
        });
    let mut counts: HashMap<String, (String, u32)> = HashMap::new();
    for game in games {
        for raw in [&game.white, &game.black] {
            let name = raw.trim();
            if name.is_empty() || name == "?" {
                continue;
            }
            let key = name.to_lowercase();
            counts
                .entry(key)
                .and_modify(|entry| entry.1 += 1)
                .or_insert_with(|| (name.to_string(), 1));
        }
    }
    if let Some(candidate) = candidate {
        if let Some((display, _)) = counts.get(&candidate) {
            return Some(DetectedAccount {
                player: display.clone(),
                platform: platform.to_string(),
            });
        }
    }
    let mut top: Option<(String, u32)> = None;
    for entry in counts.values() {
        if top.as_ref().is_none_or(|(_, count)| entry.1 > *count) {
            top = Some(entry.clone());
        }
    }
    let (player, _) = top?;
    Some(DetectedAccount {
        player,
        platform: platform.to_string(),
    })
}

pub fn classify_termination(game: &NormalizedGame) -> String {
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
        "Time forfeit".to_string()
    } else if raw.contains("resign") {
        "Resignation".to_string()
    } else if raw.contains("mate") {
        "Checkmate".to_string()
    } else if raw.contains("abandon") {
        "Abandoned".to_string()
    } else if raw.contains("stalemate") {
        "Stalemate".to_string()
    } else if raw.contains("insufficient") {
        "Insufficient material".to_string()
    } else if raw.contains("repetition") {
        "Repetition".to_string()
    } else if raw.contains("agreement") {
        "Draw agreement".to_string()
    } else if raw.contains("fifty") || raw.contains("50-move") {
        "50-move rule".to_string()
    } else if raw.contains("draw") {
        "Draw".to_string()
    } else if raw.contains("normal") {
        "Normal finish".to_string()
    } else {
        match game.result {
            Outcome::Draw => "Draw",
            Outcome::WhiteWin | Outcome::BlackWin => "Decisive (unknown)",
            Outcome::Unknown => "Unknown",
        }
        .to_string()
    }
}

pub fn time_control_seconds(time_control: Option<&str>) -> Option<f64> {
    let value = time_control?.trim();
    if value.is_empty() || value == "-" || value == "?" {
        return None;
    }
    let first = value.split(':').next()?;
    let base = first.rsplit('/').next().unwrap_or(first);
    let seconds = base.split('+').next()?.trim().parse::<f64>().ok()?;
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

pub fn compute_performance_rating(opponent_avg_elo: f64, score_pct: f64) -> i32 {
    let p = (score_pct / 100.0).clamp(0.001, 0.999);
    let dp = (400.0 * (p / (1.0 - p)).log10()).clamp(-800.0, 800.0);
    (opponent_avg_elo + dp + 0.5).floor() as i32
}

// --------------------------------------------------------- chart builder

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InsightMetricKey {
    Accuracy,
    Acpl,
    Score,
    Blunders,
    Mistakes,
    Misses,
    FastShare,
    PeakWinChance,
    FinalWinChance,
    WorstLoss,
    OpponentAccuracy,
    AccuracyDiff,
    ExpectedScore,
    ClockDiff,
    MinClock,
    PlayerErrors,
    OpponentErrors,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InsightDimensionKey {
    Opening,
    Phase,
    OpponentRating,
    Speed,
    Color,
    Termination,
    FirstMove,
    Form,
    Result,
    Month,
    Weekday,
    Hour,
    Event,
    Site,
    Round,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InsightAggregation {
    #[default]
    Average,
    Median,
    Games,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsightChartPoint {
    pub label: String,
    pub value: f64,
    pub games: usize,
}

pub const INSIGHT_AGGREGATIONS: &[(&str, &str)] = &[
    ("average", "Average"),
    ("median", "Median"),
    ("games", "Games"),
];

pub const INSIGHT_AGGREGATION_KEYS: &[(&str, &str)] = &[
    ("average", "Insights.Aggregation.Average"),
    ("median", "Insights.Aggregation.Median"),
    ("games", "Insights.Aggregation.Games"),
];

pub const INSIGHT_METRICS: &[(&str, &str, bool)] = &[
    ("accuracy", "Accuracy", true),
    ("acpl", "Avg centipawn loss", true),
    ("score", "Score", false),
    ("blunders", "Blunders per game", false),
    ("mistakes", "Mistakes per game", false),
    ("misses", "Missed wins per game", false),
    ("fastShare", "Fast-move share", false),
    ("peakWinChance", "Peak win chance", false),
    ("finalWinChance", "Final win chance", false),
    ("worstLoss", "Worst loss (cp)", false),
    ("opponentAccuracy", "Opponent accuracy", false),
    ("accuracyDiff", "Accuracy difference", false),
    ("expectedScore", "Expected score", false),
    ("clockDiff", "Clock difference", false),
    ("minClock", "Lowest clock", false),
    ("playerErrors", "Your errors per game", false),
    ("opponentErrors", "Opponent errors per game", false),
];

pub const INSIGHT_METRIC_KEYS: &[(&str, &str)] = &[
    ("accuracy", "Insights.Metric.Accuracy"),
    ("acpl", "Insights.Metric.AvgCentipawnLoss"),
    ("score", "Insights.Score"),
    ("blunders", "Insights.Metric.BlundersPerGame"),
    ("mistakes", "Insights.Metric.MistakesPerGame"),
    ("misses", "Insights.Metric.MissedWinsPerGame"),
    ("fastShare", "Insights.Metric.FastMoveShare"),
    ("peakWinChance", "Insights.Metric.PeakWinChance"),
    ("finalWinChance", "Insights.Metric.FinalWinChance"),
    ("worstLoss", "Insights.Metric.WorstLoss"),
    ("opponentAccuracy", "Insights.Metric.OpponentAccuracy"),
    ("accuracyDiff", "Insights.Metric.AccuracyDiff"),
    ("expectedScore", "Insights.Metric.ExpectedScore"),
    ("clockDiff", "Insights.Metric.ClockDiff"),
    ("minClock", "Insights.Metric.MinClock"),
    ("playerErrors", "Insights.Metric.YourErrors"),
    ("opponentErrors", "Insights.Metric.OpponentErrors"),
];

pub const INSIGHT_DIMENSIONS: &[(&str, &str)] = &[
    ("opening", "Opening"),
    ("phase", "Game phase"),
    ("opponentRating", "Opponent rating"),
    ("speed", "Time control"),
    ("color", "Color"),
    ("termination", "Termination"),
    ("firstMove", "First move"),
    ("form", "Recent form"),
    ("result", "Result"),
    ("month", "Month"),
    ("weekday", "Weekday"),
    ("hour", "Hour of day"),
    ("event", "Event"),
    ("site", "Site"),
    ("round", "Round"),
];

pub const INSIGHT_DIMENSION_KEYS: &[(&str, &str)] = &[
    ("opening", "Insights.Opening"),
    ("phase", "Insights.Dimension.GamePhase"),
    ("opponentRating", "Insights.Dimension.OpponentRating"),
    ("speed", "Insights.Dimension.TimeControl"),
    ("color", "Insights.Dimension.Color"),
    ("termination", "Insights.Dimension.Termination"),
    ("firstMove", "Insights.Dimension.FirstMove"),
    ("form", "Insights.Dimension.RecentForm"),
    ("result", "Board.Analysis.Result"),
    ("month", "Insights.Dimension.Month"),
    ("weekday", "Insights.Dimension.Weekday"),
    ("hour", "Insights.Dimension.Hour"),
    ("event", "Insights.Dimension.Event"),
    ("site", "Insights.Dimension.Site"),
    ("round", "Insights.Dimension.Round"),
];

pub const CLOCK_BUCKET_KEYS: &[(&str, &str)] = &[
    ("Lowest clock quartile", "Insights.ClockBucket.Lowest"),
    ("Low clock quartile", "Insights.ClockBucket.Low"),
    ("Medium clock quartile", "Insights.ClockBucket.Medium"),
    ("High clock quartile", "Insights.ClockBucket.High"),
];

pub const TREND_LABEL_KEYS: &[(&str, &str)] = &[
    ("Accuracy over games", "Insights.Trend.AccuracyOverGames"),
    ("Accuracy vs opponent rating", "Insights.Trend.AccuracyVsRating"),
    ("Centipawn loss vs clock", "Insights.Trend.CpLossVsClock"),
    ("Score vs opponent rating", "Insights.Trend.ScoreVsRating"),
];

pub const TERMINATION_KEYS: &[(&str, &str)] = &[
    ("Time forfeit", "Insights.Termination.TimeForfeit"),
    ("Resignation", "Insights.Termination.Resignation"),
    ("Checkmate", "Common.Checkmate"),
    ("Abandoned", "Insights.Termination.Abandoned"),
    ("Stalemate", "Common.Stalemate"),
    ("Insufficient material", "Insights.Termination.InsufficientMaterial"),
    ("Repetition", "Insights.Termination.Repetition"),
    ("Draw agreement", "Insights.Termination.DrawAgreement"),
    ("50-move rule", "Insights.Termination.FiftyMoveRule"),
    ("Draw", "Insights.Termination.Draw"),
    ("Normal finish", "Insights.Termination.NormalFinish"),
    ("Decisive (unknown)", "Insights.Termination.DecisiveUnknown"),
    ("Unknown", "Common.Unknown"),
];

pub const INSIGHT_CHART_LABEL_KEYS: &[(&str, &str)] = &[
    ("White", "Common.White"),
    ("Black", "Common.Black"),
    ("Win", "Insights.Result.Win"),
    ("Draw", "Insights.Result.Draw"),
    ("Loss", "Insights.Result.Loss"),
    ("Opening", "Insights.Opening"),
    ("Middlegame", "Board.Analysis.Middlegame"),
    ("Endgame", "Board.Analysis.Endgame"),
    ("Earlier games", "Insights.Group.EarlierGames"),
    ("Recent games", "Insights.Group.RecentGames"),
    ("Stronger opponents", "Insights.Group.StrongerOpponents"),
    ("Weaker opponents", "Insights.Group.WeakerOpponents"),
    ("bullet", "TimeControl.Bullet"),
    ("blitz", "TimeControl.Blitz"),
    ("rapid", "TimeControl.Rapid"),
    ("classical", "TimeControl.Classical"),
    ("correspondence", "TimeControl.Correspondence"),
    ("Time forfeit", "Insights.Termination.TimeForfeit"),
    ("Resignation", "Insights.Termination.Resignation"),
    ("Checkmate", "Common.Checkmate"),
    ("Abandoned", "Insights.Termination.Abandoned"),
    ("Stalemate", "Common.Stalemate"),
    ("Insufficient material", "Insights.Termination.InsufficientMaterial"),
    ("Repetition", "Insights.Termination.Repetition"),
    ("Draw agreement", "Insights.Termination.DrawAgreement"),
    ("50-move rule", "Insights.Termination.FiftyMoveRule"),
    ("Draw", "Insights.Termination.Draw"),
    ("Normal finish", "Insights.Termination.NormalFinish"),
    ("Decisive (unknown)", "Insights.Termination.DecisiveUnknown"),
    ("Unknown", "Common.Unknown"),
];

pub const SKILL_KEYS: &[(&str, &str)] = &[
    ("opening", "Insights.Deep.Skill.Opening"),
    ("middlegame", "Insights.Deep.Skill.Middlegame"),
    ("endgame", "Insights.Deep.Skill.Endgame"),
    ("tactics", "Insights.Deep.Skill.Tactics"),
    ("timeManagement", "Insights.Deep.Skill.TimeManagement"),
    ("consistency", "Insights.Deep.Skill.Consistency"),
    ("conversion", "Insights.Deep.Skill.Conversion"),
];

pub const ARCHETYPE_KEYS: &[(&str, &str)] = &[
    ("converter", "Insights.Deep.Archetype.Converter"),
    ("streaky", "Insights.Deep.Archetype.Streaky"),
    ("endgameGrinder", "Insights.Deep.Archetype.EndgameGrinder"),
    ("openingExpert", "Insights.Deep.Archetype.OpeningExpert"),
    ("timeScrambler", "Insights.Deep.Archetype.TimeScrambler"),
    ("clutchDefender", "Insights.Deep.Archetype.ClutchDefender"),
];

pub const ACCURACY_DIFF_KEYS: &[(&str, &str)] = &[
    ("muchBetter", "Insights.Bucket.muchBetter"),
    ("better", "Insights.Bucket.better"),
    ("even", "Insights.Bucket.even"),
    ("worse", "Insights.Bucket.worse"),
    ("muchWorse", "Insights.Bucket.muchWorse"),
];

pub const PIECE_ROLE_KEYS: &[(&str, &str)] = &[
    ("king", "Scoutfish.Piece.King"),
    ("queen", "Scoutfish.Piece.Queen"),
    ("rook", "Scoutfish.Piece.Rook"),
    ("bishop", "Scoutfish.Piece.Bishop"),
    ("knight", "Scoutfish.Piece.Knight"),
    ("pawn", "Scoutfish.Piece.Pawn"),
];

pub fn key_for<'a>(table: &[(&str, &'a str)], label: &str) -> Option<&'a str> {
    table
        .iter()
        .find(|(name, _)| *name == label)
        .map(|(_, key)| *key)
}

fn js_round_i64(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

/// Formatting used by `INSIGHT_METRICS[*].format` in v0.3.3.
pub fn format_metric_value(metric: InsightMetricKey, value: f64) -> String {
    match metric {
        InsightMetricKey::Accuracy
        | InsightMetricKey::PeakWinChance
        | InsightMetricKey::FinalWinChance
        | InsightMetricKey::OpponentAccuracy => format!("{}%", round1(value)),
        InsightMetricKey::Acpl
        | InsightMetricKey::Blunders
        | InsightMetricKey::Mistakes
        | InsightMetricKey::Misses
        | InsightMetricKey::WorstLoss
        | InsightMetricKey::PlayerErrors
        | InsightMetricKey::OpponentErrors => format!("{}", round1(value)),
        InsightMetricKey::Score | InsightMetricKey::FastShare | InsightMetricKey::ExpectedScore => {
            format!("{}%", js_round_i64(value * 100.0))
        }
        InsightMetricKey::AccuracyDiff => {
            format!(
                "{}{}%",
                if value > 0.0 { "+" } else { "" },
                round1(value)
            )
        }
        InsightMetricKey::ClockDiff => {
            format!(
                "{}{}%",
                if value > 0.0 { "+" } else { "" },
                js_round_i64(value)
            )
        }
        InsightMetricKey::MinClock => format!("{}%", js_round_i64(value)),
    }
}

pub fn metric_supports_phase(metric: InsightMetricKey) -> bool {
    matches!(metric, InsightMetricKey::Accuracy | InsightMetricKey::Acpl)
}

#[allow(dead_code)]
fn metric_key_name(metric: InsightMetricKey) -> &'static str {
    match metric {
        InsightMetricKey::Accuracy => "accuracy",
        InsightMetricKey::Acpl => "acpl",
        InsightMetricKey::Score => "score",
        InsightMetricKey::Blunders => "blunders",
        InsightMetricKey::Mistakes => "mistakes",
        InsightMetricKey::Misses => "misses",
        InsightMetricKey::FastShare => "fastShare",
        InsightMetricKey::PeakWinChance => "peakWinChance",
        InsightMetricKey::FinalWinChance => "finalWinChance",
        InsightMetricKey::WorstLoss => "worstLoss",
        InsightMetricKey::OpponentAccuracy => "opponentAccuracy",
        InsightMetricKey::AccuracyDiff => "accuracyDiff",
        InsightMetricKey::ExpectedScore => "expectedScore",
        InsightMetricKey::ClockDiff => "clockDiff",
        InsightMetricKey::MinClock => "minClock",
        InsightMetricKey::PlayerErrors => "playerErrors",
        InsightMetricKey::OpponentErrors => "opponentErrors",
    }
}

fn sample_metric_value(sample: &InsightSample, metric: InsightMetricKey) -> Option<f64> {
    Some(match metric {
        InsightMetricKey::Accuracy => sample.accuracy?,
        InsightMetricKey::Acpl => sample.acpl?,
        InsightMetricKey::Score => match sample.outcome.as_deref()? {
            "win" => 1.0,
            "draw" => 0.5,
            _ => 0.0,
        },
        InsightMetricKey::Blunders => sample.blunders as f64,
        InsightMetricKey::Mistakes => sample.mistakes as f64,
        InsightMetricKey::Misses => sample.misses as f64,
        InsightMetricKey::FastShare => sample.fast_share?,
        InsightMetricKey::PeakWinChance => sample.peak_win_chance?,
        InsightMetricKey::FinalWinChance => sample.final_win_chance?,
        InsightMetricKey::WorstLoss => sample.worst_loss_cp,
        InsightMetricKey::OpponentAccuracy => sample.opponent_accuracy?,
        InsightMetricKey::AccuracyDiff => sample.accuracy_diff?,
        InsightMetricKey::ExpectedScore => sample.expected_score?,
        InsightMetricKey::ClockDiff => sample.avg_clock_diff_pct?,
        InsightMetricKey::MinClock => sample.min_clock_pct?,
        InsightMetricKey::PlayerErrors => sample.player_errors? as f64,
        InsightMetricKey::OpponentErrors => sample.opponent_errors? as f64,
    })
}

fn rating_slot_resolver(samples: &[InsightSample]) -> Box<dyn Fn(Option<i32>) -> Option<String>> {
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

/// English short weekday labels matching `en-US` `Intl.DateTimeFormat("short")`.
const WEEKDAY_LABELS_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

pub fn weekday_label(index: u32) -> String {
    WEEKDAY_LABELS_EN.get(index as usize).copied().unwrap_or("Mon").to_string()
}

/// TS `buildInsightChart` with the source grouping/aggregation rules.
pub fn build_insight_chart(
    samples: &[InsightSample],
    metric: InsightMetricKey,
    dimension: InsightDimensionKey,
    aggregation: InsightAggregation,
) -> Vec<InsightChartPoint> {
    build_insight_chart_with_weekdays(
        samples,
        metric,
        dimension,
        aggregation,
        |index| weekday_label(index),
    )
}

/// Same as [`build_insight_chart`], with caller-supplied localized short
/// weekday labels (the source uses `Intl.DateTimeFormat`).
pub fn build_insight_chart_with_weekdays<F>(
    samples: &[InsightSample],
    metric: InsightMetricKey,
    dimension: InsightDimensionKey,
    aggregation: InsightAggregation,
    weekday: F,
) -> Vec<InsightChartPoint>
where
    F: Fn(u32) -> String,
{
    if dimension == InsightDimensionKey::Phase && !metric_supports_phase(metric) {
        return Vec::new();
    }
    if dimension == InsightDimensionKey::Phase && aggregation == InsightAggregation::Games {
        return Vec::new();
    }
    let mut groups: HashMap<String, Vec<f64>> = HashMap::new();
    let mut add = |label: Option<String>, value: Option<f64>| {
        let Some(label) = label else { return };
        if label.is_empty() {
            return;
        }
        if aggregation != InsightAggregation::Games
            && value.is_none_or(|value| !value.is_finite())
        {
            return;
        }
        let values = groups.entry(label).or_default();
        values.push(if aggregation == InsightAggregation::Games {
            1.0
        } else {
            value.unwrap_or(0.0)
        });
    };

    if dimension == InsightDimensionKey::Phase {
        for sample in samples {
            for (phase_name, accuracy, acpl) in [
                ("Opening", sample.phase_accuracy.opening, sample.phase_acpl.opening),
                ("Middlegame", sample.phase_accuracy.middlegame, sample.phase_acpl.middlegame),
                ("Endgame", sample.phase_accuracy.endgame, sample.phase_acpl.endgame),
            ] {
                add(
                    Some(phase_name.to_string()),
                    if metric == InsightMetricKey::Accuracy {
                        accuracy
                    } else {
                        acpl
                    },
                );
            }
        }
    } else {
        let rating_slot = if dimension == InsightDimensionKey::OpponentRating {
            Some(rating_slot_resolver(samples))
        } else {
            None
        };
        let half = (samples.len() as f64 / 2.0).ceil() as u32;
        for sample in samples {
            let value = sample_metric_value(sample, metric);
            let label = match dimension {
                InsightDimensionKey::Opening => sample.opening.clone(),
                InsightDimensionKey::OpponentRating => {
                    rating_slot.as_deref().and_then(|slot| slot(sample.opponent_elo))
                }
                InsightDimensionKey::Speed => (sample.speed != "unknown").then(|| sample.speed.clone()),
                InsightDimensionKey::Color => Some(
                    if sample.color == "white" { "White" } else { "Black" }.to_string(),
                ),
                InsightDimensionKey::Termination => Some(sample.termination.clone()),
                InsightDimensionKey::FirstMove => sample.first_move.clone(),
                InsightDimensionKey::Form => {
                    if samples.len() < 6 {
                        None
                    } else if sample.index < half {
                        Some("Recent games".to_string())
                    } else {
                        Some("Earlier games".to_string())
                    }
                }
                InsightDimensionKey::Result => sample.outcome.as_deref().map(|outcome| {
                    match outcome {
                        "win" => "Win",
                        "draw" => "Draw",
                        "loss" => "Loss",
                        _ => "",
                    }
                    .to_string()
                }),
                InsightDimensionKey::Month => parse_insights_date(&sample.date)
                    .map(|ms| format_insights_date(ms)[..7].to_string()),
                InsightDimensionKey::Weekday => sample.weekday.map(|day| weekday(day)),
                InsightDimensionKey::Hour => sample.hour.map(|hour| {
                    let start = (hour / 3) * 3;
                    format!("{start}–{}", start + 2)
                }),
                InsightDimensionKey::Event => sample.event.clone(),
                InsightDimensionKey::Site => sample.site.clone(),
                InsightDimensionKey::Round => sample
                    .round
                    .as_deref()
                    .map(str::trim)
                    .and_then(|round| {
                        let start = round.find(|c: char| c.is_ascii_digit())?;
                        let digits: String = round[start..]
                            .chars()
                            .take_while(|c| c.is_ascii_digit())
                            .collect();
                        (!digits.is_empty()).then_some(digits)
                    }),
                InsightDimensionKey::Phase => None,
            };
            add(label, value);
        }
    }
    drop(add);

    let mut points: Vec<InsightChartPoint> = groups
        .into_iter()
        .map(|(label, values)| {
            let mut sorted = values.clone();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let value = match aggregation {
                InsightAggregation::Median => {
                    let len = sorted.len();
                    let lo = sorted[(len - 1) / 2];
                    let hi = sorted[(len - 1).div_ceil(2)];
                    (lo + hi) / 2.0
                }
                InsightAggregation::Games => values.len() as f64,
                InsightAggregation::Average => mean(&values),
            };
            InsightChartPoint {
                label,
                value: round3(value),
                games: values.len(),
            }
        })
        .collect();

    match dimension {
        InsightDimensionKey::Phase => points,
        InsightDimensionKey::Form => {
            points.sort_by_key(|point| {
                if point.label == "Earlier games" { 0 } else { 1 }
            });
            points
        }
        InsightDimensionKey::OpponentRating => {
            points.sort_by(|a, b| {
                let left = a
                    .label
                    .split('–')
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let right = b
                    .label
                    .split('–')
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                left.partial_cmp(&right).unwrap_or(std::cmp::Ordering::Equal)
            });
            points
        }
        InsightDimensionKey::Month => {
            points.sort_by(|a, b| a.label.cmp(&b.label));
            points
        }
        InsightDimensionKey::Weekday => {
            let order: Vec<String> = (0..7).map(|index| weekday(index)).collect();
            points.sort_by_key(|point| {
                order
                    .iter()
                    .position(|label| label == &point.label)
                    .unwrap_or(usize::MAX)
            });
            points
        }
        InsightDimensionKey::Hour => {
            points.sort_by(|a, b| {
                let left = a
                    .label
                    .split('–')
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let right = b
                    .label
                    .split('–')
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                left.partial_cmp(&right).unwrap_or(std::cmp::Ordering::Equal)
            });
            points
        }
        InsightDimensionKey::Round => {
            points.sort_by(|a, b| {
                let left = a.label.parse::<f64>().unwrap_or(0.0);
                let right = b.label.parse::<f64>().unwrap_or(0.0);
                left.partial_cmp(&right).unwrap_or(std::cmp::Ordering::Equal)
            });
            points
        }
        InsightDimensionKey::Result => {
            let order = ["Win", "Draw", "Loss"];
            points.sort_by_key(|point| {
                order
                    .iter()
                    .position(|label| *label == point.label)
                    .unwrap_or(usize::MAX)
            });
            points
        }
        _ => {
            points.sort_by(|a, b| {
                b.value
                    .partial_cmp(&a.value)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.games.cmp(&a.games))
            });
            points
        }
    }
}

/// Convenience used by callers that have the JSON samples from
/// [`crate::insights_dataset::compute_insights_value`].
pub fn chart_points_from_json(
    samples: &serde_json::Value,
    metric: InsightMetricKey,
    dimension: InsightDimensionKey,
    aggregation: InsightAggregation,
) -> Result<Vec<InsightChartPoint>, serde_json::Error> {
    let parsed: Vec<InsightSample> = serde_json::from_value(samples.clone())?;
    Ok(build_insight_chart(&parsed, metric, dimension, aggregation))
}

/// Maps a generated chart label to its translation key when one exists.
pub fn chart_label_key(label: &str) -> Option<&'static str> {
    key_for(INSIGHT_CHART_LABEL_KEYS, label)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_game(overrides: impl FnOnce(&mut NormalizedGame)) -> NormalizedGame {
        let mut game = NormalizedGame {
            id: 1,
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into(),
            event: "Rated Blitz".into(),
            site: "lichess.org".into(),
            date: Some("2026.01.01".into()),
            time: None,
            round: None,
            white: "Alice".into(),
            white_elo: Some(1800),
            black: "Bob".into(),
            black_elo: Some(1750),
            result: Outcome::WhiteWin,
            ply_count: Some(6),
            moves: String::new(),
            time_control: Some("180+0".into()),
            other: None,
        };
        overrides(&mut game);
        game
    }

    #[test]
    fn dates_parse_format_and_reject_invalid() {
        assert_eq!(parse_insights_date("2026.01.01"), Some(1_767_225_600_000));
        assert_eq!(format_insights_date(1_767_225_600_000), "2026.01.01");
        assert_eq!(parse_insights_date("2026-01-01"), None);
        assert_eq!(parse_insights_date("2026.02.30"), None);
        assert_eq!(parse_insights_date("12026.01.01"), None);
        assert_eq!(parse_insights_date("2024.02.29").is_some(), true);
        assert_eq!(parse_insights_date("2023.02.29"), None);
    }

    #[test]
    fn annotations_parse_tags_nags_and_variations() {
        let pgn = "1. e4 {[%eval 0.28]} e5 {[%eval 0.30]} (1... c5 {[%eval 0.10] $3}) 2. Nf3! {[%eval 0.35,18]} Nc6 $6 {[%eval 1.10]} 3. Bb5?? {[%eval -4.50]} 1-0";
        let plies = parse_mainline_annotations(pgn);
        assert_eq!(plies.len(), 5);
        assert_eq!(plies[0].ply, 1);
        assert_eq!(plies[0].color, "white");
        assert_eq!(plies[0].eval_after.as_ref().unwrap().value, 28);
        assert_eq!(plies[2].quality, Some(MoveQualityKey::Good));
        assert_eq!(plies[3].quality, Some(MoveQualityKey::Inaccuracy));
        assert_eq!(plies[4].quality, Some(MoveQualityKey::Blunder));
        assert_eq!(plies[4].eval_after.as_ref().unwrap().value, -450);
    }

    #[test]
    fn annotations_handle_mates_and_clocks() {
        let plies = parse_mainline_annotations(
            "1. f3 {[%eval -1.20]} e5 {[%eval -1.30]} 2. g4 {[%eval #-1]} Qh4# {[%eval #0]} 0-1",
        );
        assert_eq!(plies[2].eval_after.as_ref().unwrap().score_type, "mate");
        assert_eq!(plies[2].eval_after.as_ref().unwrap().value, -1);
        assert_eq!(plies[3].eval_after.as_ref().unwrap().value, 0);
        let clock = parse_mainline_annotations("1. e4 {[%clk 0:04:58]} e5 {[%clk 0:04:55]} 2. Nf3 {[%clk 0:04:40]}");
        assert_eq!(
            clock.iter().map(|p| p.clock_sec).collect::<Vec<_>>(),
            vec![Some(298.0), Some(295.0), Some(280.0)]
        );
    }

    #[test]
    fn accuracy_matches_frontend_behavior() {
        let summary = compute_game_accuracy("1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 1-0");
        assert_eq!(summary.white_accuracy, None);
        assert_eq!(summary.black_accuracy, None);
        assert_eq!(summary.eval_count, 0);

        let pgn = "1. e4 {[%eval 0.25]} e5 {[%eval 0.25]} 2. Nf3 {[%eval 0.25]} f6 {[%eval 2.80]} 3. Nxe5 {[%eval 2.85]} $3 fxe5 {[%eval 5.50]} 1-0";
        let summary = compute_game_accuracy(pgn);
        assert_eq!(summary.eval_count, 6);
        assert!(summary.white_accuracy.unwrap() > 95.0);
        assert!(summary.white_accuracy.unwrap() <= 100.0);
        assert_eq!(summary.white_counts.brilliant, 1);

        let missed = compute_game_accuracy("1. e4 {[%eval 3.00]} e5 {[%eval 3.10]} 2. Qh5 {[%eval -0.50]} 1-0");
        assert_eq!(missed.white_counts.miss, 1);
    }

    #[test]
    fn performance_and_termination_helpers() {
        assert_eq!(compute_performance_rating(1800.0, 50.0), 1800);
        assert!(compute_performance_rating(1800.0, 75.0) > 1800);
        assert_eq!(compute_performance_rating(1800.0, 0.0), 1000);
        assert_eq!(compute_performance_rating(1800.0, 100.0), 2600);
        assert_eq!(
            classify_termination(&make_game(|g| {
                g.other = Some([("Termination".into(), "Alice won by resignation".into())].into());
            })),
            "Resignation"
        );
        assert_eq!(
            classify_termination(&make_game(|g| {
                g.other = Some([("Termination".into(), "Time forfeit".into())].into());
            })),
            "Time forfeit"
        );
        assert_eq!(
            classify_termination(&make_game(|g| g.result = Outcome::Draw)),
            "Draw"
        );
    }

    #[test]
    fn account_detection_and_player_listing() {
        let games = vec![
            make_game(|g| {
                g.white = "MagnusCarlsen".into();
                g.black = "Opp1".into();
            }),
            make_game(|g| {
                g.white = "Opp2".into();
                g.black = "MagnusCarlsen".into();
            }),
            make_game(|g| {
                g.white = "MagnusCarlsen".into();
                g.black = "Opp3".into();
            }),
        ];
        let detected = detect_account_player(
            Some("MagnusCarlsen_lichess"),
            Some("magnuscarlsen_lichess.db3"),
            &games,
        )
        .unwrap();
        assert_eq!(detected.player, "MagnusCarlsen");
        assert_eq!(detected.platform, "lichess");
        assert!(detect_account_player(Some("Master Games 2026"), Some("masters.db3"), &games).is_none());
        let players = list_players_from_games(&games);
        assert_eq!(players[0], PlayerCount { name: "MagnusCarlsen".into(), count: 3 });
    }

    #[test]
    fn opening_labels_and_time_controls() {
        let game = make_game(|g| {
            g.other = Some(
                [
                    ("ECO".into(), "B20".into()),
                    ("Opening".into(), "Sicilian Defense".into()),
                ]
                .into(),
            );
        });
        let label = get_opening_label(&game).unwrap();
        assert_eq!(label.key, "B20: Sicilian Defense");
        assert_eq!(time_control_seconds(Some("300+0")), Some(300.0));
        assert_eq!(time_control_seconds(Some("40/7200:1800")), Some(7200.0));
        assert_eq!(time_control_seconds(Some("-")), None);
    }

    #[test]
    fn chart_builder_groups_and_orders() {
        let samples = vec![
            InsightSample {
                index: 0,
                date: "2026.01.01".into(),
                color: "white".into(),
                speed: "blitz".into(),
                termination: "Draw".into(),
                opening: Some("B20: Sicilian Defense".into()),
                first_move: Some("e4".into()),
                opponent_elo: Some(1700),
                outcome: Some("win".into()),
                accuracy: Some(90.0),
                acpl: Some(20.0),
                blunders: 0,
                mistakes: 0,
                misses: 0,
                fast_share: None,
                peak_win_chance: None,
                final_win_chance: None,
                worst_loss_cp: 0.0,
                phase_accuracy: PhaseValues::default(),
                phase_acpl: PhaseValues::default(),
                plies: None,
                player_elo: None,
                opponent_accuracy: None,
                opponent_acpl: None,
                accuracy_diff: None,
                expected_score: None,
                player_errors: None,
                opponent_errors: None,
                avg_clock_diff_pct: None,
                min_clock_pct: None,
                final_clock: None,
                avg_spent: None,
                moves_below_30_pct: None,
                moves_below_10_pct: None,
                clock_at_20_pct: None,
                clock_at_30_pct: None,
                clock_at_40_pct: None,
                weekday: None,
                hour: None,
                event: None,
                site: None,
                round: None,
            },
            InsightSample {
                index: 1,
                date: "2026.01.02".into(),
                color: "black".into(),
                speed: "blitz".into(),
                termination: "Draw".into(),
                opening: Some("B20: Sicilian Defense".into()),
                first_move: Some("d4".into()),
                opponent_elo: Some(1600),
                outcome: Some("draw".into()),
                accuracy: Some(80.0),
                acpl: Some(40.0),
                blunders: 0,
                mistakes: 1,
                misses: 0,
                fast_share: None,
                peak_win_chance: None,
                final_win_chance: None,
                worst_loss_cp: 0.0,
                phase_accuracy: PhaseValues::default(),
                phase_acpl: PhaseValues::default(),
                plies: None,
                player_elo: None,
                opponent_accuracy: None,
                opponent_acpl: None,
                accuracy_diff: None,
                expected_score: None,
                player_errors: None,
                opponent_errors: None,
                avg_clock_diff_pct: None,
                min_clock_pct: None,
                final_clock: None,
                avg_spent: None,
                moves_below_30_pct: None,
                moves_below_10_pct: None,
                clock_at_20_pct: None,
                clock_at_30_pct: None,
                clock_at_40_pct: None,
                weekday: None,
                hour: None,
                event: None,
                site: None,
                round: None,
            },
        ];
        let points = build_insight_chart(
            &samples,
            InsightMetricKey::Accuracy,
            InsightDimensionKey::Opening,
            InsightAggregation::Average,
        );
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].value, 85.0);
        assert_eq!(points[0].games, 2);
        let counts = build_insight_chart(
            &samples,
            InsightMetricKey::Accuracy,
            InsightDimensionKey::Opening,
            InsightAggregation::Games,
        );
        assert_eq!(counts[0].value, 2.0);
        assert!(build_insight_chart(
            &samples,
            InsightMetricKey::Blunders,
            InsightDimensionKey::Phase,
            InsightAggregation::Average
        )
        .is_empty());
    }
}
