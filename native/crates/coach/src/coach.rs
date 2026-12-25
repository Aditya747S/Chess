//! Pure coaching domain ported from v0.3.3 `src/utils/coach.ts` and
//! `src/components/coach/CoachController.tsx`.
//!
//! All user-facing text is returned as structured [`Message`] keys or typed
//! message enums, never as hardcoded prose.

use chess_core::shakmaty::attacks::{bishop_attacks, knight_attacks, rook_attacks};
use chess_core::{
    Board, Color, CoreError, GamePosition, Move, Role, Square, Variant,
};
use serde::{Deserialize, Serialize};

use crate::engines::{
    is_antichess_variant, parse_position, rules_from_variant,
};
use crate::i18n::Message;
use crate::model::{color_serde, role_serde, BoardShape, EngineLine, ShapePiece};
use crate::score::{
    format_score, get_cp_loss, get_win_chance, normalize_score, ScoreValue,
};

pub const COACH_SETTINGS_KEY: &str = "coach-settings-v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CoachSettings {
    pub enabled: bool,
    pub level: CoachLevel,
    /// Minimum evaluation loss (centipawns) that triggers a warning.
    pub threshold_cp: i32,
    pub show_popup: bool,
    pub play_sound: bool,
    pub dynamic_hints: bool,
    pub opening_hints: bool,
    pub show_threat: bool,
    pub show_threatened_squares: bool,
    pub show_spy: bool,
    pub show_plans: bool,
}

impl Default for CoachSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            level: CoachLevel::Balanced,
            threshold_cp: 50,
            show_popup: true,
            play_sound: true,
            dynamic_hints: false,
            opening_hints: false,
            show_threat: false,
            show_threatened_squares: false,
            show_spy: false,
            show_plans: false,
        }
    }
}

impl CoachSettings {
    pub const fn defaults() -> Self {
        Self {
            enabled: false,
            level: CoachLevel::Balanced,
            threshold_cp: 50,
            show_popup: true,
            play_sound: true,
            dynamic_hints: false,
            opening_hints: false,
            show_threat: false,
            show_threatened_squares: false,
            show_spy: false,
            show_plans: false,
        }
    }
}

pub const DEFAULT_COACH_SETTINGS: CoachSettings = CoachSettings::defaults();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoachLevel {
    Strict,
    #[default]
    Balanced,
    Relaxed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoachBlunderThreshold {
    pub inaccuracy_cp: i32,
    pub mistake_cp: i32,
    pub blunder_cp: i32,
    pub win_chance_loss: f64,
}

pub fn get_coach_thresholds(level: CoachLevel) -> CoachBlunderThreshold {
    match level {
        CoachLevel::Strict => CoachBlunderThreshold {
            inaccuracy_cp: 40,
            mistake_cp: 90,
            blunder_cp: 180,
            win_chance_loss: 6.0,
        },
        CoachLevel::Relaxed => CoachBlunderThreshold {
            inaccuracy_cp: 100,
            mistake_cp: 200,
            blunder_cp: 350,
            win_chance_loss: 15.0,
        },
        CoachLevel::Balanced => CoachBlunderThreshold {
            inaccuracy_cp: 60,
            mistake_cp: 130,
            blunder_cp: 250,
            win_chance_loss: 10.0,
        },
    }
}

pub fn thresholds_for_cp(threshold_cp: i32) -> CoachBlunderThreshold {
    let t = threshold_cp.max(1);
    CoachBlunderThreshold {
        inaccuracy_cp: t,
        mistake_cp: t * 2,
        blunder_cp: t * 4,
        win_chance_loss: (f64::from(t) / 10.0).max(5.0),
    }
}

pub const PIECE_VALUES: [(Role, i32); 6] = [
    (Role::Pawn, 1),
    (Role::Knight, 3),
    (Role::Bishop, 3),
    (Role::Rook, 5),
    (Role::Queen, 9),
    (Role::King, 0),
];

pub fn piece_value(role: Role) -> i32 {
    match role {
        Role::Pawn => 1,
        Role::Knight => 3,
        Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 0,
    }
}

pub fn material_balance(pos: &GamePosition, side: Color) -> i32 {
    pos.board()
        .iter()
        .map(|(_, piece)| {
            let value = piece_value(piece.role);
            if piece.color == side { value } else { -value }
        })
        .sum()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttackTarget {
    pub role: Role,
    pub square: String,
}

impl AttackTarget {
    pub fn message(&self) -> Message {
        Message::new("Coach.AttackTarget")
            .param("role", role_name(self.role))
            .param("square", self.square.clone())
    }
}

pub fn role_name(role: Role) -> &'static str {
    match role {
        Role::Pawn => "pawn",
        Role::Knight => "knight",
        Role::Bishop => "bishop",
        Role::Rook => "rook",
        Role::Queen => "queen",
        Role::King => "king",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReasonPart {
    DeliversCheckmate,
    CastlesKingside,
    CastlesQueenside,
    Drops {
        piece: Role,
        to: String,
    },
    Captures {
        role: Role,
    },
    Develops {
        piece: Role,
        to: String,
    },
    Moves {
        piece: Role,
        to: String,
    },
    PromotesTo {
        role: Role,
    },
    GivesCheck,
    Forks {
        targets: Vec<AttackTarget>,
    },
    Attacks {
        target: AttackTarget,
    },
    FightsForCenter,
    LeavesPieceUndefended,
}

impl ReasonPart {
    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        let message = match self {
            Self::DeliversCheckmate => Message::new("Coach.Reason.DeliversCheckmate"),
            Self::CastlesKingside => Message::new("Coach.Reason.CastlesKingside"),
            Self::CastlesQueenside => Message::new("Coach.Reason.CastlesQueenside"),
            Self::Drops { piece, to } => Message::new("Coach.Reason.Drops")
                .param("piece", role_name(*piece))
                .param("to", to.clone()),
            Self::Captures { role } => {
                Message::new("Coach.Reason.Captures").param("captured", role_name(*role))
            }
            Self::Develops { piece, to } => Message::new("Coach.Reason.Develops")
                .param("piece", role_name(*piece))
                .param("to", to.clone()),
            Self::Moves { piece, to } => Message::new("Coach.Reason.Moves")
                .param("piece", role_name(*piece))
                .param("to", to.clone()),
            Self::PromotesTo { role } => {
                Message::new("Coach.Reason.PromotesTo").param("promotion", role_name(*role))
            }
            Self::GivesCheck => Message::new("Coach.Reason.GivesCheck"),
            Self::Forks { targets } => {
                let joined = targets
                    .iter()
                    .map(|target| target.message().render(translate))
                    .collect::<Vec<_>>()
                    .join(" & ");
                Message::new("Coach.Reason.Forks").param("targets", joined)
            }
            Self::Attacks { target } => {
                Message::new("Coach.Reason.Attacks").param("target", target.message().render(translate))
            }
            Self::FightsForCenter => Message::new("Coach.Reason.FightsForCenter"),
            Self::LeavesPieceUndefended => Message::new("Coach.Reason.LeavesPieceUndefended"),
        };
        message.render(translate)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MoveReason {
    pub parts: Vec<ReasonPart>,
}

impl MoveReason {
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        self.parts
            .iter()
            .map(|part| part.render(translate))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveDescriptor {
    pub san: String,
    pub uci: String,
    pub from: String,
    pub to: String,
    pub piece: Role,
    pub is_capture: bool,
    pub captured_role: Option<Role>,
    pub is_check: bool,
    pub is_checkmate: bool,
    pub is_promotion: bool,
    pub promotion_role: Option<Role>,
    pub is_castling: bool,
    pub material_delta: i32,
    pub leaves_piece_hanging: bool,
    pub tags: Vec<&'static str>,
    pub reason: MoveReason,
}

pub(crate) fn count_attackers(pos: &GamePosition, square: Square, by_color: Color) -> u32 {
    let board = pos.board();
    board
        .attacks_to(square, by_color, board.occupied())
        .count() as u32
}

fn parse_square(text: &str) -> Option<Square> {
    if text.len() != 2 {
        return None;
    }
    text.parse::<Square>().ok()
}

/// v0.3.3 `describeMove` from `coach.ts`.
pub fn describe_move(pos: &GamePosition, mv: Move) -> MoveDescriptor {
    let san = pos.san(mv);
    let uci = pos.uci(mv);
    let is_drop = matches!(mv, Move::Put { .. });
    let (from_str, to_str) = if is_drop {
        let to = uci.get(2..4).unwrap_or("").to_owned();
        (to.clone(), to)
    } else {
        (
            uci.get(0..2).unwrap_or("").to_owned(),
            uci.get(2..4).unwrap_or("").to_owned(),
        )
    };
    let from_sq = parse_square(&from_str);
    let to_sq = parse_square(&to_str);
    let side = pos.turn();
    let opp = side.other();
    let piece = if is_drop {
        mv.role()
    } else {
        mv.from()
            .and_then(|sq| pos.role_at(sq))
            .unwrap_or(Role::Pawn)
    };
    let is_castling = san.starts_with("O-O");
    let target_piece = if is_drop {
        None
    } else {
        to_sq.and_then(|sq| pos.piece_at(sq))
    };
    let is_opponent_piece = target_piece
        .is_some_and(|target| target.color != side && !is_castling);
    let is_en_passant = piece == Role::Pawn
        && !is_drop
        && matches!(mv, Move::EnPassant { .. } | Move::Normal { capture: Some(_), .. })
            && matches!(mv, Move::EnPassant { .. });
    let is_capture = is_opponent_piece || is_en_passant;
    let captured_role = if is_opponent_piece {
        target_piece.map(|piece| piece.role)
    } else if is_en_passant {
        Some(Role::Pawn)
    } else {
        None
    };
    let is_promotion = !is_drop && mv.promotion().is_some();
    let promotion_role = if is_promotion { mv.promotion() } else { None };
    let material_before = material_balance(pos, side);

    let mut next = pos.clone();
    next.play_unchecked(mv);
    let is_check = next.is_check();
    let is_checkmate = next.is_checkmate();
    let material_after = material_balance(&next, side);
    let material_delta = material_after - material_before;

    let mut leaves_piece_hanging = false;
    let mut attacks_after: Vec<AttackTarget> = Vec::new();
    if !is_drop && !is_checkmate {
        if let Some(dest) = to_sq {
            let attackers = count_attackers(&next, dest, opp);
            let defenders = count_attackers(&next, dest, side);
            if attackers > 0 && defenders == 0 {
                leaves_piece_hanging = true;
            }
            let occupied = next.board().occupied();
            for index in 0..64u32 {
                let sq = Square::new(index);
                let Some(target) = next.piece_at(sq) else {
                    continue;
                };
                if target.color != opp {
                    continue;
                }
                let attacked = match piece {
                    Role::Knight => {
                        matches!(target.role, Role::Queen | Role::Rook | Role::Bishop | Role::Knight)
                            && knight_attacks(dest).contains(sq)
                    }
                    Role::Bishop => {
                        matches!(target.role, Role::Queen | Role::Rook | Role::Bishop | Role::Knight)
                            && bishop_attacks(dest, occupied).contains(sq)
                    }
                    Role::Rook => {
                        matches!(target.role, Role::Queen | Role::Rook | Role::Bishop | Role::Knight)
                            && rook_attacks(dest, occupied).contains(sq)
                    }
                    Role::Queen => {
                        matches!(target.role, Role::Queen | Role::Rook | Role::Bishop | Role::Knight)
                            && (bishop_attacks(dest, occupied).contains(sq)
                                || rook_attacks(dest, occupied).contains(sq))
                    }
                    _ => false,
                };
                if attacked {
                    attacks_after.push(AttackTarget {
                        role: target.role,
                        square: sq.to_string(),
                    });
                }
            }
        }
    }

    let (from_rank, to_file, to_rank) = if is_drop {
        (None, None, None)
    } else {
        let from_rank = from_sq.map(|sq| sq.rank().to_usize());
        let to_file = to_sq.map(|sq| sq.file().to_usize());
        let to_rank = to_sq.map(|sq| sq.rank().to_usize());
        (from_rank, to_file, to_rank)
    };
    let back_rank = if side.is_white() { 0 } else { 7 };
    let is_development = matches!(piece, Role::Knight | Role::Bishop)
        && from_rank == Some(back_rank)
        && to_rank.is_some_and(|rank| rank != back_rank);
    let controls_center = to_file.is_some_and(|file| (2..=5).contains(&file))
        && to_rank.is_some_and(|rank| (2..=5).contains(&rank));
    let is_fork = attacks_after.len() >= 2;

    let mut tags = Vec::new();
    if is_drop {
        tags.push("drop");
    }
    if is_checkmate {
        tags.push("checkmate");
    } else if is_check {
        tags.push("check");
    }
    if is_capture {
        tags.push("capture");
    }
    if is_fork {
        tags.push("fork");
    }
    if is_promotion {
        tags.push("promotion");
    }
    if is_castling {
        tags.push("castle");
    }
    if is_development {
        tags.push("develop");
    }
    if controls_center && !is_castling {
        tags.push("center");
    }
    if leaves_piece_hanging {
        tags.push("hanging");
    }

    let mut parts = Vec::new();
    if is_checkmate {
        parts.push(ReasonPart::DeliversCheckmate);
    } else {
        if is_castling {
            if san == "O-O" {
                parts.push(ReasonPart::CastlesKingside);
            } else {
                parts.push(ReasonPart::CastlesQueenside);
            }
        } else if is_drop {
            parts.push(ReasonPart::Drops {
                piece,
                to: to_str.clone(),
            });
        } else if is_capture {
            if let Some(role) = captured_role {
                parts.push(ReasonPart::Captures { role });
            }
        } else if is_development {
            parts.push(ReasonPart::Develops {
                piece,
                to: to_str.clone(),
            });
        } else {
            parts.push(ReasonPart::Moves {
                piece,
                to: to_str.clone(),
            });
        }
        if is_promotion {
            if let Some(role) = promotion_role {
                parts.push(ReasonPart::PromotesTo { role });
            }
        }
        if is_check {
            parts.push(ReasonPart::GivesCheck);
        }
        if is_fork {
            parts.push(ReasonPart::Forks {
                targets: attacks_after.iter().take(2).cloned().collect(),
            });
        } else if attacks_after.len() == 1 && !is_capture {
            parts.push(ReasonPart::Attacks {
                target: attacks_after[0].clone(),
            });
        }
        if controls_center && !is_castling && !is_capture && !is_fork {
            parts.push(ReasonPart::FightsForCenter);
        }
        if leaves_piece_hanging {
            parts.push(ReasonPart::LeavesPieceUndefended);
        }
    }

    MoveDescriptor {
        san,
        uci,
        from: from_str,
        to: to_str,
        piece,
        is_capture,
        captured_role,
        is_check,
        is_checkmate,
        is_promotion,
        promotion_role,
        is_castling,
        material_delta,
        leaves_piece_hanging,
        tags,
        reason: MoveReason { parts },
    }
}

/// Describes `mv` only when it is legal in `pos`.
pub fn try_describe_move(pos: &GamePosition, mv: Move) -> Option<MoveDescriptor> {
    pos.is_legal(mv).then(|| describe_move(pos, mv))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MoveQuality {
    Best,
    Good,
    Inaccuracy,
    Mistake,
    Blunder,
    Sacrifice,
}

impl MoveQuality {
    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::Best => "ExplainMoves.Quality.Best",
            Self::Good => "ExplainMoves.Quality.Good",
            Self::Inaccuracy => "ExplainMoves.Quality.Inaccuracy",
            Self::Mistake => "ExplainMoves.Quality.Mistake",
            Self::Blunder => "ExplainMoves.Quality.Blunder",
            Self::Sacrifice => "ExplainMoves.Quality.Sacrifice",
        }
    }

    pub const fn order(self) -> u8 {
        match self {
            Self::Best => 0,
            Self::Sacrifice => 1,
            Self::Good => 2,
            Self::Inaccuracy => 3,
            Self::Mistake => 4,
            Self::Blunder => 5,
        }
    }
}

/// `classifyMoveQuality` from `coach.ts`.
pub fn classify_move_quality(
    score: ScoreValue,
    best_score: ScoreValue,
    turn: Color,
    descriptor: Option<&MoveDescriptor>,
) -> MoveQuality {
    let best_cp = normalize_score(best_score, turn);
    let move_cp = normalize_score(score, turn);
    let cp_loss = (best_cp - move_cp).max(0);
    let win_diff = (get_win_chance(f64::from(best_cp)) - get_win_chance(f64::from(move_cp)))
        .max(0.0);
    if descriptor.is_some_and(|desc| desc.leaves_piece_hanging)
        && cp_loss <= 45
        && move_cp >= best_cp - 45
        && move_cp >= -100
    {
        return MoveQuality::Sacrifice;
    }
    if cp_loss <= 15 && win_diff <= 2.0 {
        return MoveQuality::Best;
    }
    if cp_loss <= 55 && win_diff <= 5.0 {
        return MoveQuality::Good;
    }
    if cp_loss <= 120 && win_diff <= 10.0 {
        return MoveQuality::Inaccuracy;
    }
    if cp_loss <= 250 && win_diff <= 20.0 {
        return MoveQuality::Mistake;
    }
    MoveQuality::Blunder
}

fn promotion_order(role: Option<Role>) -> u8 {
    match role {
        Some(Role::Queen) => 0,
        Some(Role::Rook) => 1,
        Some(Role::Bishop) => 2,
        Some(Role::Knight) => 3,
        Some(Role::King) => 4,
        Some(Role::Pawn) | None => 5,
    }
}

/// `listAllLegalMoves` from `coach.ts`: keeps queen promotions only for normal
/// chess (matching `chessgroundDests` + the TS loop) and all promotions for
/// Giveaway/Antichess; drops are appended after board moves.
pub fn list_all_legal_moves(pos: &GamePosition, variant: Option<&str>) -> Vec<Move> {
    let giveaway = is_antichess_variant(variant);
    let mut moves: Vec<Move> = pos
        .legal_moves()
        .iter()
        .copied()
        .filter(|mv| {
            if giveaway || matches!(mv, Move::Put { .. }) {
                return true;
            }
            let is_promotion = mv.promotion().is_some();
            !is_promotion || mv.promotion() == Some(Role::Queen)
        })
        .collect();
    moves.sort_by_key(|mv| {
        let promotion = promotion_order(mv.promotion());
        match mv {
            Move::Put { role, to } => {
                let role_order = promotion_order(Some(*role));
                (1u8, role_order, 0u8, to.to_usize() as u8)
            }
            _ => {
                let from = mv.from().map_or(255, |sq| sq.to_usize() as u8);
                let to = mv.to().to_usize() as u8;
                (0u8, from, to, promotion)
            }
        }
    });
    moves
}

pub fn list_move_descriptors(
    pos: &GamePosition,
    variant: Option<&str>,
) -> Vec<MoveDescriptor> {
    list_all_legal_moves(pos, variant)
        .into_iter()
        .map(|mv| describe_move(pos, mv))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThreatStatus {
    Hanging,
    Attacked,
    Defended,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreatenedSquareInfo {
    pub square: String,
    #[serde(with = "role_serde")]
    pub role: Role,
    #[serde(with = "color_serde")]
    pub color: Color,
    pub attackers: u32,
    pub defenders: u32,
    pub status: ThreatStatus,
}

pub fn get_threatened_squares(fen: &str, variant: Option<&str>) -> Vec<ThreatenedSquareInfo> {
    let Ok(pos) = parse_position(fen, variant) else {
        return Vec::new();
    };
    let mut results = Vec::new();
    let board = pos.board();
    for (sq, piece) in board.iter() {
        if piece.role == Role::King {
            continue;
        }
        let opp = piece.color.other();
        let attackers = count_attackers(&pos, sq, opp);
        if attackers == 0 {
            continue;
        }
        let defenders = count_attackers(&pos, sq, piece.color);
        let status = if defenders == 0 {
            ThreatStatus::Hanging
        } else if attackers > defenders {
            ThreatStatus::Attacked
        } else {
            ThreatStatus::Defended
        };
        results.push(ThreatenedSquareInfo {
            square: sq.to_string(),
            role: piece.role,
            color: piece.color,
            attackers,
            defenders,
            status,
        });
    }
    results
}

pub fn build_threatened_square_shapes(
    fen: &str,
    variant: Option<&str>,
) -> Vec<BoardShape> {
    get_threatened_squares(fen, variant)
        .into_iter()
        .map(|item| BoardShape {
            orig: item.square,
            dest: None,
            brush: match item.status {
                ThreatStatus::Hanging => "red",
                ThreatStatus::Attacked => "yellow",
                ThreatStatus::Defended => "green",
            }
            .to_owned(),
            piece: None,
        })
        .collect()
}

pub fn uci_to_shape(uci: &str, brush: &str) -> Option<BoardShape> {
    if uci.len() < 4 {
        return None;
    }
    if uci.as_bytes().get(1) == Some(&b'@') {
        return Some(BoardShape {
            orig: uci.get(2..4)?.to_owned(),
            dest: None,
            brush: brush.to_owned(),
            piece: None,
        });
    }
    Some(BoardShape {
        orig: uci.get(0..2)?.to_owned(),
        dest: Some(uci.get(2..4)?.to_owned()),
        brush: brush.to_owned(),
        piece: None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HintMode {
    Subtle,
    Broad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoachHintSource {
    Engine,
    Heuristic,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HintReason {
    SubtleMove { from: String },
    SubtleDrop { to: String },
    Broad {
        san: String,
        reason: MoveReason,
        heuristic: bool,
    },
}

impl HintReason {
    pub fn translation_key(&self) -> &'static str {
        match self {
            Self::SubtleMove { .. } => "Coach.Hint.SubtleMove",
            Self::SubtleDrop { .. } => "Coach.Hint.SubtleDrop",
            Self::Broad { .. } => "Coach.Hint.Broad",
        }
    }

    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        match self {
            Self::SubtleMove { from } => Message::new("Coach.Hint.SubtleMove")
                .param("from", from.clone())
                .render(translate),
            Self::SubtleDrop { to } => Message::new("Coach.Hint.SubtleDrop")
                .param("to", to.clone())
                .render(translate),
            Self::Broad {
                san,
                reason,
                heuristic,
            } => {
                let mut reason_text = reason.render(translate);
                if *heuristic {
                    let suffix = Message::new("Coach.Hint.Heuristic").render(translate);
                    if !reason_text.is_empty() {
                        reason_text.push(' ');
                    }
                    reason_text.push_str(&suffix);
                }
                Message::new("Coach.Hint.Broad")
                    .param("san", san.clone())
                    .param("reason", reason_text)
                    .render(translate)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoachHintResult {
    pub kind: HintMode,
    pub from: String,
    pub to: String,
    pub san: String,
    pub reason: HintReason,
    pub shapes: Vec<BoardShape>,
    pub source: CoachHintSource,
}

fn pick_heuristic_move(
    pos: &GamePosition,
    variant: Option<&str>,
) -> Option<MoveDescriptor> {
    let legal = list_all_legal_moves(pos, variant);
    if legal.is_empty() {
        return None;
    }
    let giveaway = is_antichess_variant(variant);
    let mut best: Option<(MoveDescriptor, i32)> = None;
    for mv in legal {
        let desc = describe_move(pos, mv);
        let mut score = 0i32;
        if giveaway {
            if desc.leaves_piece_hanging {
                score += 50;
            }
            if desc.is_capture {
                if let Some(role) = desc.captured_role {
                    score -= piece_value(role) * 10;
                }
            }
            if desc.is_promotion {
                score -= 20;
            }
            if desc.is_checkmate {
                score -= 10_000;
            }
        } else {
            if desc.is_checkmate {
                score += 10_000;
            }
            if desc.is_promotion {
                score += 90;
            }
            if desc.is_capture {
                if let Some(role) = desc.captured_role {
                    score += piece_value(role) * 12;
                }
            }
            if desc.is_check {
                score += 8;
            }
            if desc.is_castling {
                score += 6;
            }
            if desc.leaves_piece_hanging {
                score -= piece_value(desc.piece) * 10;
            }
        }
        if let Some(sq) = parse_square(&desc.to) {
            let file = sq.file().to_usize() as i32;
            let rank = sq.rank().to_usize() as i32;
            if (2..=5).contains(&file) && (2..=5).contains(&rank) {
                score += 2;
            }
        }
        if best.as_ref().is_none_or(|(_, best_score)| score > *best_score) {
            best = Some((desc, score));
        }
    }
    best.map(|(desc, _)| desc)
}

pub fn build_coach_hint(
    fen: &str,
    best_moves: Option<&[EngineLine]>,
    mode: HintMode,
    variant: Option<&str>,
) -> Option<CoachHintResult> {
    let pos = parse_position(fen, variant).ok()?;
    let top = best_moves.and_then(|lines| lines.first());
    let mut source = CoachHintSource::Heuristic;
    let mut from = String::new();
    let mut to = String::new();
    let mut san = String::new();
    let mut move_reason = MoveReason::default();
    if let Some(top) = top {
        if let Some(uci) = top.first_uci() {
            if uci.len() >= 4 {
                let raw_from = uci.get(0..2).unwrap_or("").to_owned();
                let raw_to = uci.get(2..4).unwrap_or("").to_owned();
                if let Ok(mv) = pos.parse_uci(uci) {
                    if pos.is_legal(mv) {
                        let desc = describe_move(&pos, mv);
                        from = desc.from.clone();
                        to = desc.to.clone();
                        san = desc.san.clone();
                        move_reason = desc.reason.clone();
                        source = CoachHintSource::Engine;
                    } else {
                        from = raw_from;
                        to = raw_to;
                    }
                } else {
                    from = raw_from;
                    to = raw_to;
                }
            }
        }
    }
    if from.is_empty() || to.is_empty() {
        let pick = pick_heuristic_move(&pos, variant)?;
        from = pick.from.clone();
        to = pick.to.clone();
        san = pick.san.clone();
        move_reason = pick.reason.clone();
        source = CoachHintSource::Heuristic;
    }
    let is_drop_hint = from == to;
    let mut shapes = Vec::new();
    if is_drop_hint {
        shapes.push(BoardShape {
            orig: to.clone(),
            dest: None,
            brush: if source == CoachHintSource::Engine { "green" } else { "blue" }.to_owned(),
            piece: None,
        });
    } else if mode == HintMode::Subtle {
        shapes.push(BoardShape {
            orig: from.clone(),
            dest: None,
            brush: "blue".to_owned(),
            piece: None,
        });
    } else {
        shapes.push(BoardShape {
            orig: from.clone(),
            dest: Some(to.clone()),
            brush: if source == CoachHintSource::Engine { "green" } else { "blue" }.to_owned(),
            piece: None,
        });
    }
    let reason = match mode {
        HintMode::Subtle => {
            if is_drop_hint {
                HintReason::SubtleDrop { to: to.clone() }
            } else {
                HintReason::SubtleMove { from: from.clone() }
            }
        }
        HintMode::Broad => HintReason::Broad {
            san: san.clone(),
            reason: move_reason,
            heuristic: source == CoachHintSource::Heuristic,
        },
    };
    Some(CoachHintResult {
        kind: mode,
        from,
        to,
        san,
        reason,
        shapes,
        source,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpyTarget {
    pub role: Role,
    pub square: String,
}

impl SpyTarget {
    fn message(&self) -> Message {
        Message::new("Coach.Spy.Target")
            .param("role", role_name(self.role))
            .param("square", self.square.clone())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpyMessage {
    ExpectedReply { reply: String },
    OpponentTargets { targets: Vec<SpyTarget> },
    NoThreat,
}

impl SpyMessage {
    pub fn translation_key(&self) -> &'static str {
        match self {
            Self::ExpectedReply { .. } => "Coach.Spy.ExpectedReply",
            Self::OpponentTargets { .. } => "Coach.Spy.OpponentTargets",
            Self::NoThreat => "Coach.Spy.NoThreat",
        }
    }

    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        match self {
            Self::ExpectedReply { reply } => Message::new("Coach.Spy.ExpectedReply")
                .param("reply", reply.clone())
                .render(translate),
            Self::OpponentTargets { targets } => {
                let joined = targets
                    .iter()
                    .map(|target| target.message().render(translate))
                    .collect::<Vec<_>>()
                    .join(", ");
                Message::new("Coach.Spy.OpponentTargets")
                    .param("targets", joined)
                    .render(translate)
            }
            Self::NoThreat => Message::new("Coach.Spy.NoThreat").render(translate),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpyOverlay {
    pub shapes: Vec<BoardShape>,
    pub message: SpyMessage,
}

pub fn build_spy_overlay(
    fen: &str,
    best_moves: Option<&[EngineLine]>,
    variant: Option<&str>,
) -> Option<SpyOverlay> {
    let pos = parse_position(fen, variant).ok()?;
    let top = best_moves.and_then(|lines| lines.first());
    if let Some(top) = top {
        if top.uci_moves.len() >= 2 {
            let reply_uci = &top.uci_moves[1];
            let reply_san = top
                .san_moves
                .get(1)
                .map(String::as_str)
                .unwrap_or(reply_uci.as_str());
            let shape = uci_to_shape(reply_uci, "yellow");
            return Some(SpyOverlay {
                shapes: shape.into_iter().collect(),
                message: SpyMessage::ExpectedReply {
                    reply: reply_san.to_owned(),
                },
            });
        }
    }
    let hanging: Vec<ThreatenedSquareInfo> = get_threatened_squares(fen, variant)
        .into_iter()
        .filter(|square| {
            square.color == pos.turn()
                && matches!(square.status, ThreatStatus::Hanging | ThreatStatus::Attacked)
        })
        .collect();
    if !hanging.is_empty() {
        let shapes = hanging
            .iter()
            .map(|square| BoardShape {
                orig: square.square.clone(),
                dest: None,
                brush: match square.status {
                    ThreatStatus::Hanging => "red",
                    _ => "yellow",
                }
                .to_owned(),
                piece: None,
            })
            .collect();
        let targets = hanging
            .iter()
            .map(|square| SpyTarget {
                role: square.role,
                square: square.square.clone(),
            })
            .collect();
        return Some(SpyOverlay {
            shapes,
            message: SpyMessage::OpponentTargets { targets },
        });
    }
    Some(SpyOverlay {
        shapes: Vec::new(),
        message: SpyMessage::NoThreat,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlansOverlay {
    pub shapes: Vec<BoardShape>,
    pub message: Message,
    /// Set for heuristic fallback plans so nested reason translation is not
    /// flattened to keys at construction time.
    pub hint: Option<HintReason>,
}

impl PlansOverlay {
    pub fn render_message(&self, translate: &dyn Fn(&Message) -> String) -> String {
        if self.message.key == "Coach.Plans.Heuristic" {
            if let Some(hint) = &self.hint {
                return Message::new("Coach.Plans.Heuristic")
                    .param("reason", hint.reason.render(translate))
                    .render(translate);
            }
        }
        self.message.render(translate)
    }
}

pub fn build_plans_overlay(
    fen: &str,
    best_moves: Option<&[EngineLine]>,
    variant: Option<&str>,
) -> PlansOverlay {
    let top = best_moves.and_then(|lines| lines.first());
    if let Some(top) = top {
        if !top.uci_moves.is_empty() {
            let mut shapes = Vec::new();
            for (index, uci) in top.uci_moves.iter().take(3).enumerate() {
                let brush = match index {
                    0 => "green",
                    1 => "blue",
                    _ => "yellow",
                };
                if let Some(shape) = uci_to_shape(uci, brush) {
                    shapes.push(shape);
                }
            }
            let line = top
                .san_moves
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            return PlansOverlay {
                shapes,
                message: Message::new("Coach.Plans.Engine").param("line", line),
                hint: None,
            };
        }
    }
    if let Some(hint) = build_coach_hint(fen, None, HintMode::Broad, variant) {
        let reason_key_only = hint.reason.render(&|m| m.key.clone());
        return PlansOverlay {
            shapes: hint.shapes,
            message: Message::new("Coach.Plans.Heuristic").param("reason", reason_key_only),
            hint: Some(hint.reason),
        };
    }
    PlansOverlay {
        shapes: Vec::new(),
        message: Message::new("Coach.Plans.None"),
        hint: None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoachWatchSeverity {
    Inaccuracy,
    Mistake,
    Blunder,
}

impl CoachWatchSeverity {
    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::Inaccuracy => "Coach.Inaccuracy",
            Self::Mistake => "Annotate.Mistake",
            Self::Blunder => "Annotate.Blunder",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoachWatchResult {
    pub should_alert: bool,
    pub severity: Option<CoachWatchSeverity>,
    pub cp_loss: i32,
    pub win_chance_loss: f64,
    pub message: Message,
}

pub fn evaluate_coach_watch(
    prev_score: ScoreValue,
    next_score: ScoreValue,
    moved_color: Color,
    played_san: &str,
    best_san: Option<&str>,
    threshold_cp: i32,
) -> CoachWatchResult {
    let thresholds = thresholds_for_cp(threshold_cp);
    let cp_loss = get_cp_loss(prev_score, next_score, moved_color);
    let prev_cp = normalize_score(prev_score, moved_color);
    let next_cp = normalize_score(next_score, moved_color);
    let win_chance_loss =
        (get_win_chance(f64::from(prev_cp)) - get_win_chance(f64::from(next_cp))).max(0.0);

    let severity = if cp_loss >= thresholds.blunder_cp
        || win_chance_loss >= thresholds.win_chance_loss * 2.0
    {
        Some(CoachWatchSeverity::Blunder)
    } else if cp_loss >= thresholds.mistake_cp || win_chance_loss >= thresholds.win_chance_loss {
        Some(CoachWatchSeverity::Mistake)
    } else if cp_loss >= thresholds.inaccuracy_cp {
        Some(CoachWatchSeverity::Inaccuracy)
    } else {
        None
    };

    let Some(severity) = severity else {
        return CoachWatchResult {
            should_alert: false,
            severity: None,
            cp_loss,
            win_chance_loss,
            message: Message::new("Coach.Watch.Ok"),
        };
    };

    let mut message = Message::new("Coach.Watch.Alert")
        .param("severity", severity.translation_key())
        .param("played", played_san)
        .param("loss", format!("{:.2}", f64::from(cp_loss) / 100.0));
    if let Some(best) = best_san {
        if best != played_san {
            message = message.param("best", best);
        }
    }
    CoachWatchResult {
        should_alert: true,
        severity: Some(severity),
        cp_loss,
        win_chance_loss,
        message,
    }
}

pub fn get_attack_count(fen: &str, square: &str, by_color: Color, variant: Option<&str>) -> u32 {
    let Ok(pos) = parse_position(fen, variant) else {
        return 0;
    };
    let Some(square) = parse_square(square) else {
        return 0;
    };
    count_attackers(&pos, square, by_color)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssistedRating {
    Green,
    Yellow,
    Red,
}

impl AssistedRating {
    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::Green => "Calculation.Rating.Strong",
            Self::Yellow => "Calculation.Rating.Playable",
            Self::Red => "Calculation.Rating.Risky",
        }
    }
}

/// Backwards-compatible name matching the JavaScript `MoveRating` type.
pub type MoveRating = AssistedRating;

#[derive(Clone, Debug, PartialEq)]
pub struct AssistedMove {
    pub dest: String,
    pub san: String,
    pub rating: AssistedRating,
    pub reason: MoveReason,
    pub note: Option<Message>,
}

pub fn compute_assisted_calculation(
    fen: &str,
    from_square: &str,
    best_moves: Option<&[EngineLine]>,
    variant: Option<&str>,
) -> Vec<AssistedMove> {
    let Ok(pos) = parse_position(fen, variant) else {
        return Vec::new();
    };
    if from_square.len() != 2 {
        return Vec::new();
    }
    let Some(from_sq) = parse_square(from_square) else {
        return Vec::new();
    };
    let legal: Vec<Move> = list_all_legal_moves(&pos, variant)
        .into_iter()
        .filter(|mv| mv.from() == Some(from_sq))
        .collect();
    if legal.is_empty() {
        return Vec::new();
    }
    let giveaway = is_antichess_variant(variant);
    let mut engine_score_by_uci: std::collections::BTreeMap<String, i32> =
        std::collections::BTreeMap::new();
    let mut best_engine_cp = i32::MIN;
    if let Some(lines) = best_moves {
        for line in lines {
            let Some(uci) = line.first_uci() else {
                continue;
            };
            let cp = normalize_score(line.score, pos.turn());
            let key = uci.get(0..4).unwrap_or(uci).to_owned();
            engine_score_by_uci.entry(key).or_insert(cp);
            if cp > best_engine_cp {
                best_engine_cp = cp;
            }
        }
    }

    legal
        .into_iter()
        .map(|mv| {
            let desc = describe_move(&pos, mv);
            let key = desc.uci.get(0..4).unwrap_or(&desc.uci).to_owned();
            if let Some(engine_cp) = engine_score_by_uci.get(&key).copied() {
                if best_engine_cp > i32::MIN {
                    let loss = best_engine_cp - engine_cp;
                    let rating = if loss <= 45 {
                        AssistedRating::Green
                    } else if loss <= 150 {
                        AssistedRating::Yellow
                    } else {
                        AssistedRating::Red
                    };
                    return AssistedMove {
                        dest: desc.to.clone(),
                        san: desc.san.clone(),
                        rating,
                        reason: desc.reason.clone(),
                        note: None,
                    };
                }
            }
            if giveaway {
                let rating = if desc.leaves_piece_hanging {
                    AssistedRating::Green
                } else if desc.is_capture {
                    AssistedRating::Red
                } else {
                    AssistedRating::Yellow
                };
                return AssistedMove {
                    dest: desc.to.clone(),
                    san: desc.san.clone(),
                    rating,
                    reason: desc.reason.clone(),
                    note: Some(Message::new("Coach.Assisted.GiveawayHint")),
                };
            }
            if desc.is_checkmate {
                return AssistedMove {
                    dest: desc.to,
                    san: desc.san,
                    rating: AssistedRating::Green,
                    reason: desc.reason,
                    note: None,
                };
            }
            let captured_val = desc.captured_role.map(piece_value).unwrap_or(0);
            let moved_val = piece_value(desc.piece);
            if desc.is_capture && captured_val > moved_val {
                return AssistedMove {
                    dest: desc.to,
                    san: desc.san,
                    rating: AssistedRating::Green,
                    reason: desc.reason,
                    note: None,
                };
            }
            if desc.leaves_piece_hanging {
                return AssistedMove {
                    dest: desc.to,
                    san: desc.san,
                    rating: AssistedRating::Red,
                    reason: desc.reason,
                    note: None,
                };
            }
            if desc.is_capture
                || desc.is_check
                || desc.is_castling
                || desc.tags.contains(&"fork")
                || desc.tags.contains(&"develop")
                || desc.tags.contains(&"center")
            {
                return AssistedMove {
                    dest: desc.to,
                    san: desc.san,
                    rating: AssistedRating::Green,
                    reason: desc.reason,
                    note: None,
                };
            }
            AssistedMove {
                dest: desc.to,
                san: desc.san,
                rating: AssistedRating::Yellow,
                reason: desc.reason,
                note: None,
            }
        })
        .collect()
}

/// Pure coach session state machine for the v0.3.3 CoachController behavior.
/// It tracks settings, the last evaluated position/move, popup visibility, and
/// produces overlay/watch decisions without side effects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoachSession {
    pub settings: CoachSettings,
    pub last_fen: Option<String>,
    pub last_move_uci: Option<String>,
    pub popup_open: bool,
    pub hint_mode: Option<HintMode>,
}

impl Default for CoachSession {
    fn default() -> Self {
        Self {
            settings: CoachSettings::default(),
            last_fen: None,
            last_move_uci: None,
            popup_open: false,
            hint_mode: None,
        }
    }
}

impl CoachSession {
    pub fn new(settings: CoachSettings) -> Self {
        Self {
            settings,
            ..Self::default()
        }
    }

    pub fn set_settings(&mut self, settings: CoachSettings) {
        self.settings = settings;
        if !self.settings.enabled {
            self.popup_open = false;
            self.hint_mode = None;
        }
    }

    pub fn dismiss_popup(&mut self) {
        self.popup_open = false;
    }

    pub fn clear_position(&mut self) {
        self.last_fen = None;
        self.last_move_uci = None;
        self.popup_open = false;
        self.hint_mode = None;
    }

    /// Record a move being evaluated. Returns false when the same FEN+move was
    /// already evaluated (dedupe guard, matching controller effect guards).
    pub fn begin_evaluation(&mut self, fen: &str, move_uci: &str) -> bool {
        if self.last_fen.as_deref() == Some(fen)
            && self.last_move_uci.as_deref() == Some(move_uci)
        {
            return false;
        }
        self.last_fen = Some(fen.to_owned());
        self.last_move_uci = Some(move_uci.to_owned());
        true
    }

    pub fn should_show_watch(&self) -> bool {
        self.settings.enabled && self.settings.show_popup
    }

    pub fn should_play_sound(&self) -> bool {
        self.settings.enabled && self.settings.play_sound
    }

    pub fn apply_watch_result(&mut self, result: &CoachWatchResult) {
        self.popup_open = self.should_show_watch() && result.should_alert;
    }
}
