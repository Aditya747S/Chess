//! Pure report backend helpers from `src-tauri/src/chess.rs`: the lightweight
//! material/qsearch evaluation that flags sacrifices during `analyze_game`,
//! and the pure report-line mapping.

use chess_core::{Color, GamePosition, Move, Role, Variant};

use crate::engines::parse_position;

pub const REPORT_PIECE_VALUES: [(Role, i32); 6] = [
    (Role::Pawn, 90),
    (Role::Knight, 300),
    (Role::Bishop, 300),
    (Role::Rook, 500),
    (Role::Queen, 1000),
    (Role::King, 0),
];

fn report_piece_value(role: Role) -> i32 {
    match role {
        Role::Pawn => 90,
        Role::Knight => 300,
        Role::Bishop => 300,
        Role::Rook => 500,
        Role::Queen => 1000,
        Role::King => 0,
    }
}

/// `count_material` from `chess.rs`: checkmate is ±10000; otherwise material
/// from the side-to-move perspective with pawn 90 / knight,bishop 300 / rook
/// 500 / queen 1000.
pub fn report_count_material(position: &GamePosition) -> i32 {
    if position.is_checkmate() {
        return -10_000;
    }
    let board = position.board();
    let side_score = |side: Color| -> i32 {
        let mut total = 0;
        for role in [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen] {
            let count = (board.by_color(side) & board.by_role(role)).count() as i32;
            total += count * report_piece_value(role);
        }
        total
    };
    let white = side_score(Color::White);
    let black = side_score(Color::Black);
    if position.turn().is_white() {
        white - black
    } else {
        black - white
    }
}

fn qsearch(position: &GamePosition, mut alpha: i32, beta: i32) -> i32 {
    let stand_pat = report_count_material(position);
    if stand_pat >= beta {
        return beta;
    }
    if alpha < stand_pat {
        alpha = stand_pat;
    }
    let mut captures: Vec<Move> = position
        .legal_moves()
        .iter()
        .copied()
        .filter(|mv| mv.is_capture())
        .collect();
    captures.sort_by(|a, b| {
        let a_value = a
            .capture()
            .map(report_piece_value)
            .unwrap_or(0);
        let b_value = b
            .capture()
            .map(report_piece_value)
            .unwrap_or(0);
        b_value.cmp(&a_value)
    });
    for capture in captures {
        let mut next = position.clone();
        next.play_unchecked(capture);
        let score = -qsearch(&next, -beta, -alpha);
        if score >= beta {
            return beta;
        }
        if score > alpha {
            alpha = score;
        }
    }
    alpha
}

/// `naive_eval` from `chess.rs`: a shallow capture-only quiescence search used
/// to flag sacrifices in report analysis.
pub fn naive_eval(pos: &GamePosition) -> i32 {
    pos.legal_moves()
        .iter()
        .map(|mv| {
            let mut next = pos.clone();
            next.play_unchecked(*mv);
            -qsearch(&next, i32::MIN, i32::MAX)
        })
        .max()
        .unwrap_or(i32::MIN)
}

/// `analyze_game` sacrifice flag: previous standard position vs position after
/// the played move (`prev_eval > cur_eval + 100`, with `cur_eval` negated).
/// Returns false for variant positions where standard rules do not apply.
pub fn is_report_sacrifice(
    previous_standard: Option<&GamePosition>,
    current_standard: Option<&GamePosition>,
) -> bool {
    match (previous_standard, current_standard) {
        (Some(prev), Some(cur)) => {
            let prev_eval = naive_eval(prev);
            let cur_eval = -naive_eval(cur);
            prev_eval > cur_eval + 100
        }
        _ => false,
    }
}

/// Standard-rules game position from a FEN (used when the report variant is
/// standard chess), matching `parse_fen_to_position`.
pub fn parse_standard_position(fen: &str) -> Option<GamePosition> {
    parse_position(fen, Some("Standard"))
        .ok()
        .filter(|pos| pos.variant() == Variant::Standard)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(fen: &str) -> GamePosition {
        parse_standard_position(fen).unwrap()
    }

    #[test]
    fn naive_eval_matches_backend_fixtures() {
        assert_eq!(naive_eval(&parse_position(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            None
        ).unwrap()), 0);
        assert_eq!(
            naive_eval(&pos(
                "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2"
            )),
            0
        );
        assert_eq!(
            naive_eval(&pos(
                "r1bqkbnr/ppp1pppp/2n5/1B1p4/4P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3"
            )),
            90
        );
        assert_eq!(
            naive_eval(&pos(
                "r1bqkbnr/ppp2ppp/2n5/1B1pp3/4P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 0 4"
            )),
            90
        );
        assert_eq!(
            naive_eval(&pos(
                "r1bqkbnr/ppp2ppp/2B5/3pp3/4P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 0 4"
            )),
            -90
        );
        assert_eq!(
            naive_eval(&pos(
                "rnrq4/8/8/1R6/1R6/1R5K/1Q6/7k w - - 0 1"
            )),
            10_000
        );
        assert_eq!(
            naive_eval(&pos(
                "4kb1r/p2rqppp/5n2/1B2p1B1/4P3/1Q6/PPP2PPP/2K4R w k - 0 14"
            )),
            -120
        );
    }

    #[test]
    fn sacrifice_flag_and_material() {
        let prev = pos("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
        assert!(!is_report_sacrifice(Some(&prev), Some(&prev)));
        assert_eq!(report_count_material(&prev), 0);
        assert_eq!(
            report_count_material(&pos("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1")),
            -10_000
        );
    }
}
