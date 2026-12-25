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
                .child(mono_row(tokens, metrics, t("DeepAnalysis.Depth"), "0", scale))
                .child(mono_row(tokens, metrics, t("Insights.Score"), "0.00", scale))
                .child(mono_row(tokens, metrics, t("Board.Analysis.Multipv"), "—", scale))
                .child(muted(t("Board.Analysis.InactiveEngine"), tokens, scale));
        }
        AuxWindowKind::Report { tab_id } => {
            body = body
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Common.OpenTabs"),
                    tab_id.clone(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Workbench.Settings"),
                    coach::REPORT_SETTINGS_KEY,
                    scale,
                ));
            for label_key in coach::SUMMARY_LABELS {
                body = body.child(mono_row(
                    tokens,
                    metrics,
                    summary_label(label_key),
                    "0",
                    scale,
                ));
            }
            body = body.child(muted(t("Board.Analysis.GameReport"), tokens, scale));
        }
        AuxWindowKind::ExplainMoves => {
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("Workbench.ExplainMoves"),
                    format!(
                        "{} / {}",
                        coach::DEFAULT_EXPLAIN_LIMIT,
                        coach::MAX_EXPLAIN_LIMIT
                    ),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Board.Analysis.Time"),
                    coach::EXPLAIN_SEARCH_TIMEOUT_MS.to_string(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Workbench.Analysis"),
                    format!(
                        "{} / {}",
                        coach::DEFAULT_ANALYZE_LIMIT,
                        coach::DEFAULT_ANALYZE_MOVETIME_MS
                    ),
                    scale,
                ))
                .child(muted(t("ExplainMoves.Title"), tokens, scale));
        }
        AuxWindowKind::GmTraining => {
            body = body
                .child(row(tokens, metrics, t("Gm.Title"), t("Gm.Title"), scale))
                .child(muted(t("Workbench.TrainingHub"), tokens, scale));
        }
        AuxWindowKind::CalculationTraining => {
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("Workbench.CalculationTraining"),
                    t("Workbench.CalculationTraining"),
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
                    t("Workbench.AssistedCalculation"),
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
                    t("PathTo2000.Title"),
                    scale,
                ))
                .child(muted(t("Workbench.TrainingHub"), tokens, scale));
        }
        AuxWindowKind::DatasetAnalysis => {
            let res = insights::SystemResources::detect();
            let est = insights::estimate_dataset_analysis_time(
                100.0,
                40.0,
                &insights::DatasetGoMode::Time(250),
                1.0,
                1.0,
            );
            let cores = res.cpu_cores.to_string();
            let ram = format!("{} {}", res.usable_ram_mb, t("DatasetAnalysis.MbOfRam"));
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("DatasetAnalysis.Title"),
                    ui::i18n::t_with(
                        "DatasetAnalysis.ResourceSummary",
                        &[("cores", cores.as_str()), ("ram", ram.as_str())],
                    )
                    .into_owned(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("DatasetAnalysis.EstimatedTime"),
                    est.formatted,
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Common.Size"),
                    insights::DATASET_PAGE_SIZE.to_string(),
                    scale,
                ))
                .child(muted(t("Workbench.Databases"), tokens, scale));
        }
        AuxWindowKind::RatedGame => {
            body = body
                .child(row(tokens, metrics, t("Workbench.RatedGame"), t("Workbench.RatedGame"), scale))
                .child(muted(t("Workbench.Game"), tokens, scale));
        }
        AuxWindowKind::EloPlay => {
            body = body
                .child(row(tokens, metrics, t("Workbench.PlayElo"), t("Workbench.PlayElo"), scale))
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

fn summary_label(key: &str) -> String {
    match key {
        "Report.Summary.Brilliant" => t("Annotate.Brilliant"),
        "Report.Summary.Great" => t("Annotate.Good"),
        "Report.Summary.Best" => t("ExplainMoves.Quality.Best"),
        "Report.Summary.Interesting" => t("Annotate.Interesting"),
        "Report.Summary.Playable" => t("Calculation.Rating.Playable"),
        "Report.Summary.Dubious" => t("Annotate.Dubious"),
        "Report.Summary.Mistake" => t("Annotate.Mistake"),
        "Report.Summary.Blunder" => t("Annotate.Blunder"),
        "Board.Analysis.NotAnalysed" => t("Board.Analysis.NotAnalysed"),
        _ => t("Board.Analysis.NotAnalysed"),
    }
}
