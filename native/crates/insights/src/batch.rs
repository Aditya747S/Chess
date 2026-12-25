//! Full database-wide batch insights aggregation mirroring v0.3.3
//! `src-tauri/src/insights.rs` (works over any streaming batch of
//! [`InsightGameRecord`]s without coupling `insights` to a specific DB driver).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::database_insights::{
    InsightGameRecord, OpeningPerformance, PlayerCount, SideRecord, SpeedPerformance,
    get_opening_label, parse_insights_date,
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
    min_date: Option<(i32, u32, u32)>,
    max_date: Option<(i32, u32, u32)>,
    speed_map: BTreeMap<GameSpeed, (SideRecord, f64, usize)>,
    opening_map: BTreeMap<String, (Option<String>, SideRecord)>,
    player_map: BTreeMap<String, usize>,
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

        if let Some(d) = parse_insights_date(game.date.as_deref()) {
            self.min_date = Some(self.min_date.map_or(d, |cur| cur.min(d)));
            self.max_date = Some(self.max_date.map_or(d, |cur| cur.max(d)));
        }

        if !game.white.trim().is_empty() && self.player_map.len() < 10_000 {
            *self.player_map.entry(game.white.clone()).or_default() += 1;
        } else if let Some(c) = self.player_map.get_mut(&game.white) {
            *c += 1;
        }
        if !game.black.trim().is_empty() && self.player_map.len() < 10_000 {
            *self.player_map.entry(game.black.clone()).or_default() += 1;
        } else if let Some(c) = self.player_map.get_mut(&game.black) {
            *c += 1;
        }

        if let Some(score) = white_score {
            let speed = game_speed(game.event.as_deref(), game.time_control.as_deref());
            let entry = self.speed_map.entry(speed).or_default();
            entry.0.record(score);
            if let (Some(w), Some(b)) = (game.white_elo, game.black_elo) {
                let avg = (w + b) / 2;
                entry.1 += f64::from(avg);
                entry.2 += 1;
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

            let op_label = get_opening_label(game.eco.as_deref(), game.opening.as_deref());
            if self.opening_map.len() < 2_000 || self.opening_map.contains_key(&op_label) {
                let op = self
                    .opening_map
                    .entry(op_label)
                    .or_insert_with(|| (game.eco.clone(), SideRecord::default()));
                op.1.record(score);
            }
        }
    }

    pub fn extend<'a>(&mut self, games: impl IntoIterator<Item = &'a InsightGameRecord>) {
        for g in games {
            self.push(g);
        }
    }

    pub fn finish(self) -> DatabaseInsightsSummary {
        let fmt = |(y, m, d): (i32, u32, u32)| format!("{y:04}.{m:02}.{d:02}");
        let by_speed = self
            .speed_map
            .into_iter()
            .map(|(speed, (record, sum, count))| SpeedPerformance {
                speed,
                record,
                avg_rating: (count > 0).then_some(sum / count as f64),
            })
            .collect();

        let mut top_openings: Vec<OpeningPerformance> = self
            .opening_map
            .into_iter()
            .map(|(name, (eco, record))| OpeningPerformance { name, eco, record })
            .collect();
        top_openings.sort_by(|a, b| {
            b.record
                .games
                .cmp(&a.record.games)
                .then_with(|| a.name.cmp(&b.name))
        });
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
            min_date: self.min_date.map(fmt),
            max_date: self.max_date.map(fmt),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregates_database_summary_and_bands() {
        let games = vec![
            InsightGameRecord {
                white: "A".into(),
                black: "B".into(),
                white_elo: Some(1600),
                black_elo: Some(1650),
                result: "1-0".into(),
                time_control: Some("180+2".into()),
                eco: Some("B20".into()),
                opening: Some("Sicilian".into()),
                ply_count: 50,
                date: Some("2026.02.01".into()),
                ..Default::default()
            },
            InsightGameRecord {
                white: "B".into(),
                black: "C".into(),
                white_elo: Some(2200),
                black_elo: Some(2150),
                result: "0-1".into(),
                time_control: Some("600+5".into()),
                eco: Some("D06".into()),
                opening: Some("Queen's Gambit".into()),
                ply_count: 70,
                date: Some("2026.03.10".into()),
                ..Default::default()
            },
        ];
        let summary = compute_database_insights(&games);
        assert_eq!(summary.total_games, 2);
        assert_eq!(summary.white_wins, 1);
        assert_eq!(summary.black_wins, 1);
        assert_eq!(summary.avg_plies, 60.0);
        assert_eq!(summary.min_date.as_deref(), Some("2026.02.01"));
        assert_eq!(summary.max_date.as_deref(), Some("2026.03.10"));
    }
}
