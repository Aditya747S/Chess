//! CoachController actions, continuous overlay precedence and tactical watch
//! fallback from v0.3.3 `src/components/coach/CoachController.tsx`.

use chess_core::{Color, Role};

use crate::coach::{
    build_coach_hint, build_plans_overlay, build_spy_overlay, get_threatened_squares, role_name,
    CoachHintSource, CoachSettings, CoachWatchResult, CoachWatchSeverity, HintMode, HintReason,
    SpyMessage, ThreatStatus,
};
use crate::engines::{parse_position, rules_from_variant};
use crate::i18n::Message;
use crate::model::{BoardShape, EngineLine};
use crate::score::ScoreValue;

pub fn watch_alert_key(parent_fen: &str, san: &str, half_moves: u32) -> String {
    format!("{parent_fen}:{san}:{half_moves}")
}

impl CoachWatchResult {
    /// Render the watch alert with nested severity/suggestion translation,
    /// matching the v0.3.3 message `Blunder: Qe4?? loses 1.50 pawns. Better
    /// was Qd2.` (label from `Annotate.Blunder`/`Annotate.Mistake`/
    /// `Coach.Inaccuracy`).
    pub fn render_message(&self, translate: &dyn Fn(&Message) -> String) -> String {
        if !self.should_alert {
            return String::new();
        }
        let label_key = match self.severity {
            Some(CoachWatchSeverity::Blunder) => "Annotate.Blunder",
            Some(CoachWatchSeverity::Mistake) => "Annotate.Mistake",
            Some(CoachWatchSeverity::Inaccuracy) => "Coach.Inaccuracy",
            None => "Coach.Watch.Ok",
        };
        let label = Message::new(label_key).render(translate);
        let played = self
            .message
            .params
            .get("played")
            .cloned()
            .unwrap_or_default();
        let loss = self
            .message
            .params
            .get("loss")
            .cloned()
            .unwrap_or_else(|| format!("{:.2}", f64::from(self.cp_loss) / 100.0));
        let suggestion = match self.message.params.get("best") {
            Some(best) if best != &played => {
                let text = Message::new("Coach.Watch.BetterWas")
                    .param("best", best.clone())
                    .render(translate);
                format!(" {text}")
            }
            _ => String::new(),
        };
        Message::new("Coach.Watch.Message")
            .param("label", label)
            .param("played", played)
            .param("loss", loss)
            .param("suggestion", suggestion)
            .render(translate)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoachAction {
    Hint,
    Suggestion,
    Spy,
    Plans,
    Clear,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OverlayMessage {
    Hint(HintReason),
    Spy(SpyMessage),
    Plans(Message, Option<HintReason>),
    Opening(String),
}

impl OverlayMessage {
    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        match self {
            Self::Hint(reason) => reason.render(translate),
            Self::Spy(message) => message.render(translate),
            Self::Plans(message, hint) => {
                if message.key == "Coach.Plans.Heuristic" {
                    if let Some(hint) = hint {
                        return Message::new("Coach.Plans.Heuristic")
                            .param("reason", hint.reason.render(translate))
                            .render(translate);
                    }
                }
                message.render(translate)
            }
            Self::Opening(name) => name.clone(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoachOverlay {
    pub shapes: Vec<BoardShape>,
    pub message: Option<OverlayMessage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionMessage {
    Hint { reason: HintReason },
    Suggestion { reason: HintReason },
    Spy { message: SpyMessage },
    Plans {
        message: Message,
        hint: Option<HintReason>,
    },
}

impl ActionMessage {
    pub fn translation_key(&self) -> &'static str {
        match self {
            Self::Hint { .. } => "Coach.HintLastAction",
            Self::Suggestion { .. } => "Coach.SuggestionLastAction",
            Self::Spy { .. } => "Coach.SpyLastAction",
            Self::Plans { .. } => "Coach.Plans.Engine",
        }
    }

    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        match self {
            Self::Hint { reason } => Message::new("Coach.HintLastAction")
                .param("reason", reason.render(translate))
                .render(translate),
            Self::Suggestion { reason } => Message::new("Coach.SuggestionLastAction")
                .param("reason", reason.render(translate))
                .render(translate),
            Self::Spy { message } => Message::new("Coach.SpyLastAction")
                .param("message", message.render(translate))
                .render(translate),
            Self::Plans { message, hint } => {
                if message.key == "Coach.Plans.Heuristic" {
                    if let Some(hint) = hint {
                        return Message::new("Coach.Plans.Heuristic")
                            .param("reason", hint.reason.render(translate))
                            .render(translate);
                    }
                }
                message.render(translate)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoachActionOutcome {
    pub overlay: CoachOverlay,
    pub last_action: Option<ActionMessage>,
    pub no_kibitzer_notice: bool,
}

/// Continuous overlay precedence from `CoachController`: Spy, Plans, Dynamic
/// hints, Opening hints. Explain Moves open suppresses overlays.
pub fn sync_coach_overlay(
    settings: &CoachSettings,
    explain_open: bool,
    fen: &str,
    best_lines: Option<&[EngineLine]>,
    variant: Option<&str>,
    opening_name: Option<&str>,
) -> CoachOverlay {
    if explain_open {
        return CoachOverlay::default();
    }
    if settings.show_spy {
        if let Some(spy) = build_spy_overlay(fen, best_lines, variant) {
            return CoachOverlay {
                shapes: spy.shapes,
                message: Some(OverlayMessage::Spy(spy.message)),
            };
        }
    } else if settings.show_plans {
        let plans = build_plans_overlay(fen, best_lines, variant);
        return CoachOverlay {
            shapes: plans.shapes,
            message: Some(OverlayMessage::Plans(plans.message, plans.hint)),
        };
    } else if settings.dynamic_hints {
        if let Some(hint) = build_coach_hint(fen, best_lines, HintMode::Subtle, variant) {
            return CoachOverlay {
                shapes: hint.shapes,
                message: Some(OverlayMessage::Hint(hint.reason)),
            };
        }
    } else if settings.opening_hints {
        if let Some(name) = opening_name.filter(|name| !name.is_empty()) {
            return CoachOverlay {
                shapes: Vec::new(),
                message: Some(OverlayMessage::Opening(name.to_owned())),
            };
        }
    }
    CoachOverlay::default()
}

/// One-shot ribbon Coach action (Hint / Suggestion / Spy / Plans / Clear).
pub fn run_coach_action(
    action: CoachAction,
    fen: &str,
    best_lines: Option<&[EngineLine]>,
    variant: Option<&str>,
    has_kibitzer: bool,
) -> CoachActionOutcome {
    if action == CoachAction::Clear {
        return CoachActionOutcome {
            overlay: CoachOverlay::default(),
            last_action: None,
            no_kibitzer_notice: false,
        };
    }
    let no_kibitzer_notice = !has_kibitzer;
    match action {
        CoachAction::Hint => {
            if let Some(hint) = build_coach_hint(fen, best_lines, HintMode::Subtle, variant) {
                let last_action = Some(ActionMessage::Hint {
                    reason: hint.reason.clone(),
                });
                return CoachActionOutcome {
                    overlay: CoachOverlay {
                        shapes: hint.shapes,
                        message: Some(OverlayMessage::Hint(hint.reason)),
                    },
                    last_action,
                    no_kibitzer_notice,
                };
            }
        }
        CoachAction::Suggestion => {
            if let Some(hint) = build_coach_hint(fen, best_lines, HintMode::Broad, variant) {
                let last_action = Some(ActionMessage::Suggestion {
                    reason: hint.reason.clone(),
                });
                return CoachActionOutcome {
                    overlay: CoachOverlay {
                        shapes: hint.shapes,
                        message: Some(OverlayMessage::Hint(hint.reason)),
                    },
                    last_action,
                    no_kibitzer_notice,
                };
            }
        }
        CoachAction::Spy => {
            if let Some(spy) = build_spy_overlay(fen, best_lines, variant) {
                let last_action = Some(ActionMessage::Spy {
                    message: spy.message.clone(),
                });
                return CoachActionOutcome {
                    overlay: CoachOverlay {
                        shapes: spy.shapes,
                        message: Some(OverlayMessage::Spy(spy.message)),
                    },
                    last_action,
                    no_kibitzer_notice,
                };
            }
        }
        CoachAction::Plans => {
            let plans = build_plans_overlay(fen, best_lines, variant);
            let last_action = Some(ActionMessage::Plans {
                message: plans.message.clone(),
                hint: plans.hint.clone(),
            });
            return CoachActionOutcome {
                overlay: CoachOverlay {
                    shapes: plans.shapes,
                    message: Some(OverlayMessage::Plans(plans.message, plans.hint)),
                },
                last_action,
                no_kibitzer_notice,
            };
        }
        CoachAction::Clear => {}
    }
    CoachActionOutcome {
        overlay: CoachOverlay::default(),
        last_action: None,
        no_kibitzer_notice,
    }
}

pub fn no_kibitzer_notice_messages() -> (Message, Message) {
    (
        Message::new("Kibitzers.NoKibitzerAvailable"),
        Message::new("Coach.NoKibitzerMessage"),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoachAlertMessage {
    Watch(Message),
    AllowsMate { played: String, reply: String },
    LeavesPieceHanging {
        played: String,
        piece: Role,
        square: String,
    },
}

impl CoachAlertMessage {
    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        match self {
            Self::Watch(message) => {
                let label_key = message
                    .params
                    .get("severity")
                    .map(String::as_str)
                    .unwrap_or("Coach.Watch.Ok");
                let label = Message::new(label_key).render(translate);
                let played = message
                    .params
                    .get("played")
                    .cloned()
                    .unwrap_or_default();
                let loss = message
                    .params
                    .get("loss")
                    .cloned()
                    .unwrap_or_default();
                let suggestion = match message.params.get("best") {
                    Some(best) if best != &played => {
                        let text = Message::new("Coach.Watch.BetterWas")
                            .param("best", best.clone())
                            .render(translate);
                        format!(" {text}")
                    }
                    _ => String::new(),
                };
                Message::new("Coach.Watch.Message")
                    .param("label", label)
                    .param("played", played)
                    .param("loss", loss)
                    .param("suggestion", suggestion)
                    .render(translate)
            }
            Self::AllowsMate { played, reply } => Message::new("Coach.AllowsMate")
                .param("move", played.clone())
                .param("reply", reply.clone())
                .render(translate),
            Self::LeavesPieceHanging {
                played,
                piece,
                square,
            } => Message::new("Coach.LeavesPieceHanging")
                .param("move", played.clone())
                .param("piece", role_name(*piece))
                .param("square", square.clone())
                .render(translate),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoachAlert {
    pub severity: CoachWatchSeverity,
    pub played_san: String,
    pub best_san: Option<String>,
    pub cp_loss: i32,
    pub message: CoachAlertMessage,
}

impl CoachAlert {
    pub fn render_message(&self, translate: &dyn Fn(&Message) -> String) -> String {
        self.message.render(translate)
    }

    pub fn plays_blunder_sound(&self) -> bool {
        self.severity == CoachWatchSeverity::Blunder
    }
}

/// Tactical fallback of "Coach Is Watching" when no engine evaluation is
/// attached yet (standard/Chess960 rules only).
pub fn tactical_watch_alert(
    after_fen: &str,
    variant: Option<&str>,
    played_san: &str,
    best_san: Option<&str>,
    moved_color: Color,
) -> Option<CoachAlert> {
    if rules_from_variant(variant) != chess_core::Variant::Standard {
        return None;
    }
    let pos = parse_position(after_fen, variant).ok()?;
    if pos.is_game_over() {
        return None;
    }
    for mv in crate::coach::list_all_legal_moves(&pos, variant) {
        if matches!(mv, chess_core::Move::Put { .. }) {
            continue;
        }
        let mut test = pos.clone();
        let reply_san = test.san(mv);
        test.play_unchecked(mv);
        if test.is_checkmate() {
            return Some(CoachAlert {
                severity: CoachWatchSeverity::Blunder,
                played_san: played_san.to_owned(),
                best_san: best_san.map(str::to_owned),
                cp_loss: 999,
                message: CoachAlertMessage::AllowsMate {
                    played: played_san.to_owned(),
                    reply: reply_san,
                },
            });
        }
    }
    let mut hanging = get_threatened_squares(after_fen, variant);
    hanging.retain(|square| {
        square.color == moved_color && square.status == ThreatStatus::Hanging
    });
    hanging.sort_by_key(|square| -crate::coach::piece_value(square.role));
    if let Some(major) = hanging.iter().find(|square| square.role != Role::Pawn) {
        let (severity, cp_loss) = match major.role {
            Role::Queen => (CoachWatchSeverity::Blunder, 900),
            Role::Rook => (CoachWatchSeverity::Blunder, 500),
            _ => (CoachWatchSeverity::Mistake, 300),
        };
        return Some(CoachAlert {
            severity,
            played_san: played_san.to_owned(),
            best_san: best_san.map(str::to_owned),
            cp_loss,
            message: CoachAlertMessage::LeavesPieceHanging {
                played: played_san.to_owned(),
                piece: major.role,
                square: major.square.clone(),
            },
        });
    }
    None
}

/// Full "Coach Is Watching" decision: use real engine eval delta when both
/// scores exist; otherwise fall back to the standard-chess tactical check.
#[allow(clippy::too_many_arguments)]
pub fn watch_alert_or_tactical(
    prev_score: Option<ScoreValue>,
    next_score: Option<ScoreValue>,
    moved_color: Color,
    played_san: &str,
    best_san: Option<&str>,
    threshold_cp: i32,
    after_fen: &str,
    variant: Option<&str>,
) -> Option<CoachAlert> {
    if let (Some(prev_score), Some(next_score)) = (prev_score, next_score) {
        let result = crate::coach::evaluate_coach_watch(
            prev_score,
            next_score,
            moved_color,
            played_san,
            best_san,
            threshold_cp,
        );
        if !result.should_alert {
            return None;
        }
        return Some(CoachAlert {
            severity: result.severity?,
            played_san: played_san.to_owned(),
            best_san: best_san.map(str::to_owned),
            cp_loss: result.cp_loss,
            message: CoachAlertMessage::Watch(result.message),
        });
    }
    tactical_watch_alert(after_fen, variant, played_san, best_san, moved_color)
}

/// Null-move insertion is allowed only outside check (matching the tree store).
pub fn can_insert_null_move(fen: &str, variant: Option<&str>) -> bool {
    parse_position(fen, variant)
        .map(|pos| !pos.is_check())
        .unwrap_or(false)
}

/// Explicit unknown-engine fallback notice state used by hint/suggestion
/// actions when no kibitzer is available.
pub fn action_uses_heuristic_source(source: CoachHintSource) -> bool {
    source == CoachHintSource::Heuristic
}
