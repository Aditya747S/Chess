//! Cancellable Monte Carlo simulation loop runner backed by `chess_core` and
//! [`crate::simulation::SimulationAggregator`]. Callers supply the move
//! selector (e.g. driven by `engine::EngineSupervisor` or a test policy).

use std::sync::atomic::{AtomicBool, Ordering};

use chess_core::{Color, GameOutcome, GamePosition, Variant};

use crate::simulation::{
    SimulationAggregator, SimulationConfig, SimulationOutcome, SimulationResult,
    SimulationUpdateEvent,
};

/// Runs `config.games` simulated games synchronously on a worker thread,
/// polling `cancel` between games and plies and invoking `on_update` after
/// each completed game.
pub fn run_simulation_with_policy<F, U>(
    id: impl Into<String>,
    config: &SimulationConfig,
    cancel: &AtomicBool,
    mut pick_move_uci: F,
    mut on_update: U,
) -> Result<SimulationResult, String>
where
    F: FnMut(&GamePosition, usize, u32) -> Option<String>,
    U: FnMut(SimulationUpdateEvent),
{
    let variant = Variant::from_name(&config.variant).unwrap_or(Variant::Standard);
    let mut base = GamePosition::from_fen_variant(&config.fen, variant)
        .map_err(|err| err.to_string())?;
    for uci in &config.moves {
        base.play_uci(uci).map_err(|err| err.to_string())?;
    }

    let mut agg = SimulationAggregator::new(id);
    for game_index in 0..config.games {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let mut pos = base.clone();
        let mut first_uci: Option<String> = None;
        let mut first_san: Option<String> = None;
        let mut paths: Vec<(String, String)> = Vec::new();
        let mut plies = 0u32;

        while plies < config.max_plies {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if !matches!(pos.outcome(), GameOutcome::Ongoing) {
                break;
            }
            let Some(uci) = pick_move_uci(&pos, game_index as usize, plies) else {
                break;
            };
            let Ok(mv) = pos.parse_uci(&uci) else {
                break;
            };
            if let Some(from) = mv.from() {
                paths.push((from.to_string(), mv.to().to_string()));
            }
            let san = pos.play_and_san(mv);
            if plies == 0 {
                first_uci = Some(uci);
                first_san = Some(san);
            }
            plies += 1;
        }

        let outcome = match pos.outcome() {
            GameOutcome::Win {
                winner: Color::White,
                ..
            } => SimulationOutcome::White,
            GameOutcome::Win {
                winner: Color::Black,
                ..
            } => SimulationOutcome::Black,
            _ => SimulationOutcome::Draw,
        };
        let event = agg.record_game(
            first_uci.as_deref(),
            first_san.as_deref(),
            plies,
            outcome,
            &paths,
        );
        on_update(event);
    }

    Ok(agg.finish())
}
