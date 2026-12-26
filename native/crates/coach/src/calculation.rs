//! Pure assisted-calculation and calculation-training state machines ported
//! from v0.3.3 `AssistedCalculationWindow.tsx` and
//! `CalculationTrainingWindow.tsx`.

use std::collections::{BTreeMap, BTreeSet};

use chess_core::{Color, GamePosition, Move, Role, Square};
use chess_core::shakmaty::File;
use serde::{Deserialize, Serialize};

use crate::coach::{role_name, MoveRating};
use crate::engines::parse_position;
use crate::explain::ExplainSearchPlan;
use crate::i18n::Message;
use crate::model::{BoardShape, EngineLine, EngineOption, GoMode, ShapePiece};

pub const ASSISTED_GO_MODE: GoMode = GoMode::Time(1200);
pub const ASSISTED_HANDOFF_GO_MODE: GoMode = GoMode::Time(800);
pub const ASSISTED_MULTIPV: u16 = 3;

fn prefix4(text: &str) -> &str {
    text.get(..4).unwrap_or(text)
}

fn role_from_uci_char(ch: char) -> Option<Role> {
    Role::from_char(ch)
}

fn role_upper_char(role: Role) -> char {
    role.upper_char()
}

fn role_lower_char(role: Role) -> char {
    role.char()
}

fn parse_square(text: &str) -> Option<Square> {
    if text.len() != 2 {
        return None;
    }
    text.parse::<Square>().ok()
}

fn square_name(square: Square) -> String {
    square.to_string()
}

/// Finds the legal move matching the UI's from/to/promotion intent, including
/// standard/Chess960 castling and en passant (the game layer is authoritative
/// rather than constructing a shakmaty `Move` by hand).
fn resolve_legal_move(
    pos: &GamePosition,
    from: Square,
    to: Square,
    promotion: Option<Role>,
) -> Option<Move> {
    let piece_role = pos.role_at(from)?;
    let promotes = piece_role == Role::Pawn
        && matches!(to.rank(), chess_core::shakmaty::Rank::First | chess_core::shakmaty::Rank::Eighth);
    let desired_promotion = promotes.then(|| promotion.unwrap_or(Role::Queen));
    for mv in pos.legal_moves() {
        match mv {
            Move::Normal {
                from: mv_from,
                to: mv_to,
                promotion: mv_promotion,
                ..
            } if mv_from == from && mv_to == to => {
                if let Some(desired) = desired_promotion {
                    if mv_promotion == Some(desired) {
                        return Some(mv);
                    }
                } else if mv_promotion.is_none() {
                    return Some(mv);
                }
            }
            Move::EnPassant {
                from: mv_from,
                to: mv_to,
            } if mv_from == from && mv_to == to => return Some(mv),
            Move::Castle { king, rook } if king == from => {
                if rook == to {
                    return Some(mv);
                }
                let target_file = if rook.file().to_usize() > king.file().to_usize() {
                    File::G
                } else {
                    File::C
                };
                if to == Square::from_coords(target_file, king.rank()) {
                    return Some(mv);
                }
            }
            _ => {}
        }
    }
    None
}

fn normal_uci(orig: &str, dest: &str, promotion: Option<Role>) -> String {
    match promotion {
        Some(role) => format!("{orig}{dest}{}", role_lower_char(role)),
        None => format!("{orig}{dest}"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HintLevel {
    None,
    Square,
    Move,
}

impl HintLevel {
    pub fn next(self) -> Self {
        match self {
            Self::None => Self::Square,
            Self::Square => Self::Move,
            Self::Move => Self::None,
        }
    }

    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::None => "Calculation.Hint",
            Self::Square => "Calculation.Hint.Piece",
            Self::Move => "Calculation.Hint.Move",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalcReason {
    EngineBestMove,
    EngineLine { number: usize },
    NoEvaluation,
    NotTopLine,
}

impl CalcReason {
    pub fn translation_key(&self) -> &'static str {
        match self {
            Self::EngineBestMove => "Calculation.Reason.EngineBestMove",
            Self::EngineLine { .. } => "Calculation.Reason.EngineLine",
            Self::NoEvaluation => "Calculation.Reason.NoEvaluation",
            Self::NotTopLine => "Calculation.Reason.NotTopLine",
        }
    }

    pub fn to_message(&self) -> Message {
        match self {
            Self::EngineLine { number } => {
                Message::new(self.translation_key()).param("number", number.to_string())
            }
            _ => Message::new(self.translation_key()),
        }
    }

    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        self.to_message().render(translate)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalculationCandidate {
    /// Square, or `@role` for a drop.
    pub from: String,
    pub dest: String,
    pub san: String,
    pub rating: MoveRating,
    pub reason: CalcReason,
    pub drop_role: Option<Role>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalcNode {
    pub id: u32,
    pub parent_id: Option<u32>,
    pub from: String,
    pub to: String,
    pub uci: String,
    pub san: String,
    pub fen: String,
    pub legal: bool,
    pub rating: MoveRating,
    pub reason: Option<CalcReason>,
    pub children: Vec<u32>,
}

impl CalcNode {
    fn root(fen: &str) -> Self {
        Self {
            id: 0,
            parent_id: None,
            from: String::new(),
            to: String::new(),
            uci: String::new(),
            san: String::new(),
            fen: fen.to_owned(),
            legal: true,
            rating: MoveRating::Yellow,
            reason: None,
            children: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingPromotion {
    pub from: Square,
    pub to: Square,
}

/// Pure state of `AssistedCalculationWindow`: a bounded calculation tree,
/// current cursor, peek/hint state and engine-line candidate helper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssistedCalculationSession {
    pub start_fen: String,
    pub variant: Option<String>,
    pub nodes: BTreeMap<u32, CalcNode>,
    pub current_id: u32,
    pub peek: bool,
    pub hint_level: HintLevel,
    pub drop_role: Option<Role>,
    pub pending_promotion: Option<PendingPromotion>,
    next_id: u32,
}

impl AssistedCalculationSession {
    pub fn new(fen: &str, variant: Option<&str>) -> Self {
        let mut nodes = BTreeMap::new();
        nodes.insert(0, CalcNode::root(fen));
        Self {
            start_fen: fen.to_owned(),
            variant: variant.map(str::to_owned),
            nodes,
            current_id: 0,
            peek: false,
            hint_level: HintLevel::None,
            drop_role: None,
            pending_promotion: None,
            next_id: 1,
        }
    }

    /// Reset for a new starting FEN/scope (`useEffect` on fen/opened).
    pub fn reopen(&mut self, fen: &str) {
        self.start_fen = fen.to_owned();
        self.nodes = BTreeMap::new();
        self.nodes.insert(0, CalcNode::root(fen));
        self.current_id = 0;
        self.peek = false;
        self.hint_level = HintLevel::None;
        self.drop_role = None;
        self.pending_promotion = None;
        self.next_id = 1;
    }

    /// `reset` button: keeps peek/drop state, resets tree/cursor/hint.
    pub fn reset(&mut self) {
        self.nodes = BTreeMap::new();
        self.nodes.insert(0, CalcNode::root(&self.start_fen));
        self.current_id = 0;
        self.hint_level = HintLevel::None;
        self.next_id = 1;
    }

    pub fn current(&self) -> &CalcNode {
        self.nodes
            .get(&self.current_id)
            .or_else(|| self.nodes.get(&0))
            .expect("root node always exists")
    }

    pub fn set_current(&mut self, id: u32) -> bool {
        if self.nodes.contains_key(&id) {
            self.current_id = id;
            self.hint_level = HintLevel::None;
            true
        } else {
            false
        }
    }

    pub fn step_back(&mut self) -> bool {
        if let Some(parent) = self.current().parent_id {
            self.current_id = parent;
            self.hint_level = HintLevel::None;
            true
        } else {
            false
        }
    }

    pub fn step_forward(&mut self) -> bool {
        let Some(child) = self.current().children.first().copied() else {
            return false;
        };
        self.current_id = child;
        self.hint_level = HintLevel::None;
        true
    }

    pub fn first(&mut self) {
        self.current_id = 0;
        self.hint_level = HintLevel::None;
    }

    pub fn cycle_hint(&mut self) {
        self.hint_level = self.hint_level.next();
    }

    pub fn set_hint_level(&mut self, level: HintLevel) {
        self.hint_level = level;
    }

    pub fn toggle_peek(&mut self) {
        self.peek = !self.peek;
    }

    pub fn set_peek(&mut self, peek: bool) {
        self.peek = peek;
    }

    pub fn set_drop_role(&mut self, role: Option<Role>) {
        self.drop_role = role;
    }

    /// `candidates` memo: top three engine MultiPV first moves, rated green for
    /// the first line and yellow for later lines, deduplicated by from+dest.
    pub fn candidates(&self, best_lines: &[EngineLine]) -> Vec<CalculationCandidate> {
        // perf: max 3 lines; avoid BTreeSet<String> + per-candidate key formatting.
        let mut candidates: Vec<CalculationCandidate> = Vec::with_capacity(3);
        for (index, line) in best_lines.iter().take(3).enumerate() {
            let Some(uci) = line.first_uci() else {
                continue;
            };
            if uci.len() < 4 {
                continue;
            }
            let bytes = uci.as_bytes();
            let drop_role = if bytes.get(1) == Some(&b'@') {
                role_from_uci_char(bytes[0] as char)
            } else {
                None
            };
            let from = match drop_role {
                Some(role) => format!("@{}", role_name(role)),
                None => uci.get(0..2).unwrap_or("").to_owned(),
            };
            let dest = uci.get(2..4).unwrap_or("").to_owned();
            if candidates
                .iter()
                .any(|c| c.from == from && c.dest == dest)
            {
                continue;
            }
            candidates.push(CalculationCandidate {
                from,
                dest,
                san: line
                    .first_san()
                    .map(str::to_owned)
                    .unwrap_or_else(|| uci.to_owned()),
                rating: if index == 0 {
                    MoveRating::Green
                } else {
                    MoveRating::Yellow
                },
                reason: if index == 0 {
                    CalcReason::EngineBestMove
                } else {
                    CalcReason::EngineLine { number: index + 1 }
                },
                drop_role,
            });
        }
        candidates
    }

    pub fn strong_candidates(&self, best_lines: &[EngineLine]) -> Vec<CalculationCandidate> {
        self.candidates(best_lines)
            .into_iter()
            .filter(|candidate| candidate.rating != MoveRating::Red)
            .collect()
    }

    pub fn unexplored_strong(&self, best_lines: &[EngineLine]) -> Vec<CalculationCandidate> {
        let current = self.current();
        self.strong_candidates(best_lines)
            .into_iter()
            .filter(|candidate| {
                !current.children.iter().any(|id| {
                    self.nodes.get(id).is_some_and(|child| {
                        child.from == candidate.from && child.to == candidate.dest
                    })
                })
            })
            .collect()
    }

    pub fn hint_shapes(&self, best_lines: &[EngineLine]) -> Vec<BoardShape> {
        if self.hint_level == HintLevel::None {
            return Vec::new();
        }
        let strong = self.strong_candidates(best_lines);
        if self.hint_level == HintLevel::Square {
            let mut squares: Vec<String> = Vec::new();
            for candidate in &strong {
                let square = if candidate.drop_role.is_some() {
                    candidate.dest.clone()
                } else {
                    candidate.from.clone()
                };
                if !squares.contains(&square) {
                    squares.push(square);
                }
            }
            return squares
                .into_iter()
                .map(|square| BoardShape {
                    orig: square,
                    dest: None,
                    brush: "blue".to_owned(),
                    piece: None,
                })
                .collect();
        }
        let target = self
            .unexplored_strong(best_lines)
            .into_iter()
            .next()
            .or_else(|| strong.into_iter().next());
        let Some(target) = target else {
            return Vec::new();
        };
        if let Some(role) = target.drop_role {
            let turn = self.current_turn();
            return vec![BoardShape {
                orig: target.dest,
                dest: None,
                brush: "green".to_owned(),
                piece: Some(ShapePiece {
                    role,
                    color: turn,
                    scale: 0.85,
                }),
            }];
        }
        vec![BoardShape {
            orig: target.from,
            dest: Some(target.dest),
            brush: "green".to_owned(),
            piece: None,
        }]
    }

    fn current_turn(&self) -> Color {
        parse_position(self.current().fen.as_str(), self.variant.as_deref())
            .map(|pos| pos.turn())
            .unwrap_or(Color::White)
    }

    /// All leaf lines (root-exclusive paths) sorted by leaf id, matching
    /// `lines` memo.
    pub fn lines(&self) -> Vec<Vec<&CalcNode>> {
        let mut leaves: Vec<u32> = self
            .nodes
            .values()
            .filter(|node| node.parent_id.is_some() && node.children.is_empty())
            .map(|node| node.id)
            .collect();
        leaves.sort_unstable();
        leaves
            .into_iter()
            .map(|leaf| {
                let mut path = Vec::new();
                let mut id = Some(leaf);
                while let Some(current) = id {
                    let Some(node) = self.nodes.get(&current) else {
                        break;
                    };
                    path.push(node);
                    id = node.parent_id;
                }
                path.reverse();
                path
            })
            .collect()
    }

    /// `rateEngineMove`: rate a played UCI move against the live lines.
    pub fn rate_engine_move(&self, uci: &str, best_lines: &[EngineLine]) -> (MoveRating, CalcReason) {
        let line_index = best_lines.iter().position(|line| {
            line.first_uci()
                .is_some_and(|first| prefix4(first) == prefix4(uci))
        });
        Self::rating_from_line_index(line_index, best_lines.is_empty())
    }

    // perf: avoid allocating a temporary "orig+dest" string on every committed move.
    fn rate_engine_move_squares(
        &self,
        orig: &str,
        dest: &str,
        best_lines: &[EngineLine],
    ) -> (MoveRating, CalcReason) {
        let line_index = best_lines.iter().position(|line| {
            line.first_uci().is_some_and(|first| {
                let f = prefix4(first);
                f.len() == 4 && f.get(0..2) == Some(orig) && f.get(2..4) == Some(dest)
            })
        });
        Self::rating_from_line_index(line_index, best_lines.is_empty())
    }

    fn rating_from_line_index(
        line_index: Option<usize>,
        no_lines: bool,
    ) -> (MoveRating, CalcReason) {
        let rating = match line_index {
            Some(0) => MoveRating::Green,
            Some(_) => MoveRating::Yellow,
            None if !no_lines => MoveRating::Red,
            None => MoveRating::Yellow,
        };
        let reason = if no_lines {
            CalcReason::NoEvaluation
        } else {
            match line_index {
                Some(0) => CalcReason::EngineBestMove,
                Some(index) => CalcReason::EngineLine { number: index + 1 },
                None => CalcReason::NotTopLine,
            }
        };
        (rating, reason)
    }

    fn existing_child(&self, from: &str, to: &str) -> Option<u32> {
        self.current().children.iter().copied().find(|id| {
            self.nodes.get(id).is_some_and(|child| {
                child.from == from && child.to == to
            })
        })
    }

    /// `commitMove`: play a normal move from the current node, reusing an
    /// existing child or adding a new rated node.
    pub fn commit_move(
        &mut self,
        orig: &str,
        dest: &str,
        promotion: Option<Role>,
        best_lines: &[EngineLine],
    ) -> bool {
        if let Some(existing) = self.existing_child(orig, dest) {
            self.current_id = existing;
            self.hint_level = HintLevel::None;
            return true;
        }
        // perf: borrow only fen instead of cloning the full node (children vec, strings).
        let parent_fen = self.current().fen.clone();
        let Ok(pos) = parse_position(&parent_fen, self.variant.as_deref()) else {
            return false;
        };
        let Some(from_sq) = parse_square(orig) else {
            return false;
        };
        let Some(to_sq) = parse_square(dest) else {
            return false;
        };
        let Some(mv) = resolve_legal_move(&pos, from_sq, to_sq, promotion) else {
            return false;
        };
        let san = pos.san(mv);
        let mut next = pos.clone();
        next.play_unchecked(mv);
        let piece_role = pos.role_at(from_sq).unwrap_or(Role::Pawn);
        let promotes = piece_role == Role::Pawn
            && matches!(
                to_sq.rank(),
                chess_core::shakmaty::Rank::First | chess_core::shakmaty::Rank::Eighth
            );
        let promotion_role = if promotes {
            Some(promotion.unwrap_or(Role::Queen))
        } else {
            None
        };
        let uci = normal_uci(orig, dest, promotion_role);
        let (rating, reason) = self.rate_engine_move_squares(orig, dest, best_lines);
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        if let Some(parent_node) = self.nodes.get_mut(&self.current_id) {
            parent_node.children.push(id);
        }
        self.nodes.insert(
            id,
            CalcNode {
                id,
                parent_id: Some(self.current_id),
                from: orig.to_owned(),
                to: dest.to_owned(),
                uci,
                san,
                fen: next.to_fen(),
                legal: true,
                rating,
                reason: Some(reason),
                children: Vec::new(),
            },
        );
        self.current_id = id;
        self.hint_level = HintLevel::None;
        true
    }

    /// `addMove`: a pawn reaching the back rank opens the promotion picker
    /// instead of committing immediately.
    pub fn add_move(
        &mut self,
        orig: &str,
        dest: &str,
        best_lines: &[EngineLine],
    ) -> bool {
        // perf: borrow only fen instead of cloning the full node.
        let parent_fen = self.current().fen.clone();
        let Ok(pos) = parse_position(&parent_fen, self.variant.as_deref()) else {
            return false;
        };
        let Some(from_sq) = parse_square(orig) else {
            return false;
        };
        let Some(to_sq) = parse_square(dest) else {
            return false;
        };
        if pos.role_at(from_sq) == Some(Role::Pawn)
            && matches!(
                to_sq.rank(),
                chess_core::shakmaty::Rank::First | chess_core::shakmaty::Rank::Eighth
            )
        {
            self.pending_promotion = Some(PendingPromotion {
                from: from_sq,
                to: to_sq,
            });
            return false;
        }
        self.commit_move(orig, dest, None, best_lines)
    }

    pub fn confirm_promotion(&mut self, role: Role, best_lines: &[EngineLine]) -> bool {
        let Some(pending) = self.pending_promotion.take() else {
            return false;
        };
        self.commit_move(
            &square_name(pending.from),
            &square_name(pending.to),
            Some(role),
            best_lines,
        )
    }

    pub fn cancel_promotion(&mut self) {
        self.pending_promotion = None;
    }

    /// `addDrop`: commit a Crazyhouse drop from the current node.
    pub fn add_drop(
        &mut self,
        role: Role,
        to: &str,
        best_lines: &[EngineLine],
    ) -> bool {
        let from_key = format!("@{}", role_name(role));
        if let Some(existing) = self.existing_child(&from_key, to) {
            self.current_id = existing;
            self.hint_level = HintLevel::None;
            return true;
        }
        // perf: borrow only fen instead of cloning the full node.
        let parent_fen = self.current().fen.clone();
        let Ok(pos) = parse_position(&parent_fen, self.variant.as_deref()) else {
            return false;
        };
        let Some(to_sq) = parse_square(to) else {
            return false;
        };
        let Some(mv) = pos.legal_moves().iter().copied().find(|mv| {
            matches!(
                *mv,
                Move::Put {
                    role: mv_role,
                    to: mv_to,
                } if mv_role == role && mv_to == to_sq
            )
        }) else {
            return false;
        };
        let san = pos.san(mv);
        let mut next = pos.clone();
        next.play_unchecked(mv);
        let uci = format!("{}@{}", role_upper_char(role), to);
        let (rating, reason) = self.rate_engine_move(&uci, best_lines);
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        if let Some(parent_node) = self.nodes.get_mut(&self.current_id) {
            parent_node.children.push(id);
        }
        self.nodes.insert(
            id,
            CalcNode {
                id,
                parent_id: Some(self.current_id),
                from: from_key,
                to: to.to_owned(),
                uci,
                san,
                fen: next.to_fen(),
                legal: true,
                rating,
                reason: Some(reason),
                children: Vec::new(),
            },
        );
        self.current_id = id;
        self.hint_level = HintLevel::None;
        true
    }

    /// Board drop-target interaction: only when a pocket drop role is selected.
    pub fn drop_on_square(&mut self, to: &str, best_lines: &[EngineLine]) -> bool {
        let Some(role) = self.drop_role else {
            return false;
        };
        if self.add_drop(role, to, best_lines) {
            self.drop_role = None;
            true
        } else {
            false
        }
    }

    /// Copy current line with move numbers, matching `copyLine`.
    pub fn copy_line_text(&self) -> String {
        let Ok(start) = parse_position(&self.start_fen, self.variant.as_deref()) else {
            return String::new();
        };
        let start_turn = start.turn();
        let start_fullmove = start.fullmoves().get();
        let ply_offset = if start_turn.is_black() { 1u32 } else { 0u32 };
        let mut path: Vec<&CalcNode> = Vec::new();
        let mut id = Some(self.current_id);
        while let Some(current) = id {
            let Some(node) = self.nodes.get(&current) else {
                break;
            };
            path.push(node);
            id = node.parent_id;
        }
        path.reverse();
        // perf: build the line in one string instead of Vec<String> + join.
        let mut out = String::with_capacity(path.len() * 6);
        for (index, node) in path
            .into_iter()
            .filter(|node| node.parent_id.is_some())
            .enumerate()
        {
            if !out.is_empty() {
                out.push(' ');
            }
            let ply = index as u32 + ply_offset;
            let move_no = start_fullmove + ply / 2;
            if ply % 2 == 0 {
                use std::fmt::Write as _;
                let _ = write!(out, "{move_no}. {}", node.san);
            } else {
                out.push_str(&node.san);
            }
        }
        out
    }
}

/// Engine options for the assisted calculation session's shared engine search.
pub fn assisted_engine_options(
    settings: Option<&[EngineOption]>,
    variant: Option<&str>,
) -> Vec<EngineOption> {
    let mut options: Vec<EngineOption> = settings
        .unwrap_or(&[])
        .iter()
        .filter(|option| {
            !option.name_matches("uci_variant")
                && !option.name_matches("uci_chess960")
                && !option.name_matches("multipv")
        })
        .cloned()
        .collect();
    if let Some(value) =
        crate::engines::uci_variant_option_value(variant)
    {
        options.push(EngineOption::new("UCI_Variant", value));
    }
    options.push(EngineOption::new("MultiPV", ASSISTED_MULTIPV.to_string()));
    options
}

/// Pure cleanup decision for the assisted-calculation engine handoff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssistedEngineRelease {
    HandBack {
        plan: ExplainSearchPlan,
    },
    Keep,
    Kill {
        tab: String,
        engine_id: String,
    },
}

#[allow(clippy::too_many_arguments)]
pub fn assisted_release_action(
    same_tab: bool,
    game_state_playing: bool,
    kibitzer_needed: bool,
    engine_enabled: bool,
    explain_owned: bool,
    playing_engine: bool,
    started_tab: &str,
    started_engine_id: &str,
    started_fen: &str,
    started_options: &[EngineOption],
) -> AssistedEngineRelease {
    if same_tab && game_state_playing && kibitzer_needed {
        return AssistedEngineRelease::HandBack {
            plan: ExplainSearchPlan {
                fen: started_fen.to_owned(),
                moves: Vec::new(),
                go: ASSISTED_HANDOFF_GO_MODE,
                options: started_options.to_vec(),
            },
        };
    }
    if engine_enabled || explain_owned || playing_engine {
        return AssistedEngineRelease::Keep;
    }
    if same_tab && kibitzer_needed {
        return AssistedEngineRelease::Keep;
    }
    AssistedEngineRelease::Kill {
        tab: started_tab.to_owned(),
        engine_id: started_engine_id.to_owned(),
    }
}

// -------------------------------------------------------------------------
// Calculation Training
// -------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawMove {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub promotion: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
}

impl RawMove {
    pub fn normal(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            promotion: None,
            role: None,
        }
    }

    pub fn promotion(from: impl Into<String>, to: impl Into<String>, role: Role) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            promotion: Some(role_name(role).to_owned()),
            role: None,
        }
    }

    pub fn drop_move(role: Role, to: impl Into<String>) -> Self {
        Self {
            from: format!("@{}", role_name(role)),
            to: to.into(),
            promotion: None,
            role: Some(role_name(role).to_owned()),
        }
    }

    fn parse_role_text(text: &str) -> Option<Role> {
        match text.trim().to_ascii_lowercase().as_str() {
            "pawn" | "p" => Some(Role::Pawn),
            "knight" | "n" => Some(Role::Knight),
            "bishop" | "b" => Some(Role::Bishop),
            "rook" | "r" => Some(Role::Rook),
            "queen" | "q" => Some(Role::Queen),
            "king" | "k" => Some(Role::King),
            _ => None,
        }
    }

    fn role_value(&self) -> Option<Role> {
        self.role.as_deref().and_then(Self::parse_role_text)
    }

    fn promotion_value(&self) -> Option<Role> {
        self.promotion.as_deref().and_then(Self::parse_role_text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalcMoveEntry {
    pub from: String,
    pub to: String,
    pub uci: String,
    pub san: String,
    pub legal: bool,
    pub error: Option<Message>,
    pub resulting_fen: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalcLineEvaluation {
    pub entries: Vec<CalcMoveEntry>,
    pub final_fen: String,
    pub all_legal: bool,
    pub illegal_count: u32,
    pub turn: Color,
}

/// `evaluateCalculatedLine` from `CalculationTrainingWindow.tsx`.
pub fn evaluate_calculated_line(
    start_fen: &str,
    raw_moves: &[RawMove],
    variant: Option<&str>,
) -> CalcLineEvaluation {
    let Ok(mut pos) = parse_position(start_fen, variant) else {
        return CalcLineEvaluation {
            entries: Vec::new(),
            final_fen: start_fen.to_owned(),
            all_legal: false,
            illegal_count: 0,
            turn: Color::White,
        };
    };
    let mut entries = Vec::with_capacity(raw_moves.len());
    let mut broken = false;
    let mut illegal_count = 0u32;
    for raw in raw_moves {
        let current_fen = pos.to_fen();
        // perf: clone raw coords once per entry.
        let from = raw.from.clone();
        let to = raw.to.clone();
        let Some(to_sq) = parse_square(&to) else {
            illegal_count += 1;
            let uci = format!("{from}{to}");
            entries.push(CalcMoveEntry {
                from,
                to,
                san: uci.clone(),
                uci,
                legal: false,
                error: Some(Message::new(if broken {
                    "Calculation.Training.EarlierMoveIllegal"
                } else {
                    "Calculation.Training.InvalidSquare"
                })),
                resulting_fen: current_fen,
            });
            continue;
        };
        if broken {
            illegal_count += 1;
            let uci = format!("{from}{to}");
            entries.push(CalcMoveEntry {
                from,
                to,
                san: uci.clone(),
                uci,
                legal: false,
                error: Some(Message::new("Calculation.Training.EarlierMoveIllegal")),
                resulting_fen: current_fen,
            });
            continue;
        }
        let role_drop = raw.role_value();
        let (mv, uci_like): (Option<Move>, String) = if let Some(role) = role_drop {
            let mv = pos.legal_moves().iter().copied().find(|mv| {
                matches!(
                    *mv,
                    Move::Put {
                        role: mv_role,
                        to: mv_to,
                    } if mv_role == role && mv_to == to_sq
                )
            });
            (
                mv,
                format!("{}@{}", role_upper_char(role), to),
            )
        } else {
            let Some(from_sq) = parse_square(&from) else {
                illegal_count += 1;
                let uci = format!("{from}{to}");
                entries.push(CalcMoveEntry {
                    from: from.clone(),
                    to: to.clone(),
                    san: uci.clone(),
                    uci,
                    legal: false,
                    error: Some(Message::new("Calculation.Training.InvalidSquare")),
                    resulting_fen: current_fen,
                });
                continue;
            };
            let Some(piece_role) = pos.role_at(from_sq) else {
                broken = true;
                illegal_count += 1;
                let uci = format!("{from}{to}");
                entries.push(CalcMoveEntry {
                    from: from.clone(),
                    to: to.clone(),
                    san: format!("{from}-{to}?"),
                    uci,
                    legal: false,
                    error: Some(Message::new("Calculation.Training.IllegalFromPosition")),
                    resulting_fen: current_fen,
                });
                continue;
            };
            let needs_promotion = piece_role == Role::Pawn
                && matches!(
                    to_sq.rank(),
                    chess_core::shakmaty::Rank::First | chess_core::shakmaty::Rank::Eighth
                );
            let promotion = if needs_promotion {
                Some(raw.promotion_value().unwrap_or(Role::Queen))
            } else {
                None
            };
            let mv = resolve_legal_move(&pos, from_sq, to_sq, promotion);
            let uci = normal_uci(&from, &to, promotion);
            (mv, uci)
        };
        let Some(mv) = mv else {
            broken = true;
            illegal_count += 1;
            entries.push(CalcMoveEntry {
                from: from.clone(),
                to: to.clone(),
                uci: uci_like,
                san: format!("{from}-{to}?"),
                legal: false,
                error: Some(Message::new("Calculation.Training.IllegalFromPosition")),
                resulting_fen: current_fen,
            });
            continue;
        };
        let san = pos.san(mv);
        let uci = if role_drop.is_some() {
            uci_like
        } else {
            let piece_role = parse_square(&from)
                .and_then(|sq| pos.role_at(sq))
                .unwrap_or(Role::Pawn);
            let promotes = piece_role == Role::Pawn
                && matches!(
                    to_sq.rank(),
                    chess_core::shakmaty::Rank::First | chess_core::shakmaty::Rank::Eighth
                );
            let promotion = if promotes {
                Some(raw.promotion_value().unwrap_or(Role::Queen))
            } else {
                None
            };
            normal_uci(&from, &to, promotion)
        };
        pos.play_unchecked(mv);
        entries.push(CalcMoveEntry {
            from,
            to,
            uci,
            san,
            legal: true,
            error: None,
            resulting_fen: pos.to_fen(),
        });
    }
    CalcLineEvaluation {
        entries,
        final_fen: pos.to_fen(),
        all_legal: illegal_count == 0,
        illegal_count,
        turn: pos.turn(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrainingStatus {
    Ready,
    MoveRetracted,
    Cleared,
    EnterMovesFirst,
    AllLegal { count: usize },
    IllegalFound { count: u32 },
    LineCopied,
    Played { from: String, to: String },
    PlayedFrozen { from: String, to: String },
    EmptyLineCopied,
}

impl TrainingStatus {
    pub fn translation_key(&self) -> &'static str {
        match self {
            Self::Ready => "Calculation.Training.Ready",
            Self::MoveRetracted => "Calculation.Training.MoveRetracted",
            Self::Cleared => "Calculation.Training.Cleared",
            Self::EnterMovesFirst => "Calculation.Training.EnterMovesFirst",
            Self::AllLegal { .. } => "Calculation.Training.AllLegal",
            Self::IllegalFound { .. } => "Calculation.Training.IllegalFound",
            Self::LineCopied => "Calculation.Training.LineCopied",
            Self::Played { .. } => "Calculation.Training.Played",
            Self::PlayedFrozen { .. } => "Calculation.Training.PlayedFrozen",
            Self::EmptyLineCopied => "Calculation.Training.EmptyLineCopied",
        }
    }

    pub fn to_message(&self) -> Message {
        match self {
            Self::AllLegal { count } => {
                Message::new(self.translation_key()).param("count", count.to_string())
            }
            Self::IllegalFound { count } => {
                Message::new(self.translation_key()).param("count", count.to_string())
            }
            Self::Played { from, to } | Self::PlayedFrozen { from, to } => {
                Message::new(self.translation_key())
                    .param("from", from.clone())
                    .param("to", to.to_string())
            }
            _ => Message::new(self.translation_key()),
        }
    }

    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        self.to_message().render(translate)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckNotification {
    pub title_key: &'static str,
    pub message: Message,
    pub legal: bool,
}

/// Pure state of `CalculationTrainingWindow`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalculationTrainingSession {
    pub start_fen: String,
    pub variant: Option<String>,
    pub raw_moves: Vec<RawMove>,
    pub cursor: usize,
    pub checked: bool,
    pub peek_board: bool,
    pub drop_role: Option<Role>,
    pub pending_promotion: Option<PendingPromotion>,
    pub status: TrainingStatus,
}

impl CalculationTrainingSession {
    pub fn new(start_fen: &str, variant: Option<&str>) -> Self {
        Self {
            start_fen: start_fen.to_owned(),
            variant: variant.map(str::to_owned),
            raw_moves: Vec::new(),
            cursor: 0,
            checked: false,
            peek_board: false,
            drop_role: None,
            pending_promotion: None,
            status: TrainingStatus::Ready,
        }
    }

    pub fn reopen(&mut self, start_fen: &str) {
        self.start_fen = start_fen.to_owned();
        self.raw_moves.clear();
        self.cursor = 0;
        self.checked = false;
        self.peek_board = false;
        self.drop_role = None;
        self.pending_promotion = None;
        self.status = TrainingStatus::Ready;
    }

    pub fn evaluate(&self) -> CalcLineEvaluation {
        evaluate_calculated_line(&self.start_fen, &self.raw_moves, self.variant.as_deref())
    }

    pub fn current_real_fen(&self) -> String {
        if self.cursor == 0 {
            return self.start_fen.clone();
        }
        let evaluated = self.evaluate();
        evaluated
            .entries
            .get(self.cursor - 1)
            .map(|entry| entry.resulting_fen.clone())
            .unwrap_or_else(|| self.start_fen.clone())
    }

    pub fn current_turn(&self) -> Color {
        parse_position(&self.current_real_fen(), self.variant.as_deref())
            .map(|pos| pos.turn())
            .unwrap_or(Color::White)
    }

    /// `pushRawMove`: truncates any tail after the cursor, appends and advances
    /// the cursor; clears the checked flag. Status is set separately by UI
    /// actions (`play_move` sets Played/PlayedFrozen).
    pub fn push_raw(&mut self, raw: RawMove) {
        let truncated = self.cursor.min(self.raw_moves.len());
        self.raw_moves.truncate(truncated);
        self.raw_moves.push(raw);
        self.cursor = self.raw_moves.len();
        self.checked = false;
    }

    pub fn play_move(&mut self, raw: RawMove) {
        let from = raw.from.clone();
        let to = raw.to.clone();
        self.push_raw(raw);
        self.status = if self.peek_board {
            TrainingStatus::Played { from, to }
        } else {
            TrainingStatus::PlayedFrozen { from, to }
        };
    }

    /// Board move interaction: a pawn reaching the back rank opens promotion.
    pub fn propose_normal_move(&mut self, from: &str, to: &str) {
        let Ok(pos) = parse_position(&self.current_real_fen(), self.variant.as_deref()) else {
            return;
        };
        let (Some(from_sq), Some(to_sq)) = (parse_square(from), parse_square(to)) else {
            return;
        };
        let piece = pos.role_at(from_sq);
        if piece == Some(Role::Pawn)
            && matches!(
                to_sq.rank(),
                chess_core::shakmaty::Rank::First | chess_core::shakmaty::Rank::Eighth
            )
        {
            self.pending_promotion = Some(PendingPromotion {
                from: from_sq,
                to: to_sq,
            });
            return;
        }
        self.play_move(RawMove::normal(from, to));
    }

    pub fn confirm_promotion(&mut self, role: Role) {
        let Some(pending) = self.pending_promotion.take() else {
            return;
        };
        self.push_raw(RawMove::promotion(
            square_name(pending.from),
            square_name(pending.to),
            role,
        ));
    }

    pub fn cancel_promotion(&mut self) {
        self.pending_promotion = None;
    }

    pub fn set_drop_role(&mut self, role: Option<Role>) {
        self.drop_role = role;
    }

    /// Board drop interaction with a selected pocket piece.
    pub fn drop_on_square(&mut self, to: &str) -> bool {
        let Some(role) = self.drop_role else {
            return false;
        };
        let Ok(pos) = parse_position(&self.current_real_fen(), self.variant.as_deref()) else {
            return false;
        };
        let Some(to_sq) = parse_square(to) else {
            return false;
        };
        let legal = pos.legal_moves().iter().any(|mv| {
            matches!(
                *mv,
                Move::Put {
                    role: mv_role,
                    to: mv_to,
                } if mv_role == role && mv_to == to_sq
            )
        });
        if legal {
            self.push_raw(RawMove::drop_move(role, to));
            self.drop_role = None;
        }
        legal
    }

    /// Drop from a drag event payload (role name from `text/plain`).
    pub fn drag_drop_pocket_piece(&mut self, role_name_text: &str, to: &str) -> bool {
        let Some(role) = RawMove::parse_role_text(role_name_text) else {
            return false;
        };
        if !matches!(
            role,
            Role::Queen | Role::Rook | Role::Bishop | Role::Knight | Role::Pawn
        ) {
            return false;
        }
        let Ok(pos) = parse_position(&self.current_real_fen(), self.variant.as_deref()) else {
            return false;
        };
        let Some(to_sq) = parse_square(to) else {
            return false;
        };
        let legal = pos.legal_moves().iter().any(|mv| {
            matches!(
                *mv,
                Move::Put {
                    role: mv_role,
                    to: mv_to,
                } if mv_role == role && mv_to == to_sq
            )
        });
        if legal {
            self.push_raw(RawMove::drop_move(role, to));
            self.drop_role = None;
        }
        legal
    }

    pub fn step_back(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn step_forward(&mut self) {
        self.cursor = (self.cursor + 1).min(self.raw_moves.len());
    }

    pub fn first(&mut self) {
        self.cursor = 0;
    }

    pub fn remove_last(&mut self) {
        let keep = self.cursor.saturating_sub(1);
        self.raw_moves.truncate(keep);
        self.cursor = self.raw_moves.len();
        self.checked = false;
        self.status = TrainingStatus::MoveRetracted;
    }

    pub fn reset(&mut self) {
        self.raw_moves.clear();
        self.cursor = 0;
        self.checked = false;
        self.peek_board = false;
        self.status = TrainingStatus::Cleared;
    }

    pub fn toggle_peek(&mut self) {
        self.peek_board = !self.peek_board;
    }

    pub fn set_peek(&mut self, peek: bool) {
        self.peek_board = peek;
    }

    /// `checkLegality`: returns the notification content and updates status.
    pub fn check_legality(&mut self) -> (TrainingStatus, Option<CheckNotification>) {
        self.checked = true;
        if self.raw_moves.is_empty() {
            self.status = TrainingStatus::EnterMovesFirst;
            return (self.status.clone(), None);
        }
        let evaluated = self.evaluate();
        if evaluated.all_legal {
            let count = self.raw_moves.len();
            self.status = TrainingStatus::AllLegal { count };
            let notification = CheckNotification {
                title_key: "Calculation.Training.LegalTitle",
                message: Message::new("Calculation.Training.AllLegalNotification")
                    .param("count", count.to_string()),
                legal: true,
            };
            (self.status.clone(), Some(notification))
        } else {
            let count = evaluated.illegal_count;
            self.status = TrainingStatus::IllegalFound { count };
            let notification = CheckNotification {
                title_key: "Calculation.Training.IllegalTitle",
                message: Message::new("Calculation.Training.IllegalNotification")
                    .param("count", count.to_string()),
                legal: false,
            };
            (self.status.clone(), Some(notification))
        }
    }

    /// Copy line text matching `handleCopyLine` (numbering from 1).
    pub fn copy_line_text(&self) -> String {
        let evaluated = self.evaluate();
        evaluated
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let move_number = index / 2 + 1;
                if index % 2 == 0 {
                    format!("{move_number}. {}", entry.san)
                } else {
                    entry.san.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// `copy_line`: sets LineCopied status and returns the text (empty line
    /// still copies an empty string and reports `LineCopied` per baseline;
    /// notifications use EmptyLineCopied when text is empty).
    pub fn copy_line(&mut self) -> String {
        let text = self.copy_line_text();
        self.status = TrainingStatus::LineCopied;
        text
    }

    pub fn copy_line_notification(&self, text: &str) -> Message {
        if text.is_empty() {
            Message::new("Calculation.Training.EmptyLineCopied")
        } else {
            Message::new("Calculation.Training.LineCopied")
        }
    }

    /// `autoShapes`: highlights the move at the current cursor, red when the
    /// checked evaluation found it illegal.
    pub fn auto_shapes(&self) -> Vec<BoardShape> {
        if self.cursor == 0 {
            return Vec::new();
        }
        let Some(raw) = self.raw_moves.get(self.cursor - 1) else {
            return Vec::new();
        };
        let evaluated = self.evaluate();
        let legal = evaluated
            .entries
            .get(self.cursor - 1)
            .is_some_and(|entry| entry.legal);
        vec![BoardShape {
            orig: raw.from.clone(),
            dest: Some(raw.to.clone()),
            brush: if self.checked && !legal {
                "red"
            } else {
                "blue"
            }
            .to_owned(),
            piece: None,
        }]
    }

    /// Legal destinations for the current cursor position (for board
    /// interaction, matching `legalDests` memo).
    pub fn legal_destinations(&self) -> Vec<(String, Vec<String>)> {
        let Ok(pos) = parse_position(&self.current_real_fen(), self.variant.as_deref()) else {
            return Vec::new();
        };
        let mut map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for mv in pos.legal_moves() {
            match mv {
                Move::Put { .. } => {}
                Move::Normal {
                    from, to, promotion, ..
                } => {
                    if promotion.is_none() || promotion == Some(Role::Queen) {
                        map.entry(from.to_string())
                            .or_default()
                            .insert(to.to_string());
                    }
                }
                Move::EnPassant { from, to } => {
                    map.entry(from.to_string()).or_default().insert(to.to_string());
                }
                Move::Castle { king, rook } => {
                    let target_file = if rook.file().to_usize() > king.file().to_usize() {
                        File::G
                    } else {
                        File::C
                    };
                    let key = king.to_string();
                    let entry = map.entry(key).or_default();
                    entry.insert(rook.to_string());
                    entry.insert(Square::from_coords(target_file, king.rank()).to_string());
                }
            }
        }
        map.into_iter()
            .map(|(from, dests)| (from, dests.into_iter().collect()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::ScoreValue;

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    fn line(cp: i32, uci: &str, san: &str) -> EngineLine {
        EngineLine {
            score: ScoreValue::Cp(cp),
            uci_moves: vec![uci.into()],
            san_moves: vec![san.into()],
            ..EngineLine::default()
        }
    }

    #[test]
    fn assisted_candidates_hints_and_rating() {
        let mut session = AssistedCalculationSession::new(START, None);
        let lines = vec![
            line(30, "e2e4", "e4"),
            line(25, "d2d4", "d4"),
            line(20, "g1f3", "Nf3"),
            line(10, "b1c3", "Nc3"),
        ];
        let candidates = session.candidates(&lines);
        assert_eq!(candidates.len(), 3);
        assert_eq!(candidates[0].san, "e4");
        assert_eq!(candidates[0].rating, MoveRating::Green);
        assert_eq!(candidates[1].rating, MoveRating::Yellow);
        assert_eq!(candidates[0].reason, CalcReason::EngineBestMove);
        assert_eq!(candidates[1].reason, CalcReason::EngineLine { number: 2 });

        // Duplicate destination dedupe.
        let dup = vec![line(30, "e2e4", "e4"), line(20, "e2e4", "e4")];
        assert_eq!(session.candidates(&dup).len(), 1);

        assert_eq!(session.hint_level, HintLevel::None);
        assert!(session.hint_shapes(&lines).is_empty());
        session.cycle_hint();
        assert_eq!(session.hint_level, HintLevel::Square);
        let shapes = session.hint_shapes(&lines);
        assert_eq!(shapes.len(), 3);
        assert!(shapes.iter().all(|shape| shape.brush == "blue"));
        session.cycle_hint();
        assert_eq!(session.hint_level, HintLevel::Move);
        let shapes = session.hint_shapes(&lines);
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0].orig, "e2");
        assert_eq!(shapes[0].dest.as_deref(), Some("e4"));
        assert_eq!(session.rate_engine_move("e2e4", &lines), (MoveRating::Green, CalcReason::EngineBestMove));
        assert_eq!(
            session.rate_engine_move("a2a3", &lines),
            (MoveRating::Red, CalcReason::NotTopLine)
        );
        assert_eq!(
            session.rate_engine_move("e2e4", &[]),
            (MoveRating::Yellow, CalcReason::NoEvaluation)
        );
    }

    #[test]
    fn assisted_moves_drops_lines_copy_and_handoff() {
        let mut session = AssistedCalculationSession::new(START, None);
        let lines = vec![line(30, "e2e4", "e4")];
        assert!(session.commit_move("e2", "e4", None, &lines));
        assert_eq!(session.current().san, "e4");
        assert_eq!(session.current().rating, MoveRating::Green);
        assert_eq!(session.current().uci, "e2e4");
        assert_eq!(session.unexplored_strong(&lines).len(), 1);
        // Selecting the same move reuses the child.
        assert!(session.step_back());
        assert!(session.commit_move("e2", "e4", None, &lines));
        assert_eq!(session.nodes.len(), 2);
        assert_eq!(session.copy_line_text(), "1. e4");
        assert!(session.step_back());
        assert_eq!(session.current_id, 0);
        assert!(session.step_forward());
        assert_eq!(session.current().san, "e4");

        // Promotion opens picker.
        let mut promo = AssistedCalculationSession::new("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", None);
        assert!(!promo.add_move("a7", "a8", &lines));
        assert_eq!(
            promo.pending_promotion,
            Some(PendingPromotion {
                from: parse_square("a7").unwrap(),
                to: parse_square("a8").unwrap()
            })
        );
        assert!(promo.confirm_promotion(Role::Knight, &lines));
        assert_eq!(promo.current().san, "a8=N");

        // Crazyhouse drop and hint ghost.
        let mut crazy = AssistedCalculationSession::new(
            "4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1",
            Some("Crazyhouse"),
        );
        let drop_lines = vec![line(0, "Q@d4", "Q@d4")];
        let candidates = crazy.candidates(&drop_lines);
        assert_eq!(candidates[0].from, "@queen");
        assert_eq!(candidates[0].dest, "d4");
        assert_eq!(candidates[0].drop_role, Some(Role::Queen));
        crazy.set_hint_level(HintLevel::Move);
        let shapes = crazy.hint_shapes(&drop_lines);
        assert_eq!(shapes[0].orig, "d4");
        assert_eq!(shapes[0].piece.as_ref().unwrap().role, Role::Queen);
        crazy.set_drop_role(Some(Role::Queen));
        assert!(crazy.drop_on_square("d4", &drop_lines));
        assert_eq!(crazy.current().uci, "Q@d4");
        assert_eq!(crazy.current().from, "@queen");
        assert_eq!(crazy.current().san, "Q@d4");

        // Release decision.
        let release = assisted_release_action(
            true,
            true,
            true,
            false,
            false,
            false,
            "tab-1",
            "sf",
            START,
            &[EngineOption::new("MultiPV", "3")],
        );
        match release {
            AssistedEngineRelease::HandBack { plan } => {
                assert_eq!(plan.go, GoMode::Time(800));
                assert_eq!(plan.fen, START);
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(
            assisted_release_action(false, false, false, false, false, false, "t", "e", START, &[]),
            AssistedEngineRelease::Kill {
                tab: "t".into(),
                engine_id: "e".into()
            }
        );
        assert_eq!(
            assisted_release_action(false, false, false, false, true, false, "t", "e", START, &[]),
            AssistedEngineRelease::Keep
        );
    }

    #[test]
    fn calculation_training_evaluates_lines_and_state() {
        let mut session = CalculationTrainingSession::new(START, None);
        assert_eq!(session.status, TrainingStatus::Ready);
        session.play_move(RawMove::normal("e2", "e4"));
        assert_eq!(
            session.status,
            TrainingStatus::PlayedFrozen {
                from: "e2".into(),
                to: "e4".into()
            }
        );
        session.set_peek(true);
        session.play_move(RawMove::normal("e7", "e5"));
        assert_eq!(
            session.status,
            TrainingStatus::Played {
                from: "e7".into(),
                to: "e5".into()
            }
        );
        let evaluated = session.evaluate();
        assert!(evaluated.all_legal);
        assert_eq!(evaluated.illegal_count, 0);
        assert_eq!(evaluated.entries.len(), 2);
        assert_eq!(evaluated.entries[0].san, "e4");
        assert_eq!(evaluated.entries[1].san, "e5");
        assert_eq!(session.current_real_fen(), evaluated.final_fen);
        assert_eq!(session.copy_line_text(), "1. e4 e5");
        assert_eq!(session.copy_line(), "1. e4 e5");
        assert_eq!(session.status, TrainingStatus::LineCopied);

        // Illegal move breaks following moves.
        let mut bad = CalculationTrainingSession::new(START, None);
        bad.push_raw(RawMove::normal("e2", "e5"));
        bad.push_raw(RawMove::normal("e7", "e5"));
        let evaluated = bad.evaluate();
        assert!(!evaluated.all_legal);
        assert_eq!(evaluated.illegal_count, 2);
        assert!(evaluated.entries[0].error.is_some());
        assert_eq!(
            evaluated.entries[1].error.as_ref().unwrap().key,
            "Calculation.Training.EarlierMoveIllegal"
        );
        let (status, notification) = bad.check_legality();
        assert_eq!(status, TrainingStatus::IllegalFound { count: 2 });
        assert!(!notification.unwrap().legal);

        // Cursor/retract/reset operations.
        let mut nav = CalculationTrainingSession::new(START, None);
        nav.play_move(RawMove::normal("e2", "e4"));
        nav.play_move(RawMove::normal("e7", "e5"));
        nav.step_back();
        assert_eq!(nav.cursor, 1);
        nav.step_forward();
        assert_eq!(nav.cursor, 2);
        nav.first();
        assert_eq!(nav.cursor, 0);
        nav.step_forward();
        nav.remove_last();
        assert_eq!(nav.raw_moves.len(), 0);
        assert_eq!(nav.status, TrainingStatus::MoveRetracted);
        nav.reset();
        assert_eq!(nav.status, TrainingStatus::Cleared);

        // Promotion flow and drop flow.
        let mut promo = CalculationTrainingSession::new("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", None);
        promo.propose_normal_move("a7", "a8");
        assert!(promo.pending_promotion.is_some());
        assert!(promo.raw_moves.is_empty());
        promo.confirm_promotion(Role::Rook);
        let evaluated = promo.evaluate();
        assert_eq!(evaluated.entries[0].san, "a8=R+");
        assert_eq!(evaluated.entries[0].uci, "a7a8r");

        let mut crazy = CalculationTrainingSession::new(
            "4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1",
            Some("Crazyhouse"),
        );
        crazy.set_drop_role(Some(Role::Queen));
        assert!(crazy.drop_on_square("d4"));
        let evaluated = crazy.evaluate();
        assert_eq!(evaluated.entries[0].san, "Q@d4");
        assert_eq!(evaluated.entries[0].uci, "Q@d4");

        // Antichess forced capture and all-promotion legality.
        let mut giveaway = CalculationTrainingSession::new(
            "4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1",
            Some("Antichess"),
        );
        giveaway.push_raw(RawMove::normal("e4", "d5"));
        giveaway.push_raw(RawMove::normal("e4", "e5"));
        let evaluated = giveaway.evaluate();
        assert!(evaluated.entries[0].legal);
        assert!(!evaluated.entries[1].legal);
        assert_eq!(evaluated.illegal_count, 1);
    }

    #[test]
    fn calculation_training_legal_dests_and_auto_shapes() {
        let mut session = CalculationTrainingSession::new(START, None);
        let dests = session.legal_destinations();
        assert!(dests.iter().any(|(from, to)| from == "e2" && to.contains(&"e4".to_owned())));
        session.play_move(RawMove::normal("e2", "e5"));
        let shapes = session.auto_shapes();
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0].brush, "blue");
        session.check_legality();
        let shapes = session.auto_shapes();
        assert_eq!(shapes[0].brush, "red");
        assert_eq!(session.check_legality().1.unwrap().title_key, "Calculation.Training.IllegalTitle");
    }
}
