//! Categorized, interactive Training Hub view matching v0.3.3 ribbon training
//! modes and backed by the `trainer` crate.
//!
//! All strings come from verified keys in `native/crates/ui/locales/en-US.json`,
//! and all visual tokens/spacing/typography come from `ui`.

use std::rc::Rc;

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};
use ui::gpui_ui::{self, AeroStyleExt};
use ui::metrics::LayoutMetrics;
use ui::theme::ThemeTokens;
use ui::typography::{FontScale, TextRole};

use crate::gpui_app::screens::training_modes::TrainingModeAction;
use crate::tabs::TabType;

use super::{label, muted, rgba, t};

/// Every v0.3.3 ribbon and training-hub mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrainingModeId {
    Puzzles,
    OpeningTraining,
    EndgameTraining,
    EndgameLibrary,
    PlayLikeAGm,
    PathTo2000,
    Calculation,
    AssistedCalculation,
    Sts,
    Mate15,
    MateCourse,
    Tactical,
    ThemeBlitz,
    Campaign,
    DailyTest,
    Challenge101,
    StrengthTest,
    MiniatureOfTheDay,
    Vision,
    Resistance,
    PlayElo,
    RatedGame,
    TrainingLevels,
    RepertoirePractice,
    GameDerived,
    TestSuite,
}

impl TrainingModeId {
    pub const ALL: [Self; 26] = [
        Self::Puzzles,
        Self::OpeningTraining,
        Self::EndgameTraining,
        Self::EndgameLibrary,
        Self::PlayLikeAGm,
        Self::PathTo2000,
        Self::Calculation,
        Self::AssistedCalculation,
        Self::Sts,
        Self::Mate15,
        Self::MateCourse,
        Self::Tactical,
        Self::ThemeBlitz,
        Self::Campaign,
        Self::DailyTest,
        Self::Challenge101,
        Self::StrengthTest,
        Self::MiniatureOfTheDay,
        Self::Vision,
        Self::Resistance,
        Self::PlayElo,
        Self::RatedGame,
        Self::TrainingLevels,
        Self::RepertoirePractice,
        Self::GameDerived,
        Self::TestSuite,
    ];

    /// Stable sessionStorage token used in `training-tab-config:<tabId>`.
    pub const fn storage_key(self) -> &'static str {
        match self {
            Self::Puzzles => "puzzles",
            Self::OpeningTraining => "opening-training",
            Self::EndgameTraining => "endgame-training",
            Self::EndgameLibrary => "endgame-library",
            Self::PlayLikeAGm => "gm",
            Self::PathTo2000 => "path-to-2000",
            Self::Calculation => "calculation",
            Self::AssistedCalculation => "assisted-calculation",
            Self::Sts => "sts",
            Self::Mate15 => "mate15",
            Self::MateCourse => "mate-course",
            Self::Tactical => "tactical",
            Self::ThemeBlitz => "theme-blitz",
            Self::Campaign => "campaign",
            Self::DailyTest => "daily-test",
            Self::Challenge101 => "challenge-101",
            Self::StrengthTest => "strength-test",
            Self::MiniatureOfTheDay => "miniature",
            Self::Vision => "vision",
            Self::Resistance => "resistance",
            Self::PlayElo => "elo",
            Self::RatedGame => "rated",
            Self::TrainingLevels => "training-levels",
            Self::RepertoirePractice => "repertoire",
            Self::GameDerived => "game-derived",
            Self::TestSuite => "test-suite",
        }
    }

    pub fn from_storage_key(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.storage_key() == value.trim())
    }

    pub const fn meta(self) -> TrainingModeMeta {
        match self {
            Self::Puzzles => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Train,
                title_key: "Home.PuzzleTraining",
                desc_key: "Home.Card.Puzzle.Desc",
                group_key: "Training.Hub.GroupTrain",
            },
            Self::OpeningTraining => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Train,
                title_key: "Workbench.OpeningTraining",
                desc_key: "Training.Hub.OpeningsDesc",
                group_key: "Training.Hub.GroupTrain",
            },
            Self::EndgameTraining => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Train,
                title_key: "Training.EndgameTraining",
                desc_key: "Training.Hub.EndingsDesc",
                group_key: "Training.Hub.GroupTrain",
            },
            Self::EndgameLibrary => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Train,
                title_key: "Training.EndgameLibrary",
                desc_key: "Training.EndgameCatalog",
                group_key: "Training.Hub.GroupTrain",
            },
            Self::PlayLikeAGm => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Play,
                title_key: "Gm.Title",
                desc_key: "Training.Hub.GmDesc",
                group_key: "Training.Hub.GroupPlay",
            },
            Self::PathTo2000 => TrainingModeMeta {
                id: self,
                category: TrainingCategory::LongTerm,
                title_key: "PathTo2000.Title",
                desc_key: "Training.Hub.PathDesc",
                group_key: "Training.Hub.GroupLongTerm",
            },
            Self::Calculation => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Train,
                title_key: "Workbench.CalculationTraining",
                desc_key: "Training.Hub.CalculationDesc",
                group_key: "Training.Hub.GroupTrain",
            },
            Self::AssistedCalculation => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Train,
                title_key: "Workbench.AssistedCalculation",
                desc_key: "Calculation.Assisted.Title",
                group_key: "Training.Hub.GroupTrain",
            },
            Self::Sts => TrainingModeMeta {
                id: self,
                category: TrainingCategory::LongTerm,
                title_key: "Training.StsTraining",
                desc_key: "Training.StsIntro",
                group_key: "Training.Hub.GroupLongTerm",
            },
            Self::Mate15 => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Train,
                title_key: "Training.Mate15Title",
                desc_key: "Training.MateIn1HalfHint",
                group_key: "Training.Hub.GroupTrain",
            },
            Self::MateCourse => TrainingModeMeta {
                id: self,
                category: TrainingCategory::LongTerm,
                title_key: "Training.MateCourse",
                desc_key: "Training.MateCourseHint",
                group_key: "Training.Hub.GroupLongTerm",
            },
            Self::Tactical => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Train,
                title_key: "Training.TacticalTraining",
                desc_key: "Training.Hub.TacticsDesc",
                group_key: "Training.Hub.GroupTrain",
            },
            Self::ThemeBlitz => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Play,
                title_key: "Training.ThemeBlitz",
                desc_key: "Training.ThemeBlitzDesc",
                group_key: "Training.Hub.GroupPlay",
            },
            Self::Campaign => TrainingModeMeta {
                id: self,
                category: TrainingCategory::LongTerm,
                title_key: "Campaign.WindowTitle",
                desc_key: "Training.Hub.CampaignsDesc",
                group_key: "Training.Hub.GroupLongTerm",
            },
            Self::DailyTest => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Daily,
                title_key: "Puzzle.Daily.Title",
                desc_key: "Puzzle.Daily.Desc",
                group_key: "Home.Personal.Daily",
            },
            Self::Challenge101 => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Daily,
                title_key: "Puzzle.Challenge.Title",
                desc_key: "Puzzle.Challenge.Desc",
                group_key: "Home.Personal.Daily",
            },
            Self::StrengthTest => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Daily,
                title_key: "Puzzle.Strength.Title",
                desc_key: "Puzzle.Strength.Desc",
                group_key: "Home.Personal.Daily",
            },
            Self::MiniatureOfTheDay => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Daily,
                title_key: "Puzzle.Miniature.Title",
                desc_key: "Puzzle.Miniature.Desc",
                group_key: "Home.Personal.Daily",
            },
            Self::Vision => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Train,
                title_key: "Training.BoardVision",
                desc_key: "Training.Hub.VisionDesc",
                group_key: "Training.Hub.GroupTrain",
            },
            Self::Resistance => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Play,
                title_key: "Resistance.Title",
                desc_key: "Resistance.Mode",
                group_key: "Training.Hub.GroupPlay",
            },
            Self::PlayElo => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Play,
                title_key: "Workbench.PlayElo",
                desc_key: "Training.FriendModeDesc",
                group_key: "Training.Hub.GroupPlay",
            },
            Self::RatedGame => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Play,
                title_key: "Workbench.RatedGame",
                desc_key: "Training.Hub.RatedDesc",
                group_key: "Training.Hub.GroupPlay",
            },
            Self::TrainingLevels => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Play,
                title_key: "Workbench.TrainingLevels",
                desc_key: "Training.HandicapFunDesc",
                group_key: "Training.Hub.GroupPlay",
            },
            Self::RepertoirePractice => TrainingModeMeta {
                id: self,
                category: TrainingCategory::LongTerm,
                title_key: "Workbench.Repertoire",
                desc_key: "Workbench.OpenRepertoireFirst.Desc",
                group_key: "Training.Hub.GroupLongTerm",
            },
            Self::GameDerived => TrainingModeMeta {
                id: self,
                category: TrainingCategory::Train,
                title_key: "Training.GameDerivedTraining",
                desc_key: "Training.Hub.Intro",
                group_key: "Training.Hub.GroupTrain",
            },
            Self::TestSuite => TrainingModeMeta {
                id: self,
                category: TrainingCategory::LongTerm,
                title_key: "Workbench.EPDTestSuite",
                desc_key: "Training.Hub.TestSuiteDesc",
                group_key: "Training.Hub.GroupLongTerm",
            },
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Puzzles => "puzzles",
            Self::OpeningTraining => "opening-training",
            Self::EndgameTraining => "endgame-training",
            Self::EndgameLibrary => "endgame-library",
            Self::PlayLikeAGm => "play-like-a-gm",
            Self::PathTo2000 => "path-to-2000",
            Self::Calculation => "calculation",
            Self::AssistedCalculation => "assisted-calculation",
            Self::Sts => "sts",
            Self::Mate15 => "mate-15",
            Self::MateCourse => "mate-course",
            Self::Tactical => "tactical",
            Self::ThemeBlitz => "theme-blitz",
            Self::Campaign => "campaign",
            Self::DailyTest => "daily-test",
            Self::Challenge101 => "challenge-101",
            Self::StrengthTest => "strength-test",
            Self::MiniatureOfTheDay => "miniature",
            Self::Vision => "vision",
            Self::Resistance => "resistance",
            Self::PlayElo => "play-elo",
            Self::RatedGame => "rated",
            Self::TrainingLevels => "training-levels",
            Self::RepertoirePractice => "repertoire-practice",
            Self::GameDerived => "game-derived",
            Self::TestSuite => "test-suite",
        }
    }

    /// Maps route/tab ids (including v0.3.3 aliases) to a training mode.
    pub fn from_route_id(id: &str) -> Option<Self> {
        match id {
            "puzzles" | "tactics" => Some(Self::Puzzles),
            "opening-training" => Some(Self::OpeningTraining),
            "endgame-training" => Some(Self::EndgameTraining),
            "endgame-library" => Some(Self::EndgameLibrary),
            "play-like-a-gm" | "play-like-gm" => Some(Self::PlayLikeAGm),
            "path-to-2000" | "path-2000" => Some(Self::PathTo2000),
            "calculation" => Some(Self::Calculation),
            "assisted-calculation" => Some(Self::AssistedCalculation),
            "sts" | "strategic-test" => Some(Self::Sts),
            "mate-15" | "mate15" => Some(Self::Mate15),
            "mate-course" | "mateCourse" => Some(Self::MateCourse),
            "tactical" | "tactical-training" => Some(Self::Tactical),
            "theme-blitz" => Some(Self::ThemeBlitz),
            "campaign" => Some(Self::Campaign),
            "daily-test" => Some(Self::DailyTest),
            "challenge-101" => Some(Self::Challenge101),
            "strength-test" => Some(Self::StrengthTest),
            "miniature" | "miniature-of-the-day" => Some(Self::MiniatureOfTheDay),
            "vision" | "board-vision" => Some(Self::Vision),
            "resistance" => Some(Self::Resistance),
            "play-elo" => Some(Self::PlayElo),
            "rated" | "rated-game" => Some(Self::RatedGame),
            "training-levels" => Some(Self::TrainingLevels),
            "repertoire-practice" => Some(Self::RepertoirePractice),
            "game-derived" => Some(Self::GameDerived),
            "test-suite" | "epd-suite" => Some(Self::TestSuite),
            _ => None,
        }
    }
}

/// Filter categories shown as chips at the top of the Training Hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum TrainingCategory {
    #[default]
    All,
    Train,
    Play,
    LongTerm,
    Daily,
}

impl TrainingCategory {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Train,
        Self::Play,
        Self::LongTerm,
        Self::Daily,
    ];

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::All => "Common.All",
            Self::Train => "Training.Hub.GroupTrain",
            Self::Play => "Training.Hub.GroupPlay",
            Self::LongTerm => "Training.Hub.GroupLongTerm",
            Self::Daily => "Home.Personal.Daily",
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Train => "train",
            Self::Play => "play",
            Self::LongTerm => "long-term",
            Self::Daily => "daily",
        }
    }

    pub fn matches(self, mode_category: TrainingCategory) -> bool {
        self == Self::All || self == mode_category
    }
}

/// Static metadata describing a training mode card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrainingModeMeta {
    pub id: TrainingModeId,
    pub category: TrainingCategory,
    pub title_key: &'static str,
    pub desc_key: &'static str,
    pub group_key: &'static str,
}

/// Compact per-mode progress summary displayed on hub cards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrainingModeProgress {
    pub streak_days: u32,
    pub completed: u32,
    pub total: u32,
    pub due_count: u32,
    pub best_score: Option<u32>,
}

/// Interactive state for the categorized Training Hub screen.
#[derive(Clone, Debug, Default)]
pub struct TrainingHubState {
    pub selected_category: TrainingCategory,
    pub daily_streak: u32,
    pub active_mode: Option<TrainingModeId>,
    pub progress: Vec<(TrainingModeId, TrainingModeProgress)>,
}

impl TrainingHubState {
    pub fn progress_for(&self, id: TrainingModeId) -> TrainingModeProgress {
        self.progress
            .iter()
            .find(|(mode, _)| *mode == id)
            .map(|(_, progress)| *progress)
            .unwrap_or_default()
    }
}

/// Actions emitted by interactive controls in the Training Hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainingHubAction {
    OpenMode(TrainingModeId),
    SelectCategory(TrainingCategory),
    StartQuickDrill(TrainingModeId),
    ResetProgress(TrainingModeId),
}

fn soft_badge(
    text: impl Into<SharedString>,
    color: ui::theme::Color,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    div()
        .px(px(metrics.spacing.sm))
        .py(px(metrics.spacing.xxs))
        .rounded(px(tokens.radii.lg))
        .border_aero(color.with_alpha(0.26))
        .bg_aero(color.with_alpha(0.10))
        .text_role(TextRole::Caption, scale)
        .text_aero(color)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(text.into())
}

fn hub_progress_bar(
    done: u32,
    total: u32,
    color: ui::theme::Color,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
) -> Div {
    let ratio = if total == 0 {
        0.0
    } else {
        (done as f32 / total as f32).clamp(0.0, 1.0)
    };
    let bar_h = metrics.spacing.sm.max(5.0);
    div()
        .w_full()
        .h(px(bar_h))
        .rounded(px(tokens.radii.lg))
        .border_aero(tokens.border_subtle)
        .bg_aero(tokens.surface_subtle)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .rounded(px(tokens.radii.lg))
                .w(gpui::relative(ratio))
                .bg_aero(color),
        )
}

fn chip_button(
    id: SharedString,
    text: String,
    active: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    let border = if active {
        tokens.accent_border
    } else {
        tokens.border_subtle
    };
    let bg = if active {
        tokens.accent_soft
    } else {
        tokens.surface
    };
    let ink = if active {
        tokens.accent_ink
    } else {
        tokens.ink_muted
    };
    let hover_bg = if active {
        rgba(tokens.accent_soft)
    } else {
        rgba(tokens.hover)
    };
    let hover_border = rgba(if active {
        tokens.accent_border
    } else {
        tokens.border
    });

    div()
        .id(id)
        .cursor_pointer()
        .px(px(metrics.spacing.lg))
        .py(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.lg))
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Compact, scale)
        .text_aero(ink)
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .on_click(move |_, _, _| on_click())
        .child(text)
}

fn action_button(
    id: SharedString,
    text: String,
    primary: bool,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    let bg = if primary {
        tokens.accent
    } else {
        tokens.surface_subtle
    };
    let ink = if primary {
        tokens.on_accent
    } else {
        tokens.ink
    };
    let border = if primary {
        tokens.accent
    } else {
        tokens.border_subtle
    };
    let hover_bg = rgba(if primary {
        tokens.accent_hover
    } else {
        tokens.hover
    });
    let hover_border = rgba(if primary {
        tokens.accent_hover
    } else {
        tokens.border
    });

    div()
        .id(id)
        .cursor_pointer()
        .px(px(metrics.spacing.lg))
        .py(px(metrics.spacing.xs))
        .rounded(px(tokens.radii.md))
        .border_aero(border)
        .bg_aero(bg)
        .text_role(TextRole::Compact, scale)
        .text_aero(ink)
        .font_weight(if primary {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .on_click(move |_, _, _| on_click())
        .child(text)
}

fn render_mode_card(
    meta: TrainingModeMeta,
    progress: TrainingModeProgress,
    is_active: bool,
    on_action: Rc<dyn Fn(TrainingHubAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> impl IntoElement {
    let hover_bg = rgba(if is_active {
        tokens.accent_soft
    } else {
        tokens.surface.mix(tokens.surface_subtle, 0.7)
    });
    let hover_border = rgba(if is_active {
        tokens.accent
    } else {
        tokens.accent_border.with_alpha(0.75)
    });
    let border = if is_active {
        tokens.accent_border
    } else {
        tokens.border_subtle
    };
    let bg = if is_active {
        tokens.accent_soft
    } else {
        tokens.surface
    };

    let mut badges = gpui_ui::h_flex()
        .gap(px(metrics.spacing.xs))
        .items_center()
        .flex_none();

    if progress.due_count > 0 {
        badges = badges.child(soft_badge(
            format!("{}", progress.due_count),
            tokens.warning,
            tokens,
            metrics,
            scale,
        ));
    }
    if progress.total > 0 {
        let ratio_color = if progress.completed >= progress.total {
            tokens.success
        } else {
            tokens.accent
        };
        badges = badges.child(soft_badge(
            format!("{}/{}", progress.completed, progress.total),
            ratio_color,
            tokens,
            metrics,
            scale,
        ));
    }
    if progress.streak_days > 0 {
        badges = badges.child(soft_badge(
            format!("{}d", progress.streak_days),
            tokens.success,
            tokens,
            metrics,
            scale,
        ));
    }
    if let Some(best) = progress.best_score {
        badges = badges.child(soft_badge(
            format!("{best}"),
            tokens.ink_muted,
            tokens,
            metrics,
            scale,
        ));
    }

    let open_cb = on_action.clone();
    let launch_cb = on_action.clone();
    let quick_cb = on_action.clone();
    let reset_cb = on_action;
    let mode_id = meta.id;
    let slug = meta.id.slug();

    let mut info_col = gpui_ui::v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(metrics.spacing.xs))
        .child(
            gpui_ui::h_flex()
                .gap(px(metrics.spacing.sm))
                .items_center()
                .min_w_0()
                .child(
                    label(t(meta.title_key), TextRole::Subhead, scale, tokens.ink)
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate(),
                )
                .child(soft_badge(
                    t(meta.group_key),
                    tokens.ink_subtle,
                    tokens,
                    metrics,
                    scale,
                )),
        )
        .child(muted(t(meta.desc_key), tokens, scale));

    if progress.total > 0 {
        let bar_color = if progress.completed >= progress.total {
            tokens.success
        } else {
            tokens.accent
        };
        info_col = info_col.child(
            div()
                .pt(px(metrics.spacing.xxs))
                .child(hub_progress_bar(
                    progress.completed,
                    progress.total,
                    bar_color,
                    tokens,
                    metrics,
                )),
        );
    }

    let mut row_el = div()
        .id(SharedString::from(format!("training-mode-{slug}")))
        .w_full()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(metrics.spacing.lg))
        .px(px(metrics.spacing.lg))
        .py(px(metrics.spacing.md))
        .rounded(px(tokens.radii.lg))
        .border_aero(border)
        .bg_aero(bg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .on_click(move |_, _, _| open_cb(TrainingHubAction::OpenMode(mode_id)))
        .child(info_col)
        .child(badges);

    let mut controls = gpui_ui::h_flex()
        .flex_none()
        .items_center()
        .gap(px(metrics.spacing.xs))
        .child(action_button(
            SharedString::from(format!("training-launch-{slug}")),
            t("Training.StartTraining"),
            true,
            tokens,
            metrics,
            scale,
            move || launch_cb(TrainingHubAction::OpenMode(mode_id)),
        ))
        .child(action_button(
            SharedString::from(format!("training-quick-{slug}")),
            t("Training.StartDrill"),
            false,
            tokens,
            metrics,
            scale,
            move || quick_cb(TrainingHubAction::StartQuickDrill(mode_id)),
        ));

    if progress.completed > 0 || progress.streak_days > 0 || progress.best_score.is_some() {
        controls = controls.child(action_button(
            SharedString::from(format!("training-reset-{slug}")),
            t("Training.ResetProgress"),
            false,
            tokens,
            metrics,
            scale,
            move || reset_cb(TrainingHubAction::ResetProgress(mode_id)),
        ));
    }

    row_el = row_el.child(controls);
    row_el
}

/// Interactive categorized Training Hub with category filter chips, daily
/// streak / progress badges, clickable mode cards and Launch / Quick Drill /
/// Reset controls.
pub fn render_training_hub_interactive(
    tab_name: &str,
    _tab_kind: TabType,
    state: &TrainingHubState,
    on_action: Rc<dyn Fn(TrainingHubAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let header = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .justify_between()
        .gap(px(metrics.spacing.lg))
        .child(
            gpui_ui::v_flex()
                .min_w_0()
                .gap(px(metrics.spacing.xxs))
                .child(
                    label(tab_name.to_owned(), TextRole::Title, scale, tokens.ink)
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate(),
                )
                .child(muted(t("Training.Hub.Intro"), tokens, scale)),
        )
        .child(
            gpui_ui::h_flex()
                .flex_none()
                .items_center()
                .gap(px(metrics.spacing.sm))
                .child(soft_badge(
                    format!("{}: {}", t("Puzzle.Streak"), state.daily_streak),
                    tokens.success,
                    tokens,
                    metrics,
                    scale,
                ))
                .child(soft_badge(
                    format!("{}: {}", t("Training.Hub.Back"), TrainingModeId::ALL.len()),
                    tokens.accent,
                    tokens,
                    metrics,
                    scale,
                )),
        );

    let visible: Vec<TrainingModeMeta> = TrainingModeId::ALL
        .into_iter()
        .map(TrainingModeId::meta)
        .filter(|meta| state.selected_category.matches(meta.category))
        .collect();

    let mut category_chips = gpui_ui::h_flex()
        .flex_1()
        .min_w_0()
        .flex_wrap()
        .gap(px(metrics.spacing.sm))
        .items_center();

    for category in TrainingCategory::ALL {
        let cb = on_action.clone();
        category_chips = category_chips.child(chip_button(
            SharedString::from(format!("training-cat-{}", category.slug())),
            t(category.label_key()),
            state.selected_category == category,
            tokens,
            metrics,
            scale,
            move || cb(TrainingHubAction::SelectCategory(category)),
        ));
    }

    let filter_bar = gpui_ui::h_flex()
        .w_full()
        .min_w_0()
        .justify_between()
        .items_center()
        .gap(px(metrics.spacing.md))
        .pb(px(metrics.spacing.md))
        .border_b_1()
        .border_color(rgba(tokens.border_subtle))
        .child(category_chips)
        .child(soft_badge(
            format!("{}/{}", visible.len(), TrainingModeId::ALL.len()),
            tokens.ink_muted,
            tokens,
            metrics,
            scale,
        ));

    let mut cards = gpui_ui::v_flex()
        .w_full()
        .gap(px(metrics.spacing.sm));

    for meta in &visible {
        let progress = state.progress_for(meta.id);
        let is_active = state.active_mode == Some(meta.id);
        cards = cards.child(render_mode_card(
            *meta,
            progress,
            is_active,
            on_action.clone(),
            tokens,
            metrics,
            scale,
        ));
    }

    let list = div()
        .id("training-hub-list")
        .w_full()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .pt(px(metrics.spacing.xs))
        .child(cards);

    div()
        .w_full()
        .h_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(px(metrics.spacing.md))
        .p(px(metrics.spacing.xl))
        .rounded(px(tokens.radii.lg))
        .bg_aero(tokens.surface)
        .border_aero(tokens.border_subtle)
        .child(header)
        .child(filter_bar)
        .child(list)
}

/// Full training workspace state owned by the view: hub + active mode screen.
#[derive(Clone, Debug)]
pub struct TrainingWorkspaceState {
    pub hub: TrainingHubState,
    pub active_mode: Option<TrainingModeId>,
    pub mode_state: Option<super::training_modes::TrainingModeState>,
    /// Persisted tutor/graded progression (native tutorProgress equivalent).
    pub tutor_progress: trainer::progress::TutorProgress,
    /// Path to 2000 task progress map.
    pub path_progress: trainer::progress::TaskProgressMap,
    /// Daily/challenge history persistence payload.
    pub daily_history: trainer::progress::HistoryMap,
    pub strength_attempts: Vec<trainer::progress::StrengthAttempt>,
    /// STS best scores.
    pub sts_best: trainer::sts::StsBestScores,
    /// Vision best scores.
    pub vision_best: trainer::vision::VisionBestScores,
}

impl Default for TrainingWorkspaceState {
    fn default() -> Self {
        Self {
            hub: TrainingHubState::default(),
            active_mode: None,
            mode_state: None,
            tutor_progress: trainer::progress::TutorProgress::default(),
            path_progress: trainer::progress::TaskProgressMap::default(),
            daily_history: trainer::progress::HistoryMap::default(),
            strength_attempts: Vec::new(),
            sts_best: trainer::sts::StsBestScores::default(),
            vision_best: trainer::vision::VisionBestScores::default(),
        }
    }
}

impl TrainingWorkspaceState {
    pub fn open_mode(&mut self, mode: TrainingModeId) {
        self.active_mode = Some(mode);
        self.hub.active_mode = Some(mode);
        self.mode_state = Some(super::training_modes::TrainingModeState::default_for(mode));
        // hydrate mode-specific persisted state
        super::training_modes::hydrate_mode_state(self);
    }

    pub fn back_to_hub(&mut self) {
        self.active_mode = None;
        self.hub.active_mode = None;
        self.mode_state = None;
    }

    /// Apply a hub action. Returns true if state changed.
    pub fn apply_hub_action(&mut self, action: TrainingHubAction) -> bool {
        match action {
            TrainingHubAction::OpenMode(mode) => {
                self.open_mode(mode);
                true
            }
            TrainingHubAction::SelectCategory(category) => {
                self.hub.selected_category = category;
                true
            }
            TrainingHubAction::StartQuickDrill(mode) => {
                self.open_mode(mode);
                if let Some(mut state) = self.mode_state.take() {
                    super::training_modes::apply_training_mode_action(&mut state, self, TrainingModeAction::Start);
                    self.mode_state = Some(state);
                }
                true
            }
            TrainingHubAction::ResetProgress(mode) => {
                self.hub.progress.retain(|(id, _)| *id != mode);
                if self.active_mode == Some(mode) {
                    self.mode_state = Some(super::training_modes::TrainingModeState::default_for(mode));
                    super::training_modes::hydrate_mode_state(self);
                }
                true
            }
        }
    }

    /// Apply a mode action. Returns true if state changed.
    pub fn apply_mode_action(&mut self, action: TrainingModeAction) -> bool {
        if matches!(action, TrainingModeAction::BackToHub) {
            self.back_to_hub();
            return true;
        }
        let Some(mut state) = self.mode_state.take() else {
            return false;
        };
        let changed = super::training_modes::apply_training_mode_action(&mut state, self, action);
        self.mode_state = Some(state);
        changed
    }

    /// Persisted snapshot for saving (JSON-serializable).
    pub fn persistence_snapshot(&self) -> TrainingPersistenceSnapshot {
        TrainingPersistenceSnapshot {
            tutor_progress: self.tutor_progress.clone(),
            path_progress: self.path_progress.clone(),
            daily_history: self.daily_history.clone(),
            strength_attempts: self.strength_attempts.clone(),
            sts_best: self.sts_best.clone(),
            vision_best: self.vision_best.clone(),
            daily_streak: self.hub.daily_streak,
        }
    }

    pub fn load_persistence_snapshot(&mut self, snap: TrainingPersistenceSnapshot) {
        self.tutor_progress = snap.tutor_progress;
        self.path_progress = snap.path_progress;
        self.daily_history = snap.daily_history;
        self.strength_attempts = snap.strength_attempts;
        self.sts_best = snap.sts_best;
        self.vision_best = snap.vision_best;
        self.hub.daily_streak = snap.daily_streak;
    }
}

/// Serializable persistence payload for training histories/progress.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainingPersistenceSnapshot {
    #[serde(default)]
    pub tutor_progress: trainer::progress::TutorProgress,
    #[serde(default)]
    pub path_progress: trainer::progress::TaskProgressMap,
    #[serde(default)]
    pub daily_history: trainer::progress::HistoryMap,
    #[serde(default)]
    pub strength_attempts: Vec<trainer::progress::StrengthAttempt>,
    #[serde(default)]
    pub sts_best: trainer::sts::StsBestScores,
    #[serde(default)]
    pub vision_best: trainer::vision::VisionBestScores,
    #[serde(default)]
    pub daily_streak: u32,
}

/// Renders the training suite overview for non-dock training/puzzle tabs.
/// Preserves the legacy signature while delegating to the categorized v0.3.3 hub.
/// Prefer `render_training_workspace` for fully wired interactive state.
pub fn render_training_hub(
    tab_name: &str,
    tab_kind: TabType,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    let workspace = std::cell::RefCell::new(TrainingWorkspaceState::default());
    let ws1 = std::rc::Rc::new(workspace);
    let ws2 = ws1.clone();
    let on_hub: Rc<dyn Fn(TrainingHubAction) + 'static> = Rc::new(move |action| {
        ws1.borrow_mut().apply_hub_action(action);
    });
    let _on_mode: Rc<dyn Fn(super::training_modes::TrainingModeAction) + 'static> = Rc::new(move |action| {
        ws2.borrow_mut().apply_mode_action(action);
    });
    let state = TrainingHubState::default();
    render_training_hub_interactive(tab_name, tab_kind, &state, on_hub, tokens, metrics, scale)
}

/// Render hub backed by workspace state. Callbacks dispatch into the provided
/// closure (view wires this to `workspace.apply_hub_action`).
pub fn render_training_hub_stateful(
    tab_name: &str,
    tab_kind: TabType,
    workspace: &TrainingWorkspaceState,
    on_action: Rc<dyn Fn(TrainingHubAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    render_training_hub_interactive(tab_name, tab_kind, &workspace.hub, on_action, tokens, metrics, scale)
}

/// Render active training mode backed by workspace state. Falls back to hub.
pub fn render_training_workspace(
    tab_name: &str,
    tab_kind: TabType,
    workspace: &TrainingWorkspaceState,
    on_hub_action: Rc<dyn Fn(TrainingHubAction) + 'static>,
    on_mode_action: Rc<dyn Fn(TrainingModeAction) + 'static>,
    tokens: &ThemeTokens,
    metrics: &LayoutMetrics,
    scale: FontScale,
) -> Div {
    match (&workspace.active_mode, &workspace.mode_state) {
        (Some(_), Some(mode_state)) => {
            super::training_modes::render_training_mode(mode_state, on_mode_action, tokens, metrics, scale)
        }
        _ => render_training_hub_stateful(tab_name, tab_kind, workspace, on_hub_action, tokens, metrics, scale),
    }
}
