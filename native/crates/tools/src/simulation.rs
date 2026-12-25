//! Monte Carlo position simulation models and aggregator ported verbatim from
//! v0.3.3 `src-tauri/src/simulation.rs` (engine execution runs through
//! `engine::EngineSupervisor`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulationEngineOption {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimulationConfig {
    pub fen: String,
    pub moves: Vec<String>,
    /// Variant header of the current tab (`"Standard"`, `"Atomic"`, ...).
    pub variant: String,
    pub engine_path: String,
    pub engine_options: Vec<SimulationEngineOption>,
    pub movetime_ms: u32,
    pub games: u32,
    pub max_plies: u32,
    pub multipv: u8,
    pub temperature: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SimulationFirstMove {
    pub uci: String,
    pub san: String,
    pub total: u32,
    pub white: u32,
    pub draw: u32,
    pub black: u32,
    pub avg_length: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PiecePath {
    pub from: String,
    pub to: String,
    pub count: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SimulationResult {
    pub games: u32,
    pub white: u32,
    pub draw: u32,
    pub black: u32,
    pub avg_length: f64,
    pub first_moves: Vec<SimulationFirstMove>,
    pub piece_paths: Vec<PiecePath>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulationUpdateEvent {
    pub id: String,
    pub games_done: u32,
    pub white: u32,
    pub draw: u32,
    pub black: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimulationOutcome {
    White,
    Draw,
    Black,
}

/// Bounded accumulator converting completed simulated games into a
/// [`SimulationResult`].
#[derive(Clone, Debug, Default)]
pub struct SimulationAggregator {
    pub id: String,
    pub games: u32,
    pub white: u32,
    pub draw: u32,
    pub black: u32,
    total_plies: u64,
    first_moves: BTreeMap<String, (SimulationFirstMove, u64)>,
    piece_paths: BTreeMap<(String, String), u32>,
}

impl SimulationAggregator {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            ..Default::default()
        }
    }

    pub fn record_game(
        &mut self,
        first_uci: Option<&str>,
        first_san: Option<&str>,
        plies: u32,
        outcome: SimulationOutcome,
        paths: &[(String, String)],
    ) -> SimulationUpdateEvent {
        self.games += 1;
        self.total_plies += u64::from(plies);
        match outcome {
            SimulationOutcome::White => self.white += 1,
            SimulationOutcome::Draw => self.draw += 1,
            SimulationOutcome::Black => self.black += 1,
        }
        if let Some(uci) = first_uci {
            let entry = self
                .first_moves
                .entry(uci.to_owned())
                .or_insert_with(|| {
                    (
                        SimulationFirstMove {
                            uci: uci.to_owned(),
                            san: first_san.unwrap_or(uci).to_owned(),
                            ..Default::default()
                        },
                        0,
                    )
                });
            entry.0.total += 1;
            entry.1 += u64::from(plies);
            match outcome {
                SimulationOutcome::White => entry.0.white += 1,
                SimulationOutcome::Draw => entry.0.draw += 1,
                SimulationOutcome::Black => entry.0.black += 1,
            }
        }
        for (from, to) in paths {
            *self
                .piece_paths
                .entry((from.clone(), to.clone()))
                .or_default() += 1;
        }
        SimulationUpdateEvent {
            id: self.id.clone(),
            games_done: self.games,
            white: self.white,
            draw: self.draw,
            black: self.black,
        }
    }

    pub fn finish(&self) -> SimulationResult {
        let avg_length = if self.games == 0 {
            0.0
        } else {
            self.total_plies as f64 / f64::from(self.games)
        };
        let mut first_moves: Vec<SimulationFirstMove> = self
            .first_moves
            .values()
            .map(|(stat, total_plies)| {
                let mut row = stat.clone();
                row.avg_length = if row.total == 0 {
                    0.0
                } else {
                    *total_plies as f64 / f64::from(row.total)
                };
                row
            })
            .collect();
        first_moves.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.uci.cmp(&b.uci)));

        let mut piece_paths: Vec<PiecePath> = self
            .piece_paths
            .iter()
            .map(|((from, to), count)| PiecePath {
                from: from.clone(),
                to: to.clone(),
                count: *count,
            })
            .collect();
        piece_paths.sort_by(|a, b| b.count.cmp(&a.count));
        piece_paths.truncate(64);

        SimulationResult {
            games: self.games,
            white: self.white,
            draw: self.draw,
            black: self.black,
            avg_length,
            first_moves,
            piece_paths,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregates_simulation_games() {
        let mut agg = SimulationAggregator::new("sim-1");
        let ev = agg.record_game(
            Some("e2e4"),
            Some("e4"),
            60,
            SimulationOutcome::White,
            &[("e2".to_owned(), "e4".to_owned())],
        );
        assert_eq!(ev.games_done, 1);
        assert_eq!(ev.white, 1);
        let result = agg.finish();
        assert_eq!(result.games, 1);
        assert_eq!(result.avg_length, 60.0);
        assert_eq!(result.first_moves[0].san, "e4");
        assert_eq!(result.piece_paths[0].count, 1);
    }
}
