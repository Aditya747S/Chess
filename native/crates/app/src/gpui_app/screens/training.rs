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
        ("Home.PuzzleTraining", "trainer::puzzle + db::puzzle_db"),
        ("Workbench.OpeningTraining", "trainer::opening_training + FSRS"),
        ("PathTo2000.Title", "trainer::path_to_2000"),
        ("Workbench.CalculationTraining", "coach::calculation"),
        ("Workbench.AssistedCalculation", "coach::calculation"),
        ("Gm.Title", "trainer::gm"),
        ("Workbench.PlayElo", "trainer::elo"),
        ("Home.Personal.Daily", "trainer::daily"),
        ("Training.BoardVision", "trainer::vision"),
        ("Resistance.Title", "trainer::resistance"),
    ];

    for (title_key, module_hint) in modes {
        panel = panel.child(row(tokens, metrics, t(title_key), module_hint, scale));
    }

    panel
        .child(mono_row(
            tokens,
            metrics,
            "STS / Mate / Game-Derived",
            "trainer::{sts, mate_course, game_derived}",
            scale,
        ))
        .child(muted(t("Workbench.TrainingHub"), tokens, scale))
}
