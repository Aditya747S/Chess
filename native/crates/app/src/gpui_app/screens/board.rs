//! Interactive board workspace screen: chess_core `GameTree` + `BoardView`,
//! scoresheet/moves list, eval bar, clocks, material balance, position setup
//! summary and engine MultiPV analysis panel.

use chess_core::{Cursor, GamePosition, GameTree, Move, NodeId, Variant};
use engine::{AnalysisInfo, Score};
use gpui::{Div, Entity, FontWeight, div, prelude::*, px, relative};
use ui::board::{BoardView, LastMove, MaterialDisplayMode};
use ui::gpui_ui::{self, AeroStyleExt};
use ui::metrics::LayoutMetrics;
use ui::theme::{Color, ThemeTokens};
use ui::typography::{FontScale, TextRole};

use super::{badge, card, label, mono_row, muted, section_title, t};

/// Bounded number of MultiPV lines shown in the live analysis panel.
pub const MAX_MULTIPV_LINES: usize = 5;

/// Self-contained board/game snapshot backing the workbench dock panes.
#[derive(Clone, Debug)]
pub struct BoardWorkspaceModel {
    pub tree: GameTree,
    pub cursor: Cursor,
    pub flipped: bool,
    pub white_clock_ms: u64,
    pub black_clock_ms: u64,
    pub eval_cp: Option<i32>,
    pub eval_mate: Option<i32>,
    /// Bounded centipawn history (White POV, normalized `[-1.0, 1.0]`) for the curve chart.
    pub eval_history: Vec<f32>,
    pub pv_lines: Vec<AnalysisInfo>,
    pub engine_running: bool,
    pub engine_name: Option<String>,
}

impl Default for BoardWorkspaceModel {
    fn default() -> Self {
        let tree = GameTree::from_variant(Variant::Standard);
        let cursor = tree.cursor();
        Self {
            tree,
            cursor,
            flipped: false,
            white_clock_ms: 5 * 60 * 1000,
            black_clock_ms: 5 * 60 * 1000,
            eval_cp: Some(0),
            eval_mate: None,
            eval_history: vec![0.0],
            pv_lines: Vec::new(),
            engine_running: false,
            engine_name: None,
        }
    }
}

impl BoardWorkspaceModel {
    pub fn current_node_id(&self) -> NodeId {
        self.cursor.node()
    }

    pub fn current_position(&self) -> &GamePosition {
        &self.tree.node(self.cursor.node()).pos
    }

    pub fn current_fen(&self) -> String {
        self.tree.fen(self.cursor.node())
    }

    pub fn last_move(&self) -> Option<LastMove> {
        self.tree.node(self.cursor.node()).mv.map(LastMove::from_move)
    }

    pub fn play_move(&mut self, mv: Move) -> bool {
        let parent = self.cursor.node();
        if !self.tree.node(parent).pos.is_legal(mv) {
            return false;
        }
        let next = self.tree.add_move(parent, mv);
        self.cursor.goto(&self.tree, next)
    }

    pub fn goto_first(&mut self) -> bool {
        self.cursor.goto(&self.tree, GameTree::ROOT)
    }

    pub fn goto_prev(&mut self) -> bool {
        self.cursor.prev(&self.tree)
    }

    pub fn goto_next(&mut self) -> bool {
        self.cursor.next(&self.tree)
    }

    pub fn goto_last(&mut self) -> bool {
        let main = self.tree.mainline();
        if let Some(&last) = main.last() {
            self.cursor.goto(&self.tree, last)
        } else {
            false
        }
    }

    pub fn flip(&mut self) {
        self.flipped = !self.flipped;
    }

    pub fn apply_analysis(&mut self, info: AnalysisInfo) {
        if let Some(score) = info.score {
            if info.multipv <= 1 {
                let norm = match score {
                    Score::Cp(cp) => {
                        self.eval_cp = Some(cp);
                        self.eval_mate = None;
                        (f64::from(cp) / 600.0).tanh() as f32
                    }
                    Score::Mate(mate) => {
                        self.eval_cp = None;
                        self.eval_mate = Some(mate);
                        if mate >= 0 { 1.0 } else { -1.0 }
                    }
                };
                if self.eval_history.len() >= 500 {
                    self.eval_history.remove(0);
                }
                self.eval_history.push(norm.clamp(-1.0, 1.0));
            }
        }
        let idx = info.multipv.saturating_sub(1) as usize;
        if idx >= MAX_MULTIPV_LINES {
            return;
        }
        if self.pv_lines.len() <= idx {
            self.pv_lines.resize_with(idx + 1, AnalysisInfo::default);
        }
        self.pv_lines[idx] = info;
    }

    pub fn clear_analysis(&mut self) {
        self.pv_lines.clear();
    }

    /// Formats a centipawn/mate evaluation for the eval bar badge.
    pub fn eval_label(&self) -> String {
        if let Some(mate) = self.eval_mate {
            return format!("#{mate}");
        }
        let cp = self.eval_cp.unwrap_or(0);
        format!("{:+.2}", f64::from(cp) / 100.0)
    }

    /// Returns White's vertical fill ratio in `[0.03, 0.97]` for the eval bar.
    pub fn white_bar_ratio(&self) -> f32 {
        if let Some(mate) = self.eval_mate {
            return if mate >= 0 { 0.97 } else { 0.03 };
        }
        let cp = f64::from(self.eval_cp.unwrap_or(0));
        let normalized = 0.5 + 0.5 * (cp / 600.0).tanh();
        (normalized as f32).clamp(0.03, 0.97)
    }
}

fn format_clock(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

/// Renders the live interactive `BoardView` inside the workbench dock pane.
pub fn render_live_board_pane(
    board_view: &Entity<BoardView>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .p(px(metrics.spacing.sm))
        .items_center()
        .justify_center()
        .child(board_view.clone())
}

/// Renders the vertical evaluation bar dock pane.
pub fn render_eval_bar(
    model: &BoardWorkspaceModel,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let ratio = model.white_bar_ratio();
    let white_color = Color::rgb(244, 247, 251);
    let black_color = Color::rgb(18, 23, 30);
    card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .items_center()
        .p(px(metrics.spacing.sm))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w(px(metrics.controls.button_height() * 0.72))
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border)
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(div().h(relative(1.0 - ratio)).w_full().bg_aero(black_color))
                .child(div().flex_1().w_full().bg_aero(white_color)),
        )
        .child(
            label(model.eval_label(), TextRole::Caption, scale, tokens.ink)
                .font_weight(FontWeight::SEMIBOLD),
        )
}

/// Renders the clocks dock pane for White and Black.
pub fn render_clocks_pane(
    model: &BoardWorkspaceModel,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let turn = model.current_position().turn();
    let clock_box = |name: String, ms: u64, active: bool| {
        let bg = if active {
            Color::rgb(18, 23, 30)
        } else {
            Color::rgb(47, 56, 69)
        };
        let fg = Color::rgb(244, 247, 251);
        gpui_ui::h_flex()
            .w_full()
            .justify_between()
            .px(px(metrics.spacing.md))
            .py(px(metrics.spacing.sm))
            .rounded(px(tokens.radii.sm))
            .bg_aero(bg)
            .border_aero(if active { tokens.accent } else { tokens.border })
            .child(label(name, TextRole::Caption, scale, fg).truncate())
            .child(
                div()
                    .font_mono()
                    .text_role(TextRole::Title, scale)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_aero(fg)
                    .child(format_clock(ms)),
            )
    };
    card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .child(section_title(t("Workbench.Clocks"), tokens, scale))
        .child(clock_box(
            t("Common.Black"),
            model.black_clock_ms,
            turn == chess_core::Color::Black,
        ))
        .child(clock_box(
            t("Common.White"),
            model.white_clock_ms,
            turn == chess_core::Color::White,
        ))
}

/// Renders the material balance summary pane.
pub fn render_material_pane(
    model: &BoardWorkspaceModel,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let pos = model.current_position();
    let white = ui::board::material_row_for(pos, MaterialDisplayMode::Diff, chess_core::Color::White);
    let black = ui::board::material_row_for(pos, MaterialDisplayMode::Diff, chess_core::Color::Black);
    let summary = match (white.and_then(|r| r.lead), black.and_then(|r| r.lead)) {
        (Some(w), _) => format!("+{w}"),
        (_, Some(b)) => format!("-{b}"),
        _ => "0".to_owned(),
    };
    card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .child(section_title(t("Workbench.MaterialBalance"), tokens, scale))
        .child(mono_row(
            tokens,
            metrics,
            t("Common.White"),
            summary,
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Workbench.Game"),
            pos.fullmoves().to_string(),
            scale,
        ))
}

/// Renders the live MultiPV analysis pane backed by `engine::AnalysisInfo`.
pub fn render_analysis_pane(
    model: &BoardWorkspaceModel,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let status_text = if model.engine_running {
        model.engine_name.clone().unwrap_or_else(|| t("Engines.Title"))
    } else {
        t("Workbench.EnginesIdle")
    };
    let status_color = if model.engine_running {
        tokens.success
    } else {
        tokens.ink_muted
    };
    let mut panel = card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .gap(px(metrics.spacing.sm))
                .child(section_title(t("Workbench.Analysis"), tokens, scale))
                .child(badge(status_text, status_color, tokens, metrics, scale)),
        );

    if model.pv_lines.is_empty() {
        panel = panel.child(muted(t("Board.Analysis.InactiveEngine"), tokens, scale));
    } else {
        for (idx, line) in model.pv_lines.iter().enumerate() {
            let score_str = line
                .score
                .map(Score::display)
                .unwrap_or_else(|| "0.00".to_owned());
            let pv_str = if line.pv.is_empty() {
                "—".to_owned()
            } else {
                line.pv
                    .iter()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let meta = format!("{} {}", line.depth, score_str);
            panel = panel.child(mono_row(
                tokens,
                metrics,
                format!("{}. {}", idx + 1, pv_str),
                meta,
                scale,
            ));
        }
    }
    panel
}

/// Renders the game notation / scoresheet & position info pane.
pub fn render_notation_pane(
    model: &BoardWorkspaceModel,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let mainline = model.tree.mainline();
    let active = model.current_node_id();
    let fen = model.current_fen();

    let mut panel = card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(t("Workbench.GameInfo"), tokens, scale))
        .child(mono_row(tokens, metrics, t("Board.EnterFen"), fen, scale));

    if mainline.len() <= 1 {
        panel = panel.child(muted(t("Calculation.Training.EmptyNotation"), tokens, scale));
    } else {
        let mut moves = gpui_ui::v_flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .gap(px(metrics.spacing.xxs))
            .overflow_hidden();

        let mut i = 1usize;
        while i < mainline.len() {
            let w_id = mainline[i];
            let w_node = model.tree.node(w_id);
            let move_num = (w_node.ply + 1) / 2;
            let b_san = mainline
                .get(i + 1)
                .map(|&b_id| model.tree.node(b_id).san.to_string())
                .unwrap_or_default();
            let is_active = w_id == active || mainline.get(i + 1) == Some(&active);
            let row_bg = if is_active {
                tokens.accent_soft
            } else {
                tokens.surface
            };
            let row_fg = if is_active {
                tokens.accent_ink
            } else {
                tokens.ink
            };
            moves = moves.child(
                gpui_ui::h_flex()
                    .w_full()
                    .gap(px(metrics.spacing.md))
                    .px(px(metrics.spacing.sm))
                    .py(px(metrics.spacing.xxs))
                    .rounded(px(tokens.radii.sm))
                    .bg_aero(row_bg)
                    .child(
                        label(format!("{move_num}."), TextRole::Compact, scale, tokens.ink_muted)
                            .flex_none(),
                    )
                    .child(
                        label(w_node.san.to_string(), TextRole::Body, scale, row_fg)
                            .flex_1()
                            .min_w_0()
                            .truncate(),
                    )
                    .child(
                        label(b_san, TextRole::Body, scale, row_fg)
                            .flex_1()
                            .min_w_0()
                            .truncate(),
                    ),
            );
            i += 2;
        }
        panel = panel.child(moves);
    }
    panel
}

/// Renders the Explain Moves / Coach dock pane.
pub fn render_explain_pane(
    model: &BoardWorkspaceModel,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let legal_count = model.current_position().legal_moves_len();
    card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(t("Workbench.ExplainMoves"), tokens, scale))
        .child(mono_row(
            tokens,
            metrics,
            t("Workbench.Game"),
            legal_count.to_string(),
            scale,
        ))
        .child(muted(t("ExplainMoves.Title"), tokens, scale))
}

/// Renders the evaluation curve chart dock pane using GPUI `canvas` + `PathBuilder`.
pub fn render_eval_chart_pane(
    model: &BoardWorkspaceModel,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let depth = model.pv_lines.first().map(|l| l.depth).unwrap_or(0);
    let history = model.eval_history.clone();
    let line_color = gpui::Hsla::from(gpui::rgba(tokens.accent.to_rgba_u32()));
    let fill_color = gpui::Hsla::from(gpui::rgba(Color::rgba(31, 127, 212, 0.22).to_rgba_u32()));
    let mid_color = gpui::Hsla::from(gpui::rgba(tokens.border.to_rgba_u32()));
    let chart_bg = tokens.surface_subtle;

    let chart = gpui::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let w = f32::from(bounds.size.width).max(1.0);
            let h = f32::from(bounds.size.height).max(1.0);
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            let mid_y = y0 + h * 0.5;

            // Zero evaluation centerline.
            let mut mid = gpui::PathBuilder::stroke(px(1.0));
            mid.move_to(gpui::point(px(x0), px(mid_y)));
            mid.line_to(gpui::point(px(x0 + w), px(mid_y)));
            if let Ok(path) = mid.build() {
                window.paint_path(path, mid_color);
            }

            if history.is_empty() {
                return;
            }
            let count = history.len();
            let point_for = |idx: usize, val: f32| {
                let x = if count == 1 {
                    x0 + w * 0.5
                } else {
                    x0 + (idx as f32 / (count - 1) as f32) * w
                };
                let y = mid_y - val.clamp(-1.0, 1.0) * (h * 0.44);
                gpui::point(px(x), px(y))
            };

            if count >= 2 {
                let mut area = gpui::PathBuilder::fill();
                area.move_to(gpui::point(px(x0), px(mid_y)));
                for (i, &v) in history.iter().enumerate() {
                    area.line_to(point_for(i, v));
                }
                area.line_to(gpui::point(px(x0 + w), px(mid_y)));
                area.close();
                if let Ok(path) = area.build() {
                    window.paint_path(path, fill_color);
                }

                let mut stroke = gpui::PathBuilder::stroke(px(2.0));
                for (i, &v) in history.iter().enumerate() {
                    let pt = point_for(i, v);
                    if i == 0 {
                        stroke.move_to(pt);
                    } else {
                        stroke.line_to(pt);
                    }
                }
                if let Ok(path) = stroke.build() {
                    window.paint_path(path, line_color);
                }
            }
        },
    )
    .size_full();

    card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .child(section_title(t("Workbench.EvaluationChart"), tokens, scale))
                .child(badge(model.eval_label(), tokens.accent, tokens, metrics, scale)),
        )
        .child(
            div()
                .flex_1()
                .min_h(px(metrics.controls.button_height() * 2.0))
                .w_full()
                .rounded(px(tokens.radii.sm))
                .border_aero(tokens.border)
                .bg_aero(chart_bg)
                .overflow_hidden()
                .child(chart),
        )
        .child(
            gpui_ui::h_flex()
                .w_full()
                .justify_between()
                .child(mono_row(tokens, metrics, t("DeepAnalysis.Depth"), depth.to_string(), scale))
                .child(mono_row(
                    tokens,
                    metrics,
                    t("Board.Analysis.Multipv"),
                    model.pv_lines.len().to_string(),
                    scale,
                )),
        )
}

/// Renders the position setup / inspector dock pane backed by `chess_core`.
pub fn render_position_setup_pane(
    model: &BoardWorkspaceModel,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let pos = model.current_position();
    let side_to_move = match pos.turn() {
        chess_core::Color::White => t("Common.White"),
        chess_core::Color::Black => t("Common.Black"),
    };
    card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(t("Workbench.PositionSetup"), tokens, scale))
        .child(mono_row(tokens, metrics, t("Board.EnterFen"), model.current_fen(), scale))
        .child(mono_row(
            tokens,
            metrics,
            t("Board.Variant"),
            format!("{:?}", pos.variant()),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Scoutfish.Rule.SideToMove"),
            side_to_move,
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Training.LegalMovesQuestion"),
            pos.legal_moves_len().to_string(),
            scale,
        ))
        .child(mono_row(
            tokens,
            metrics,
            t("Board.Analysis.Move"),
            format!("{} / {}", pos.halfmoves(), pos.fullmoves()),
            scale,
        ))
}
