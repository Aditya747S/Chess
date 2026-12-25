//! Database & player insights analytics ported from v0.3.3
//! `src/utils/databaseInsights.ts`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::dataset_analysis::{GameSpeed, game_speed};

pub const CLOCK_BUCKET_KEYS: &[(&str, &str)] = &[
    ("plenty", "Insights.Clock.Plenty"),
    ("normal", "Insights.Clock.Normal"),
    ("low", "Insights.Clock.Low"),
    ("scramble", "Insights.Clock.Scramble"),
];

pub const TREND_LABEL_KEYS: &[(&str, &str)] = &[
    ("improving", "Insights.Trend.Improving"),
    ("steady", "Insights.Trend.Steady"),
    ("declining", "Insights.Trend.Declining"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveQualityCounts {
    pub best: usize,
    pub excellent: usize,
    pub good: usize,
    pub inaccuracy: usize,
    pub mistake: usize,
    pub blunder: usize,
    pub brilliant: usize,
    pub great: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideRecord {
    pub games: usize,
    pub wins: usize,
    pub draws: usize,
    pub losses: usize,
}

impl SideRecord {
    pub fn record(&mut self, score: i8) {
        self.games += 1;
        match score {
            1 => self.wins += 1,
            0 => self.draws += 1,
            _ => self.losses += 1,
        }
    }

    pub fn win_rate(&self) -> f64 {
        if self.games == 0 {
            0.0
        } else {
            self.wins as f64 / self.games as f64
        }
    }

    pub fn score_rate(&self) -> f64 {
        if self.games == 0 {
            0.0
        } else {
            (self.wins as f64 + 0.5 * self.draws as f64) / self.games as f64
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminationStat {
    pub label: String,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpeedPerformance {
    pub speed: GameSpeed,
    pub record: SideRecord,
    pub avg_rating: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpeningPerformance {
    pub name: String,
    pub eco: Option<String>,
    pub record: SideRecord,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GameLengthStats {
    pub avg_plies: f64,
    pub min_plies: usize,
    pub max_plies: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PhaseAccuracy {
    pub opening: Option<f64>,
    pub middlegame: Option<f64>,
    pub endgame: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GameAccuracySummary {
    pub white_accuracy: Option<f64>,
    pub black_accuracy: Option<f64>,
    pub white_moves: MoveQualityCounts,
    pub black_moves: MoveQualityCounts,
    pub phase_accuracy: PhaseAccuracy,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RatingPoint {
    pub date: String,
    pub rating: i32,
    pub speed: GameSpeed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerCount {
    pub name: String,
    pub count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerInsights {
    pub player: String,
    pub total_games: usize,
    pub overall: SideRecord,
    pub as_white: SideRecord,
    pub as_black: SideRecord,
    pub length: GameLengthStats,
    pub by_speed: Vec<SpeedPerformance>,
    pub top_openings: Vec<OpeningPerformance>,
    pub rating_history: Vec<RatingPoint>,
}

/// Minimal game record needed to compute database/player insights without
/// tying `insights` to DuckDB or GPUI.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsightGameRecord {
    pub white: String,
    pub black: String,
    pub white_elo: Option<i32>,
    pub black_elo: Option<i32>,
    /// `"1-0"`, `"0-1"`, `"1/2-1/2"`, or `"*"`.
    pub result: String,
    pub event: Option<String>,
    pub date: Option<String>,
    pub time_control: Option<String>,
    pub eco: Option<String>,
    pub opening: Option<String>,
    pub ply_count: usize,
}

/// Parses `YYYY.MM.DD` / `YYYY-MM-DD` PGN dates into `(year, month, day)`.
pub fn parse_insights_date(date: Option<&str>) -> Option<(i32, u32, u32)> {
    let raw = date?.trim();
    let sep = if raw.contains('.') { '.' } else { '-' };
    let mut parts = raw.split(sep);
    let y = parts.next()?.parse::<i32>().ok()?;
    let m = parts.next()?.parse::<u32>().ok()?;
    let d = parts.next()?.parse::<u32>().ok()?;
    if (1..=12).contains(&m) && (1..=31).contains(&d) {
        Some((y, m, d))
    } else {
        None
    }
}

pub fn format_insights_date(y: i32, m: u32, d: u32) -> String {
    format!("{y:04}.{m:02}.{d:02}")
}

/// Extracts base seconds from a PGN time control string (`"300+2"` -> `Some(300)`).
pub fn time_control_seconds(time_control: Option<&str>) -> Option<f64> {
    let tc = time_control?.trim();
    if tc.is_empty() || tc == "-" {
        return None;
    }
    let tail = tc.rsplit(':').next().unwrap_or(tc);
    let base = tail.split('+').next()?.parse::<f64>().ok()?;
    (base.is_finite() && base > 0.0).then_some(base)
}

pub fn get_opening_label(eco: Option<&str>, opening: Option<&str>) -> String {
    match (eco.filter(|s| !s.is_empty()), opening.filter(|s| !s.is_empty())) {
        (Some(e), Some(o)) => format!("{e} {o}"),
        (Some(e), None) => e.to_owned(),
        (None, Some(o)) => o.to_owned(),
        (None, None) => "Unknown".to_owned(),
    }
}

/// Lists distinct players sorted by descending game count.
pub fn list_players_from_games(games: &[InsightGameRecord]) -> Vec<PlayerCount> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for g in games {
        if !g.white.trim().is_empty() {
            *counts.entry(g.white.clone()).or_default() += 1;
        }
        if !g.black.trim().is_empty() {
            *counts.entry(g.black.clone()).or_default() += 1;
        }
    }
    let mut list: Vec<PlayerCount> = counts
        .into_iter()
        .map(|(name, count)| PlayerCount { name, count })
        .collect();
    list.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    list
}

/// Computes aggregated insights for a single player across `games`.
pub fn compute_player_insights(player: &str, games: &[InsightGameRecord]) -> PlayerInsights {
    let target = player.trim().to_lowercase();
    let mut out = PlayerInsights {
        player: player.to_owned(),
        ..Default::default()
    };

    let mut total_plies = 0usize;
    let mut min_plies = usize::MAX;
    let mut max_plies = 0usize;
    let mut speed_map: BTreeMap<GameSpeed, (SideRecord, f64, usize)> = BTreeMap::new();
    let mut opening_map: BTreeMap<String, (Option<String>, SideRecord)> = BTreeMap::new();

    for g in games {
        let is_white = g.white.trim().to_lowercase() == target;
        let is_black = g.black.trim().to_lowercase() == target;
        if !is_white && !is_black {
            continue;
        }

        let outcome_score: Option<i8> = match g.result.trim() {
            "1-0" => Some(if is_white { 1 } else { -1 }),
            "0-1" => Some(if is_black { 1 } else { -1 }),
            "1/2-1/2" => Some(0),
            _ => None,
        };
        let Some(score) = outcome_score else {
            continue;
        };

        out.total_games += 1;
        out.overall.record(score);
        if is_white {
            out.as_white.record(score);
        } else {
            out.as_black.record(score);
        }

        total_plies += g.ply_count;
        min_plies = min_plies.min(g.ply_count);
        max_plies = max_plies.max(g.ply_count);

        let speed = game_speed(g.event.as_deref(), g.time_control.as_deref());
        let elo = if is_white { g.white_elo } else { g.black_elo };
        let entry = speed_map.entry(speed).or_default();
        entry.0.record(score);
        if let Some(r) = elo {
            entry.1 += f64::from(r);
            entry.2 += 1;
            if let Some(date) = &g.date {
                out.rating_history.push(RatingPoint {
                    date: date.clone(),
                    rating: r,
                    speed,
                });
            }
        }

        let label = get_opening_label(g.eco.as_deref(), g.opening.as_deref());
        let op = opening_map
            .entry(label)
            .or_insert_with(|| (g.eco.clone(), SideRecord::default()));
        op.1.record(score);
    }

    if out.total_games > 0 {
        out.length = GameLengthStats {
            avg_plies: total_plies as f64 / out.total_games as f64,
            min_plies: if min_plies == usize::MAX { 0 } else { min_plies },
            max_plies,
        };
    }

    out.by_speed = speed_map
        .into_iter()
        .map(|(speed, (record, sum, count))| SpeedPerformance {
            speed,
            record,
            avg_rating: (count > 0).then_some(sum / count as f64),
        })
        .collect();

    let mut openings: Vec<OpeningPerformance> = opening_map
        .into_iter()
        .map(|(name, (eco, record))| OpeningPerformance { name, eco, record })
        .collect();
    openings.sort_by(|a, b| {
        b.record
            .games
            .cmp(&a.record.games)
            .then_with(|| a.name.cmp(&b.name))
    });
    openings.truncate(20);
    out.top_openings = openings;

    out.rating_history.sort_by(|a, b| a.date.cmp(&b.date));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_player_insights_summary() {
        let games = vec![
            InsightGameRecord {
                white: "Alice".to_owned(),
                black: "Bob".to_owned(),
                white_elo: Some(1800),
                black_elo: Some(1750),
                result: "1-0".to_owned(),
                time_control: Some("300+0".to_owned()),
                eco: Some("C50".to_owned()),
                opening: Some("Italian Game".to_owned()),
                ply_count: 60,
                date: Some("2026.01.01".to_owned()),
                ..Default::default()
            },
            InsightGameRecord {
                white: "Bob".to_owned(),
                black: "Alice".to_owned(),
                white_elo: Some(1760),
                black_elo: Some(1810),
                result: "1/2-1/2".to_owned(),
                time_control: Some("300+0".to_owned()),
                eco: Some("C50".to_owned()),
                opening: Some("Italian Game".to_owned()),
                ply_count: 80,
                date: Some("2026.01.02".to_owned()),
                ..Default::default()
            },
        ];
        let insights = compute_player_insights("Alice", &games);
        assert_eq!(insights.total_games, 2);
        assert_eq!(insights.overall.wins, 1);
        assert_eq!(insights.overall.draws, 1);
        assert_eq!(insights.length.avg_plies, 70.0);
        assert_eq!(insights.top_openings.len(), 1);
        assert_eq!(insights.rating_history.len(), 2);
    }
}
