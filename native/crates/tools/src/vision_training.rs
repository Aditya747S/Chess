//! Board Vision drill logic, re-exported from the trainer crate's port of
//! `src/utils/visionTraining.ts`, plus the modal fallback helpers and
//! localStorage key from `VisionTrainingModal.tsx` / `state/visionTraining.ts`.

pub use trainer::formats::{FnsEntry, is_fen_like, normalize_fen, parse_fns};
pub use trainer::vision::*;

/// localStorage key for personal bests (`state/visionTraining.ts`).
pub const VISION_BEST_SCORES_KEY: &str = "wb-vision-best-scores";
pub const MEMORY_PIECE_ORDER: [&str; 12] = ["K", "Q", "R", "B", "N", "P", "k", "q", "r", "b", "n", "p"];

/// `pickRecallLine` falls back to `RECALL_FALLBACK_MOVES` when no loaded game
/// gives at least 6 legal plies.
pub fn pick_recall_line_with_fallback(
    games: &[GameRecord],
    rng: &mut impl FnMut() -> f64,
) -> Vec<RecallStep> {
    for _ in 0..8 {
        if games.is_empty() {
            break;
        }
        let roll = rng();
        let roll = if roll.is_finite() {
            roll.clamp(0.0, 0.999_999_999)
        } else {
            0.0
        };
        let index = ((roll * games.len() as f64).floor() as usize).min(games.len() - 1);
        let line = build_move_recall_line(&games[index], RECALL_PLIES);
        if line.len() >= 6 {
            return line;
        }
    }
    let fallback = GameRecord {
        headers: std::collections::BTreeMap::new(),
        moves: RECALL_FALLBACK_MOVES.iter().map(|mv| (*mv).to_owned()).collect(),
    };
    build_move_recall_line(&fallback, RECALL_PLIES)
}

/// `pickMemoryFen` with the 6..=24 piece preference and final fallback.
pub fn pick_memory_fen_with_fallback(entries: &[FnsEntry], rng: &mut impl FnMut() -> f64) -> String {
    let candidates: Vec<&FnsEntry> = entries
        .iter()
        .filter(|entry| {
            let pieces = count_pieces(&entry.fen);
            (6..=24).contains(&pieces)
        })
        .collect();
    let pool: Vec<&FnsEntry> = if candidates.is_empty() {
        entries.iter().collect()
    } else {
        candidates
    };
    if pool.is_empty() {
        return MEMORY_FALLBACK_FEN.to_owned();
    }
    let roll = rng();
    let roll = if roll.is_finite() {
        roll.clamp(0.0, 0.999_999_999)
    } else {
        0.0
    };
    let index = ((roll * pool.len() as f64).floor() as usize).min(pool.len() - 1);
    pool[index].fen.clone()
}

/// Loader helper shared by the vision drill data files
/// (`find-all-moves.dkv`, `board-at-a-glance.vis`, `positions-games.mfn`).
pub fn load_vision_text(public_dir: &std::path::Path, url: &str) -> Option<String> {
    std::fs::read_to_string(public_dir.join(url.trim_start_matches('/'))).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vision::imported_fen;

    #[test]
    fn fallback_recall_and_memory_helpers_match_modal() {
        let line = pick_recall_line_with_fallback(&[], &mut || 0.0);
        assert_eq!(line.len(), 12);
        assert_eq!(line[0].san, "e4");
        let fen = pick_memory_fen_with_fallback(&[], &mut || 0.0);
        assert_eq!(fen, MEMORY_FALLBACK_FEN);

        let entries = vec![FnsEntry {
            fen: "8/8/8/8/8/8/8/K6k w - - 0 1".to_owned(),
            label: String::new(),
            solution: String::new(),
        }];
        assert_eq!(
            pick_memory_fen_with_fallback(&entries, &mut || 0.0),
            entries[0].fen
        );
        assert!(is_fen_like(&imported_fen("8/8/8/8/8/8/8/8")));
    }

    #[test]
    fn board_helpers_from_vision_training_are_reexported() {
        assert_eq!(ALL_SQUARES.len(), 64);
        assert_eq!(square_color("a1"), Some("dark"));
        assert_eq!(knight_distance("a1", "h8"), Some(6));
        let targets = list_move_targets("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
        assert_eq!(targets.len(), 20);
        assert_eq!(format_clock(65.0, false), "1:05");
        assert_eq!(parse_find_all_moves_dkv("[[\"8/8/8/8/8/8/8/K6k w - -\"]]").len(), 1);
        assert_eq!(parse_board_at_a_glance_vis("L|8/8/8/8/8/8/8/K6k w - - 0 1").len(), 1);
        assert_eq!(parse_games_mfn("Event T||e2e4||1").len(), 1);
        assert_eq!(VISION_BEST_SCORES_KEY, "wb-vision-best-scores");
    }
}
