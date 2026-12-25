//! Training hub view backed by `trainer` crate capabilities (repertoire/FSRS,
//! puzzles, campaigns, STS, mate course, Path to 2000, daily test, vision,
//! resistance, game-derived, half-mate, GM, Elo play and tactical drills).

use gpui::Div;
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::FontScale;

use crate::tabs::TabType;

use super::{badge, card, mono_row, muted, row, section_title, t};

/// Renders the training suite overview for non-dock training/puzzle tabs.
pub fn render_training_hub(
    tab_name: &str,
    tab_kind: TabType,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let mut panel = card(tokens, metrics)
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(section_title(tab_name.to_owned(), tokens, scale))
        .child(badge(
            format!("{tab_kind:?}"),
            tokens.accent,
            tokens,
            metrics,
            scale,
        ));

    let modes: [(&str, &str); 10] = [
        ("Home.PuzzleTraining", "Home.Card.Puzzle.Desc"),
        ("Workbench.OpeningTraining", "Workbench.OpeningTraining"),
        ("PathTo2000.Title", "Training.Hub.PathDesc"),
        ("Workbench.CalculationTraining", "Workbench.CalculationTraining"),
        ("Workbench.AssistedCalculation", "Workbench.AssistedCalculation"),
        ("Gm.Title", "Gm.Title"),
        ("Workbench.PlayElo", "Workbench.PlayElo"),
        ("Home.Personal.Daily", "Home.Personal.Daily"),
        ("Training.BoardVision", "Training.BoardVision"),
        ("Resistance.Title", "Resistance.Title"),
    ];

    for (title_key, detail_key) in modes {
        panel = panel.child(row(
            tokens,
            metrics,
            t(title_key),
            t(detail_key),
            scale,
        ));
    }

    panel
        .child(mono_row(
            tokens,
            metrics,
            t("Workbench.TrainingHub"),
            t("Training.StsTraining"),
            scale,
        ))
        .child(muted(t("Workbench.TrainingHub"), tokens, scale))
}
