//! Dedicated views for detached/auxiliary windows mirroring v0.3.3
//! `MultiWindowState` (`DetachedEval`, `Report`, `ExplainMoves`, `GmTraining`,
//! `CalculationTraining`, `AssistedCalculation`, `PathTo2000`,
//! `DatasetAnalysis`, `RatedGame`, `EloPlay`).

use engine::{AnalysisInfo, Score};
use gpui::{Div, FontWeight, div, prelude::*, px, relative};
use ui::gpui_ui::{self, AeroStyleExt};
use ui::metrics::LayoutMetrics;
use ui::theme::{Color, ThemeTokens};
use ui::typography::{FontScale, TextRole};

use crate::gpui_app::AuxWindowKind;

use super::analysis_panel::{ExplainMoveItem, ReportMoveRow, ReportPanelState};
use super::{card, mono_row, muted, rgba, row, section_title, t};

/// Live engine snapshot backing the detached evaluation window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetachedEvalSnapshot {
    pub engine_name: Option<String>,
    pub running: bool,
    pub depth: u32,
    pub nodes: u64,
    pub nps: u64,
    pub score: Option<Score>,
    pub wdl: Option<[i32; 3]>,
    pub pv_lines: Vec<AnalysisInfo>,
}

/// Optional live domain data for auxiliary windows. When fields are `None` or
/// default, views render real configuration & schema metadata from `coach`,
/// `insights`, and `trainer` crates rather than hardcoded zeros or stubs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AuxWindowData {
    pub detached_eval: DetachedEvalSnapshot,
    pub report: Option<ReportPanelState>,
    pub explain_moves: Vec<ExplainMoveItem>,
    pub explain_engine_name: Option<String>,
    pub gm_collection_name: Option<String>,
    pub gm_side: Option<trainer::GmSide>,
    pub gm_games_count: usize,
    pub path_level_index: usize,
    pub path_completed_tasks: usize,
}

fn format_nodes(nodes: u64) -> String {
    if nodes >= 1_000_000 {
        format!("{:.2}M", nodes as f64 / 1_000_000.0)
    } else if nodes >= 1_000 {
        format!("{:.1}k", nodes as f64 / 1_000.0)
    } else {
        nodes.to_string()
    }
}

/// Renders the structured body for an auxiliary GPUI window with default data.
pub fn render_aux_window(
    kind: &AuxWindowKind,
    title: &str,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    render_aux_window_with_data(kind, title, &AuxWindowData::default(), tokens, metrics, scale)
}

fn soft_badge(
    text: impl Into<gpui::SharedString>,
    color: Color,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    div()
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.sm))
        .border_aero(color.with_alpha(0.32))
        .bg_aero(color.with_alpha(0.08))
        .text_role(TextRole::Caption, scale)
        .text_aero(color)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(text.into())
}

fn status_badge(
    text: impl Into<gpui::SharedString>,
    color: Color,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::h_flex()
        .gap(px(metrics.spacing.xs))
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.sm))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface_subtle)
        .child(
            div()
                .w(px(6.0))
                .h(px(6.0))
                .rounded(px(999.0))
                .bg_aero(color),
        )
        .child(
            div()
                .text_role(TextRole::Caption, scale)
                .text_aero(tokens.ink)
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .child(text.into()),
        )
}

fn metric_tile(
    label_text: impl Into<gpui::SharedString>,
    value_text: impl Into<gpui::SharedString>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    gpui_ui::v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(metrics.spacing.xxs))
        .p(px(metrics.spacing.md))
        .rounded(px(tokens.radii.md))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface_subtle)
        .child(muted(label_text, tokens, scale))
        .child(
            div()
                .font_mono()
                .text_role(TextRole::BodyLarge, scale)
                .font_weight(FontWeight::SEMIBOLD)
                .text_aero(tokens.ink)
                .truncate()
                .child(value_text.into()),
        )
}

/// Renders the structured body for an auxiliary GPUI window backed by live
/// `coach`, `insights`, `trainer`, and `engine` snapshots.
pub fn render_aux_window_with_data(
    kind: &AuxWindowKind,
    title: &str,
    data: &AuxWindowData,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let mut body = card(tokens, metrics)
        .id(gpui::SharedString::from(format!("aux-window-scroll-{title}")))
        .flex_1()
        .min_h_0()
        .min_w_0()
        .w_full()
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .p(px(metrics.spacing.lg))
        .gap(px(metrics.spacing.sm))
        .overflow_y_scroll();

    match kind {
        AuxWindowKind::DetachedEval => {
            let snap = &data.detached_eval;
            let status_color = if snap.running {
                tokens.success
            } else {
                tokens.ink_muted
            };
            let status_text = if snap.running {
                snap.engine_name
                    .clone()
                    .unwrap_or_else(|| t("Workbench.Engines"))
            } else {
                t("Workbench.EnginesIdle")
            };
            let score_text = snap
                .score
                .or_else(|| snap.pv_lines.first().and_then(|l| l.score))
                .map(Score::display)
                .unwrap_or_else(|| "—".to_owned());

            body = body
                .child(status_badge(status_text, status_color, tokens, metrics, scale))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .gap(px(metrics.spacing.sm))
                        .child(metric_tile(
                            t("Insights.Score"),
                            score_text,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(metric_tile(
                            t("DeepAnalysis.Depth"),
                            if snap.depth > 0 {
                                snap.depth.to_string()
                            } else {
                                "—".to_owned()
                            },
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(metric_tile(
                            t("GoMode.Nodes"),
                            if snap.nodes > 0 {
                                format_nodes(snap.nodes)
                            } else {
                                "—".to_owned()
                            },
                            tokens,
                            metrics,
                            scale,
                        )),
                );

            if snap.running && snap.nps > 0 {
                body = body.child(mono_row(
                    tokens,
                    metrics,
                    t("Board.Analysis.EngineSpeedHint"),
                    format!("{} n/s", format_nodes(snap.nps)),
                    scale,
                ));
            }

            if let Some([w, d, l]) = snap.wdl {
                let total = (w + d + l).max(1) as f32;
                body = body
                    .child(
                        div()
                            .w_full()
                            .h(px(metrics.controls.button_height() * 0.42))
                            .rounded(px(tokens.radii.sm))
                            .border_aero(tokens.border_subtle)
                            .overflow_hidden()
                            .flex()
                            .flex_row()
                            .child(
                                div()
                                    .w(relative(w.max(0) as f32 / total))
                                    .h_full()
                                    .bg_aero(Color::rgb(242, 245, 249)),
                            )
                            .child(
                                div()
                                    .w(relative(d.max(0) as f32 / total))
                                    .h_full()
                                    .bg_aero(Color::rgb(148, 156, 166)),
                            )
                            .child(div().flex_1().h_full().bg_aero(Color::rgb(28, 33, 41))),
                    )
                    .child(mono_row(
                        tokens,
                        metrics,
                        t("Insights.Wdl"),
                        format!("{w} / {d} / {l}"),
                        scale,
                    ));
            }

            if snap.pv_lines.is_empty() {
                body = body.child(muted(t("Board.Analysis.InactiveEngine"), tokens, scale));
            } else {
                let mut pv_card = gpui_ui::v_flex()
                    .w_full()
                    .gap(px(metrics.spacing.xxs))
                    .p(px(metrics.spacing.xs))
                    .rounded(px(tokens.radii.md))
                    .border_aero(tokens.border_subtle)
                    .bg_aero(tokens.surface_subtle);
                for (i, line) in snap.pv_lines.iter().enumerate() {
                    let s = line
                        .score
                        .map(Score::display)
                        .unwrap_or_else(|| "—".to_owned());
                    let pv = line
                        .pv
                        .iter()
                        .take(8)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" ");
                    pv_card = pv_card.child(mono_row(
                        tokens,
                        metrics,
                        format!("{}. {s}", i + 1),
                        pv,
                        scale,
                    ));
                }
                body = body
                    .child(section_title(t("Board.Analysis.Multipv"), tokens, scale))
                    .child(pv_card);
            }
        }
        AuxWindowKind::Report { tab_id } => {
            body = body.child(mono_row(
                tokens,
                metrics,
                t("Common.OpenTabs"),
                tab_id.clone(),
                scale,
            ));

            if let Some(report) = &data.report {
                let coverage = ui::i18n::t_with(
                    "Board.Analysis.Coverage",
                    &[
                        ("evaluated", &report.evaluated_moves.to_string()),
                        ("total", &report.total_moves.to_string()),
                    ],
                )
                .into_owned();
                body = body
                    .child(row(
                        tokens,
                        metrics,
                        t("Board.Analysis.GameReport"),
                        coverage,
                        scale,
                    ))
                    .child(
                        gpui_ui::h_flex()
                            .w_full()
                            .gap(px(metrics.spacing.sm))
                            .child(metric_tile(
                                t("Common.White"),
                                format!(
                                    "{:.1}% · {:.0} ACPL",
                                    report.white_accuracy, report.white_acpl
                                ),
                                tokens,
                                metrics,
                                scale,
                            ))
                            .child(metric_tile(
                                t("Common.Black"),
                                format!(
                                    "{:.1}% · {:.0} ACPL",
                                    report.black_accuracy, report.black_acpl
                                ),
                                tokens,
                                metrics,
                                scale,
                            )),
                    );

                if !report.summary.is_empty() {
                    let mut summary_box = gpui_ui::v_flex()
                        .w_full()
                        .gap(px(metrics.spacing.xxs))
                        .p(px(metrics.spacing.xs))
                        .rounded(px(tokens.radii.md))
                        .border_aero(tokens.border_subtle)
                        .bg_aero(tokens.surface_subtle);
                    for summary in &report.summary {
                        summary_box = summary_box.child(mono_row(
                            tokens,
                            metrics,
                            summary.label.clone(),
                            format!("{} / {}", summary.white_count, summary.black_count),
                            scale,
                        ));
                    }
                    body = body.child(summary_box);
                }

                for mv in report.moves.iter() {
                    body = body.child(report_move_row(mv, tokens, metrics, scale));
                }
            } else {
                body = body
                    .child(mono_row(
                        tokens,
                        metrics,
                        t("Workbench.Settings"),
                        coach::REPORT_SETTINGS_KEY,
                        scale,
                    ))
                    .child(section_title(t("Board.Analysis.MoveQuality"), tokens, scale));
                for group in coach::SummaryGroup::ALL {
                    body = body.child(mono_row(
                        tokens,
                        metrics,
                        summary_label(group.translation_key()),
                        group.key().to_owned(),
                        scale,
                    ));
                }
                body = body.child(muted(t("Board.Analysis.ReportHint"), tokens, scale));
            }
        }
        AuxWindowKind::ExplainMoves => {
            let engine_label = data
                .explain_engine_name
                .clone()
                .unwrap_or_else(|| t("ExplainMoves.NoEngine"));
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("ExplainMoves.Engine"),
                    engine_label,
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("ExplainMoves.MaxLines"),
                    format!(
                        "{} / {}",
                        coach::DEFAULT_EXPLAIN_LIMIT as u32,
                        coach::MAX_EXPLAIN_LIMIT as u32
                    ),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Board.Analysis.Time"),
                    format!("{}ms", coach::EXPLAIN_SEARCH_TIMEOUT_MS),
                    scale,
                ));

            if data.explain_moves.is_empty() {
                body = body
                    .child(section_title(
                        t("ExplainMoves.FilterByQuality"),
                        tokens,
                        scale,
                    ))
                    .child(
                        gpui_ui::h_flex()
                            .w_full()
                            .flex_wrap()
                            .gap(px(metrics.spacing.xs))
                            .child(soft_badge(
                                t("ExplainMoves.Quality.Best"),
                                tokens.success,
                                tokens,
                                metrics,
                                scale,
                            ))
                            .child(soft_badge(
                                t("ExplainMoves.Quality.Sacrifice"),
                                tokens.accent,
                                tokens,
                                metrics,
                                scale,
                            ))
                            .child(soft_badge(
                                t("ExplainMoves.Quality.Good"),
                                tokens.ink,
                                tokens,
                                metrics,
                                scale,
                            ))
                            .child(soft_badge(
                                t("ExplainMoves.Quality.Inaccuracy"),
                                tokens.warning,
                                tokens,
                                metrics,
                                scale,
                            ))
                            .child(soft_badge(
                                t("ExplainMoves.Quality.Mistake"),
                                Color::rgb(230, 126, 34),
                                tokens,
                                metrics,
                                scale,
                            ))
                            .child(soft_badge(
                                t("ExplainMoves.Quality.Blunder"),
                                tokens.danger,
                                tokens,
                                metrics,
                                scale,
                            )),
                    )
                    .child(muted(t("ExplainMoves.FallbackNotice"), tokens, scale));
            } else {
                let mut list_card = gpui_ui::v_flex()
                    .w_full()
                    .gap(px(metrics.spacing.xxs))
                    .p(px(metrics.spacing.xs))
                    .rounded(px(tokens.radii.md))
                    .border_aero(tokens.border_subtle)
                    .bg_aero(tokens.surface_subtle);
                for mv in data.explain_moves.iter() {
                    list_card = list_card.child(mono_row(
                        tokens,
                        metrics,
                        format!("{} ({})", mv.san, mv.reason),
                        format!("{} · d{}", mv.score_text, mv.depth),
                        scale,
                    ));
                }
                body = body.child(list_card);
            }
        }
        AuxWindowKind::GmTraining => {
            let side_label = match data.gm_side {
                Some(trainer::GmSide::Black) => t("Common.Black"),
                _ => t("Common.White"),
            };
            let collection = data
                .gm_collection_name
                .clone()
                .unwrap_or_else(|| t("Gm.AllGames"));
            body = body
                .child(row(tokens, metrics, t("Gm.Grandmaster"), collection, scale))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Gm.GameList"),
                    data.gm_games_count.to_string(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Gm.CoachGroup"),
                    side_label,
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Workbench.Settings"),
                    trainer::gm::GM_RECORD_STORAGE_KEY,
                    scale,
                ))
                .child(muted(t("Gm.LineComplete"), tokens, scale));
        }
        AuxWindowKind::CalculationTraining => {
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("Workbench.CalculationTraining"),
                    t("Calculation.BlindInput"),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Calculation.EngineHints"),
                    format!("MultiPV {}", coach::ASSISTED_MULTIPV),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Board.Analysis.Time"),
                    format!("{}ms", coach::DEFAULT_ANALYZE_MOVETIME_MS),
                    scale,
                ))
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap(px(metrics.spacing.xs))
                        .child(soft_badge(
                            t("Calculation.Hint.Piece"),
                            tokens.accent,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(soft_badge(
                            t("Calculation.Hint.Move"),
                            tokens.success,
                            tokens,
                            metrics,
                            scale,
                        )),
                )
                .child(muted(t("Calculation.Hint.Cycle"), tokens, scale));
        }
        AuxWindowKind::AssistedCalculation => {
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("Calculation.Assisted.Title"),
                    t("Calculation.CandidateHelper"),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Board.Analysis.Multipv"),
                    coach::ASSISTED_MULTIPV.to_string(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("DeepAnalysis.SearchLimit"),
                    coach::ASSISTED_GO_MODE.to_uci_string(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Workbench.Settings"),
                    coach::ASSISTED_CALCULATION_SPLIT_KEY,
                    scale,
                ))
                .child(muted(t("Calculation.Candidate.Waiting"), tokens, scale));
        }
        AuxWindowKind::PathTo2000 => {
            let level_idx = data
                .path_level_index
                .min(trainer::path_to_2000::LEVEL_NAMES.len().saturating_sub(1));
            let total_tasks = trainer::path_to_2000::PLANNED_TASKS_PER_LEVEL;
            let done_tasks = data.path_completed_tasks.min(total_tasks);
            let progress_ratio = done_tasks as f32 / total_tasks.max(1) as f32;

            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("PathTo2000.Level"),
                    format!(
                        "{} / {} · {}",
                        level_idx + 1,
                        trainer::path_to_2000::LEVEL_COUNT,
                        trainer::path_to_2000::LEVEL_NAMES[level_idx]
                    ),
                    scale,
                ))
                .child(
                    div()
                        .w_full()
                        .h(px(6.0))
                        .rounded(px(999.0))
                        .border_aero(tokens.border_subtle)
                        .bg_aero(tokens.surface_subtle)
                        .overflow_hidden()
                        .child(
                            div()
                                .w(relative(progress_ratio))
                                .h_full()
                                .rounded(px(999.0))
                                .bg_aero(tokens.accent),
                        ),
                )
                .child(mono_row(
                    tokens,
                    metrics,
                    t("PathTo2000.Tasks"),
                    format!("{done_tasks} / {total_tasks}"),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("PathTo2000.Kind.Opening"),
                    trainer::path_to_2000::TASK_MIX_OPENINGS.to_string(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("PathTo2000.Kind.Puzzle"),
                    trainer::path_to_2000::TASK_MIX_PUZZLES.to_string(),
                    scale,
                ))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("PathTo2000.Kind.Ending"),
                    trainer::path_to_2000::TASK_MIX_ENDINGS.to_string(),
                    scale,
                ));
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
                .child(
                    gpui_ui::h_flex()
                        .w_full()
                        .gap(px(metrics.spacing.sm))
                        .child(metric_tile(
                            t("DatasetAnalysis.EstimatedTime"),
                            est.formatted,
                            tokens,
                            metrics,
                            scale,
                        ))
                        .child(metric_tile(
                            t("Common.Size"),
                            insights::DATASET_PAGE_SIZE.to_string(),
                            tokens,
                            metrics,
                            scale,
                        )),
                )
                .child(muted(t("Workbench.Databases"), tokens, scale));
        }
        AuxWindowKind::RatedGame => {
            let ranges = trainer::default_ranges();
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("Workbench.RatedGame"),
                    format!("{} bands", ranges.len()),
                    scale,
                ))
                .child(muted(t("Workbench.Game"), tokens, scale));
        }
        AuxWindowKind::EloPlay => {
            let profile = trainer::empty_elo_profile(1200);
            body = body
                .child(row(
                    tokens,
                    metrics,
                    t("Workbench.PlayElo"),
                    format!("{}", profile.rating),
                    scale,
                ))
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
                .px(px(metrics.spacing.lg))
                .py(px(metrics.spacing.md))
                .rounded(px(tokens.radii.lg))
                .bg_aero(tokens.surface)
                .border_aero(tokens.border_subtle)
                .child(section_title(title.to_owned(), tokens, scale))
                .text_role(TextRole::Title, scale),
        )
        .child(body)
}

fn report_move_row(
    mv: &ReportMoveRow,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let prefix = if mv.is_white {
        format!("{}.", mv.move_number)
    } else {
        format!("{}...", mv.move_number)
    };
    let border_color = if mv.critical {
        tokens.warning.with_alpha(0.55)
    } else {
        tokens.border_subtle
    };
    let hover = rgba(tokens.hover.with_alpha(0.55));
    gpui_ui::h_flex()
        .w_full()
        .justify_between()
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.xs))
        .border_b_1()
        .border_color(rgba(border_color))
        .hover(move |s| s.bg(hover))
        .child(
            super::label(
                format!("{prefix} {} ({})", mv.san, mv.quality_label),
                TextRole::Compact,
                scale,
                tokens.ink,
            )
            .truncate(),
        )
        .child(
            div()
                .font_mono()
                .text_role(TextRole::Compact, scale)
                .text_aero(tokens.ink_muted)
                .child(format!("{} ({})", mv.eval_text, mv.diff_text)),
        )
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
