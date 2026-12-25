//! Full database-wide batch insights aggregation mirroring v0.3.3
//! `src-tauri/src/insights.rs` (works over any streaming batch of
//! [`InsightGameRecord`]s without coupling `insights` to a specific DB driver).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::database_insights::{
    InsightGameRecord, OpeningPerformance, PlayerCount, SideRecord, SpeedPerformance,
    format_insights_date, parse_insights_date,
};
use crate::dataset_analysis::{GameSpeed, game_speed};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingBandStat {
    pub label: String,
    pub min_elo: i32,
    pub max_elo: i32,
    pub games: usize,
    pub white_wins: usize,
    pub draws: usize,
    pub black_wins: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DatabaseInsightsSummary {
    pub total_games: usize,
    pub decisive_games: usize,
    pub white_wins: usize,
    pub draws: usize,
    pub black_wins: usize,
    pub avg_plies: f64,
    pub min_date: Option<String>,
    pub max_date: Option<String>,
    pub by_speed: Vec<SpeedPerformance>,
    pub top_openings: Vec<OpeningPerformance>,
    pub top_players: Vec<PlayerCount>,
    pub rating_bands: Vec<RatingBandStat>,
}

/// Streaming accumulator for computing [`DatabaseInsightsSummary`] in bounded memory.
#[derive(Default)]
pub struct DatabaseInsightsAccumulator {
    total_games: usize,
    white_wins: usize,
    draws: usize,
    black_wins: usize,
    total_plies: u64,
    min_date: Option<i64>,
    max_date: Option<i64>,
    speed_map: BTreeMap<GameSpeed, SideRecord>,
    opening_map: BTreeMap<String, (Option<String>, Option<String>, SideRecord)>,
    player_map: BTreeMap<String, u32>,
    bands: [RatingBandStat; 6],
}

impl DatabaseInsightsAccumulator {
    pub fn new() -> Self {
        let bands = [
            RatingBandStat { label: "< 1200".into(), min_elo: 0, max_elo: 1199, ..Default::default() },
            RatingBandStat { label: "1200-1499".into(), min_elo: 1200, max_elo: 1499, ..Default::default() },
            RatingBandStat { label: "1500-1799".into(), min_elo: 1500, max_elo: 1799, ..Default::default() },
            RatingBandStat { label: "1800-2099".into(), min_elo: 1800, max_elo: 2099, ..Default::default() },
            RatingBandStat { label: "2100-2399".into(), min_elo: 2100, max_elo: 2399, ..Default::default() },
            RatingBandStat { label: "2400+".into(), min_elo: 2400, max_elo: 4000, ..Default::default() },
        ];
        Self {
            bands,
            ..Default::default()
        }
    }

    pub fn push(&mut self, game: &InsightGameRecord) {
        self.total_games += 1;
        self.total_plies += game.ply_count as u64;

        let white_score: Option<i8> = match game.result.trim() {
            "1-0" => {
                self.white_wins += 1;
                Some(1)
            }
            "1/2-1/2" => {
                self.draws += 1;
                Some(0)
            }
            "0-1" => {
                self.black_wins += 1;
                Some(-1)
            }
            _ => None,
        };

        if let Some(date_str) = game.date.as_deref() {
            if let Some(ms) = parse_insights_date(date_str) {
                self.min_date = Some(self.min_date.map_or(ms, |cur| cur.min(ms)));
                self.max_date = Some(self.max_date.map_or(ms, |cur| cur.max(ms)));
            }
        }

        if !game.white.trim().is_empty() && (self.player_map.len() < 10_000 || self.player_map.contains_key(&game.white)) {
            *self.player_map.entry(game.white.clone()).or_default() += 1;
        }
        if !game.black.trim().is_empty() && (self.player_map.len() < 10_000 || self.player_map.contains_key(&game.black)) {
            *self.player_map.entry(game.black.clone()).or_default() += 1;
        }

        if let Some(score) = white_score {
            let speed = game_speed(game.event.as_deref(), game.time_control.as_deref());
            self.speed_map.entry(speed).or_default().record(score);

            if let (Some(w), Some(b)) = (game.white_elo, game.black_elo) {
                let avg = (w + b) / 2;
                if let Some(band) = self
                    .bands
                    .iter_mut()
                    .find(|band| avg >= band.min_elo && avg <= band.max_elo)
                {
                    band.games += 1;
                    match score {
                        1 => band.white_wins += 1,
                        0 => band.draws += 1,
                        _ => band.black_wins += 1,
                    }
                }
            }

            let op_key = match (
                game.eco.as_deref().filter(|s| !s.is_empty()),
                game.opening.as_deref().filter(|s| !s.is_empty()),
            ) {
                (Some(e), Some(o)) => format!("{e} {o}"),
                (Some(e), None) => e.to_owned(),
                (None, Some(o)) => o.to_owned(),
                (None, None) => "Unknown".to_owned(),
            };
            if self.opening_map.len() < 2_000 || self.opening_map.contains_key(&op_key) {
                let op = self
                    .opening_map
                    .entry(op_key)
                    .or_insert_with(|| (game.eco.clone(), game.opening.clone(), SideRecord::default()));
                op.2.record(score);
            }
        }
    }

    pub fn extend<'a>(&mut self, games: impl IntoIterator<Item = &'a InsightGameRecord>) {
        for g in games {
            self.push(g);
        }
    }

    pub fn finish(self) -> DatabaseInsightsSummary {
        let by_speed = self
            .speed_map
            .into_iter()
            .map(|(speed, record)| SpeedPerformance {
                speed: format!("{speed:?}").to_lowercase(),
                record,
            })
            .collect();

        let mut top_openings: Vec<OpeningPerformance> = self
            .opening_map
            .into_iter()
            .map(|(key, (eco, name, record))| {
                let games = record.games as u32;
                let wins = record.wins as u32;
                let draws = record.draws as u32;
                let losses = record.losses as u32;
                let score_pct = record.score_rate() * 100.0;
                OpeningPerformance {
                    key,
                    eco,
                    name,
                    games,
                    wins,
                    draws,
                    losses,
                    score_pct,
                    analyzed_games: 0,
                    avg_accuracy: None,
                }
            })
            .collect();
        top_openings.sort_by(|a, b| b.games.cmp(&a.games).then_with(|| a.key.cmp(&b.key)));
        top_openings.truncate(25);

        let mut top_players: Vec<PlayerCount> = self
            .player_map
            .into_iter()
            .map(|(name, count)| PlayerCount { name, count })
            .collect();
        top_players.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
        top_players.truncate(25);

        let avg_plies = if self.total_games == 0 {
            0.0
        } else {
            self.total_plies as f64 / self.total_games as f64
        };

        DatabaseInsightsSummary {
            total_games: self.total_games,
            decisive_games: self.white_wins + self.black_wins,
            white_wins: self.white_wins,
            draws: self.draws,
            black_wins: self.black_wins,
            avg_plies,
            min_date: self.min_date.map(format_insights_date),
            max_date: self.max_date.map(format_insights_date),
            by_speed,
            top_openings,
            top_players,
            rating_bands: self.bands.to_vec(),
        }
    }
}

/// Convenience helper aggregating a slice of games into a summary.
pub fn compute_database_insights(games: &[InsightGameRecord]) -> DatabaseInsightsSummary {
    let mut acc = DatabaseInsightsAccumulator::new();
    acc.extend(games);
    acc.finish()
}
