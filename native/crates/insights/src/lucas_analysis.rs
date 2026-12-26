//! Lucas Chess analysis formulas (`src/utils/lucasAnalysis.ts`).
//!
//! Already ported completely in the `coach::lucas` module; this crate
//! re-exports it so the insights/dataset domain has one public surface.
//! `EMPTY_INDICES` mirrors the TS constant.

pub use coach::lucas::*;

use coach::lucas::AnalysisIndices as Indices;

/// TS `EMPTY_INDICES`: every summary index is 0.
pub const EMPTY_INDICES: Indices = AnalysisIndices::EMPTY;

#[cfg(test)]
mod tests {
    use super::*;
    use coach::score::ScoreValue;

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    #[test]
    fn lucas_analysis_formulas_are_available_through_insights() {
        let cp = ScoreValue::Cp(100);
        assert_eq!(classify_gap(4.0), Some(MoveClass::Inaccuracy));
        assert_eq!(classify_gap(8.0), Some(MoveClass::Mistake));
        assert_eq!(classify_gap(20.0), Some(MoveClass::Blunder));
        assert_eq!(move_elo(0.0), 3300);
        assert_eq!(elo_factor(Some(MoveClass::Blunder)), 12);
        assert_eq!(cp_to_wdl(0.0, 3, START), [1000, 0, 0]);
        assert_eq!(position_phase(START), GamePhase::Opening);
        assert_eq!(lucas_accuracy(eval_info(cp), eval_info(cp)), 100.0);
        assert_eq!(index_level(-1.0), IndexLevel::ExtremelyLow);
        let indices = analysis_indices(START, true, &[ScoreValue::Cp(20), ScoreValue::Cp(10)]);
        assert!(indices.complexity > 0.0);
        assert_eq!(EMPTY_INDICES, AnalysisIndices::EMPTY);
    }
}
