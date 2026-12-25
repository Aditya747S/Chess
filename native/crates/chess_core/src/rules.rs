//! How a game ends: checkmate, variant endings and the draw rules that need
//! the game's history (repetition, fifty- and seventy-five-move rules).
//! Adapted from Disservin/fast (GPL-3.0-or-later).

use shakmaty::Color;

use crate::{DrawReason, GameOutcome, GamePosition, GameTree, NodeId, WinReason};

/// A terminal result for a position, including variant-specific wins and draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameEnd {
    Checkmate {
        winner: Color,
    },
    Stalemate,
    InsufficientMaterial,
    VariantWin {
        winner: Color,
        reason: WinReason,
    },
    VariantDraw {
        reason: DrawReason,
    },
    /// The same position for the third time (claimable).
    Threefold,
    /// The same position for the fifth time (automatic).
    Fivefold,
    /// Fifty moves by each side without a capture or pawn move (claimable).
    FiftyMoves,
    /// Seventy-five moves by each side (automatic).
    SeventyFiveMoves,
}

impl GameEnd {
    /// True unless a side wins.
    pub fn is_draw(self) -> bool {
        !matches!(self, Self::Checkmate { .. } | Self::VariantWin { .. })
    }

    /// The winning side, if any.
    pub fn winner(self) -> Option<Color> {
        match self {
            Self::Checkmate { winner } | Self::VariantWin { winner, .. } => Some(winner),
            _ => None,
        }
    }

    /// The PGN result: "1-0", "0-1" or "1/2-1/2".
    pub fn result(self) -> &'static str {
        match self.winner() {
            Some(Color::White) => "1-0",
            Some(Color::Black) => "0-1",
            None => "1/2-1/2",
        }
    }

    /// Human-readable description.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Checkmate {
                winner: Color::White,
            } => "White wins by checkmate",
            Self::Checkmate {
                winner: Color::Black,
            } => "Black wins by checkmate",
            Self::Stalemate => "Stalemate: draw",
            Self::InsufficientMaterial => "Draw by insufficient material",
            Self::VariantWin {
                winner: Color::White,
                reason,
            } => match reason {
                WinReason::Checkmate => "White wins by checkmate",
                WinReason::Antichess => "White wins by losing all pieces",
                WinReason::AtomicExplosion => "White wins by atomic explosion",
                WinReason::HordeElimination => "White wins by eliminating the horde",
                WinReason::KingOfTheHill => "White wins by king of the hill",
                WinReason::RacingKings => "White wins by racing to the eighth rank",
                WinReason::ThreeCheck => "White wins by three checks",
            },
            Self::VariantWin {
                winner: Color::Black,
                reason,
            } => match reason {
                WinReason::Checkmate => "Black wins by checkmate",
                WinReason::Antichess => "Black wins by losing all pieces",
                WinReason::AtomicExplosion => "Black wins by atomic explosion",
                WinReason::HordeElimination => "Black wins by eliminating the horde",
                WinReason::KingOfTheHill => "Black wins by king of the hill",
                WinReason::RacingKings => "Black wins by racing to the eighth rank",
                WinReason::ThreeCheck => "Black wins by three checks",
            },
            Self::VariantDraw { reason } => match reason {
                DrawReason::Stalemate => "Stalemate: draw",
                DrawReason::InsufficientMaterial => "Draw by insufficient material",
                DrawReason::RacingKings => "Draw in Racing Kings",
                DrawReason::VariantRule => "Draw by variant rule",
            },
            Self::Threefold => "Draw by threefold repetition",
            Self::Fivefold => "Draw by fivefold repetition",
            Self::FiftyMoves => "Draw by the fifty-move rule",
            Self::SeventyFiveMoves => "Draw by the seventy-five-move rule",
        }
    }
}

fn immediate_end(pos: &GamePosition) -> Option<GameEnd> {
    match pos.outcome() {
        GameOutcome::Ongoing => None,
        GameOutcome::Win {
            winner,
            reason: WinReason::Checkmate,
        } => Some(GameEnd::Checkmate { winner }),
        GameOutcome::Win { winner, reason } => Some(GameEnd::VariantWin { winner, reason }),
        GameOutcome::Draw {
            reason: DrawReason::Stalemate,
        } => Some(GameEnd::Stalemate),
        GameOutcome::Draw {
            reason: DrawReason::InsufficientMaterial,
        } => Some(GameEnd::InsufficientMaterial),
        GameOutcome::Draw { reason } => Some(GameEnd::VariantDraw { reason }),
    }
}

/// How the game stands at `pos`, given every position from the start up to
/// and including `pos`. Repetition compares piece placement, side to move,
/// castling rights, pockets/checks and legal en passant, as the rules do.
pub fn game_end(pos: &GamePosition, history: &[GamePosition]) -> Option<GameEnd> {
    let seen = history.iter().filter(|known| *known == pos).count().max(1);
    game_end_with_seen(pos, seen)
}

/// Shared implementation when the repetition count is already known.
pub(crate) fn game_end_with_seen(pos: &GamePosition, seen: usize) -> Option<GameEnd> {
    if let Some(end) = immediate_end(pos) {
        return Some(end);
    }
    let halfmoves = pos.halfmoves();
    if seen >= 5 {
        Some(GameEnd::Fivefold)
    } else if halfmoves >= 150 {
        Some(GameEnd::SeventyFiveMoves)
    } else if seen >= 3 {
        Some(GameEnd::Threefold)
    } else if halfmoves >= 100 {
        Some(GameEnd::FiftyMoves)
    } else {
        None
    }
}

impl GameTree {
    /// How the game stands after the moves leading to `id`.
    pub fn game_end(&self, id: NodeId) -> Option<GameEnd> {
        let pos = &self.node(id).pos;
        let mut seen = 0usize;
        let mut current = Some(id);
        while let Some(node_id) = current {
            let node = self.node(node_id);
            if &node.pos == pos {
                seen += 1;
            }
            current = node.parent;
        }
        game_end_with_seen(pos, seen.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Variant;

    fn play(moves: &[&str]) -> (GameTree, NodeId) {
        let mut tree = GameTree::new();
        let mut node = GameTree::ROOT;
        for san in moves {
            node = tree.add_san(node, san).unwrap();
        }
        (tree, node)
    }

    #[test]
    fn knights_shuffling_repeat_three_then_five_times() {
        let shuffle = ["Nf3", "Nf6", "Ng1", "Ng8"];
        let (tree, node) = play(&shuffle);
        assert_eq!(tree.game_end(node), None, "start position seen twice");
        let twice: Vec<&str> = shuffle.iter().chain(&shuffle).copied().collect();
        let (tree, node) = play(&twice);
        assert_eq!(tree.game_end(node), Some(GameEnd::Threefold));
        assert!(GameEnd::Threefold.is_draw());
        let four: Vec<&str> = twice.iter().chain(&twice).copied().collect();
        let (tree, node) = play(&four);
        assert_eq!(tree.game_end(node), Some(GameEnd::Fivefold));
    }

    #[test]
    fn a_different_side_to_move_is_not_a_repetition() {
        let (tree, node) = play(&["Nf3", "Nf6", "Ng1", "Ng8", "Nf3"]);
        assert_eq!(tree.game_end(node), None);
    }

    #[test]
    fn repetition_compares_positions_and_ignores_move_counters() {
        let position = |fen: &str| {
            GameTree::from_fen(fen)
                .unwrap()
                .node(GameTree::ROOT)
                .pos
                .clone()
        };
        let pos = position("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 8 5");
        let earlier = position("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
        assert_eq!(
            game_end(&pos, &[earlier.clone(), earlier, pos.clone()]),
            Some(GameEnd::Threefold)
        );
        for fen in [
            "r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1",
            "r3k2r/8/8/8/8/8/8/R3K2R w Qq - 0 1",
            "r3k2r/8/8/8/8/8/R7/4K2R w Kkq - 0 1",
        ] {
            let other = position(fen);
            assert_eq!(game_end(&pos, &[other.clone(), other, pos.clone()]), None);
        }
    }

    #[test]
    fn only_legal_en_passant_distinguishes_repetitions() {
        for (pawns, expected) in [("3pP3", None), ("3p4", Some(GameEnd::Threefold))] {
            let position = |ep| {
                GameTree::from_fen(&format!("4k3/8/8/{pawns}/8/8/8/R3K3 w - {ep} 0 2"))
                    .unwrap()
                    .node(GameTree::ROOT)
                    .pos
                    .clone()
            };
            let pos = position("d6");
            let earlier = position("-");
            assert_eq!(
                game_end(&pos, &[earlier.clone(), earlier, pos.clone()]),
                expected
            );
        }
    }

    #[test]
    fn zobrist_collision_is_not_a_repetition() {
        // Collision example from Disservin/chess-library#252.
        let mut tree = GameTree::from_fen("3q4/2q5/4q3/q4k2/8/8/R5q1/2K1B1BQ w - - 0 1").unwrap();
        let mut node = GameTree::ROOT;
        for san in [
            "Rc2", "Qcb8", "Ra2", "Qbc7+", "Rc2", "Qgg8", "Bb6", "Qcg3", "Bb4", "Qec8", "Qg2",
            "Qa1",
        ] {
            node = tree.add_san(node, san).unwrap();
        }
        let pos = &tree.node(node).pos;
        let hash = crate::position_hash(pos);
        let collision = tree
            .history(node)
            .into_iter()
            .find(|earlier| crate::position_hash(earlier) == hash && earlier != pos)
            .expect("fixture must contain a real Zobrist collision");
        // Use the earlier, nonterminal position so checkmate precedence cannot
        // hide a false repetition in this regression test.
        assert_eq!(
            game_end(&collision, &[pos.clone(), pos.clone(), collision.clone()]),
            None
        );
    }

    #[test]
    fn insufficient_material_and_material_that_can_still_mate() {
        for pieces in [
            "4k3/8/8/8/8/8/8/4K3",    // Bare kings.
            "4k3/8/8/8/8/8/8/2B1K3",  // King and bishop.
            "4k3/8/8/8/8/8/8/4K1N1",  // King and knight.
            "4kb2/8/8/8/8/8/8/2B1K3", // Bishops on the same colour.
        ] {
            let tree = GameTree::from_fen(&format!("{pieces} w - - 0 1")).unwrap();
            assert_eq!(
                tree.game_end(GameTree::ROOT),
                Some(GameEnd::InsufficientMaterial),
                "{pieces}"
            );
        }
        for pieces in [
            "4k3/8/8/8/8/8/8/2B1K1N1", // Bishop and knight can mate.
            "4k3/8/8/8/8/8/8/4K1NN",   // Two knights can mate with cooperation.
            "2b1k3/8/8/8/8/8/8/2B1K3", // Opposite-coloured bishops.
            "4k3/8/8/8/8/8/P7/4K3",    // A pawn can promote.
        ] {
            let tree = GameTree::from_fen(&format!("{pieces} w - - 0 1")).unwrap();
            assert_eq!(tree.game_end(GameTree::ROOT), None, "{pieces}");
        }
    }

    #[test]
    fn stalemate_and_checkmate_take_precedence_over_move_counters() {
        let stalemate = GameTree::from_fen("7k/5K2/6Q1/8/8/8/8/8 b - - 150 80").unwrap();
        assert_eq!(stalemate.game_end(GameTree::ROOT), Some(GameEnd::Stalemate));
        let mate = GameTree::from_fen("7k/6Q1/5K2/8/8/8/8/8 b - - 150 80").unwrap();
        assert_eq!(
            mate.game_end(GameTree::ROOT),
            Some(GameEnd::Checkmate {
                winner: Color::White
            })
        );
    }

    #[test]
    fn mate_and_move_counters() {
        let (tree, node) = play(&["f3", "e5", "g4", "Qh4#"]);
        assert_eq!(
            tree.game_end(node),
            Some(GameEnd::Checkmate {
                winner: Color::Black
            })
        );
        assert_eq!(tree.game_end(node).unwrap().result(), "0-1");
        let fen = |halfmoves: u32| {
            GameTree::from_fen(&format!("4k3/8/8/8/8/8/8/R3K3 w - - {halfmoves} 80")).unwrap()
        };
        assert_eq!(fen(99).game_end(GameTree::ROOT), None);
        assert_eq!(fen(100).game_end(GameTree::ROOT), Some(GameEnd::FiftyMoves));
        assert_eq!(
            fen(150).game_end(GameTree::ROOT),
            Some(GameEnd::SeventyFiveMoves)
        );
        let bare = GameTree::from_fen("4k3/8/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        assert_eq!(
            bare.game_end(GameTree::ROOT),
            Some(GameEnd::InsufficientMaterial)
        );
    }

    #[test]
    fn variant_endings_report_their_reasons() {
        let mut atomic = GameTree::from_fen_variant(
            "4k3/4p3/8/8/8/8/8/4R1K1 w - - 0 1",
            Variant::Atomic,
        )
        .unwrap();
        let id = atomic.add_san(GameTree::ROOT, "Rxe7").unwrap();
        assert_eq!(
            atomic.game_end(id),
            Some(GameEnd::VariantWin {
                winner: Color::White,
                reason: WinReason::AtomicExplosion
            })
        );

        let mut koth = GameTree::from_fen_variant(
            "4k3/8/8/8/8/3K4/8/8 w - - 0 1",
            Variant::KingOfTheHill,
        )
        .unwrap();
        let id = koth.add_san(GameTree::ROOT, "Kd4").unwrap();
        assert_eq!(
            koth.game_end(id),
            Some(GameEnd::VariantWin {
                winner: Color::White,
                reason: WinReason::KingOfTheHill
            })
        );
    }
}
