//! Pure interactive board model. Rules come from `chess_core::GamePosition`;
//! this module only caches per-position move data, tracks selection/drag,
//! promotion, premoves, pockets and annotations, and maps pointer input to
//! legal `Move`s. No GPUI dependency and no per-frame allocations.

use chess_core::shakmaty::attacks;
use chess_core::{
    Bitboard, ByColor, ByRole, CastlingSide, Color, GameOutcome, GamePosition, Move,
    MoveList, Piece, Position, Role, Square, Variant,
};
use chess_core::shakmaty::{File, Rank};

use super::animation::{
    AnimationPlan, AnimationSettings, ExplosionState,
    compute_plan as compute_animation_plan,
};
use super::editing::EditBoard;
use super::geometry::BoardGeometry;
use super::material::{MaterialDiff, MaterialDisplayMode, MaterialRow};
use super::shapes::{Brush, Modifiers, Shape, ShapeList, MAX_OVERLAY_SHAPES, MAX_USER_SHAPES};

/// Squares on the board (kept as a named constant for square-indexed arrays).
pub const BOARD_SQUARES: usize = 64;

/// Roles offered by the promotion picker (king only in Antichess).
pub const PROMOTION_ROLES: [Role; 5] = [
    Role::Queen,
    Role::Knight,
    Role::Rook,
    Role::Bishop,
    Role::King,
];

/// Crazyhouse hand order shown in the pocket rail.
pub const POCKET_ROLES: [Role; 5] = [
    Role::Queen,
    Role::Rook,
    Role::Bishop,
    Role::Knight,
    Role::Pawn,
];

/// Which side(s) the board accepts moves for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Movable {
    #[default]
    Turn,
    White,
    Black,
    Both,
    None,
}

impl Movable {
    pub const fn allows_color(self, color: Color) -> bool {
        match self {
            Self::Turn | Self::Both => true,
            Self::White => color.is_white(),
            Self::Black => color.is_black(),
            Self::None => false,
        }
    }
}

/// Pointer interaction style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    ClickOnly,
    DragOnly,
    #[default]
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Right,
}

/// Coordinate label style matching the old app's `showCoordinates` setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoordinateStyle {
    Off,
    #[default]
    Inside,
    /// Labels on every square (`coordinatesOnSquares` / "all").
    InsideAll,
    Outside,
}

/// Per-view preferences. Copy and cheap to compare/replace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardOptions {
    pub movable: Movable,
    pub player: Option<Color>,
    pub input: InputMode,
    pub premoves: bool,
    pub auto_promote: bool,
    /// Preferred auto-promotion role (queen/rook/bishop/knight; king allowed in antichess).
    pub promotion_preference: Role,
    pub show_legal: bool,
    pub highlight_last: bool,
    pub show_check: bool,
    pub coordinates: CoordinateStyle,
    pub erase_annotations_on_click: bool,
    pub interactive: bool,
    /// Free-placement Position Setup mode (`EditingCard`/`PiecesGrid`).
    pub editing: bool,
    /// Clicking an engine/overlay arrow plays its move (Fast board behaviour).
    pub click_arrows: bool,
    /// Restrict legal destinations to the en-passant capture when available.
    pub force_en_passant: bool,
    /// Persisted `piece-animation` speed plus board/editor override.
    pub animation: AnimationSettings,
    /// Wheel over the board emits next/previous move (`board-scroll` atom).
    pub scroll_through_moves: bool,
    /// Screen-level move gate (e.g. `disableVariations && children` in
    /// Board.tsx): pieces can still be selected but no move is accepted.
    pub allow_moves: bool,
}

impl Default for BoardOptions {
    fn default() -> Self {
        Self {
            movable: Movable::Turn,
            player: None,
            input: InputMode::Both,
            premoves: false,
            auto_promote: true,
            promotion_preference: Role::Queen,
            show_legal: true,
            highlight_last: true,
            show_check: true,
            coordinates: CoordinateStyle::Off,
            erase_annotations_on_click: false,
            interactive: true,
            editing: false,
            click_arrows: true,
            force_en_passant: false,
            animation: AnimationSettings::default(),
            scroll_through_moves: true,
            allow_moves: true,
        }
    }
}

/// Active drag gesture (piece is lifted from `from`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragState {
    pub from: Square,
    pub piece: Piece,
    pub moved: bool,
}

/// A move waiting for the player to pick a promotion piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromotionState {
    pub from: Square,
    pub to: Square,
    pub color: Color,
}

/// Ordered promotion choices (already oriented/reversed for the board).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromotionRoles {
    roles: [Role; 5],
    len: u8,
}

impl PromotionRoles {
    pub fn as_slice(&self) -> &[Role] {
        &self.roles[..self.len as usize]
    }

    pub fn len(&self) -> usize {
        self.len as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn contains(&self, role: Role) -> bool {
        self.as_slice().contains(&role)
    }
}

/// A single queued premove (from -> to). One slot mirrors the original app's
/// single-premove chessground configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Premove {
    pub from: Square,
    pub to: Square,
}

/// Last-move highlight data. Drops have no `from`; Chess960 castling records
/// both the king and the rook squares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastMove {
    pub from: Option<Square>,
    pub to: Square,
    pub rook_from: Option<Square>,
    pub rook_to: Option<Square>,
}

impl LastMove {
    pub fn from_move(mv: Move) -> Self {
        match mv {
            Move::Normal { from, to, .. } | Move::EnPassant { from, to } => Self {
                from: Some(from),
                to,
                rook_from: None,
                rook_to: None,
            },
            Move::Put { to, .. } => Self {
                from: None,
                to,
                rook_from: None,
                rook_to: None,
            },
            Move::Castle { king, rook } => {
                let side = CastlingSide::from_king_side(rook.file() > king.file());
                let color = if king.rank() == Rank::First {
                    Color::White
                } else {
                    Color::Black
                };
                Self {
                    from: Some(king),
                    to: side.king_to(color),
                    rook_from: Some(rook),
                    rook_to: Some(side.rook_to(color)),
                }
            }
        }
    }

    pub fn contains(&self, square: Square) -> bool {
        self.from == Some(square)
            || self.to == square
            || self.rook_from == Some(square)
            || self.rook_to == Some(square)
    }

    pub fn squares(&self) -> [Option<Square>; 4] {
        [self.from, Some(self.to), self.rook_from, self.rook_to]
    }
}

/// The target square on the board for a move: castling is entered on the
/// king's destination (g/c) or on the rook's square (Chess960/king-takes-rook).
pub fn board_target(mv: Move) -> Square {
    match mv {
        Move::Castle { king, rook } => {
            let side = CastlingSide::from_king_side(rook.file() > king.file());
            let color = if king.rank() == Rank::First {
                Color::White
            } else {
                Color::Black
            };
            side.king_to(color)
        }
        _ => mv.to(),
    }
}

/// Where the castling rook lands, for a castling move.
pub fn castle_rook_to(mv: Move) -> Option<Square> {
    match mv {
        Move::Castle { king, rook } => {
            let side = CastlingSide::from_king_side(rook.file() > king.file());
            let color = if king.rank() == Rank::First {
                Color::White
            } else {
                Color::Black
            };
            Some(side.rook_to(color))
        }
        _ => None,
    }
}

/// Whether `to` selects this move. Castling accepts both the king destination
/// and dropping the king on its rook.
pub fn makes_move(mv: Move, to: Square) -> bool {
    board_target(mv) == to || matches!(mv, Move::Castle { rook, .. } if rook == to)
}

/// Prefers an ordinary king step when its destination could also mean castling.
pub fn unambiguous_target(mv: Move, to: Square, legal: &MoveList) -> bool {
    if !makes_move(mv, to) {
        return false;
    }
    match mv {
        Move::Castle { rook, .. } if rook != to => !legal.iter().any(|other| {
            other.from() == mv.from() && !other.is_castle() && other.to() == to
        }),
        _ => true,
    }
}

/// Premoves assume a piece moves as if the board were otherwise empty, because
/// the opponent's reply may vacate or block squares first.
pub fn premove_targets(pos: &GamePosition, from: Square) -> Bitboard {
    let Some(piece) = pos.piece_at(from) else {
        return Bitboard::EMPTY;
    };
    let empty = Bitboard::EMPTY;
    let mut targets = match piece.role {
        Role::Pawn => {
            let mut squares = attacks::pawn_attacks(piece.color, from);
            let forward: i32 = if piece.color.is_white() { 8 } else { -8 };
            if let Some(one) = from.offset(forward) {
                squares.add(one);
                let start_rank = if piece.color.is_white() {
                    Rank::Second
                } else {
                    Rank::Seventh
                };
                if from.rank() == start_rank
                    && let Some(two) = from.offset(forward * 2)
                {
                    squares.add(two);
                }
            }
            squares
        }
        Role::Knight => attacks::knight_attacks(from),
        Role::Bishop => attacks::bishop_attacks(from, empty),
        Role::Rook => attacks::rook_attacks(from, empty),
        Role::Queen => attacks::queen_attacks(from, empty),
        Role::King => {
            let mut squares = attacks::king_attacks(from);
            let castles = pos.as_position().castles();
            if pos.board().king_of(piece.color) == Some(from) {
                for side in CastlingSide::ALL {
                    if castles.has(piece.color, side)
                        && let Some(rook) = castles.rook(piece.color, side)
                    {
                        squares.add(side.king_to(piece.color));
                        squares.add(rook);
                    }
                }
            }
            squares
        }
    };
    targets.discard(from);
    targets
}

/// Resolves a queued premove in `pos` once it is the player's turn again:
/// prefers the queen promotion, accepts castling via either target square.
pub fn premove_move(pos: &GamePosition, from: Square, to: Square) -> Option<Move> {
    let legal = pos.legal_moves();
    let mut first = None;
    let mut queen = None;
    for mv in legal.iter().copied() {
        if mv.from() != Some(from) || !unambiguous_target(mv, to, &legal) {
            continue;
        }
        if mv.promotion() == Some(Role::Queen) {
            queen = Some(mv);
        }
        if first.is_none() {
            first = Some(mv);
        }
    }
    queen.or(first)
}

/// Whether premoves are supported for this variant. Standard and Chess960
/// follow empty-board piece movement + castling; variant-specific state
/// (pockets, check counters, racing rules) is left to real moves.
pub const fn supports_premoves(variant: Variant) -> bool {
    matches!(variant, Variant::Standard | Variant::Chess960)
}

/// The 3x3 blast radius of an Atomic capture, clipped to the board.
pub fn atomic_blast_squares(square: Square) -> Bitboard {
    let file = square.file().to_u32() as i32;
    let rank = square.rank().to_u32() as i32;
    let mut blast = Bitboard::EMPTY;
    let mut df = -1;
    while df <= 1 {
        let mut dr = -1;
        while dr <= 1 {
            let f = file + df;
            let r = rank + dr;
            if (0..8).contains(&f) && (0..8).contains(&r) {
                blast.add(Square::from_coords(File::new(f as u32), Rank::new(r as u32)));
            }
            dr += 1;
        }
        df += 1;
    }
    blast
}

/// Blast squares for a move in Atomic, or empty when the move does not capture.
pub fn atomic_blast_for_move(pos: &GamePosition, mv: Move) -> Bitboard {
    if pos.variant() == Variant::Atomic && mv.is_capture() {
        atomic_blast_squares(board_target(mv))
    } else {
        Bitboard::EMPTY
    }
}

/// Variant goal squares: KOTH centre or Racing Kings eighth rank.
pub fn variant_goal_squares(variant: Variant) -> Bitboard {
    match variant {
        Variant::KingOfTheHill => Bitboard::CENTER,
        Variant::RacingKings => Bitboard::from_rank(Rank::Eighth),
        _ => Bitboard::EMPTY,
    }
}

#[derive(Clone, Copy, Debug)]
struct RightDrag {
    from: Square,
    brush: Brush,
}

/// Cached per-position data. Rebuilt only when the position changes.
struct PositionCache {
    pieces: [Option<Piece>; BOARD_SQUARES],
    legal: MoveList,
    dest_masks: [u64; BOARD_SQUARES],
    promo_masks: [u64; BOARD_SQUARES],
    check: Option<Square>,
}

impl PositionCache {
    fn build(pos: &GamePosition) -> Self {
        let mut pieces = [None; BOARD_SQUARES];
        for index in 0..BOARD_SQUARES {
            let square = Square::new(index as u32);
            pieces[index] = pos.piece_at(square);
        }
        let legal = pos.legal_moves();
        let mut dest_masks = [0u64; BOARD_SQUARES];
        let mut promo_masks = [0u64; BOARD_SQUARES];
        for mv in legal.iter().copied() {
            let Some(from) = mv.from() else {
                continue;
            };
            let from_index = from.to_u32() as usize;
            let target = board_target(mv);
            dest_masks[from_index] |= 1u64 << target.to_u32();
            if let Move::Castle { rook, .. } = mv {
                dest_masks[from_index] |= 1u64 << rook.to_u32();
            }
            if mv.promotion().is_some() {
                promo_masks[from_index] |= 1u64 << target.to_u32();
            }
        }
        let check = if pos.variant() != Variant::Antichess && pos.is_check() {
            pos.board().king_of(pos.turn())
        } else {
            None
        };
        Self {
            pieces,
            legal,
            dest_masks,
            promo_masks,
            check,
        }
    }
}

/// Pure board state. Holds the position, cached rules, interaction state and
/// bounded annotations. Interaction methods return a `Move` (or open
/// `promotion`) for the owner to play; they never mutate history themselves.
pub struct BoardModel {
    pos: GamePosition,
    orientation: super::geometry::Orientation,
    options: BoardOptions,
    cache: PositionCache,
    selected: Option<Square>,
    active_dests: u64,
    drag: Option<DragState>,
    drag_ctrl: bool,
    promotion: Option<PromotionState>,
    selected_drop: Option<Role>,
    premove: Option<Premove>,
    last_move: Option<LastMove>,
    right_drag: Option<RightDrag>,
    user_shapes: ShapeList<MAX_USER_SHAPES>,
    overlay_shapes: ShapeList<MAX_OVERLAY_SHAPES>,
    editing: Option<EditBoard>,
    edit_revision: u64,
    animation: AnimationPlan,
    animation_serial: u64,
    explosion: Option<ExplosionState>,
}

impl BoardModel {
    pub fn new(pos: GamePosition) -> Self {
        let cache = PositionCache::build(&pos);
        Self {
            pos,
            orientation: super::geometry::Orientation::White,
            options: BoardOptions::default(),
            cache,
            selected: None,
            active_dests: 0,
            drag: None,
            drag_ctrl: false,
            promotion: None,
            selected_drop: None,
            premove: None,
            last_move: None,
            right_drag: None,
            user_shapes: ShapeList::new(),
            overlay_shapes: ShapeList::new(),
            editing: None,
            edit_revision: 0,
            animation: AnimationPlan::empty(),
            animation_serial: 0,
            explosion: None,
        }
    }

    pub fn position(&self) -> &GamePosition {
        &self.pos
    }

    pub fn variant(&self) -> Variant {
        self.pos.variant()
    }

    pub fn turn(&self) -> Color {
        self.pos.turn()
    }

    pub fn orientation(&self) -> super::geometry::Orientation {
        self.orientation
    }

    pub fn set_orientation(&mut self, orientation: super::geometry::Orientation) {
        self.orientation = orientation;
        self.right_drag = None;
    }

    pub fn flip(&mut self) {
        self.orientation = self.orientation.flip();
    }

    pub fn is_flipped(&self) -> bool {
        self.orientation.is_flipped()
    }

    pub fn options(&self) -> BoardOptions {
        self.options
    }

    pub fn set_options(&mut self, options: BoardOptions) {
        let was_editing = self.editing.is_some();
        let place_piece = self.editing.as_ref().and_then(|edit| edit.place_piece());
        self.options = options;
        if options.editing && !was_editing {
            let mut edit = EditBoard::from_position(&self.pos);
            edit.set_place_piece(place_piece);
            self.editing = Some(edit);
        } else if !options.editing && was_editing {
            self.editing = None;
        }
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.promotion = None;
        self.selected_drop = None;
        self.right_drag = None;
        if !options.premoves {
            self.premove = None;
        }
        if options.animation.effective_duration_ms(options.editing) == 0 {
            self.animation.clear();
        }
        self.refresh_active_dests();
    }

    pub fn piece_at(&self, square: Square) -> Option<Piece> {
        if let Some(edit) = &self.editing {
            edit.piece_at(square)
        } else {
            self.cache.pieces[square.to_u32() as usize]
        }
    }

    pub fn pieces(&self) -> &[Option<Piece>; BOARD_SQUARES] {
        &self.cache.pieces
    }

    /// Piece currently displayed for `square` (edit board in Position Setup,
    /// cached position otherwise).
    pub fn display_piece_at(&self, square: Square) -> Option<Piece> {
        self.piece_at(square)
    }

    pub fn legal_moves(&self) -> &MoveList {
        &self.cache.legal
    }

    pub fn check_square(&self) -> Option<Square> {
        self.cache.check
    }

    pub fn is_check(&self) -> bool {
        self.pos.is_check()
    }

    pub fn is_checkmate(&self) -> bool {
        self.pos.is_checkmate()
    }

    pub fn outcome(&self) -> GameOutcome {
        self.pos.outcome()
    }

    pub fn is_game_over(&self) -> bool {
        self.pos.outcome().is_over()
    }

    /// Bitmask of legal destinations for `from`, including Chess960 castling
    /// king and rook destinations. Applies forced en passant when enabled.
    pub fn dest_mask(&self, from: Square) -> u64 {
        if self.options.force_en_passant
            && let Some(ep_square) = self.pos.as_dyn().legal_ep_square()
        {
            let mask = self.cache.dest_masks[from.to_u32() as usize];
            let ep_bit = 1u64 << ep_square.to_u32();
            return if mask & ep_bit != 0 { ep_bit } else { 0 };
        }
        self.cache.dest_masks[from.to_u32() as usize]
    }

    pub fn dests_from(&self, from: Square) -> Bitboard {
        Bitboard(self.dest_mask(from))
    }

    pub fn promotion_mask(&self, from: Square) -> u64 {
        self.cache.promo_masks[from.to_u32() as usize]
    }

    /// Destinations to draw/accept for the current selection, premove or drop.
    pub fn active_dests(&self) -> u64 {
        self.active_dests
    }

    pub fn selected(&self) -> Option<Square> {
        self.selected
    }

    pub fn drag(&self) -> Option<DragState> {
        self.drag
    }

    pub fn promotion(&self) -> Option<PromotionState> {
        self.promotion
    }

    pub fn selected_drop(&self) -> Option<Role> {
        self.selected_drop
    }

    pub fn premove(&self) -> Option<Premove> {
        self.premove
    }

    pub fn last_move(&self) -> Option<LastMove> {
        self.last_move
    }

    pub fn last_move_highlighted(&self) -> Option<LastMove> {
        (self.options.highlight_last && !self.options.editing)
            .then_some(self.last_move)
            .flatten()
    }

    pub fn animation_plan(&self) -> &AnimationPlan {
        &self.animation
    }

    pub fn animation_serial(&self) -> u64 {
        self.animation_serial
    }

    pub fn animation_duration_ms(&self) -> u32 {
        self.options.animation.effective_duration_ms(self.options.editing)
    }

    pub fn clear_animation(&mut self) {
        self.animation.clear();
    }

    pub fn explosion(&self) -> Option<ExplosionState> {
        self.explosion
    }

    pub fn explode(&mut self, squares: Bitboard) {
        if squares.any() {
            self.explosion = Some(ExplosionState::new(squares));
        }
    }

    pub fn advance_explosion(&mut self) -> bool {
        let Some(explosion) = &mut self.explosion else {
            return false;
        };
        if explosion.advance() {
            true
        } else {
            self.explosion = None;
            false
        }
    }

    pub fn clear_explosion(&mut self) {
        self.explosion = None;
    }

    /// True while free-placement Position Setup editing is active.
    pub fn is_editing(&self) -> bool {
        self.editing.is_some()
    }

    pub fn edit_board(&self) -> Option<&EditBoard> {
        self.editing.as_ref()
    }

    /// Counter incremented whenever an edit changes board/pockets; the GPUI
    /// view compares it to emit `PositionEdited`.
    pub fn edit_revision(&self) -> u64 {
        self.edit_revision
    }

    pub fn edit_place_piece(&self) -> Option<Piece> {
        self.editing.as_ref().and_then(|edit| edit.place_piece())
    }

    pub fn select_edit_piece(&mut self, piece: Option<Piece>) -> bool {
        let Some(edit) = &mut self.editing else {
            return false;
        };
        edit.set_place_piece(piece);
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.refresh_active_dests();
        true
    }

    pub fn toggle_edit_piece(&mut self, piece: Piece) -> bool {
        let Some(edit) = &mut self.editing else {
            return false;
        };
        edit.toggle_place_piece(piece);
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.refresh_active_dests();
        true
    }

    /// Edited FEN preserving the current position's suffix and pockets.
    pub fn edit_fen(&self) -> Option<String> {
        self.editing.as_ref().map(|edit| edit.to_fen(&self.pos))
    }

    fn mark_edited(&mut self) {
        self.edit_revision = self.edit_revision.wrapping_add(1);
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.animation.clear();
        self.refresh_active_dests();
    }

    pub fn edit_set_piece(&mut self, square: Square, piece: Piece) -> bool {
        let Some(edit) = &mut self.editing else {
            return false;
        };
        if !edit.set_piece(square, piece) {
            return false;
        }
        self.mark_edited();
        self.clear_user_shapes();
        true
    }

    pub fn edit_erase_square(&mut self, square: Square) -> bool {
        let Some(edit) = &mut self.editing else {
            return false;
        };
        if !edit.erase_square(square) {
            return false;
        }
        self.mark_edited();
        true
    }

    pub fn edit_move_piece(&mut self, from: Square, to: Square) -> bool {
        let Some(edit) = &mut self.editing else {
            return false;
        };
        if !edit.move_piece(from, to) {
            return false;
        }
        self.mark_edited();
        self.clear_user_shapes();
        true
    }

    pub fn edit_add_pocket_piece(&mut self, color: Color, role: Role) -> bool {
        let Some(edit) = &mut self.editing else {
            return false;
        };
        if !edit.add_pocket_piece(color, role) {
            return false;
        }
        self.mark_edited();
        true
    }

    pub fn edit_remove_pocket_piece(&mut self, color: Color, role: Role) -> bool {
        let Some(edit) = &mut self.editing else {
            return false;
        };
        if !edit.remove_pocket_piece(color, role) {
            return false;
        }
        self.mark_edited();
        true
    }

    pub fn edit_move_piece_to_pocket(&mut self, from: Square, pocket_color: Color) -> bool {
        let Some(edit) = &mut self.editing else {
            return false;
        };
        if !edit.move_piece_to_pocket(from, pocket_color) {
            return false;
        }
        self.mark_edited();
        true
    }

    /// Circle/arrow annotations from the overlay layer, topmost/nearest first.
    pub fn overlay_arrow_at(
        &self,
        geometry: &BoardGeometry,
        point: (f32, f32),
    ) -> Option<(Square, Square)> {
        let mut best: Option<(f32, usize, Square, Square)> = None;
        for (index, shape) in self.overlay_shapes.iter().enumerate() {
            let Some(to) = shape.dest else {
                continue;
            };
            if let Some(distance) = geometry.arrow_distance(point, shape.orig, to) {
                let better = match best {
                    None => true,
                    Some((best_distance, best_index, _, _)) => {
                        distance < best_distance
                            || ((distance - best_distance).abs() < 1e-4 && index > best_index)
                    }
                };
                if better {
                    best = Some((distance, index, shape.orig, to));
                }
            }
        }
        best.map(|(_, _, from, to)| (from, to))
    }

    /// Click-to-play on an engine/overlay arrow (`click_arrows` option).
    pub fn click_arrow(
        &mut self,
        geometry: &BoardGeometry,
        point: (f32, f32),
        modifiers: Modifiers,
    ) -> Option<Move> {
        if !self.options.click_arrows
            || !self.options.interactive
            || self.options.editing
            || self.promotion.is_some()
            || self.premove_mode()
        {
            return None;
        }
        let (from, to) = self.overlay_arrow_at(geometry, point)?;
        if self.options.erase_annotations_on_click {
            self.user_shapes.clear();
        }
        let mv = self.attempt_move(from, to, modifiers.control);
        if mv.is_some() || self.promotion.is_some() {
            mv
        } else {
            None
        }
    }

    /// Pointer down with geometry: prefers normal piece/destination handling
    /// and falls back to click-to-play engine arrows when the click lands on
    /// an arrow but not on a pickable piece or selected destination.
    pub fn pointer_down_at(
        &mut self,
        geometry: &BoardGeometry,
        point: (f32, f32),
        button: PointerButton,
        modifiers: Modifiers,
    ) -> Option<Move> {
        let square = geometry.hit_square(point);
        if button == PointerButton::Left
            && self.options.click_arrows
            && !self.options.editing
            && self.options.interactive
            && self.promotion.is_none()
            && self.selected_drop.is_none()
            && !self.premove_mode()
        {
            let square_has_piece = square.is_some_and(|square| self.can_pick(square));
            let square_is_dest = square.is_some_and(|square| {
                self.selected.is_some_and(|from| {
                    from != square
                        && (self.dest_mask(from) & (1u64 << square.to_u32())) != 0
                })
            });
            if !square_has_piece
                && !square_is_dest
                && let Some(mv) = self.click_arrow(geometry, point, modifiers)
            {
                return Some(mv);
            }
        }
        square.and_then(|square| self.pointer_down(square, button, modifiers))
    }

    pub fn material(&self) -> MaterialDiff {
        if let Some(edit) = &self.editing {
            MaterialDiff::from_board(edit.board())
        } else {
            MaterialDiff::from_position(&self.pos)
        }
    }

    pub fn material_row(
        &self,
        mode: MaterialDisplayMode,
        color: Color,
    ) -> Option<MaterialRow> {
        self.material().row(mode, color)
    }

    pub fn user_shapes(&self) -> &ShapeList<MAX_USER_SHAPES> {
        &self.user_shapes
    }

    pub fn overlay_shapes(&self) -> &ShapeList<MAX_OVERLAY_SHAPES> {
        &self.overlay_shapes
    }

    pub fn goal_squares(&self) -> Bitboard {
        variant_goal_squares(self.pos.variant())
    }

    /// Three-check remaining checks as `(white, black)`, if applicable.
    pub fn remaining_checks(&self) -> Option<(u8, u8)> {
        self.pos
            .remaining_checks()
            .map(|checks| (u8::from(checks.white), u8::from(checks.black)))
    }

    pub fn pockets(&self) -> Option<&ByColor<ByRole<u8>>> {
        if let Some(edit) = &self.editing {
            return edit.pockets();
        }
        self.pos.pockets()
    }

    pub fn pocket(&self, color: Color) -> Option<ByRole<u8>> {
        if let Some(edit) = &self.editing {
            return edit.pocket(color);
        }
        self.pos.pocket(color).copied()
    }

    pub fn pocket_count(&self, color: Color, role: Role) -> u8 {
        if let Some(edit) = &self.editing {
            return edit.pocket_count(color, role);
        }
        self.pos.pocket(color).map_or(0, |pocket| pocket[role])
    }

    pub fn promoted(&self) -> Bitboard {
        self.pos.promoted()
    }

    /// Promotion picker order for the open promotion (or side to move).
    pub fn promotion_roles(&self) -> PromotionRoles {
        let color = self
            .promotion
            .map(|promotion| promotion.color)
            .unwrap_or_else(|| self.pos.turn());
        let len = if self.pos.variant() == Variant::Antichess {
            5
        } else {
            4
        };
        let mut roles = PROMOTION_ROLES;
        let reverse = (color.is_black()
            && !self.orientation.is_flipped())
            || (color.is_white() && self.orientation.is_flipped());
        if reverse {
            roles[..len].reverse();
        }
        PromotionRoles {
            roles,
            len: len as u8,
        }
    }

    pub fn set_position(&mut self, pos: GamePosition) {
        self.set_position_with_last_move(pos, None);
    }

    /// Replaces the shown position. Interaction state and user drawings reset;
    /// a queued premove is retained until the owner resolves or clears it.
    pub fn set_position_with_last_move(&mut self, pos: GamePosition, last_move: Option<LastMove>) {
        let previous_pieces = self.cache.pieces;
        self.pos = pos;
        self.cache = PositionCache::build(&self.pos);
        self.last_move = last_move;
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.promotion = None;
        self.selected_drop = None;
        self.right_drag = None;
        self.explosion = None;
        self.user_shapes.clear();
        if let Some(edit) = &mut self.editing {
            let place_piece = edit.place_piece();
            let mut fresh = EditBoard::from_position(&self.pos);
            fresh.set_place_piece(place_piece);
            *edit = fresh;
        }
        let duration = self.animation_duration_ms();
        self.animation.clear();
        if duration > 0 {
            let plan = compute_animation_plan(&previous_pieces, &self.cache.pieces);
            if !plan.is_empty() {
                self.animation = plan;
                self.animation_serial = self.animation_serial.wrapping_add(1);
            }
        }
        self.refresh_active_dests();
    }

    pub fn set_last_move(&mut self, last_move: Option<LastMove>) {
        self.last_move = last_move;
    }

    /// Plays a legal move on the model's own position, updating caches and
    /// last-move highlight. Returns false for illegal moves.
    pub fn apply_move(&mut self, mv: Move) -> bool {
        let last = LastMove::from_move(mv);
        let previous_pieces = self.cache.pieces;
        if self.pos.variant() == Variant::Atomic && mv.is_capture() {
            let blast = atomic_blast_squares(board_target(mv));
            self.explosion = Some(ExplosionState::new(blast));
        }
        if self.pos.play(mv).is_err() {
            return false;
        }
        self.cache = PositionCache::build(&self.pos);
        self.last_move = Some(last);
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.promotion = None;
        self.selected_drop = None;
        self.right_drag = None;
        self.user_shapes.clear();
        let duration = self.animation_duration_ms();
        self.animation.clear();
        if duration > 0 {
            let plan = compute_animation_plan(&previous_pieces, &self.cache.pieces);
            if !plan.is_empty() {
                self.animation = plan;
                self.animation_serial = self.animation_serial.wrapping_add(1);
            }
        }
        self.refresh_active_dests();
        true
    }

    pub fn set_overlay_shapes(&mut self, shapes: &[Shape]) {
        self.overlay_shapes = ShapeList::new();
        for shape in shapes.iter().copied() {
            if !self.overlay_shapes.push(shape) {
                break;
            }
        }
    }

    pub fn push_overlay_shape(&mut self, shape: Shape) -> bool {
        self.overlay_shapes.push(shape)
    }

    pub fn clear_overlay_shapes(&mut self) {
        self.overlay_shapes.clear();
    }

    pub fn clear_user_shapes(&mut self) {
        self.user_shapes.clear();
    }

    pub fn toggle_circle(&mut self, square: Square, brush: Brush) -> bool {
        self.user_shapes.toggle_circle(square, brush)
    }

    pub fn toggle_arrow(&mut self, from: Square, to: Square, brush: Brush) -> bool {
        self.user_shapes.toggle_arrow(from, to, brush)
    }

    /// True while the player may queue a move during the opponent's turn.
    pub fn premove_mode(&self) -> bool {
        if !self.options.premoves
            || !self.options.interactive
            || !self.options.allow_moves
            || self.promotion.is_some()
            || !supports_premoves(self.pos.variant())
        {
            return false;
        }
        let Some(player) = self.premove_player() else {
            return false;
        };
        player != self.pos.turn() && self.options.movable.allows_color(player)
    }

    fn premove_player(&self) -> Option<Color> {
        self.options.player.or(match self.options.movable {
            Movable::White => Some(Color::White),
            Movable::Black => Some(Color::Black),
            _ => None,
        })
    }

    fn can_move_now(&self) -> bool {
        self.options.interactive
            && self.options.allow_moves
            && self.promotion.is_none()
            && self.options.movable.allows_color(self.pos.turn())
            && self
                .options
                .player
                .is_none_or(|player| player == self.pos.turn())
    }

    /// Whether this side may drop a Crazyhouse piece right now.
    pub fn can_drop_color(&self, color: Color) -> bool {
        self.pos.variant() == Variant::Crazyhouse
            && self.options.interactive
            && self.promotion.is_none()
            && color == self.pos.turn()
            && self.options.movable.allows_color(color)
            && self.options.player.is_none_or(|player| player == color)
    }

    fn can_pick(&self, square: Square) -> bool {
        if self.promotion.is_some() || !self.options.interactive {
            return false;
        }
        let Some(piece) = self.pos.piece_at(square) else {
            return false;
        };
        if self.premove_mode() {
            let Some(player) = self.premove_player() else {
                return false;
            };
            return piece.color == player
                && self.options.movable.allows_color(piece.color)
                && !premove_targets(&self.pos, square).is_empty();
        }
        self.can_move_now()
            && piece.color == self.pos.turn()
            && self.cache.dest_masks[square.to_u32() as usize] != 0
    }

    fn can_pick_premove(&self, square: Square) -> bool {
        let Some(piece) = self.pos.piece_at(square) else {
            return false;
        };
        let Some(player) = self.premove_player() else {
            return false;
        };
        piece.color == player && self.options.movable.allows_color(piece.color)
    }

    /// Legal Put destinations for `role` (used for drop hints and drops).
    pub fn drop_dests(&self, role: Role) -> u64 {
        let mut mask = 0u64;
        for mv in self.cache.legal.iter().copied() {
            if let Move::Put { role: put_role, to } = mv
                && put_role == role
            {
                mask |= 1u64 << to.to_u32();
            }
        }
        mask
    }

    fn refresh_active_dests(&mut self) {
        let dests = if !self.options.interactive || self.options.editing {
            0
        } else if let Some(role) = self.selected_drop {
            if self.can_drop_color(self.pos.turn()) {
                self.drop_dests(role)
            } else {
                0
            }
        } else if let Some(from) = self.selected {
            if self.premove_mode() {
                if self.can_pick_premove(from) {
                    premove_targets(&self.pos, from).0
                } else {
                    0
                }
            } else {
                self.dest_mask(from)
            }
        } else {
            0
        };
        self.active_dests = dests;
    }

    /// Selects/toggles a Crazyhouse pocket role for dropping this turn.
    pub fn select_pocket_role(&mut self, role: Option<Role>) -> bool {
        if let Some(role) = role {
            if !self.can_drop_color(self.pos.turn())
                || self.pocket_count(self.pos.turn(), role) == 0
                || role == Role::King
            {
                return false;
            }
            self.selected_drop = (self.selected_drop != Some(role)).then_some(role);
            self.selected = None;
            self.drag = None;
            self.drag_ctrl = false;
            self.refresh_active_dests();
            return true;
        }
        let changed = self.selected_drop.take().is_some();
        self.refresh_active_dests();
        changed
    }

    /// Tries to drop `role` on `to`; legal drops produce a `Move::Put`.
    pub fn try_drop(&mut self, role: Role, to: Square) -> Option<Move> {
        if !self.can_drop_color(self.pos.turn()) {
            return None;
        }
        let found = self.cache.legal.iter().copied().find(|mv| {
            matches!(*mv, Move::Put { role: put_role, to: put_to } if put_role == role && put_to == to)
        })?;
        self.selected_drop = None;
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.refresh_active_dests();
        Some(found)
    }

    fn attempt_move(&mut self, from: Square, to: Square, ctrl: bool) -> Option<Move> {
        if self.options.force_en_passant
            && (self.dest_mask(from) & (1u64 << to.to_u32())) == 0
        {
            return None;
        }
        let legal = &self.cache.legal;
        let mut count = 0usize;
        let mut first = None;
        let mut preferred = None;
        let mut any_promotion = false;
        let pref = self.options.promotion_preference;
        for mv in legal.iter().copied() {
            if mv.from() != Some(from) || !unambiguous_target(mv, to, legal) {
                continue;
            }
            count += 1;
            if first.is_none() {
                first = Some(mv);
            }
            if mv.promotion().is_some() {
                any_promotion = true;
                if mv.promotion() == Some(pref) {
                    preferred = Some(mv);
                }
            }
        }
        if count == 0 {
            return None;
        }
        if any_promotion {
            // Antichess allows king promotion; keep antichess manual unless the
            // preferred role is explicitly legal (including king) and auto-promote
            // is enabled. Non-antichess falls back to queen when preference is unset/illegal.
            if self.options.auto_promote && !ctrl {
                let pick = if self.pos.variant() == Variant::Antichess {
                    if self.options.promotion_preference == Role::King {
                        preferred
                    } else {
                        None
                    }
                } else {
                    preferred.or_else(|| {
                        legal.iter().copied().find(|mv| {
                            mv.from() == Some(from)
                                && mv.promotion() == Some(Role::Queen)
                                && unambiguous_target(*mv, to, legal)
                        })
                    })
                };
                if let Some(mv) = pick {
                    self.selected = None;
                    self.drag = None;
                    self.drag_ctrl = false;
                    self.refresh_active_dests();
                    return Some(mv);
                }
            }
            let color = self.cache.pieces[from.to_u32() as usize]
                .map(|piece| piece.color)
                .unwrap_or_else(|| self.pos.turn());
            self.promotion = Some(PromotionState { from, to, color });
            self.selected = None;
            self.drag = None;
            self.drag_ctrl = false;
            self.refresh_active_dests();
            return None;
        }
        let mv = first?;
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.refresh_active_dests();
        Some(mv)
    }

    /// Picks the promotion piece for the open promotion overlay.
    pub fn choose_promotion(&mut self, role: Role) -> Option<Move> {
        let promotion = self.promotion?;
        let legal = &self.cache.legal;
        let found = legal.iter().copied().find(|mv| {
            mv.from() == Some(promotion.from)
                && mv.promotion() == Some(role)
                && unambiguous_target(*mv, promotion.to, legal)
        });
        self.promotion = None;
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.refresh_active_dests();
        found
    }

    pub fn cancel_promotion(&mut self) {
        self.promotion = None;
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.refresh_active_dests();
    }

    fn set_premove(&mut self, premove: Option<Premove>) {
        self.premove = premove;
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.right_drag = None;
        self.refresh_active_dests();
    }

    pub fn clear_premove(&mut self) {
        self.premove = None;
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.refresh_active_dests();
    }

    /// Once it is the player's turn again, resolves the queued premove into a
    /// legal move (or clears it if it can no longer be played).
    pub fn take_ready_premove(&mut self) -> Option<Move> {
        let premove = self.premove?;
        if self.premove_mode() {
            return None;
        }
        self.premove = None;
        let mv = premove_move(&self.pos, premove.from, premove.to);
        self.selected = None;
        self.drag = None;
        self.drag_ctrl = false;
        self.refresh_active_dests();
        mv
    }

    fn pointer_down_left(&mut self, square: Square, modifiers: Modifiers) -> Option<Move> {
        if self.options.erase_annotations_on_click {
            self.user_shapes.clear();
        }
        if self.editing.is_some() {
            return self.pointer_down_left_edit(square);
        }
        if self.animation.moving_to(square).is_some() && self.can_pick(square) {
            self.animation.clear();
        }
        if let Some(role) = self.selected_drop {
            return self.try_drop(role, square);
        }
        if self.premove_mode() {
            if self.options.input != InputMode::DragOnly
                && let Some(from) = self.selected
                && from != square
                && premove_targets(&self.pos, from).contains(square)
            {
                self.set_premove(Some(Premove { from, to: square }));
                return None;
            }
            if self.can_pick(square) {
                let same = self.selected == Some(square);
                self.selected = match self.options.input {
                    InputMode::DragOnly => Some(square),
                    _ => (!same).then_some(square),
                };
                if self.options.input == InputMode::ClickOnly {
                    self.drag = None;
                } else if let Some(piece) = self.pos.piece_at(square) {
                    self.drag = Some(DragState {
                        from: square,
                        piece,
                        moved: false,
                    });
                    self.drag_ctrl = modifiers.control;
                } else {
                    self.drag = None;
                }
                self.refresh_active_dests();
                return None;
            }
            self.selected = None;
            self.drag = None;
            self.drag_ctrl = false;
            self.premove = None;
            self.refresh_active_dests();
            return None;
        }

        if !self.can_move_now() {
            self.selected = None;
            self.drag = None;
            self.drag_ctrl = false;
            self.refresh_active_dests();
            return None;
        }
        if self.options.input != InputMode::DragOnly
            && let Some(from) = self.selected
            && from != square
            && (self.dest_mask(from) & (1u64 << square.to_u32())) != 0
        {
            let mv = self.attempt_move(from, square, modifiers.control);
            self.selected = None;
            self.drag = None;
            self.drag_ctrl = false;
            return mv;
        }
        if self.can_pick(square) {
            let same = self.selected == Some(square);
            self.selected = match self.options.input {
                InputMode::DragOnly => Some(square),
                _ => (!same).then_some(square),
            };
            if self.options.input == InputMode::ClickOnly {
                self.drag = None;
            } else if let Some(piece) = self.pos.piece_at(square) {
                self.drag = Some(DragState {
                    from: square,
                    piece,
                    moved: false,
                });
                self.drag_ctrl = modifiers.control;
            } else {
                self.drag = None;
            }
        } else {
            self.selected = None;
            self.drag = None;
            self.drag_ctrl = false;
        }
        self.refresh_active_dests();
        None
    }

    /// Free-placement Position Setup pointer handling. Palette piece places
    /// immediately; otherwise click-click or drag moves any piece to any
    /// square (replacing occupants), matching chessground's `free` mode.
    fn pointer_down_left_edit(&mut self, square: Square) -> Option<Move> {
        if let Some(piece) = self.edit_place_piece() {
            if self.edit_set_piece(square, piece) {
                return None;
            }
            return None;
        }
        if self.options.input != InputMode::DragOnly
            && let Some(from) = self.selected
            && from != square
        {
            self.edit_move_piece(from, square);
            self.selected = None;
            self.drag = None;
            self.refresh_active_dests();
            return None;
        }
        let edit_piece = self
            .editing
            .as_ref()
            .and_then(|edit| edit.piece_at(square));
        if let Some(piece) = edit_piece {
            if self.options.input != InputMode::DragOnly && self.selected == Some(square) {
                self.selected = None;
                self.drag = None;
                self.refresh_active_dests();
                return None;
            }
            if self.options.input == InputMode::ClickOnly {
                self.selected = Some(square);
                self.drag = None;
            } else {
                self.selected = Some(square);
                self.drag = Some(DragState {
                    from: square,
                    piece,
                    moved: false,
                });
                self.drag_ctrl = false;
            }
        } else {
            self.selected = None;
            self.drag = None;
        }
        self.refresh_active_dests();
        None
    }

    /// Primary-button down / secondary-button down on a square.
    pub fn pointer_down(
        &mut self,
        square: Square,
        button: PointerButton,
        modifiers: Modifiers,
    ) -> Option<Move> {
        if self.promotion.is_some() || !self.options.interactive {
            return None;
        }
        match button {
            PointerButton::Left => self.pointer_down_left(square, modifiers),
            PointerButton::Right => {
                if self.premove.is_some() {
                    self.clear_premove();
                    self.right_drag = None;
                    return None;
                }
                self.right_drag = Some(RightDrag {
                    from: square,
                    brush: modifiers.brush(),
                });
                None
            }
        }
    }

    /// Pointer moved to `square` (or left the board). Marks an active drag as
    /// moved when the pointer leaves its origin square; GPUI also calls
    /// [`BoardModel::mark_dragging`] for sub-square movement.
    pub fn pointer_move(&mut self, square: Option<Square>) {
        if let Some(drag) = &mut self.drag
            && square != Some(drag.from)
        {
            drag.moved = true;
        }
    }

    pub fn mark_dragging(&mut self) {
        if let Some(drag) = &mut self.drag {
            drag.moved = true;
        }
    }

    /// Primary/secondary button up. Returns a completed move or pending
    /// promotion (via `promotion()`) for left-button gestures.
    pub fn pointer_up(&mut self, square: Option<Square>, button: PointerButton) -> Option<Move> {
        if self.promotion.is_some() {
            self.drag = None;
            self.drag_ctrl = false;
            self.right_drag = None;
            return None;
        }
        match button {
            PointerButton::Left => {
                if self.editing.is_some() {
                    if self.drag.is_none() {
                        return None;
                    }
                    let drag = self.drag.take()?;
                    self.drag_ctrl = false;
                    if drag.moved {
                        if let Some(to) = square
                            && to != drag.from
                        {
                            self.edit_move_piece(drag.from, to);
                        } else if square.is_none() {
                            let variant = self.pos.variant();
                            let changed = self
                                .editing
                                .as_mut()
                                .is_some_and(|edit| edit.delete_dropped_piece(drag.from, variant));
                            if changed {
                                self.mark_edited();
                            }
                        }
                        self.selected = None;
                    } else if self.options.input == InputMode::DragOnly {
                        self.selected = None;
                    }
                    self.refresh_active_dests();
                    return None;
                }
                if self.drag.is_none() {
                    if let Some(role) = self.selected_drop
                        && let Some(to) = square
                    {
                        return self.try_drop(role, to);
                    }
                    return None;
                }
                let drag = self.drag.take()?;
                let ctrl = self.drag_ctrl;
                self.drag_ctrl = false;
                if !drag.moved || square == Some(drag.from) {
                    if self.options.input == InputMode::DragOnly {
                        self.selected = None;
                        self.refresh_active_dests();
                    }
                    return None;
                }
                let Some(to) = square else {
                    self.refresh_active_dests();
                    return None;
                };
                if self.premove_mode() {
                    if premove_targets(&self.pos, drag.from).contains(to) {
                        self.set_premove(Some(Premove {
                            from: drag.from,
                            to,
                        }));
                    } else {
                        self.refresh_active_dests();
                    }
                    return None;
                }
                if !self.can_move_now() {
                    self.refresh_active_dests();
                    return None;
                }
                let mv = self.attempt_move(drag.from, to, ctrl);
                if mv.is_none() && self.promotion.is_none() {
                    self.selected = None;
                }
                self.refresh_active_dests();
                mv
            }
            PointerButton::Right => {
                let right = self.right_drag.take()?;
                let Some(to) = square else {
                    return None;
                };
                if right.from == to {
                    self.user_shapes.toggle_circle(to, right.brush);
                } else {
                    self.user_shapes
                        .toggle_arrow(right.from, to, right.brush);
                }
                None
            }
        }
    }

    pub fn cancel_pointer(&mut self) {
        self.drag = None;
        self.drag_ctrl = false;
        self.right_drag = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::AnimationSpeed;
    use chess_core::{GamePosition, Piece};

    fn pos(fen: &str, variant: Variant) -> GamePosition {
        GamePosition::from_fen_variant(fen, variant).unwrap()
    }

    fn model(fen: &str, variant: Variant) -> BoardModel {
        let mut board = BoardModel::new(pos(fen, variant));
        let mut options = board.options();
        options.auto_promote = false;
        board.set_options(options);
        board
    }

    fn click(source: Square, target: Square) -> impl FnOnce(&mut BoardModel) -> Option<Move> {
        move |board: &mut BoardModel| {
            board.pointer_down(source, PointerButton::Left, Modifiers::NONE);
            board.pointer_down(target, PointerButton::Left, Modifiers::NONE)
        }
    }

    fn drag(source: Square, target: Square) -> impl FnOnce(&mut BoardModel) -> Option<Move> {
        move |board: &mut BoardModel| {
            board.pointer_down(source, PointerButton::Left, Modifiers::NONE);
            board.pointer_move(Some(target));
            board.pointer_up(Some(target), PointerButton::Left)
        }
    }

    fn bit(mask: u64, square: Square) -> bool {
        mask & (1u64 << square.to_u32()) != 0
    }

    #[test]
    fn standard_legal_dests_selection_drag_click_and_checkmate() {
        let start = GamePosition::start(Variant::Standard);
        let mut board = BoardModel::new(start);
        assert_eq!(board.orientation(), super::super::Orientation::White);
        assert_eq!(board.piece_at(Square::E1), Some(Piece { color: Color::White, role: Role::King }));
        assert!(board.legal_moves().len() == 20);
        assert!(bit(board.dest_mask(Square::E2), Square::E4));
        assert!(bit(board.dest_mask(Square::G1), Square::F3));

        // Click source then destination.
        assert_eq!(board.pointer_down(Square::E2, PointerButton::Left, Modifiers::NONE), None);
        assert_eq!(board.selected(), Some(Square::E2));
        assert!(bit(board.active_dests(), Square::E4));
        let mv = board
            .pointer_down(Square::E4, PointerButton::Left, Modifiers::NONE)
            .expect("click move");
        assert_eq!(board.position().uci(mv), "e2e4");
        assert_eq!(board.selected(), None);
        assert!(board.apply_move(mv));
        assert_eq!(board.last_move(), Some(LastMove { from: Some(Square::E2), to: Square::E4, rook_from: None, rook_to: None }));
        assert_eq!(board.last_move_highlighted().map(|last| last.to), Some(Square::E4));
        assert_eq!(board.turn(), Color::Black);

        // Drag on the other side.
        board.flip();
        assert!(board.is_flipped());
        let mv = drag(Square::E7, Square::E5)(&mut board).expect("drag move");
        assert_eq!(board.position().uci(mv), "e7e5");
        assert!(board.apply_move(mv));

        // Invalid drop leaves position unchanged and selection cleared on miss.
        board.pointer_down(Square::D2, PointerButton::Left, Modifiers::NONE);
        board.pointer_move(Some(Square::D5));
        assert_eq!(board.pointer_up(Some(Square::D5), PointerButton::Left), None);

        // Check highlight and checkmate flags.
        let checking = model("4k3/8/8/8/8/8/4r3/4K3 w - - 0 1", Variant::Standard);
        assert_eq!(checking.check_square(), Some(Square::E1));
        assert!(checking.is_check());
        let mut mate = model("7k/6Q1/5K2/8/8/8/8/8 b - - 0 1", Variant::Standard);
        assert!(mate.is_checkmate());
        assert!(mate.is_game_over());
        assert!(mate.check_square().is_some());
        assert!(mate.pointer_down(Square::H8, PointerButton::Left, Modifiers::NONE).is_none());
        assert_eq!(mate.selected(), None);

        // Hidden last-move highlight still keeps raw last_move state.
        let mut hidden = BoardModel::new(GamePosition::start(Variant::Standard));
        let mut opts = hidden.options();
        opts.highlight_last = false;
        hidden.set_options(opts);
        let mv = hidden.position().parse_uci("e2e4").unwrap();
        assert!(hidden.apply_move(mv));
        assert!(hidden.last_move().is_some());
        assert!(hidden.last_move_highlighted().is_none());
    }

    #[test]
    fn click_only_and_drag_only_modes() {
        let mut click_board = BoardModel::new(GamePosition::start(Variant::Standard));
        let mut opts = click_board.options();
        opts.input = InputMode::ClickOnly;
        click_board.set_options(opts);
        let clicked = click(Square::E2, Square::E4)(&mut click_board).expect("click move");
        assert_eq!(click_board.position().uci(clicked), "e2e4");
        // Dragging in ClickOnly does not move.
        let mut drag_board = BoardModel::new(GamePosition::start(Variant::Standard));
        opts.input = InputMode::ClickOnly;
        drag_board.set_options(opts);
        drag_board.pointer_down(Square::E2, PointerButton::Left, Modifiers::NONE);
        drag_board.pointer_move(Some(Square::E4));
        assert_eq!(drag_board.pointer_up(Some(Square::E4), PointerButton::Left), None);

        let mut drag_only = BoardModel::new(GamePosition::start(Variant::Standard));
        opts.input = InputMode::DragOnly;
        drag_only.set_options(opts);
        // Clicking source then destination does not select/move.
        assert_eq!(click(Square::E2, Square::E4)(&mut drag_only), None);
        // Dragging works.
        let mv = drag(Square::D2, Square::D4)(&mut drag_only).expect("drag");
        assert_eq!(drag_only.position().uci(mv), "d2d4");
        // Click release without movement clears DragOnly selection.
        drag_only.pointer_down(Square::G1, PointerButton::Left, Modifiers::NONE);
        assert_eq!(drag_only.selected(), Some(Square::G1));
        drag_only.pointer_up(Some(Square::G1), PointerButton::Left);
        assert_eq!(drag_only.selected(), None);

        // Movable restrictions and read-only board.
        let mut restricted = BoardModel::new(GamePosition::start(Variant::Standard));
        opts = restricted.options();
        opts.movable = Movable::Black;
        restricted.set_options(opts);
        restricted.pointer_down(Square::E2, PointerButton::Left, Modifiers::NONE);
        assert_eq!(restricted.selected(), None);
        opts.interactive = false;
        restricted.set_options(opts);
        restricted.pointer_down(Square::E2, PointerButton::Left, Modifiers::NONE);
        assert_eq!(restricted.selected(), None);
    }

    #[test]
    fn promotion_flow_standard_auto_queen_ctrl_and_antichess_king() {
        let mut board = model("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", Variant::Standard);
        board.pointer_down(Square::A7, PointerButton::Left, Modifiers::NONE);
        assert_eq!(
            board.pointer_down(Square::A8, PointerButton::Left, Modifiers::NONE),
            None
        );
        let promotion = board.promotion().expect("promotion pending");
        assert_eq!(promotion.from, Square::A7);
        assert_eq!(promotion.to, Square::A8);
        assert_eq!(promotion.color, Color::White);
        assert_eq!(
            board.promotion_roles().as_slice(),
            &[Role::Queen, Role::Knight, Role::Rook, Role::Bishop]
        );
        // Input is ignored while the picker is open.
        board.pointer_down(Square::E1, PointerButton::Left, Modifiers::NONE);
        assert_eq!(board.selected(), None);
        let mv = board.choose_promotion(Role::Knight).expect("knight promotion");
        assert_eq!(board.position().uci(mv), "a7a8n");
        assert_eq!(board.promotion(), None);
        assert!(board.apply_move(mv));
        assert_eq!(board.piece_at(Square::A8).map(|p| p.role), Some(Role::Knight));

        let mut cancel = model("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", Variant::Standard);
        cancel.pointer_down(Square::A7, PointerButton::Left, Modifiers::NONE);
        cancel.pointer_down(Square::A8, PointerButton::Left, Modifiers::NONE);
        assert!(cancel.promotion().is_some());
        cancel.cancel_promotion();
        assert!(cancel.promotion().is_none());
        assert_eq!(cancel.pointer_up(Some(Square::A8), PointerButton::Left), None);

        // Auto promote to queen, but Ctrl forces the picker.
        let mut auto = model("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", Variant::Standard);
        let mut opts = auto.options();
        opts.auto_promote = true;
        auto.set_options(opts);
        auto.pointer_down(Square::A7, PointerButton::Left, Modifiers::NONE);
        let mv = auto
            .pointer_down(Square::A8, PointerButton::Left, Modifiers::NONE)
            .expect("auto queen");
        assert_eq!(auto.position().uci(mv), "a7a8q");
        let mut ctrl = model("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", Variant::Standard);
        let mut opts = ctrl.options();
        opts.auto_promote = true;
        ctrl.set_options(opts);
        ctrl.pointer_down(Square::A7, PointerButton::Left, Modifiers::NONE);
        assert_eq!(
            ctrl.pointer_down(
                Square::A8,
                PointerButton::Left,
                Modifiers { control: true, ..Modifiers::NONE }
            ),
            None
        );
        assert!(ctrl.promotion().is_some());

        // Antichess offers a king promotion and never auto-queens.
        let mut antichess = model("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", Variant::Antichess);
        let mut opts = antichess.options();
        opts.auto_promote = true;
        antichess.set_options(opts);
        assert!(antichess.check_square().is_none());
        antichess.pointer_down(Square::A7, PointerButton::Left, Modifiers::NONE);
        assert_eq!(
            antichess.pointer_down(Square::A8, PointerButton::Left, Modifiers::NONE),
            None
        );
        assert!(antichess.promotion().is_some());
        assert!(antichess.promotion_roles().contains(Role::King));
        let king_move = antichess.choose_promotion(Role::King).expect("king promotion");
        assert_eq!(antichess.position().uci(king_move), "a7a8k");
    }

    #[test]
    fn orientation_reverses_promotion_picker_order() {
        let mut board = model("4k3/p7/8/8/8/8/8/4K3 b - - 0 1", Variant::Standard);
        let mut opts = board.options();
        opts.movable = Movable::Both;
        board.set_options(opts);
        board.pointer_down(Square::A2, PointerButton::Left, Modifiers::NONE);
        board.pointer_down(Square::A1, PointerButton::Left, Modifiers::NONE);
        assert_eq!(
            board.promotion_roles().as_slice(),
            &[Role::Bishop, Role::Rook, Role::Knight, Role::Queen]
        );
        board.cancel_promotion();
        board.flip();
        board.pointer_down(Square::A2, PointerButton::Left, Modifiers::NONE);
        board.pointer_down(Square::A1, PointerButton::Left, Modifiers::NONE);
        assert_eq!(
            board.promotion_roles().as_slice(),
            &[Role::Queen, Role::Knight, Role::Rook, Role::Bishop]
        );
    }

    #[test]
    fn crazyhouse_pockets_select_drop_and_promoted_piece_metadata() {
        let mut board = model("4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1", Variant::Crazyhouse);
        assert_eq!(board.pocket_count(Color::White, Role::Queen), 1);
        assert_eq!(board.pocket_count(Color::Black, Role::Queen), 0);
        assert_eq!(board.pocket(Color::White).unwrap()[Role::Queen], 1);
        assert!(!board.select_pocket_role(None));
        assert!(board.select_pocket_role(Some(Role::Queen)));
        assert_eq!(board.selected_drop(), Some(Role::Queen));
        assert!(bit(board.active_dests(), Square::A1));
        assert!(bit(board.active_dests(), Square::E4));
        assert!(bit(board.drop_dests(Role::Queen), Square::H8));
        let mv = board.try_drop(Role::Queen, Square::A1).expect("drop queen");
        assert_eq!(board.position().uci(mv), "Q@a1");
        assert_eq!(board.selected_drop(), None);
        assert!(board.apply_move(mv));
        assert_eq!(board.pocket_count(Color::White, Role::Queen), 0);
        assert_eq!(board.piece_at(Square::A1).map(|p| p.role), Some(Role::Queen));

        // Selection toggles off; unavailable pockets/roles are rejected.
        let mut toggle = model("4k3/8/8/8/8/8/8/4K3[P] w - - 0 1", Variant::Crazyhouse);
        assert!(!toggle.select_pocket_role(Some(Role::Queen)));
        assert!(toggle.select_pocket_role(Some(Role::Pawn)));
        assert_eq!(toggle.selected_drop(), Some(Role::Pawn));
        assert!(bit(toggle.active_dests(), Square::E4));
        assert!(!bit(toggle.active_dests(), Square::A8));
        assert!(toggle.select_pocket_role(Some(Role::Pawn)));
        assert_eq!(toggle.selected_drop(), None);
        assert!(toggle.try_drop(Role::Pawn, Square::E4).is_none());

        // Clicking a pocket role then a board square drops it.
        let mut click = model("4k3/8/8/8/8/8/8/4K3[P] w - - 0 1", Variant::Crazyhouse);
        assert!(click.select_pocket_role(Some(Role::Pawn)));
        let mv = click
            .pointer_down(Square::E4, PointerButton::Left, Modifiers::NONE)
            .expect("click drop");
        assert_eq!(click.position().uci(mv), "P@e4");

        // Capturing a promoted piece returns a pawn (metadata stays in position).
        let mut promoted = model(
            "4k3/8/8/4p3/3Q~4/8/8/4K3 b - - 0 1",
            Variant::Crazyhouse,
        );
        assert!(promoted.promoted().contains(Square::D4));
        let capture = promoted.position().parse_san("exd4").unwrap();
        assert!(promoted.apply_move(capture));
        assert_eq!(promoted.pocket_count(Color::Black, Role::Pawn), 1);
        assert_eq!(promoted.pocket_count(Color::Black, Role::Queen), 0);
    }

    #[test]
    fn chess960_castling_destinations_and_king_takes_rook() {
        let mut board = model("4k3/8/8/8/8/8/8/R4K1R w HA - 0 1", Variant::Chess960);
        let mask = board.dest_mask(Square::F1);
        assert!(bit(mask, Square::G1), "king destination");
        assert!(bit(mask, Square::H1), "king-takes-rook destination");
        assert!(bit(mask, Square::C1));
        assert!(bit(mask, Square::A1));

        // Ordinary king step wins when it shares the castling king target.
        let step = drag(Square::F1, Square::G1)(&mut board).expect("normal king step");
        assert!(!step.is_castle());
        assert_eq!(board.position().uci(step), "f1g1");

        // Dropping on the rook castles (king-takes-rook UCI).
        let mut castle = model("4k3/8/8/8/8/8/8/R4K1R w HA - 0 1", Variant::Chess960);
        let mv = drag(Square::F1, Square::H1)(&mut castle).expect("castle");
        assert!(mv.is_castle());
        assert_eq!(castle.position().uci(mv), "f1h1");
        assert!(castle.apply_move(mv));
        let last = castle.last_move().unwrap();
        assert_eq!(last.from, Some(Square::F1));
        assert_eq!(last.to, Square::G1);
        assert_eq!(last.rook_from, Some(Square::H1));
        assert_eq!(last.rook_to, Some(Square::F1));

        // King already on g1: castling is entered by dropping on h1.
        let mut side = model("4k3/8/8/8/8/8/8/R5KR w HA - 0 1", Variant::Chess960);
        assert!(bit(side.dest_mask(Square::G1), Square::H1));
        let mv = drag(Square::G1, Square::H1)(&mut side).expect("castle from g1");
        assert!(mv.is_castle());
        assert_eq!(side.position().uci(mv), "g1h1");
        assert!(side.apply_move(mv));
        assert_eq!(side.piece_at(Square::G1).map(|p| p.role), Some(Role::King));
        assert_eq!(side.piece_at(Square::F1).map(|p| p.role), Some(Role::Rook));
        assert_eq!(side.last_move().unwrap().to, Square::G1);
        assert_eq!(side.last_move().unwrap().rook_to, Some(Square::F1));
        assert_eq!(castle_rook_to(mv), Some(Square::F1));
        assert_eq!(board_target(mv), Square::G1);
    }

    #[test]
    fn premove_queue_resolution_blocking_and_cancel() {
        let after_e4 = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
        let mut board = model(after_e4, Variant::Standard);
        let mut opts = board.options();
        opts.premoves = true;
        opts.player = Some(Color::White);
        opts.movable = Movable::Turn;
        board.set_options(opts);
        assert!(board.premove_mode());
        assert!(!supports_premoves(Variant::Atomic));
        assert!(supports_premoves(Variant::Chess960));

        // White's knight can premove even through its own unmoved pawns.
        board.pointer_down(Square::G1, PointerButton::Left, Modifiers::NONE);
        assert_eq!(board.selected(), Some(Square::G1));
        assert!(bit(board.active_dests(), Square::F3));
        assert!(bit(board.active_dests(), Square::H3));
        assert!(board
            .pointer_down(Square::F3, PointerButton::Left, Modifiers::NONE)
            .is_none());
        assert_eq!(board.premove(), Some(Premove { from: Square::G1, to: Square::F3 }));
        assert_eq!(board.selected(), None);
        assert_eq!(board.active_dests(), 0);
        // Still Black to move: nothing resolves yet.
        assert!(board.take_ready_premove().is_none());

        // Black replies e7e5; now the premove resolves.
        let reply = board.position().parse_uci("e7e5").unwrap();
        let mut after_reply = board.position().clone();
        after_reply.play(reply).unwrap();
        board.set_position(after_reply);
        assert_eq!(board.turn(), Color::White);
        let mv = board.take_ready_premove().expect("ready premove");
        assert_eq!(board.position().uci(mv), "g1f3");
        assert_eq!(board.premove(), None);

        // Blocked premove is dropped when it becomes the player's turn.
        let mut blocked = model(after_e4, Variant::Standard);
        blocked.set_options(opts);
        blocked.pointer_down(Square::E4, PointerButton::Left, Modifiers::NONE);
        assert_eq!(
            blocked.pointer_down(Square::E5, PointerButton::Left, Modifiers::NONE),
            None
        );
        assert_eq!(blocked.premove(), Some(Premove { from: Square::E4, to: Square::E5 }));
        let mut after_block = blocked.position().clone();
        let reply = after_block.parse_uci("e7e5").unwrap();
        after_block.play(reply).unwrap();
        blocked.set_position(after_block);
        assert_eq!(blocked.take_ready_premove(), None);
        assert_eq!(blocked.premove(), None);

        // Drag premove and right-click cancel.
        let mut drag_board = model(after_e4, Variant::Standard);
        drag_board.set_options(opts);
        assert!(drag(Square::G1, Square::F3)(&mut drag_board).is_none());
        assert_eq!(drag_board.premove(), Some(Premove { from: Square::G1, to: Square::F3 }));
        drag_board.pointer_down(Square::E4, PointerButton::Right, Modifiers::NONE);
        drag_board.pointer_up(Some(Square::E4), PointerButton::Right);
        assert_eq!(drag_board.premove(), None);

        // Variants without premove support stay in normal mode.
        let mut atomic = model(
            "4k3/4p3/8/8/8/8/8/4R1K1 b - - 0 1",
            Variant::Atomic,
        );
        let mut atomic_opts = atomic.options();
        atomic_opts.premoves = true;
        atomic_opts.player = Some(Color::White);
        atomic.set_options(atomic_opts);
        assert!(!atomic.premove_mode());
    }

    #[test]
    fn right_click_annotations_toggle_recolour_bound_and_clear() {
        let mut board = BoardModel::new(GamePosition::start(Variant::Standard));
        // Right drag draws an arrow in the Shift/Ctrl red brush.
        board.pointer_down(
            Square::E2,
            PointerButton::Right,
            Modifiers { shift: true, ..Modifiers::NONE },
        );
        board.pointer_up(Some(Square::E4), PointerButton::Right);
        assert_eq!(board.user_shapes().len(), 1);
        assert_eq!(
            board.user_shapes().arrow(Square::E2, Square::E4).map(|shape| shape.brush),
            Some(Brush::Red)
        );

        // Same brush removes it; clicking again in another brush recolours.
        board.pointer_down(Square::E2, PointerButton::Right, Modifiers { shift: true, ..Modifiers::NONE });
        board.pointer_up(Some(Square::E4), PointerButton::Right);
        assert!(board.user_shapes().is_empty());
        board.pointer_down(Square::E2, PointerButton::Right, Modifiers::NONE);
        board.pointer_up(Some(Square::E4), PointerButton::Right);
        board.pointer_down(Square::E2, PointerButton::Right, Modifiers { alt: true, ..Modifiers::NONE });
        board.pointer_up(Some(Square::E4), PointerButton::Right);
        assert_eq!(
            board.user_shapes().arrow(Square::E2, Square::E4).map(|shape| shape.brush),
            Some(Brush::Blue)
        );

        // Right click on one square toggles a circle; different brush recolours.
        board.pointer_down(Square::D5, PointerButton::Right, Modifiers::NONE);
        board.pointer_up(Some(Square::D5), PointerButton::Right);
        assert_eq!(board.user_shapes().circle(Square::D5).map(|shape| shape.brush), Some(Brush::Green));
        board.pointer_down(Square::D5, PointerButton::Right, Modifiers { alt: true, ..Modifiers::NONE });
        board.pointer_up(Some(Square::D5), PointerButton::Right);
        assert_eq!(board.user_shapes().circle(Square::D5).map(|shape| shape.brush), Some(Brush::Blue));
        board.pointer_down(Square::D5, PointerButton::Right, Modifiers { alt: true, ..Modifiers::NONE });
        board.pointer_up(Some(Square::D5), PointerButton::Right);
        assert!(board.user_shapes().circle(Square::D5).is_none());

        // Bounded collections never grow past capacity.
        for index in 0..64u32 {
            board.toggle_circle(Square::new(index), Brush::Green);
        }
        assert!(board.user_shapes().len() <= MAX_USER_SHAPES);
        assert!(board.user_shapes().is_full());
        let mut overlay = [Shape::circle(Square::A1, Brush::PaleBlue); MAX_OVERLAY_SHAPES + 10];
        overlay[1] = Shape::arrow(Square::A1, Square::H8, Brush::Variation);
        board.set_overlay_shapes(&overlay);
        assert_eq!(board.overlay_shapes().len(), MAX_OVERLAY_SHAPES);

        // Left click clears user annotations when enabled.
        let mut opts = board.options();
        opts.erase_annotations_on_click = true;
        board.set_options(opts);
        board.pointer_down(Square::E2, PointerButton::Left, Modifiers::NONE);
        assert!(board.user_shapes().is_empty());
        // ...and leaves them alone when disabled (v0.3.3 default is false).
        let mut keep = BoardModel::new(GamePosition::start(Variant::Standard));
        let default_options = keep.options();
        assert!(!default_options.erase_annotations_on_click);
        assert!(default_options.auto_promote);
        assert_eq!(default_options.coordinates, CoordinateStyle::Off);
        assert!(default_options.scroll_through_moves);
        let mut opts = keep.options();
        opts.erase_annotations_on_click = false;
        keep.set_options(opts);
        keep.toggle_circle(Square::D5, Brush::Green);
        keep.pointer_down(Square::E2, PointerButton::Left, Modifiers::NONE);
        assert_eq!(keep.user_shapes().len(), 1);
        keep.clear_user_shapes();
        assert!(keep.user_shapes().is_empty());
        keep.clear_overlay_shapes();
        assert!(keep.overlay_shapes().is_empty());

        // Positions changes clear user drawings too.
        keep.toggle_circle(Square::D5, Brush::Green);
        keep.set_position(GamePosition::start(Variant::Standard));
        assert!(keep.user_shapes().is_empty());
    }

    #[test]
    fn variant_extras_three_check_koth_racing_horde_atomic_and_antichess() {
        // Three-check counters.
        let mut three = model("4k3/8/8/8/8/8/8/4K2R w - - 3+3 0 1", Variant::ThreeCheck);
        assert_eq!(three.remaining_checks(), Some((3, 3)));
        let check_move = three.position().parse_uci("h1h8").unwrap();
        assert!(three.apply_move(check_move));
        assert_eq!(three.remaining_checks(), Some((2, 3)));
        assert!(three.is_check());
        assert_eq!(three.check_square(), Some(Square::E8));

        // King of the Hill goal squares + immediate win.
        let mut koth = model("4k3/8/8/8/8/3K4/8/8 w - - 0 1", Variant::KingOfTheHill);
        let goals = koth.goal_squares();
        for square in [Square::D4, Square::E4, Square::D5, Square::E5] {
            assert!(goals.contains(square));
        }
        assert_eq!(goals.count(), 4);
        let mv = koth.position().parse_uci("d3d4").unwrap();
        assert!(koth.apply_move(mv));
        assert_eq!(koth.outcome().winner(), Some(Color::White));
        assert!(koth.is_game_over());

        // Racing Kings goal rank + no-check rule.
        let racing = model("8/7k/8/8/8/8/8/R3K3 w - - 0 1", Variant::RacingKings);
        assert_eq!(racing.goal_squares(), Bitboard::from_rank(Rank::Eighth));
        assert!(racing.position().parse_uci("a1a2").is_ok());
        assert!(racing.position().parse_uci("a1a7").is_err());
        assert_eq!(racing.check_square(), None);
        let racing_win = model("7K/8/8/8/8/8/k7/8 w - - 0 1", Variant::RacingKings);
        assert!(racing_win.outcome().is_over());
        assert_eq!(racing_win.goal_squares(), Bitboard::from_rank(Rank::Eighth));

        // Horde has no white king, no goals, and still has legal moves.
        let horde = model(
            "rnbqkbnr/pppppppp/8/1PP2PP1/PPPPPPPP/PPPPPPPP/PPPPPPPP/PPPPPPPP w kq - 0 1",
            Variant::Horde,
        );
        assert_eq!(horde.piece_at(Square::E1), None);
        assert!(!horde.legal_moves().is_empty());
        assert_eq!(horde.check_square(), None);
        assert!(horde.goal_squares().is_empty());
        assert_eq!(horde.piece_at(Square::H8).map(|p| p.color), Some(Color::Black));

        // Atomic blast geometry and capture win.
        assert_eq!(atomic_blast_squares(Square::A1).count(), 4);
        assert_eq!(atomic_blast_squares(Square::D4).count(), 9);
        assert!(atomic_blast_squares(Square::E7).contains(Square::E8));
        let mut atomic = model("4k3/4p3/8/8/8/8/8/4R1K1 w - - 0 1", Variant::Atomic);
        let capture = atomic.position().parse_uci("e1e7").unwrap();
        assert!(capture.is_capture());
        let blast = atomic_blast_for_move(atomic.position(), capture);
        assert!(blast.contains(Square::E7));
        assert!(blast.contains(Square::E8));
        assert_eq!(blast.count(), 9); // full 3x3 around e7
        assert!(atomic.apply_move(capture));
        assert_eq!(atomic.piece_at(Square::E7), None);
        assert_eq!(atomic.piece_at(Square::E8), None);
        assert_eq!(atomic.outcome().winner(), Some(Color::White));

        // Antichess forced capture and inverted ending.
        let antichess = model("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", Variant::Antichess);
        assert_eq!(antichess.legal_moves().len(), 1);
        assert_eq!(antichess.check_square(), None);
        let empty_white = model("4k3/8/8/8/8/8/8/8 w - - 0 1", Variant::Antichess);
        assert_eq!(empty_white.outcome().winner(), Some(Color::White));
    }

    #[test]
    fn every_variant_starts_with_legal_moves_and_correct_metadata() {
        for variant in Variant::ALL {
            let position = GamePosition::start(variant);
            assert_eq!(position.variant(), variant);
            let mut board = BoardModel::new(position);
            assert!(!board.legal_moves().is_empty(), "{variant:?}");
            assert_eq!(board.check_square(), None, "{variant:?}");
            assert!(board.goal_squares() == variant_goal_squares(variant));
            assert_eq!(board.remaining_checks().is_some(), variant == Variant::ThreeCheck);
            assert_eq!(board.pockets().is_some(), variant == Variant::Crazyhouse);
            let mv = board.legal_moves()[0];
            assert!(board.apply_move(mv), "{variant:?}");
            assert_eq!(board.turn(), Color::Black, "{variant:?}");
            assert!(board.last_move().is_some());
        }
    }

    #[test]
    fn last_move_handles_drops_and_castling() {
        let drop = Move::Put { role: Role::Knight, to: Square::E4 };
        let last = LastMove::from_move(drop);
        assert_eq!(last.from, None);
        assert_eq!(last.to, Square::E4);
        assert!(last.contains(Square::E4));
        assert_eq!(last.squares(), [None, Some(Square::E4), None, None]);

        let castle = Move::Castle { king: Square::F1, rook: Square::H1 };
        let last = LastMove::from_move(castle);
        assert_eq!(last.from, Some(Square::F1));
        assert_eq!(last.to, Square::G1);
        assert_eq!(last.rook_from, Some(Square::H1));
        assert_eq!(last.rook_to, Some(Square::F1));
        assert!(last.contains(Square::H1));
        assert!(last.contains(Square::F1));
        assert_eq!(board_target(castle), Square::G1);
        assert_eq!(castle_rook_to(castle), Some(Square::F1));

        // Handling an ep square / promotion keeps from/to and does not duplicate rules.
        let promo = Move::Normal {
            role: Role::Pawn,
            from: Square::A7,
            capture: None,
            to: Square::A8,
            promotion: Some(Role::Queen),
        };
        let last = LastMove::from_move(promo);
        assert_eq!(last.from, Some(Square::A7));
        assert_eq!(last.to, Square::A8);
    }

    #[test]
    fn animation_plan_follows_speed_editing_and_capture() {
        let mut board = BoardModel::new(GamePosition::start(Variant::Standard));
        assert_eq!(board.animation_duration_ms(), 200);
        let mv = board.position().parse_uci("e2e4").unwrap();
        assert!(board.apply_move(mv));
        assert_eq!(board.animation_duration_ms(), 200);
        let plan = *board.animation_plan();
        assert_eq!(plan.moving().count(), 1);
        assert_eq!(plan.moving().next().unwrap().from, Square::E2);
        assert_eq!(plan.moving().next().unwrap().to, Square::E4);
        assert!(board.animation_serial() > 0);

        let mut opts = board.options();
        opts.animation.speed = AnimationSpeed::Fast;
        board.set_options(opts);
        assert_eq!(board.animation_duration_ms(), 120);
        opts.animation.speed = AnimationSpeed::None;
        board.set_options(opts);
        assert_eq!(board.animation_duration_ms(), 0);
        let mut none_board = BoardModel::new(GamePosition::start(Variant::Standard));
        none_board.set_options(opts);
        let mv = none_board.position().parse_uci("e2e4").unwrap();
        assert!(none_board.apply_move(mv));
        assert!(none_board.animation_plan().is_empty());

        opts.animation.speed = AnimationSpeed::Normal;
        opts.editing = true;
        let mut edit_board = BoardModel::new(GamePosition::start(Variant::Standard));
        edit_board.set_options(opts);
        assert_eq!(edit_board.animation_duration_ms(), 0);
        assert!(edit_board.animation_plan().is_empty());

        // Capture fades the captured piece in diff; atomic capture starts blast.
        let mut capture = model("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", Variant::Standard);
        let mv = capture.position().parse_uci("e4d5").unwrap();
        assert!(capture.apply_move(mv));
        assert!(capture.animation_plan().fading().any(|f| f.square == Square::D5));

        let mut atomic = model("4k3/4p3/8/8/8/8/8/4R1K1 w - - 0 1", Variant::Atomic);
        let mv = atomic.position().parse_uci("e1e7").unwrap();
        assert!(atomic.apply_move(mv));
        let explosion = atomic.explosion().expect("atomic blast");
        assert!(explosion.squares.contains(Square::E7));
        assert_eq!(explosion.stage, 1);
        assert!(atomic.advance_explosion());
        assert_eq!(atomic.explosion().unwrap().stage, 2);
        assert!(!atomic.advance_explosion());
        assert!(atomic.explosion().is_none());
        atomic.explode(chess_core::Bitboard::CENTER);
        assert!(atomic.explosion().is_some());
        atomic.clear_explosion();
        assert!(atomic.explosion().is_none());
    }

    #[test]
    fn click_to_play_engine_arrows() {
        let mut board = BoardModel::new(GamePosition::start(Variant::Standard));
        board.set_overlay_shapes(&[Shape::arrow(Square::E2, Square::E4, Brush::Blue)]);
        let geometry = BoardGeometry::new(0.0, 0.0, 800.0, super::super::Orientation::White);
        let from = geometry.square_center(Square::E2);
        let to = geometry.square_center(Square::E4);
        let midpoint = ((from.0 + to.0) * 0.5, (from.1 + to.1) * 0.5);
        assert_eq!(
            board.overlay_arrow_at(&geometry, midpoint),
            Some((Square::E2, Square::E4))
        );
        let mv = board
            .pointer_down_at(&geometry, midpoint, PointerButton::Left, Modifiers::NONE)
            .expect("engine arrow move");
        assert_eq!(board.position().uci(mv), "e2e4");
        assert!(board.selected().is_none());

        // User-drawn arrows are not engine arrows; click_arrows=false disables it.
        let mut user = BoardModel::new(GamePosition::start(Variant::Standard));
        user.toggle_arrow(Square::E2, Square::E4, Brush::Green);
        assert!(user.overlay_arrow_at(&geometry, midpoint).is_none());
        let mut disabled = BoardModel::new(GamePosition::start(Variant::Standard));
        disabled.set_overlay_shapes(&[Shape::arrow(Square::E2, Square::E4, Brush::Blue)]);
        let mut opts = disabled.options();
        opts.click_arrows = false;
        disabled.set_options(opts);
        assert!(
            disabled
                .pointer_down_at(&geometry, midpoint, PointerButton::Left, Modifiers::NONE)
                .is_none()
        );
        // Clicking own movable piece still selects rather than playing the arrow.
        let mut pick = BoardModel::new(GamePosition::start(Variant::Standard));
        pick.set_overlay_shapes(&[Shape::arrow(Square::E2, Square::E4, Brush::Blue)]);
        let e2_center = geometry.square_center(Square::E2);
        assert!(pick
            .pointer_down_at(&geometry, e2_center, PointerButton::Left, Modifiers::NONE)
            .is_none());
        assert_eq!(pick.selected(), Some(Square::E2));
    }

    #[test]
    fn force_en_passant_restricts_dests_to_ep_square() {
        let pos = pos("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", Variant::Standard);
        let mut board = BoardModel::new(pos);
        assert!(bit(board.dest_mask(Square::E5), Square::D6));
        assert!(bit(board.dest_mask(Square::E5), Square::E6));
        let mut opts = board.options();
        opts.force_en_passant = true;
        board.set_options(opts);
        assert_eq!(board.dest_mask(Square::E5), 1u64 << Square::D6.to_u32());
        assert_eq!(board.dest_mask(Square::E1), 0);
        board.pointer_down(Square::E5, PointerButton::Left, Modifiers::NONE);
        assert_eq!(board.active_dests(), 1u64 << Square::D6.to_u32());
    }

    #[test]
    fn editing_free_placement_drag_delete_pockets_and_fen() {
        let mut opts = BoardOptions::default();
        opts.editing = true;
        let mut board = BoardModel::new(GamePosition::start(Variant::Standard));
        board.set_options(opts);
        assert!(board.is_editing());
        assert_eq!(board.animation_duration_ms(), 0);
        assert_eq!(board.edit_revision(), 0);

        // Palette selection places a chosen piece on a clicked square.
        let black_queen = Piece { color: Color::Black, role: Role::Queen };
        assert!(board.select_edit_piece(Some(black_queen)));
        assert_eq!(board.edit_place_piece(), Some(black_queen));
        assert!(board
            .pointer_down(Square::E4, PointerButton::Left, Modifiers::NONE)
            .is_none());
        assert_eq!(board.piece_at(Square::E4), Some(black_queen));
        assert_eq!(board.edit_revision(), 1);
        assert!(board.edit_fen().unwrap().contains("4q3"));

        // Click-click free move replaces the destination and keeps the piece.
        assert!(board.select_edit_piece(None));
        assert!(board
            .pointer_down(Square::E2, PointerButton::Left, Modifiers::NONE)
            .is_none());
        assert_eq!(board.selected(), Some(Square::E2));
        assert!(board
            .pointer_down(Square::E4, PointerButton::Left, Modifiers::NONE)
            .is_none());
        let moved = board.piece_at(Square::E4).unwrap();
        assert_eq!(moved.color, Color::White);
        assert_eq!(moved.role, Role::Pawn);
        assert_eq!(board.piece_at(Square::E2), None);
        assert!(board.edit_revision() >= 2);

        // Drag free move and drops off board (non-Crazyhouse deletes).
        assert!(board
            .pointer_down(Square::D1, PointerButton::Left, Modifiers::NONE)
            .is_none());
        board.pointer_move(Some(Square::D3));
        board.pointer_up(Some(Square::D3), PointerButton::Left);
        assert_eq!(board.piece_at(Square::D3).map(|p| p.role), Some(Role::Queen));
        assert_eq!(board.piece_at(Square::D1), None);
        assert!(board
            .pointer_down(Square::D3, PointerButton::Left, Modifiers::NONE)
            .is_none());
        board.pointer_move(None);
        board.pointer_up(None, PointerButton::Left);
        assert_eq!(board.piece_at(Square::D3), None);

        // Right-click annotations still work in editing mode.
        board.pointer_down(Square::A1, PointerButton::Right, Modifiers::NONE);
        board.pointer_up(Some(Square::A2), PointerButton::Right);
        assert_eq!(board.user_shapes().len(), 1);

        // Leaving editing resets local selection state and restores normal mode.
        let mut opts = board.options();
        opts.editing = false;
        board.set_options(opts);
        assert!(!board.is_editing());
        assert_eq!(board.animation_duration_ms(), 200);
        assert!(board.pointer_down(Square::E2, PointerButton::Left, Modifiers::NONE).is_none());
        // Position is unchanged (edits are emitted as FEN for the owner to apply).
        assert_eq!(board.piece_at(Square::E4), None);
        assert_eq!(board.piece_at(Square::E2).map(|p| p.role), Some(Role::Pawn));

        // Crazyhouse pocket editing: add/remove, board-to-pocket, FEN pockets.
        let mut crazy_opts = BoardOptions::default();
        crazy_opts.editing = true;
        let mut crazy = BoardModel::new(
            GamePosition::from_fen_variant(
                "4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1",
                Variant::Crazyhouse,
            )
            .unwrap(),
        );
        crazy.set_options(crazy_opts);
        assert!(crazy.edit_add_pocket_piece(Color::White, Role::Knight));
        assert!(crazy.edit_remove_pocket_piece(Color::White, Role::Queen));
        assert!(crazy.edit_set_piece(
            Square::E4,
            Piece { color: Color::White, role: Role::Rook }
        ));
        assert!(crazy.edit_move_piece_to_pocket(Square::E4, Color::Black));
        assert_eq!(crazy.piece_at(Square::E4), None);
        assert_eq!(crazy.pocket_count(Color::White, Role::Knight), 1);
        assert_eq!(crazy.pocket_count(Color::Black, Role::Rook), 1);
        let fen = crazy.edit_fen().unwrap();
        assert!(fen.contains("[Nr]"), "{fen}");
        let parsed = GamePosition::from_fen_variant(&fen, Variant::Crazyhouse).unwrap();
        assert_eq!(parsed.pocket(Color::White).unwrap().knight, 1);
        assert_eq!(parsed.pocket(Color::Black).unwrap().rook, 1);
    }

    #[test]
    fn material_rows_use_current_position_or_edit_board() {
        let board = BoardModel::new(GamePosition::start(Variant::Standard));
        assert_eq!(board.material().diff, 0);
        assert!(board
            .material_row(MaterialDisplayMode::Diff, Color::White)
            .is_none());
        let mut editing = BoardModel::new(
            GamePosition::from_fen_variant(
                "rnb1kbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                Variant::Standard,
            )
            .unwrap(),
        );
        let mut opts = editing.options();
        opts.editing = true;
        editing.set_options(opts);
        assert_eq!(editing.material().diff, 9);
        assert!(editing.edit_erase_square(Square::D1));
        assert_eq!(editing.piece_at(Square::D1), None);
    }
}
