//! Lucas Chess analysis formulas (`src/utils/lucasAnalysis.ts`).
//!
//! Already ported completely in the `coach::lucas` module; this crate
//! re-exports it so the insights/dataset domain has one public surface.
//! `EMPTY_INDICES` mirrors the TS constant.

pub use coach::lucas::*;

use crate::lucas_analysis::AnalysisIndices as Indices;

/// TS `EMPTY_INDICES`: every summary index is 0.
pub const EMPTY_INDICES: Indices = AnalysisIndices::EMPTY;
