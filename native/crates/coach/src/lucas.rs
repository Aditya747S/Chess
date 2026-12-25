//! Lucas Chess move quality, accuracy, WDL and summary-index model ported from
//! v0.3.3 `src/utils/lucasAnalysis.ts` (and `AnalysisEval.py`/`AnalysisWDL.py`/
//! `AnalysisIndexes.py`).

use chess_core::{GamePosition, Role, Variant};
use serde::{Deserialize, Serialize};

use crate::score::{score_to_cp, ScoreValue};

pub const EVAL_LIMIT_SCORE: i32 = 2000;
pub const EVAL_CURVE_DEGREE: i32 = 30;
pub const EVAL_MATE_HUMAN: i32 = 15;
pub const EVAL_DIFMATE_INACCURACY: i32 = 3;
pub const EVAL_DIFMATE_MISTAKE: i32 = 12;
pub const EVAL_DIFMATE_BLUNDER: i32 = 20;
pub const EVAL_BLUNDER: f64 = 15.5;
pub const EVAL_MISTAKE: f64 = 7.5;
pub const EVAL_INACCURACY: f64 = 3.3;
pub const EVAL_MAX_ELO: i32 = 3300;
pub const EVAL_MIN_ELO: i32 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveClass {
    Inaccuracy,
    Mistake,
    Blunder,
}

impl MoveClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inaccuracy => "inaccuracy",
            Self::Mistake => "mistake",
            Self::Blunder => "blunder",
        }
    }
}

/// A score split the way Lucas keeps it: centipawns plus mate distance.
/// `mate == 0` means no mate, positive is mating, negative is getting mated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvalInfo {
    pub cp: i32,
    pub mate: i32,
}

pub fn eval_info(score: ScoreValue) -> EvalInfo {
    if let ScoreValue::Mate(value) = score {
        EvalInfo {
            cp: score_to_cp(score),
            mate: if value == 0 { -1 } else { value },
        }
    } else {
        EvalInfo {
            cp: score.value(),
            mate: 0,
        }
    }
}

/// Lucas' "lv" curve: centipawns mapped to a 0-100 quality scale.
pub fn lv(cp: f64) -> f64 {
    let negative = cp < 0.0;
    let base = |value: f64| {
        200.0 / (1.0 + (-(f64::from(EVAL_CURVE_DEGREE)) * value / 10000.0).exp()) - 100.0
    };
    let scaled = ((base(cp.abs()) * 50.0) / base(f64::from(EVAL_LIMIT_SCORE))).clamp(0.0, 50.0);
    50.0 + if negative { -scaled } else { scaled }
}

fn lv_dif(best_cp: i32, played_cp: i32) -> f64 {
    lv(f64::from(best_cp)) - lv(f64::from(played_cp))
}

/// Mate-aware quality gap, exactly the branches of `AnalysisEval.evaluate_dif`.
pub fn evaluate_dif(best: EvalInfo, played: EvalInfo) -> f64 {
    if best.mate == 0 && played.mate == 0 {
        return lv_dif(best.cp, played.cp);
    }
    if played.mate == 0 {
        let mut extra = 0.0;
        if best.mate > EVAL_MATE_HUMAN {
            extra = EVAL_INACCURACY;
        } else {
            let difference = EVAL_MATE_HUMAN - best.mate;
            if difference >= EVAL_DIFMATE_BLUNDER {
                extra = EVAL_BLUNDER;
            } else if difference >= EVAL_DIFMATE_MISTAKE {
                extra = EVAL_MISTAKE;
            } else if difference >= EVAL_DIFMATE_INACCURACY {
                extra = EVAL_INACCURACY;
            }
        }
        return lv_dif(EVAL_LIMIT_SCORE, played.cp) + extra;
    }
    if best.mate == 0 && played.mate < 0 {
        return lv_dif(best.cp, played.cp).max(EVAL_MISTAKE);
    }
    if (best.mate > 0) != (played.mate > 0) {
        return EVAL_BLUNDER;
    }
    let difference = (best.mate - played.mate).abs();
    if difference >= EVAL_DIFMATE_BLUNDER {
        EVAL_BLUNDER
    } else if difference >= EVAL_DIFMATE_MISTAKE {
        EVAL_MISTAKE
    } else if difference >= EVAL_DIFMATE_INACCURACY {
        EVAL_INACCURACY
    } else {
        0.0
    }
}

pub fn classify_gap(dif: f64) -> Option<MoveClass> {
    if dif >= EVAL_BLUNDER {
        Some(MoveClass::Blunder)
    } else if dif >= EVAL_MISTAKE {
        Some(MoveClass::Mistake)
    } else if dif >= EVAL_INACCURACY {
        Some(MoveClass::Inaccuracy)
    } else {
        None
    }
}

/// `Util.calculate_accuracy`: Lichess-style accuracy using Lucas' win-rate curve.
pub fn lucas_accuracy(best: EvalInfo, played: EvalInfo) -> f64 {
    if played.cp >= best.cp {
        return 100.0;
    }
    let win_percent = |cp: i32| {
        let clamped = f64::from(cp).clamp(-10_000.0, 10_000.0);
        50.0 + 50.0 * (2.0 / (1.0 + (-0.00368208 * clamped).exp()) - 1.0)
    };
    let diff = (win_percent(best.cp) - win_percent(played.cp)).max(0.0);
    let accuracy = 103.1668 * (-0.04354 * diff).exp() - 3.1669;
    ((accuracy.clamp(0.0, 100.0) * 100.0).round()) / 100.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IndexLevel {
    ExtremelyLow,
    VeryLow,
    Low,
    Moderate,
    High,
    VeryHigh,
    Extreme,
}

impl IndexLevel {
    /// Translation key for the qualitative label.
    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::ExtremelyLow => "Report.Level.ExtremelyLow",
            Self::VeryLow => "Report.Level.VeryLow",
            Self::Low => "Report.Level.Low",
            Self::Moderate => "Report.Level.Moderate",
            Self::High => "Report.Level.High",
            Self::VeryHigh => "Report.Level.VeryHigh",
            Self::Extreme => "Report.Level.Extreme",
        }
    }
}

/// `AnalysisIndexes.lb_levels`.
pub fn index_level(value: f64) -> IndexLevel {
    if value < 0.0 {
        IndexLevel::ExtremelyLow
    } else if value < 5.0 {
        IndexLevel::VeryLow
    } else if value < 15.0 {
        IndexLevel::Low
    } else if value < 35.0 {
        IndexLevel::Moderate
    } else if value < 55.0 {
        IndexLevel::High
    } else if value < 85.0 {
        IndexLevel::VeryHigh
    } else {
        IndexLevel::Extreme
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GamePhase {
    #[default]
    Opening,
    Middlegame,
    Endgame,
}

impl GamePhase {
    pub const fn order(self) -> u8 {
        match self {
            Self::Opening => 0,
            Self::Middlegame => 1,
            Self::Endgame => 2,
        }
    }

    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::Opening => "Report.Phase.Opening",
            Self::Middlegame => "Report.Phase.Middlegame",
            Self::Endgame => "Report.Phase.Endgame",
        }
    }
}

fn fen_fields(fen: &str) -> Vec<&str> {
    fen.trim().split_whitespace().collect()
}

/// Parses only the placement into a 64-square array (a1 = 0). Unknown or
/// unreadable squares stay `'\0'`, mirroring the tolerant TS helper.
fn placement_squares(placement: &str) -> [char; 64] {
    let mut board = ['\0'; 64];
    for (rank_index, rank_text) in placement.split('/').enumerate() {
        if rank_index >= 8 {
            break;
        }
        let board_rank = 7 - rank_index;
        let mut file = 0usize;
        for token in rank_text.chars() {
            if let Some(digit) = token.to_digit(10) {
                file = file.saturating_add(digit as usize);
            } else {
                if file < 8 {
                    board[board_rank * 8 + file] = token;
                }
                file += 1;
            }
        }
    }
    board
}

/// `Position.phase()`: estimate game phase from remaining material and
/// development.
pub fn position_phase(fen: &str) -> GamePhase {
    let fields = fen_fields(fen);
    let placement = fields.first().copied().unwrap_or("");
    let castles = fields.get(2).copied().unwrap_or("-");
    let board = placement_squares(placement);

    let mut npm = 0i32;
    for piece in board {
        npm += match piece {
            'N' | 'B' | 'R' | 'Q' | 'n' | 'b' | 'r' | 'q' => match piece {
                'N' | 'B' | 'n' | 'b' => 1,
                'R' | 'r' => 2,
                'Q' | 'q' => 4,
                _ => 0,
            },
            _ => 0,
        };
    }
    if npm < 10 {
        return GamePhase::Endgame;
    }

    let white_home = [1usize, 2, 5, 6]; // b1 c1 f1 g1
    let black_home = [57usize, 58, 61, 62]; // b8 c8 f8 g8
    let white_developed = white_home
        .iter()
        .filter(|&&sq| !matches!(board[sq], 'N' | 'B'))
        .count();
    let black_developed = black_home
        .iter()
        .filter(|&&sq| !matches!(board[sq], 'n' | 'b'))
        .count();

    if white_developed >= 3 && black_developed >= 3 {
        return GamePhase::Middlegame;
    }
    if !castles.contains('K') && !castles.contains('Q') && white_developed == 4 {
        return GamePhase::Middlegame;
    }
    if !castles.contains('k') && !castles.contains('q') && black_developed == 4 {
        return GamePhase::Middlegame;
    }
    if npm >= 20 {
        GamePhase::Opening
    } else {
        GamePhase::Middlegame
    }
}

/// `AnalysisEval.elo`: the Elo a move was played at.
pub fn move_elo(dif: f64) -> i32 {
    let blunder2 = EVAL_BLUNDER * 1.5;
    if dif > blunder2 {
        return EVAL_MIN_ELO;
    }
    if dif == 0.0 {
        return EVAL_MAX_ELO;
    }
    let mut max = f64::from(EVAL_MAX_ELO);
    if dif >= EVAL_BLUNDER {
        max *= 0.1;
    } else if dif >= EVAL_MISTAKE {
        max *= 0.3;
    } else if dif >= EVAL_INACCURACY {
        max *= 0.6;
    }
    let range = (max - f64::from(EVAL_MIN_ELO)).max(0.0);
    (((blunder2 - dif / 10.0) * range) / blunder2 + f64::from(EVAL_MIN_ELO)).floor() as i32
}

/// `Move.factor_elo`: weight of a bad move in the Elo average.
pub fn elo_factor(classification: Option<MoveClass>) -> i32 {
    match classification {
        Some(MoveClass::Blunder) => 12,
        Some(MoveClass::Mistake) => 6,
        Some(MoveClass::Inaccuracy) => 2,
        None => 1,
    }
}

const WDL_AS: [f64; 4] = [-72.32565836, 185.93832038, -144.58862193, 416.44950446];
const WDL_BS: [f64; 4] = [83.86794042, -136.06112997, 69.98820887, 47.62901433];

fn win_rate_params(fen: &str) -> (f64, f64) {
    let placement = fen.trim().split(' ').next().unwrap_or("");
    let mut material: f64 = 0.0;
    for ch in placement.chars() {
        material += match ch.to_ascii_lowercase() {
            'p' => 1.0,
            'n' | 'b' => 3.0,
            'r' => 5.0,
            'q' => 9.0,
            _ => 0.0,
        };
    }
    let m = material.clamp(17.0, 78.0) / 58.0;
    let a = ((WDL_AS[0] * m + WDL_AS[1]) * m + WDL_AS[2]) * m + WDL_AS[3];
    let b = ((WDL_BS[0] * m + WDL_BS[1]) * m + WDL_BS[2]) * m + WDL_BS[3];
    (a, b)
}

/// `AnalysisWDL.cp_to_wdl`: win/draw/loss in 0-1000 for the exact position.
pub fn cp_to_wdl(cp: f64, mate: i32, fen: &str) -> [i32; 3] {
    if mate != 0 {
        return if mate > 0 {
            [1000, 0, 0]
        } else {
            [0, 0, 1000]
        };
    }
    if cp >= 2000.0 {
        return [1000, 0, 0];
    }
    if cp <= -2000.0 {
        return [0, 0, 1000];
    }
    let (a, b) = win_rate_params(fen);
    let v = cp * a / 100.0;
    let wr = |x: f64| (0.5 + 1000.0 / (1.0 + ((a - x) / b).exp())).trunc() as i32;
    let win = wr(v);
    let loss = wr(-v);
    [win, 1000 - win - loss, loss]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisIndices {
    pub complexity: f64,
    pub efficient_mobility: f64,
    pub narrowness: f64,
    pub pieces_activity: f64,
    pub exchange_tendency: f64,
    pub win_probability: f64,
    pub positional_pressure: f64,
    pub material_asymmetry: f64,
    pub game_stage: f64,
}

impl AnalysisIndices {
    pub const EMPTY: Self = Self {
        complexity: 0.0,
        efficient_mobility: 0.0,
        narrowness: 0.0,
        pieces_activity: 0.0,
        exchange_tendency: 0.0,
        win_probability: 0.0,
        positional_pressure: 0.0,
        material_asymmetry: 0.0,
        game_stage: 0.0,
    };

    pub fn add(&mut self, other: Self) {
        self.complexity += other.complexity;
        self.efficient_mobility += other.efficient_mobility;
        self.narrowness += other.narrowness;
        self.pieces_activity += other.pieces_activity;
        self.exchange_tendency += other.exchange_tendency;
        self.win_probability += other.win_probability;
        self.positional_pressure += other.positional_pressure;
        self.material_asymmetry += other.material_asymmetry;
        self.game_stage += other.game_stage;
    }

    pub fn scale(self, factor: f64) -> Self {
        Self {
            complexity: self.complexity * factor,
            efficient_mobility: self.efficient_mobility * factor,
            narrowness: self.narrowness * factor,
            pieces_activity: self.pieces_activity * factor,
            exchange_tendency: self.exchange_tendency * factor,
            win_probability: self.win_probability * factor,
            positional_pressure: self.positional_pressure * factor,
            material_asymmetry: self.material_asymmetry * factor,
            game_stage: self.game_stage * factor,
        }
    }

    pub fn half_sum(a: Self, b: Self) -> Self {
        Self {
            complexity: (a.complexity + b.complexity) / 2.0,
            efficient_mobility: (a.efficient_mobility + b.efficient_mobility) / 2.0,
            narrowness: (a.narrowness + b.narrowness) / 2.0,
            pieces_activity: (a.pieces_activity + b.pieces_activity) / 2.0,
            exchange_tendency: (a.exchange_tendency + b.exchange_tendency) / 2.0,
            win_probability: (a.win_probability + b.win_probability) / 2.0,
            positional_pressure: (a.positional_pressure + b.positional_pressure) / 2.0,
            material_asymmetry: (a.material_asymmetry + b.material_asymmetry) / 2.0,
            game_stage: (a.game_stage + b.game_stage) / 2.0,
        }
    }
}

fn index_piece_value(role: Role) -> f64 {
    match role {
        Role::King => 3.0,
        Role::Queen => 9.9,
        Role::Rook => 5.5,
        Role::Bishop => 3.5,
        Role::Knight => 3.1,
        Role::Pawn => 1.0,
    }
}

fn guard(value: f64) -> f64 {
    if value.is_finite() { value } else { 0.0 }
}

fn distinct_destination_count(position: &GamePosition) -> usize {
    let mut seen = std::collections::BTreeSet::new();
    for mv in position.legal_moves() {
        if matches!(mv, chess_core::Move::Put { .. }) {
            continue;
        }
        seen.insert((mv.from(), mv.to()));
    }
    seen.len()
}

/// The variables `AnalysisIndexes._compute_context_variables` builds from the
/// board and the engine's MultiPV, then each `.formula` expression.
pub fn analysis_indices(fen: &str, is_white: bool, lines: &[ScoreValue]) -> AnalysisIndices {
    if lines.is_empty() {
        return AnalysisIndices::EMPTY;
    }
    let variant = Variant::from_fen(fen).unwrap_or(Variant::Standard);
    let Ok(position) = GamePosition::from_fen_variant(fen, variant) else {
        return AnalysisIndices::EMPTY;
    };
    let board = position.board();

    let mut total_material = 0.0;
    let mut white_material = 0.0;
    let mut black_material = 0.0;
    let mut white_pieces = 0.0;
    let mut black_pieces = 0.0;
    for (_, piece) in board.iter() {
        let value = index_piece_value(piece.role);
        total_material += value;
        if piece.color.is_white() {
            white_pieces += 1.0;
            white_material += value;
        } else {
            black_pieces += 1.0;
            black_material += value;
        }
    }

    let pieces = white_pieces + black_pieces;
    let pieces_side = if is_white { white_pieces } else { black_pieces };
    let material_side = if is_white {
        white_material
    } else {
        black_material
    };
    let base = f64::from(score_to_cp(lines[0]));
    let eval_cp = base * if is_white { 1.0 } else { -1.0 };

    let mut gmo34 = 0.0;
    let mut gmo68: f64 = 0.0;
    let mut gmo100: f64 = 0.0;
    for score in lines {
        let diff = (f64::from(score_to_cp(*score)) - base).abs();
        if diff < 34.0 {
            gmo34 += 1.0;
        } else if diff < 68.0 {
            gmo68 += 1.0;
        } else if diff < 101.0 {
            gmo100 += 1.0;
        }
    }
    let gmo = gmo34 + gmo68.powf(0.8) + gmo100.powf(0.5);

    let moves = distinct_destination_count(&position) as f64;

    let fields = fen_fields(fen);
    let turn = fields.get(1).copied().unwrap_or("w");
    let fullmove = fields
        .get(5)
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value != 0.0)
        .unwrap_or(1.0);
    let plm = (fullmove - 1.0) * 2.0 + if turn == "b" { 1.0 } else { 0.0 };
    let stm = if is_white { 1.0 } else { -1.0 };

    AnalysisIndices {
        complexity: if material_side > 0.0 {
            guard(
                ((gmo * moves * pieces) / 200.0)
                    * ((0.5 * total_material) / material_side),
            )
        } else {
            0.0
        },
        efficient_mobility: if moves > 0.0 {
            guard((100.0 * (gmo - 1.0)) / moves)
        } else {
            0.0
        },
        narrowness: if gmo > 0.0 && moves > 0.0 && pieces_side > 0.0 {
            guard(
                10.0 * (pieces / (gmo.sqrt() * moves.sqrt()))
                    * ((0.5 * pieces) / pieces_side)
                    * ((0.5 * total_material) / material_side),
            )
        } else {
            0.0
        },
        pieces_activity: if pieces_side > 0.0 && pieces > 0.0 && total_material > 0.0 {
            guard(
                20.0 * ((gmo.sqrt() * moves.sqrt()) / pieces_side)
                    * ((2.0 * pieces_side) / pieces)
                    * ((2.0 * material_side) / total_material),
            )
        } else {
            0.0
        },
        exchange_tendency: if pieces_side > 0.0 && material_side > 0.0 {
            guard(
                (100.0 * ((16.0 / pieces_side) * (45.1 / material_side)).sqrt() - 100.0 - plm)
                    as f64,
            )
        } else {
            0.0
        },
        win_probability: if total_material > 0.0 {
            guard(((100.0 * eval_cp) / (2.0 * total_material)).abs().powf(0.9))
        } else {
            0.0
        },
        positional_pressure: guard(stm * eval_cp - (2.0 * material_side - total_material)),
        material_asymmetry: if pieces > 0.0 {
            guard(
                (((2.0 * pieces_side - pieces).abs() + 1.0)
                    * ((2.0 * material_side - total_material).abs() + 1.0)
                    - 1.0)
                    .powf(1.6)
                    / (0.005 * pieces),
            )
        } else {
            0.0
        },
        game_stage: guard((pieces * total_material) / (3.0 * (plm + 0.001))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::ScoreValue;

    fn cp(value: i32) -> ScoreValue {
        ScoreValue::Cp(value)
    }

    fn mate(value: i32) -> ScoreValue {
        ScoreValue::Mate(value)
    }

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    #[test]
    fn classifies_quality_gap_thresholds() {
        assert_eq!(classify_gap(1.0), None);
        assert_eq!(classify_gap(4.0), Some(MoveClass::Inaccuracy));
        assert_eq!(classify_gap(8.0), Some(MoveClass::Mistake));
        assert_eq!(classify_gap(20.0), Some(MoveClass::Blunder));
    }

    #[test]
    fn estimates_move_elo_and_weights() {
        assert_eq!(move_elo(0.0), 3300);
        assert_eq!(move_elo(30.0), 200);
        assert!(move_elo(5.0) < move_elo(0.0));
        assert!(move_elo(5.0) > move_elo(20.0));
        assert_eq!(elo_factor(Some(MoveClass::Blunder)), 12);
        assert_eq!(elo_factor(Some(MoveClass::Mistake)), 6);
        assert_eq!(elo_factor(Some(MoveClass::Inaccuracy)), 2);
        assert_eq!(elo_factor(None), 1);
    }

    #[test]
    fn handles_mate_scores_in_the_quality_gap() {
        let missed_mate = evaluate_dif(eval_info(mate(3)), eval_info(cp(50)));
        assert_eq!(classify_gap(missed_mate), Some(MoveClass::Blunder));
        let slower_mate = evaluate_dif(eval_info(mate(3)), eval_info(mate(4)));
        assert!(slower_mate < EVAL_BLUNDER);
        assert_eq!(
            eval_info(mate(0)),
            EvalInfo {
                cp: -10000,
                mate: -1
            }
        );
    }

    #[test]
    fn position_based_wdl_is_exact_for_mates_and_sum_to_1000() {
        assert_eq!(cp_to_wdl(0.0, 3, START), [1000, 0, 0]);
        assert_eq!(cp_to_wdl(0.0, -3, START), [0, 0, 1000]);
        assert_eq!(cp_to_wdl(2500.0, 0, START), [1000, 0, 0]);
        assert_eq!(cp_to_wdl(-2500.0, 0, START), [0, 0, 1000]);
        for eval_cp in [-800.0, -300.0, 0.0, 120.0, 900.0] {
            let [win, draw, loss] = cp_to_wdl(eval_cp, 0, START);
            assert_eq!(win + draw + loss, 1000);
            assert!(win >= 0 && loss >= 0);
        }
    }

    #[test]
    fn detects_game_phases_from_material_and_development() {
        assert_eq!(position_phase(START), GamePhase::Opening);
        assert_eq!(
            position_phase("8/8/8/4k3/8/8/4P3/4K3 w - - 0 1"),
            GamePhase::Endgame
        );
        assert_eq!(
            position_phase("r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2N2N2/PPPP1PPP/R1BQK2R w KQkq - 4 4"),
            GamePhase::Middlegame
        );
    }

    #[test]
    fn computes_lucas_accuracy_and_index_levels() {
        assert_eq!(lucas_accuracy(eval_info(cp(100)), eval_info(cp(100))), 100.0);
        assert!(lucas_accuracy(eval_info(cp(100)), eval_info(cp(-300))) < 50.0);
        assert_eq!(index_level(-1.0), IndexLevel::ExtremelyLow);
        assert_eq!(index_level(0.0), IndexLevel::VeryLow);
        assert_eq!(index_level(20.0), IndexLevel::Moderate);
        assert_eq!(index_level(90.0), IndexLevel::Extreme);
    }

    #[test]
    fn summary_indices_are_finite_and_empty_without_lines() {
        assert_eq!(analysis_indices(START, true, &[]), AnalysisIndices::EMPTY);
        let indices = analysis_indices(START, true, &[cp(20), cp(10), cp(-30)]);
        for value in [
            indices.complexity,
            indices.efficient_mobility,
            indices.narrowness,
            indices.pieces_activity,
            indices.exchange_tendency,
            indices.win_probability,
            indices.positional_pressure,
            indices.material_asymmetry,
            indices.game_stage,
        ] {
            assert!(value.is_finite());
        }
        assert!(indices.complexity > 0.0);
        assert!(indices.game_stage > 0.0);
    }
}
