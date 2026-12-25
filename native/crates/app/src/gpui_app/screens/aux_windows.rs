//! Dedicated views for detached/auxiliary windows mirroring v0.3.3
//! `MultiWindowState` (`DetachedEval`, `Report`, `ExplainMoves`, `GmTraining`,
//! `CalculationTraining`, `AssistedCalculation`, `PathTo2000`,
//! `DatasetAnalysis`, `RatedGame`, `EloPlay`).

use gpui::{Div, px};
use ui::gpui_ui::{self, AeroStyleExt};
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::{FontScale, TextRole};

use crate::gpui_app::AuxWindowKind;

use super::{badge, card, mono_row, muted, row, section_title, t};

/// Renders the structured body for an auxiliary GPUI window.
pub fn render_aux_window(
    kind: &AuxWindowKind,
    title: &str,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let mut body = card(tokens, metrics).flex_1().min_h_0().w_full();

    match kind {
        AuxWindowKind::DetachedEval => {
            body = body
                .child(badge(
                    t("Workbench.EnginesIdle"),
                    tokens.ink_muted,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(mono_row(tokens, metrics, "Depth", "0", scale))
                .child(mono_row(tokens, metrics, "Score", "0.00", scale))
                .child(mono_row(tokens, metrics, "MultiPV", "—", scale))
                .child(muted(t("Board.Analysis.InactiveEngine"), tokens, scale));
        }
        AuxWindowKind::Report { tab_id } => {
            body = body
                .child(mono_row(tokens, metrics, "Tab", tab_id.clone(), scale))
                .child(mono_row(
                    tokens,
                    metrics,
                    "Settings key",
                    coach::REPORT_SETTINGS_KEY,
                    scale,
                ));
            for label_key in coach::SUMMARY_LABELS {
                body = body.child(mono_row(tokens, metrics, t(label_key), "0", scale));
            }
            body = body.child(muted(t("Board.Analysis.GameReport"), tokens, scale));
        }
        AuxWindowKind::ExplainMoves => {
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("Workbench.ExplainMoves"),
                    format!("limit {} (max {})", coach::DEFAULT_EXPLAIN_LIMIT, coach::MAX_EXPLAIN_LIMIT),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    "Timeout",
                    format!("{} ms", coach::EXPLAIN_SEARCH_TIMEOUT_MS),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    "Default analyze",
                    format!(
                        "{} moves · {} ms",
                        coach::DEFAULT_ANALYZE_LIMIT,
                        coach::DEFAULT_ANALYZE_MOVETIME_MS
                    ),
                    scale,
                ))
                .child(muted(t("ExplainMoves.Title"), tokens, scale));
        }
        AuxWindowKind::GmTraining => {
            body = body
                .child(row(tokens, metrics, t("Gm.Title"), "trainer::gm", scale))
                .child(muted(t("Workbench.TrainingHub"), tokens, scale));
        }
        AuxWindowKind::CalculationTraining => {
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("Workbench.CalculationTraining"),
                    "coach::calculation",
                    scale,
                ))
                .child(muted(t("Workbench.TrainingHub"), tokens, scale));
        }
        AuxWindowKind::AssistedCalculation => {
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("Workbench.AssistedCalculation"),
                    "coach::calculation",
                    scale,
                ))
                .child(muted(t("Workbench.TrainingHub"), tokens, scale));
        }
        AuxWindowKind::PathTo2000 => {
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("PathTo2000.Title"),
                    "trainer::path_to_2000",
                    scale,
                ))
                .child(muted(t("Workbench.TrainingHub"), tokens, scale));
        }
        AuxWindowKind::DatasetAnalysis => {
            let res = insights::SystemResources::detect();
            let est = insights::estimate_dataset_time(
                100,
                40.0,
                &insights::DatasetGoMode::Time(250),
                1,
            );
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("DatasetAnalysis.Title"),
                    format!("{} cores · {} MB usable", res.cpu_cores, res.usable_ram_mb),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    "100-game estimate (250ms/pos)",
                    est.formatted,
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    "Page size",
                    insights::DATASET_PAGE_SIZE.to_string(),
                    scale,
                ))
                .child(muted(t("Workbench.Databases"), tokens, scale));
        }
        AuxWindowKind::RatedGame => {
            body = body
                .child(row(tokens, metrics, t("Workbench.RatedGame"), "engine + trainer::elo", scale))
                .child(muted(t("Workbench.Game"), tokens, scale));
        }
        AuxWindowKind::EloPlay => {
            body = body
                .child(row(tokens, metrics, t("Workbench.PlayElo"), "trainer::elo", scale))
                .child(muted(t("Workbench.Game"), tokens, scale));
        }
    }

    gpui_ui::v_flex()
        .size_full()
        .p(px(metrics.spacing.page))
        .gap(px(metrics.spacing.md))
        .bg_aero(tokens.canvas)
        .text_aero(tokens.ink)
        .child(
            gpui_ui::h_flex()
                .w_full()
                .p(px(metrics.spacing.md))
                .rounded(px(tokens.radii.md))
                .bg_aero(tokens.surface)
                .border_aero(tokens.border)
                .child(section_title(title.to_owned(), tokens, scale))
                .text_role(TextRole::Title, scale),
        )
        .child(body)
}
