//! Optional GPUI rendering and input layer (`gpui-ui` feature).
//!
//! The view owns a [`BoardModel`] and paints it with Aero [`ThemeTokens`] and
//! adaptive typography/layout metrics. Assets are never embedded here: boards
//! are supplied as `SharedString` paths via [`BoardView::set_board_image`] and
//! pieces through [`PieceProvider`], with a glyph/shape fallback so the board
//! works before any assets are wired.
//!
//! Layout: the board is always square and fits the available column (minus an
//! optional Crazyhouse pocket rail and outside-coordinate gutter). The outer
//! probe measures the column width on prepaint and snaps the board to whole
//! device-pixel cells for the current `scale_factor`; logical pixels are used
//! throughout GPUI layout/painting, so high-DPI stays crisp without manual
//! physical-pixel math.

use std::time::Duration;

use chess_core::{Color, GamePosition, Move, Piece, Square, Variant};
use gpui::{
    Animation, AnimationExt as _, AnyElement, Bounds, Context, Div, ElementId, EventEmitter,
    FontWeight, Hsla, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, Pixels, Point, Render, ScrollDelta, ScrollEvent, SharedString,
    Window, canvas, deferred, div, img, point, prelude::*, px,
    relative,
};

use crate::gpui_ui::SANS_FAMILY;
use crate::theme::Color as AeroColor;

use super::geometry::{BoardGeometry, Orientation, snap_board_size};
use super::material::MaterialDisplayMode;
use super::model::{
    BoardModel, BoardOptions, CoordinateStyle, LastMove, PointerButton, Premove, PromotionState,
};
use super::shapes::{Modifiers as BoardModifiers, Shape};
use super::style::{
    ALL_PIECES, BOARD_3D_IMAGE_HEIGHT, BOARD_3D_IMAGE_TOP, BoardPalette, BoardSquareTexture,
    BoardStyle, COORDS_3D_FILES_BOTTOM, PIECE_3D_HEIGHT, PIECE_3D_LEFT, PIECE_3D_TOP,
    PIECE_3D_WIDTH, asset_paths,
};

const PIECE_GLYPH_RATIO: f32 = 0.68;
const FALLBACK_DISC_RATIO: f32 = 0.78;
const HINT_DOT_RATIO: f32 = 0.26;
const HINT_RING_BORDER_RATIO: f32 = 0.08;
const CIRCLE_INSET_RATIO: f32 = 0.07;
const CIRCLE_BORDER_RATIO: f32 = 0.07;
const PROMOTION_PAD_RATIO: f32 = 0.04;
const POCKET_PIECE_RATIO: f32 = 0.62;
const ARROW_SHAFT_RATIO: f32 = 0.095;
const ARROW_HEAD_HALF_RATIO: f32 = 0.27;
const ARROW_HEAD_LEN_RATIO: f32 = 0.56;
const ARROW_START_RATIO: f32 = 0.18;

/// Resolves the image for a piece in the active set. Implementations must be
/// cheap (`SharedString` clones / cached paths): `image` is called per visible
/// piece per frame. Returning `None` paints the built-in glyph disc fallback.
pub trait PieceProvider {
    fn image(&self, piece: Piece) -> Option<SharedString>;

    /// Share of the square filled by the image; defaults to the old app's 0.94.
    fn piece_scale(&self) -> f32 {
        0.94
    }
}

/// Fallback provider: always paints the glyph/shape piece.
#[derive(Clone, Copy, Debug, Default)]
pub struct GlyphPieceProvider;

impl PieceProvider for GlyphPieceProvider {
    fn image(&self, _piece: Piece) -> Option<SharedString> {
        None
    }
}

/// Fixed table of pre-resolved piece image sources indexed by
/// [`asset_paths::piece_index`], so rendering never formats paths.
#[derive(Clone)]
pub struct TablePieceProvider {
    images: [Option<SharedString>; 12],
}

impl Default for TablePieceProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl TablePieceProvider {
    pub fn new() -> Self {
        Self {
            images: std::array::from_fn(|_| None),
        }
    }

    pub fn from_lookup(mut lookup: impl FnMut(Piece) -> Option<SharedString>) -> Self {
        let mut table = Self::new();
        for piece in ALL_PIECES {
            table.images[asset_paths::piece_index(piece)] = lookup(piece);
        }
        table
    }

    pub fn set(&mut self, piece: Piece, image: Option<SharedString>) {
        self.images[asset_paths::piece_index(piece)] = image;
    }
}

impl PieceProvider for TablePieceProvider {
    fn image(&self, piece: Piece) -> Option<SharedString> {
        self.images[asset_paths::piece_index(piece)].clone()
    }
}

/// Events emitted to the owning screen/controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardEvent {
    /// A legal move (click, drag, drop, engine-arrow click or promotion
    /// choice) is ready to play.
    Moved(Move),
    /// The queued premove changed (queued, replaced or cancelled).
    PremoveChanged(Option<Premove>),
    /// User arrows/circles changed or were cleared.
    AnnotationsChanged,
    /// Position Setup edit produced a new FEN (preserving the original turn /
    /// castling / en passant / clocks suffix and Crazyhouse pockets).
    PositionEdited(String),
    /// Board wheel scrolled while `scroll_through_moves` is enabled:
    /// `true` = next move, `false` = previous move (`Board.tsx` onWheel).
    ScrollStep(bool),
}

/// GPUI board entity.
pub struct BoardView {
    id: ElementId,
    model: BoardModel,
    style: BoardStyle,
    provider: Box<dyn PieceProvider>,
    board_image: Option<SharedString>,
    board_side: Pixels,
    max_side: Option<Pixels>,
    bounds: Bounds<Pixels>,
    drag_point: Option<Point<Pixels>>,
    suppress_next_animation: bool,
    /// Bounds of the black/white pocket sides (`0` black, `1` white) for
    /// Crazyhouse board-to-pocket drops while editing.
    pocket_bounds: [Bounds<Pixels>; 2],
}

impl EventEmitter<BoardEvent> for BoardView {}

impl BoardView {
    pub fn new(id: impl Into<ElementId>, position: GamePosition) -> Self {
        Self {
            id: id.into(),
            model: BoardModel::new(position),
            style: BoardStyle::default(),
            provider: Box::new(GlyphPieceProvider),
            board_image: None,
            board_side: px(480.0),
            max_side: None,
            bounds: Bounds::default(),
            drag_point: None,
            suppress_next_animation: false,
            pocket_bounds: [Bounds::default(), Bounds::default()],
        }
    }

    pub fn with_style(mut self, style: BoardStyle) -> Self {
        self.style = style;
        self
    }

    pub fn with_options(mut self, options: BoardOptions) -> Self {
        self.model.set_options(options);
        self
    }

    pub fn with_piece_provider(mut self, provider: Box<dyn PieceProvider>) -> Self {
        self.provider = provider;
        self
    }

    pub fn with_board_image(mut self, image: Option<SharedString>) -> Self {
        self.board_image = image;
        self
    }

    pub fn with_max_side(mut self, max_side: Pixels) -> Self {
        self.max_side = Some(max_side);
        self
    }

    pub fn model(&self) -> &BoardModel {
        &self.model
    }

    pub fn model_mut(&mut self) -> &mut BoardModel {
        &mut self.model
    }

    pub fn style(&self) -> &BoardStyle {
        &self.style
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    pub fn set_style(&mut self, style: BoardStyle, cx: &mut Context<Self>) {
        if self.style != style {
            self.style = style;
            cx.notify();
        }
    }

    pub fn set_options(&mut self, options: BoardOptions, cx: &mut Context<Self>) {
        if self.model.options() != options {
            self.model.set_options(options);
            self.drag_point = None;
            cx.notify();
        }
    }

    pub fn set_orientation(&mut self, orientation: Orientation, cx: &mut Context<Self>) {
        if self.model.orientation() != orientation {
            self.model.set_orientation(orientation);
            cx.notify();
        }
    }

    pub fn flip(&mut self, cx: &mut Context<Self>) {
        self.model.flip();
        cx.notify();
    }

    pub fn set_editing(&mut self, editing: bool, cx: &mut Context<Self>) {
        if self.model.options().editing != editing {
            let mut options = self.model.options();
            options.editing = editing;
            self.model.set_options(options);
            self.drag_point = None;
            cx.notify();
        }
    }

    pub fn select_edit_piece(&mut self, piece: Option<Piece>, cx: &mut Context<Self>) -> bool {
        let changed = self.model.select_edit_piece(piece);
        if changed {
            cx.notify();
        }
        changed
    }

    pub fn toggle_edit_piece(&mut self, piece: Piece, cx: &mut Context<Self>) -> bool {
        let changed = self.model.toggle_edit_piece(piece);
        if changed {
            cx.notify();
        }
        changed
    }

    pub fn set_position(
        &mut self,
        position: GamePosition,
        last_move: Option<LastMove>,
        cx: &mut Context<Self>,
    ) {
        if self.model.position() == &position && self.model.last_move() == last_move {
            return;
        }
        self.model.set_position_with_last_move(position, last_move);
        if std::mem::take(&mut self.suppress_next_animation) {
            self.model.clear_animation();
        }
        self.drag_point = None;
        cx.notify();
    }

    pub fn set_overlay_shapes(&mut self, shapes: &[Shape], cx: &mut Context<Self>) {
        self.model.set_overlay_shapes(shapes);
        cx.notify();
    }

    pub fn set_piece_provider(
        &mut self,
        provider: Box<dyn PieceProvider>,
        cx: &mut Context<Self>,
    ) {
        self.provider = provider;
        cx.notify();
    }

    pub fn set_board_image(&mut self, image: Option<SharedString>, cx: &mut Context<Self>) {
        self.board_image = image;
        cx.notify();
    }

    pub fn set_max_side(&mut self, max_side: Option<Pixels>, cx: &mut Context<Self>) {
        self.max_side = max_side;
        cx.notify();
    }

    /// Resolves a queued premove after `set_position` once it is legal again.
    ///
    /// Returns the legal move to play, if any. Always clears the queued premove
    /// when it is no longer pending for the opponent's turn, and emits
    /// `BoardEvent::PremoveChanged(None)` so controllers stay in sync.
    pub fn take_ready_premove(&mut self, cx: &mut Context<Self>) -> Option<Move> {
        let before = self.model.premove();
        let mv = self.model.take_ready_premove();
        if self.model.premove() != before {
            cx.emit(BoardEvent::PremoveChanged(self.model.premove()));
            cx.notify();
        } else if mv.is_some() {
            cx.notify();
        }
        mv
    }

    /// Clears any queued premove and emits `PremoveChanged(None)` when it changed.
    pub fn clear_premove(&mut self, cx: &mut Context<Self>) -> bool {
        let before = self.model.premove();
        if before.is_none() {
            return false;
        }
        self.model.clear_premove();
        cx.emit(BoardEvent::PremoveChanged(None));
        cx.notify();
        true
    }

    /// Current queued premove, if any.
    pub fn premove(&self) -> Option<Premove> {
        self.model.premove()
    }

    /// Applies a legal move to the displayed position and notifies the view.
    /// Returns false when the move is illegal for the current position.
    pub fn apply_move(&mut self, mv: Move, cx: &mut Context<Self>) -> bool {
        let ok = self.model.apply_move(mv);
        if ok {
            self.drag_point = None;
            cx.notify();
        }
        ok
    }

    /// `<ShowMaterial>` display row for one side: captured/signed pieces in
    /// ShowMaterial order plus the `+N` lead. Returns an empty div when there
    /// is nothing to show (mode `none`, even material or no captures).
    pub fn material_strip(&self, color: Color, mode: MaterialDisplayMode) -> Div {
        let Some(row) = self.model.material_row(mode, color) else {
            return div();
        };
        let metrics = self.style.metrics;
        let tokens = self.style.tokens;
        let piece_size = px(metrics.typography.rem_px(1.1));
        let overlap = f32::from(piece_size) * 0.32;
        let mut strip = div().flex().flex_row().items_center().gap(px(metrics.spacing.xs));
        let mut group = div().flex().flex_row().items_center();
        let mut first = true;
        for (role, count) in row.roles() {
            let piece = Piece { color, role };
            for _ in 0..count {
                let mut item = div()
                    .relative()
                    .flex_none()
                    .size(piece_size)
                    .child(self.piece_element(piece, piece_size));
                if !first {
                    item = item.ml(px(-overlap));
                }
                first = false;
                group = group.child(item);
            }
        }
        strip = strip.child(group);
        if let Some(lead) = row.lead {
            strip = strip.child(lead_digits(lead, metrics, tokens.ink));
        }
        strip
    }

    /// Convenience wrapper accepting stored mode text (`"diff"`, `"all"`,
    /// `"none"`).
    pub fn material_strip_stored(&self, color: Color, mode: &str) -> Div {
        self.material_strip(color, MaterialDisplayMode::parse_stored(mode))
    }

    fn piece_element(&self, piece: Piece, size: Pixels) -> AnyElement {
        if let Some(source) = self.provider.image(piece) {
            let scale = self.provider.piece_scale().clamp(0.4, 1.0);
            let target = px((f32::from(size) * scale).round().max(1.0));
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    img(source)
                        .w(target)
                        .h(target)
                        .object_fit(gpui::ObjectFit::Contain),
                )
                .into_any_element();
        }
        let tokens = self.style.tokens;
        let (disc, glyph_color) = if piece.color.is_white() {
            (AeroColor::rgb(246, 247, 249), tokens.ink)
        } else {
            (AeroColor::rgb(27, 31, 38), AeroColor::rgb(245, 247, 250))
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(relative(FALLBACK_DISC_RATIO))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(aero_rgba(disc))
                    .font_family(SANS_FAMILY)
                    .font_weight(FontWeight::BOLD)
                    .text_size(size * PIECE_GLYPH_RATIO)
                    .text_color(aero_rgba(glyph_color))
                    .child(asset_paths::piece_glyph(piece)),
            )
            .into_any_element()
    }

    fn board_geometry(&self) -> BoardGeometry {
        BoardGeometry::new_rect(
            f32::from(self.bounds.origin.x),
            f32::from(self.bounds.origin.y),
            f32::from(self.bounds.size.width),
            f32::from(self.bounds.size.height),
            self.model.orientation(),
        )
    }

    fn square_at_event(&self, position: Point<Pixels>) -> Option<Square> {
        self.board_geometry()
            .hit_square((f32::from(position.x), f32::from(position.y)))
    }

    fn pocket_at(&self, position: Point<Pixels>) -> Option<Color> {
        for index in 0..2usize {
            let bounds = self.pocket_bounds[index];
            if bounds.size.width > px(0.0) && bounds.contains(&position) {
                return Some(if index == 0 { Color::Black } else { Color::White });
            }
        }
        None
    }

    fn emit_edit_if_changed(
        &mut self,
        before_revision: u64,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.model.edit_revision() != before_revision {
            if let Some(fen) = self.model.edit_fen() {
                cx.emit(BoardEvent::PositionEdited(fen));
            }
            return true;
        }
        false
    }

    fn handle_mouse_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(button) = pointer_button(event.button) else {
            return;
        };
        let before_premove = self.model.premove();
        let before_shapes = *self.model.user_shapes();
        let before_revision = self.model.edit_revision();
        let modifiers = BoardModifiers {
            shift: event.modifiers.shift,
            control: event.modifiers.control,
            alt: event.modifiers.alt,
        };
        let geometry = self.board_geometry();
        let point = (f32::from(event.position.x), f32::from(event.position.y));
        let mv = self
            .model
            .pointer_down_at(&geometry, point, button, modifiers);
        if self.model.drag().is_some() {
            self.drag_point = Some(event.position);
        }
        if self.model.premove() != before_premove {
            cx.emit(BoardEvent::PremoveChanged(self.model.premove()));
        }
        if *self.model.user_shapes() != before_shapes {
            cx.emit(BoardEvent::AnnotationsChanged);
        }
        self.emit_edit_if_changed(before_revision, cx);
        if let Some(mv) = mv {
            cx.emit(BoardEvent::Moved(mv));
        }
        cx.notify();
    }

    fn handle_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.model.drag().is_none() {
            return;
        }
        self.drag_point = Some(event.position);
        let square = self.square_at_event(event.position);
        self.model.pointer_move(square);
        self.model.mark_dragging();
        cx.notify();
    }

    fn handle_mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        let Some(button) = pointer_button(event.button) else {
            return;
        };
        let target = self.square_at_event(event.position);
        let before_premove = self.model.premove();
        let before_shapes = *self.model.user_shapes();
        let before_revision = self.model.edit_revision();
        // Crazyhouse editing: drag a board piece onto a pocket side.
        if button == PointerButton::Left
            && self.model.options().editing
            && let Some(drag) = self.model.drag()
            && drag.moved
            && let Some(pocket_color) = self.pocket_at(event.position)
        {
            self.model
                .edit_move_piece_to_pocket(drag.from, pocket_color);
            self.model.cancel_pointer();
            self.drag_point = None;
            self.emit_edit_if_changed(before_revision, cx);
            cx.notify();
            return;
        }
        let was_drag = self.model.drag().is_some_and(|drag| drag.moved);
        let mv = self.model.pointer_up(target, button);
        self.drag_point = None;
        if was_drag && mv.is_some() {
            self.suppress_next_animation = true;
        }
        if self.model.premove() != before_premove {
            cx.emit(BoardEvent::PremoveChanged(self.model.premove()));
        }
        if *self.model.user_shapes() != before_shapes {
            cx.emit(BoardEvent::AnnotationsChanged);
        }
        self.emit_edit_if_changed(before_revision, cx);
        if let Some(mv) = mv {
            cx.emit(BoardEvent::Moved(mv));
        }
        cx.notify();
    }

    fn handle_scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        if !self.model.options().interactive || !self.model.options().scroll_through_moves {
            return;
        }
        let forward = match event.delta {
            ScrollDelta::Lines(delta) => delta.y > 0.0,
            ScrollDelta::Pixels(delta) => f32::from(delta.y) > 0.0,
        };
        cx.emit(BoardEvent::ScrollStep(forward));
    }

    fn render_base_layer(
        &self,
        palette: BoardPalette,
        orientation: Orientation,
        side: Pixels,
    ) -> Div {
        let mut grid = div().absolute().inset_0().flex().flex_col();
        for row in 0..8u32 {
            let mut row_el = div().flex().flex_1().flex_row();
            for column in 0..8u32 {
                let Some(square) = orientation.square_at_grid(column, row) else {
                    continue;
                };
                let paint = palette.square_paint(square);
                let mut square_el = div()
                    .relative()
                    .flex_1()
                    .bg(aero_rgba(paint.top));
                if paint.bottom != paint.top || paint.mid != paint.top {
                    // Three vertical stops approximating the SVG gradients.
                    let mid_color = paint.mid;
                    let bottom_color = paint.bottom;
                    square_el = square_el.child(
                        div()
                            .absolute()
                            .left_0()
                            .top(relative(0.48))
                            .w_full()
                            .h(relative(0.16))
                            .bg(aero_rgba(mid_color)),
                    );
                    square_el = square_el.child(
                        div()
                            .absolute()
                            .left_0()
                            .top(relative(0.64))
                            .w_full()
                            .h(relative(0.36))
                            .bg(aero_rgba(bottom_color)),
                    );
                }
                if let Some(sheen) = paint.sheen {
                    square_el = square_el.child(
                        div()
                            .absolute()
                            .left_0()
                            .top(relative(0.0))
                            .w_full()
                            .h(relative(0.48))
                            .bg(aero_rgba(sheen)),
                    );
                }
                // Bevel lines from squareTextureDefs (top/left light, bottom/right shade).
                // Only custom textures draw them; flat SVG/bitmap boards already carry their own bevels.
                if paint.texture != BoardSquareTexture::Flat {
                    square_el = square_el
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .w_full()
                                .h(relative(0.025))
                                .bg(aero_rgba(paint.edge_light)),
                        )
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .w(relative(0.025))
                                .h_full()
                                .bg(aero_rgba(paint.edge_light)),
                        )
                        .child(
                            div()
                                .absolute()
                                .right(px(0.0))
                                .bottom(px(0.0))
                                .w_full()
                                .h(relative(0.02))
                                .bg(aero_rgba(paint.edge_dark)),
                        )
                        .child(
                            div()
                                .absolute()
                                .right(px(0.0))
                                .bottom(px(0.0))
                                .w(relative(0.02))
                                .h_full()
                                .bg(aero_rgba(paint.edge_dark)),
                        );
                }
                row_el = row_el.child(square_el);
            }
            grid = grid.child(row_el);
        }
        let _ = side;
        grid
    }

    fn render_overlay_layer(
        &self,
        palette: BoardPalette,
        orientation: Orientation,
        _side: Pixels,
        board_height: Pixels,
    ) -> Div {
        let metrics = self.style.metrics;
        let options = self.model.options();
        let last = self.model.last_move_highlighted();
        let selected = self.model.selected();
        let premove = self.model.premove();
        let checked = options
            .show_check
            .then(|| self.model.check_square())
            .flatten();
        let goals = if options.editing {
            chess_core::Bitboard::EMPTY
        } else {
            self.model.goal_squares()
        };
        let file_bottom = if self.style.face.is_3d() {
            px(metrics.spacing.xs + f32::from(board_height) * COORDS_3D_FILES_BOTTOM)
        } else {
            px(metrics.spacing.xs)
        };
        let show_inside = matches!(
            options.coordinates,
            CoordinateStyle::Inside | CoordinateStyle::InsideAll
        );
        let show_all = options.coordinates == CoordinateStyle::InsideAll;
        if last.is_none()
            && selected.is_none()
            && premove.is_none()
            && checked.is_none()
            && goals.is_empty()
            && !show_inside
        {
            return div().absolute().inset_0();
        }
        let label_size = px(metrics.typography.px(crate::typography::TextRole::Micro));
        let label_pad = px((metrics.spacing.xs * 0.75).max(2.0));
        let mut layer = div().absolute().inset_0();
        for row in 0..8u32 {
            for column in 0..8u32 {
                let Some(square) = orientation.square_at_grid(column, row) else {
                    continue;
                };
                let last_here = last.is_some_and(|last| last.contains(square));
                let goal_here = goals.contains(square);
                let selected_here = selected == Some(square);
                let premove_here = premove
                    .is_some_and(|premove| premove.from == square || premove.to == square);
                let checked_here = checked == Some(square);
                let rank_here = show_inside && (show_all || column == 0);
                let file_here = show_inside && (show_all || row == 7);
                if !(last_here
                    || goal_here
                    || selected_here
                    || premove_here
                    || checked_here
                    || rank_here
                    || file_here)
                {
                    continue;
                }
                let mut square_el = div()
                    .absolute()
                    .left(relative(column as f32 / 8.0))
                    .top(relative(row as f32 / 8.0))
                    .size(relative(0.125));
                if last_here {
                    square_el = square_el.child(div().absolute().inset_0().bg(aero_rgba(palette.last_move)));
                }
                if goal_here {
                    let color = if self.model.variant() == Variant::RacingKings {
                        palette.racing_band
                    } else {
                        palette.goal
                    };
                    square_el = square_el.child(div().absolute().inset_0().bg(aero_rgba(color)));
                }
                if selected_here {
                    square_el = square_el.child(div().absolute().inset_0().bg(aero_rgba(palette.selected)));
                }
                if premove_here {
                    square_el = square_el.child(div().absolute().inset_0().bg(aero_rgba(palette.premove)));
                }
                if checked_here {
                    square_el = square_el.child(div().absolute().inset_0().bg(aero_rgba(palette.check)));
                }
                if show_inside {
                    let text_color = palette.coordinate_color(square);
                    if rank_here {
                        let rank = square.rank().to_u32() as usize;
                        square_el = square_el.child(
                            div()
                                .absolute()
                                .left(label_pad)
                                .top(label_pad)
                                .font_family(SANS_FAMILY)
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(label_size)
                                .text_color(aero_rgba(text_color))
                                .opacity(0.78)
                                .child(RANK_LABELS[rank]),
                        );
                    }
                    if file_here {
                        let file = square.file().to_u32() as usize;
                        square_el = square_el.child(
                            div()
                                .absolute()
                                .right(label_pad)
                                .bottom(file_bottom)
                                .font_family(SANS_FAMILY)
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(label_size)
                                .text_color(aero_rgba(text_color))
                                .opacity(0.78)
                                .child(FILE_LABELS[file]),
                        );
                    }
                }
                layer = layer.child(square_el);
            }
        }
        layer
    }

    fn render_outside_coordinates(
        &self,
        _palette: BoardPalette,
        orientation: Orientation,
        side: Pixels,
        board_height: Pixels,
        margin: f32,
    ) -> Div {
        let metrics = self.style.metrics;
        let cell_width = f32::from(side) / 8.0;
        let cell_height = f32::from(board_height) / 8.0;
        let label_size = px(metrics.typography.px(crate::typography::TextRole::Micro));
        let mut layer = div().absolute().inset_0();
        for index in 0..8u32 {
            let rank_label = if orientation.is_flipped() {
                RANK_LABELS[index as usize]
            } else {
                RANK_LABELS[(7 - index) as usize]
            };
            let file_index = if orientation.is_flipped() {
                7 - index
            } else {
                index
            };
            let file_label = FILE_LABELS[file_index as usize];
            layer = layer
                .child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(margin
                            + cell_height * index as f32
                            + cell_height * 0.5
                            - f32::from(label_size) * 0.5))
                        .w(px(margin - metrics.spacing.xxs))
                        .flex()
                        .justify_end()
                        .font_family(SANS_FAMILY)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(label_size)
                        .text_color(aero_rgba(self.style.tokens.ink_muted))
                        .opacity(0.72)
                        .child(rank_label),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(margin + cell_width * index as f32))
                        .top(px(margin + f32::from(board_height) + metrics.spacing.xxs))
                        .w(px(cell_width))
                        .flex()
                        .justify_center()
                        .font_family(SANS_FAMILY)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(label_size)
                        .text_color(aero_rgba(self.style.tokens.ink_muted))
                        .opacity(0.72)
                        .child(file_label),
                );
        }
        layer
    }

    fn render_pieces_layer(
        &self,
        orientation: Orientation,
        cell: Pixels,
        hidden: Option<Square>,
    ) -> Div {
        let is_3d = self.style.face.is_3d();
        let duration_ms = self.model.animation_duration_ms();
        let plan = *self.model.animation_plan();
        let serial = self.model.animation_serial();
        let mut layer = div().absolute().inset_0();

        if duration_ms > 0 && !plan.is_empty() && !self.model.is_editing() {
            let duration = Duration::from_millis(duration_ms as u64);
            for fading in plan.fading() {
                let (left, top, width, height) =
                    piece_rect_fractions(fading.square, orientation, is_3d);
                let key_index = (serial as usize) % FADE_KEYS.len();
                let id = (FADE_KEYS[key_index], fading.square.to_u32());
                let wrapper = div()
                    .absolute()
                    .left(relative(left))
                    .top(relative(top))
                    .w(relative(width))
                    .h(relative(height))
                    .child(self.piece_element(fading.piece, cell))
                    .with_animation(
                        id,
                        Animation::new(duration).with_easing(gpui::ease_out_quint()),
                        |el, delta| el.opacity(0.5 * (1.0 - delta)),
                    );
                layer = layer.child(wrapper);
            }
        }

        // Rows top-to-bottom: the natural back-to-front paint order needed by
        // 3D pieces (front ranks paint last).
        for row in 0..8u32 {
            for column in 0..8u32 {
                let Some(square) = orientation.square_at_grid(column, row) else {
                    continue;
                };
                if hidden == Some(square) {
                    continue;
                }
                let Some(piece) = self.model.piece_at(square) else {
                    continue;
                };
                let (left, top, width, height) =
                    piece_rect_fractions(square, orientation, is_3d);
                let wrapper = div()
                    .absolute()
                    .left(relative(left))
                    .top(relative(top))
                    .w(relative(width))
                    .h(relative(height))
                    .child(self.piece_element(piece, cell));
                if duration_ms > 0
                    && !self.model.is_editing()
                    && let Some(animation) = plan.moving_to(square)
                {
                    let (from_left, from_top, _, _) =
                        piece_rect_fractions(animation.from, orientation, is_3d);
                    let duration = Duration::from_millis(duration_ms as u64);
                    let key_index = (serial as usize) % MOVE_KEYS.len();
                    let id = (MOVE_KEYS[key_index], square.to_u32());
                    layer = layer.child(wrapper.with_animation(
                        id,
                        Animation::new(duration).with_easing(gpui::ease_out_quint()),
                        move |el, delta| {
                            let lerp = |from: f32, to: f32| from + (to - from) * delta;
                            el.left(relative(lerp(from_left, left)))
                                .top(relative(lerp(from_top, top)))
                        },
                    ));
                } else {
                    layer = layer.child(wrapper);
                }
            }
        }
        layer
    }

    fn render_circles_layer(
        &self,
        palette: BoardPalette,
        orientation: Orientation,
        cell: Pixels,
    ) -> Div {
        let _ = palette;
        let inset = px(f32::from(cell) * CIRCLE_INSET_RATIO);
        let border = px(f32::from(cell) * CIRCLE_BORDER_RATIO);
        let mut layer = div().absolute().inset_0();
        for shape in self
            .model
            .overlay_shapes()
            .iter()
            .chain(self.model.user_shapes().iter())
        {
            if shape.is_arrow() {
                continue;
            }
            let (column, row) = orientation.grid(shape.orig);
            layer = layer.child(
                div()
                    .absolute()
                    .left(relative(column as f32 / 8.0))
                    .top(relative(row as f32 / 8.0))
                    .size(relative(0.125))
                    .child(
                        div()
                            .absolute()
                            .inset(inset)
                            .rounded_full()
                            .border(border)
                            .border_color(aero_rgba(shape.brush.color())),
                    ),
            );
        }
        layer
    }

    fn render_hints_layer(
        &self,
        palette: BoardPalette,
        orientation: Orientation,
        cell: Pixels,
    ) -> Div {
        let options = self.model.options();
        let mut layer = div().absolute().inset_0();
        if !options.show_legal || !options.interactive {
            return layer;
        }
        let hint_color = if self.model.premove_mode() {
            palette.premove
        } else {
            palette.dest
        };
        let ring_border = px(f32::from(cell) * HINT_RING_BORDER_RATIO);
        let mut mask = self.model.active_dests();
        if let Some(selected) = self.model.selected() {
            mask &= !(1u64 << selected.to_u32());
        }
        while mask != 0 {
            let index = mask.trailing_zeros();
            mask &= mask - 1;
            let square = Square::new(index);
            let (column, row) = orientation.grid(square);
            let occupied = self.model.piece_at(square).is_some();
            let hint = if occupied {
                div()
                    .size(relative(0.94))
                    .rounded_full()
                    .border(ring_border)
                    .border_color(aero_rgba(hint_color))
            } else {
                div()
                    .size(relative(HINT_DOT_RATIO))
                    .rounded_full()
                    .bg(aero_rgba(hint_color))
            };
            layer = layer.child(
                div()
                    .absolute()
                    .left(relative(column as f32 / 8.0))
                    .top(relative(row as f32 / 8.0))
                    .size(relative(0.125))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(hint),
            );
        }
        layer
    }

    fn render_explosion_layer(&self, orientation: Orientation, cell: Pixels) -> Div {
        let mut layer = div().absolute().inset_0();
        let Some(explosion) = self.model.explosion() else {
            return layer;
        };
        if !explosion.is_active() {
            return layer;
        }
        let serial = self.model.animation_serial();
        let key_index = (serial as usize) % EXPLOSION_KEYS.len();
        let duration = Duration::from_millis((super::animation::EXPLOSION_STAGE_MS as u64) * 2);
        let stage_alpha = if explosion.stage == 1 { 0.85f32 } else { 0.55f32 };
        let core_color = AeroColor::rgb(0xff, 0x6b, 0x2b);
        let ring_color = AeroColor::rgb(0xff, 0xd4, 0x3b);
        let border_w = px((f32::from(cell) * 0.08).max(1.5));
        for square in explosion.squares {
            let (column, row) = orientation.grid(square);
            let id = (EXPLOSION_KEYS[key_index], square.to_u32());
            let burst = div()
                .absolute()
                .left(relative(column as f32 / 8.0))
                .top(relative(row as f32 / 8.0))
                .size(relative(0.125))
                .rounded_full()
                .bg(aero_rgba(core_color))
                .border(border_w)
                .border_color(aero_rgba(ring_color))
                .with_animation(
                    id,
                    Animation::new(duration).with_easing(gpui::ease_out_quint()),
                    move |el, delta| el.opacity(stage_alpha * (1.0 - delta)),
                );
            layer = layer.child(burst);
        }
        layer
    }

    fn render_promotion(
        &self,
        promotion: PromotionState,
        palette: BoardPalette,
        cell: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let orientation = self.model.orientation();
        let (column, row) = orientation.grid(promotion.to);
        let from_top = row == 0;
        let roles = self.model.promotion_roles();
        let mut column_el = div()
            .absolute()
            .left(cell * column as f32)
            .top(if from_top { px(0.0) } else { cell * 4.0 })
            .w(cell)
            .h(cell * 4.0)
            .flex()
            .flex_col();
        for &role in roles.as_slice() {
            let piece = Piece {
                color: promotion.color,
                role,
            };
            let pad = px(f32::from(cell) * PROMOTION_PAD_RATIO);
            column_el = column_el.child(
                div()
                    .id(("promotion", role as u32))
                    .flex_1()
                    .w_full()
                    .p(pad)
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |board, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(mv) = board.model.choose_promotion(role) {
                                cx.emit(BoardEvent::Moved(mv));
                            }
                            board.drag_point = None;
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .size_full()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(aero_rgba(palette.promotion_disc))
                            .border_1()
                            .border_color(aero_rgba(self.style.tokens.accent_border))
                            .child(self.piece_element(piece, cell)),
                    ),
            );
        }
        div()
            .absolute()
            .inset_0()
            .bg(aero_rgba(palette.promotion_scrim))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|board, _, _, cx| {
                    cx.stop_propagation();
                    board.model.cancel_promotion();
                    board.drag_point = None;
                    cx.notify();
                }),
            )
            .child(column_el)
            .into_any_element()
    }

    fn render_pockets(
        &self,
        palette: BoardPalette,
        side: Pixels,
        cx: &mut Context<Self>,
    ) -> Div {
        let metrics = self.style.metrics;
        let tokens = self.style.tokens;
        let orientation = self.model.orientation();
        let sides = if orientation.is_flipped() {
            [Color::White, Color::Black]
        } else {
            [Color::Black, Color::White]
        };
        let rail_width = self.style.pocket_rail_width();
        let piece_size = px((f32::from(side) / 8.0 * 0.9)
            .min(rail_width * POCKET_PIECE_RATIO));
        let count_size = px(metrics.typography.px(crate::typography::TextRole::Micro));
        let probe_entity = cx.entity();
        let editing = self.model.options().editing;
        let mut rail = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(rail_width))
            .h(side)
            .gap(px(metrics.spacing.xs));
        for color in sides {
            let active = if editing {
                color == self.model.turn()
            } else {
                self.model.can_drop_color(color)
            };
            let mut side_el = div()
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .justify_center()
                .p(px(metrics.spacing.xxs))
                .gap(px(metrics.spacing.xs))
                .rounded(px(metrics.radii.md))
                .border_1()
                .border_color(aero_rgba(if active {
                    tokens.accent_border
                } else {
                    tokens.border_subtle
                }))
                .bg(aero_rgba(if active {
                    tokens.accent_soft
                } else {
                    tokens.surface_subtle
                }))
                .when(!active, |el| el.opacity(0.78));
            let side_index = if color.is_white() { 1usize } else { 0usize };
            let probe = probe_entity.clone();
            side_el = side_el.child(
                canvas(
                    move |bounds, _, cx| {
                        let _ = probe.update(cx, |board, _| {
                            board.pocket_bounds[side_index] = bounds;
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
            let pocket = self.model.pocket(color);
            for role in super::model::POCKET_ROLES {
                let count = pocket.map_or(0, |pocket| pocket[role]);
                if count == 0 {
                    continue;
                }
                let selected = !editing && active && self.model.selected_drop() == Some(role);
                let piece = Piece { color, role };
                let pocket_key = (if color.is_white() { 6u32 } else { 0u32 }) + role as u32;
                let pocket_hover_bg = aero_rgba(tokens.surface);
                side_el = side_el.child(
                    div()
                        .id(("pocket", pocket_key))
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(piece_size)
                        .rounded(px(metrics.radii.sm))
                        .when(selected, |el| {
                            el.bg(aero_rgba(tokens.surface))
                                .border_1()
                                .border_color(aero_rgba(tokens.accent))
                        })
                        .when(active, |el| {
                            el.cursor_pointer()
                                .hover(move |s| s.bg(pocket_hover_bg))
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |board, _, _, cx| {
                                cx.stop_propagation();
                                if board.model.options().editing {
                                    let before = board.model.edit_revision();
                                    if board.model.edit_remove_pocket_piece(color, role) {
                                        board.emit_edit_if_changed(before, cx);
                                        cx.notify();
                                    }
                                } else if board.model.can_drop_color(color)
                                    && board.model.select_pocket_role(Some(role))
                                {
                                    cx.notify();
                                }
                            }),
                        )
                        .child(self.piece_element(piece, piece_size))
                        .child(
                            div()
                                .absolute()
                                .right(px(-2.0))
                                .bottom(px(-2.0))
                                .min_w(px(metrics.spacing.mantine_sm))
                                .px(px(metrics.spacing.xxs))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .border_1()
                                .border_color(aero_rgba(tokens.border_subtle))
                                .bg(aero_rgba(tokens.surface))
                                .font_family(SANS_FAMILY)
                                .font_weight(FontWeight::BOLD)
                                .text_size(count_size)
                                .text_color(aero_rgba(tokens.ink))
                                .opacity(0.95)
                                .child(count_label(count)),
                        ),
                );
            }
            rail = rail.child(side_el);
        }
        let _ = palette;
        rail
    }

    fn render_board_canvas(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let prepaint_entity = cx.entity();
        let paint_entity = cx.entity();
        let event_entity = cx.entity();
        canvas(
            move |bounds, _, cx| {
                let _ = prepaint_entity.update(cx, |board, _| {
                    board.bounds = bounds;
                });
            },
            move |bounds, _, window, cx| {
                {
                    let board = paint_entity.read(cx);
                    let orientation = board.model.orientation();
                    let geometry = BoardGeometry::new_rect(
                        f32::from(bounds.origin.x),
                        f32::from(bounds.origin.y),
                        f32::from(bounds.size.width),
                        f32::from(bounds.size.height),
                        orientation,
                    );
                    let cell = bounds.size.width / 8.0;
                    for shape in board
                        .model
                        .overlay_shapes()
                        .iter()
                        .chain(board.model.user_shapes().iter())
                    {
                        let Some(dest) = shape.dest else {
                            continue;
                        };
                        let from = geometry.square_center(shape.orig);
                        let to = geometry.square_center(dest);
                        let scale = shape.scale as f32 / 1000.0;
                        if let Some(path) = arrow_path(
                            point(px(from.0), px(from.1)),
                            point(px(to.0), px(to.1)),
                            cell,
                            scale,
                        ) {
                            let color: Hsla = aero_hsla(shape.brush.color());
                            window.paint_path(path, color);
                        }
                    }
                }

                let down = event_entity.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                    if phase.bubble() {
                        down.update(cx, |board, cx| board.handle_mouse_down(event, cx));
                    }
                });
                let moved = event_entity.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.bubble() && moved.read(cx).model.drag().is_some() {
                        moved.update(cx, |board, cx| board.handle_mouse_move(event, cx));
                    }
                });
                let up = event_entity.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.bubble() {
                        up.update(cx, |board, cx| board.handle_mouse_up(event, cx));
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
}

impl Render for BoardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.style.palette();
        let options = self.model.options();
        let orientation = self.model.orientation();
        let is_3d = self.style.face.is_3d();
        let aspect = self.style.face.aspect_ratio();
        let margin = self.style.coordinate_margin(options.coordinates);
        let side = self.board_side;
        let board_height = px(f32::from(side) * aspect);
        let outer_w = f32::from(side) + 2.0 * margin;
        let outer_h = f32::from(board_height) + 2.0 * margin;
        let cell = side / 8.0;
        let has_pockets = self.model.variant() == Variant::Crazyhouse;
        let rail_width = if has_pockets {
            self.style.pocket_rail_width()
        } else {
            0.0
        };
        let rail_gap = if has_pockets {
            self.style.pocket_rail_gap()
        } else {
            0.0
        };
        let scale = window.scale_factor();
        let max_side = self.max_side;
        let measure_entity = cx.entity();
        let board_canvas = self.render_board_canvas(cx);

        let board_image = self.board_image.clone();
        let hidden = self.model.drag().map(|drag| drag.from);
        let promotion = self
            .model
            .promotion()
            .map(|promotion| self.render_promotion(promotion, palette, cell, cx));

        let mut board_layer = div()
            .relative()
            .absolute()
            .left(px(margin))
            .top(px(margin))
            .w(side)
            .h(board_height)
            .when(!is_3d, |el| {
                el.rounded(px(self.style.metrics.radii.xs))
                    .overflow_hidden()
            })
            .child(self.render_base_layer(palette, orientation, side));
        if let Some(image) = board_image {
            if is_3d {
                board_layer = board_layer.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(relative(BOARD_3D_IMAGE_TOP))
                        .w_full()
                        .h(relative(BOARD_3D_IMAGE_HEIGHT))
                        .child(img(image).size_full()),
                );
            } else {
                board_layer = board_layer.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(img(image).size_full()),
                );
            }
        }
        board_layer = board_layer
            .child(self.render_overlay_layer(palette, orientation, side, board_height))
            .child(self.render_pieces_layer(orientation, cell, hidden))
            .child(self.render_explosion_layer(orientation, cell))
            .child(self.render_circles_layer(palette, orientation, cell))
            .child(self.render_hints_layer(palette, orientation, cell))
            .child(board_canvas)
            .children(promotion);

        if let (Some(drag), Some(pointer)) = (self.model.drag(), self.drag_point) {
            let origin = self.board_geometry();
            let px_x = f32::from(pointer.x) - origin.x - f32::from(cell) * 0.5;
            let px_y = f32::from(pointer.y) - origin.y - f32::from(cell) * 0.5;
            board_layer = board_layer.child(deferred(
                div()
                    .absolute()
                    .left(px(px_x))
                    .top(px(px_y))
                    .size(cell)
                    .child(self.piece_element(drag.piece, cell)),
            ));
        }

        let mut wrapper = div()
            .relative()
            .flex_none()
            .w(px(outer_w))
            .h(px(outer_h));
        if !is_3d {
            wrapper = wrapper
                .rounded(px(self.style.metrics.radii.xs))
                .border(px(1.0 / scale))
                .border_color(aero_rgba(palette.frame));
        }
        wrapper = wrapper.child(board_layer);
        if options.coordinates == CoordinateStyle::Outside {
            wrapper = wrapper.child(self.render_outside_coordinates(
                palette,
                orientation,
                side,
                board_height,
                margin,
            ));
        }

        let pocket_rail = has_pockets.then(|| self.render_pockets(palette, board_height, cx));

        let variant_line = variant_status_line(&self.model);
        let has_variant_line = variant_line.is_some();
        let metrics = self.style.metrics;
        let bar_h = if has_variant_line {
            metrics.spacing.lg + metrics.spacing.xs
        } else {
            0.0
        };

        let measure_canvas = canvas(
            move |bounds, _, cx| {
                let available_width = f32::from(bounds.size.width).max(1.0);
                let available_height = f32::from(bounds.size.height);
                let chrome = if has_pockets {
                    rail_width + rail_gap
                } else {
                    0.0
                };
                let usable_w = (available_width - chrome - 2.0 * margin).max(1.0);
                let usable_h = if available_height > 1.0 {
                    ((available_height - 2.0 * margin).max(1.0)) / aspect
                } else {
                    usable_w
                };
                let usable = usable_w.min(usable_h).max(1.0);
                let capped = max_side.map_or(usable, |max| usable.min(f32::from(max)).max(1.0));
                let side = snap_board_size(capped, scale).max(1.0);
                let _ = measure_entity.update(cx, |board, cx| {
                    if (f32::from(board.board_side) - side).abs() > 0.01 {
                        board.board_side = px(side);
                        cx.notify();
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let board_row = div()
            .id(self.id.clone())
            .relative()
            .flex_1()
            .w_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(rail_gap))
            .overflow_hidden()
            .on_scroll(cx.listener(|board, event: &ScrollEvent, _, cx| {
                board.handle_scroll(event, cx);
            }))
            .child(measure_canvas)
            .child(wrapper)
            .children(pocket_rail);

        let mut root = div()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .child(board_row);

        if let Some(line) = variant_line {
            let tokens = self.style.tokens;
            let status_bar = div()
                .w_full()
                .h(px(bar_h))
                .px(px(metrics.spacing.xs))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(metrics.radii.sm))
                .font_family(SANS_FAMILY)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(metrics.typography.px(crate::typography::TextRole::Caption)))
                .text_color(aero_rgba(tokens.ink_muted))
                .opacity(0.85)
                .child(line);
            root = root.child(status_bar);
        }

        root
    }
}

fn aero_rgba(color: AeroColor) -> gpui::Rgba {
    gpui::rgba(color.to_rgba_u32())
}

fn aero_hsla(color: AeroColor) -> Hsla {
    gpui::rgba(color.to_rgba_u32()).into()
}

fn pointer_button(button: MouseButton) -> Option<PointerButton> {
    match button {
        MouseButton::Left => Some(PointerButton::Left),
        MouseButton::Right => Some(PointerButton::Right),
        _ => None,
    }
}

fn count_label(count: u8) -> &'static str {
    const LABELS: [&str; 10] = ["", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    if (count as usize) < LABELS.len() {
        LABELS[count as usize]
    } else {
        "9+"
    }
}

const RANK_LABELS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];
const FILE_LABELS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
const DIGIT_LABELS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
const MOVE_KEYS: [&str; 16] = [
    "m0", "m1", "m2", "m3", "m4", "m5", "m6", "m7", "m8", "m9", "m10", "m11", "m12", "m13",
    "m14", "m15",
];
const FADE_KEYS: [&str; 16] = [
    "f0", "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12", "f13",
    "f14", "f15",
];
const EXPLOSION_KEYS: [&str; 16] = [
    "e0", "e1", "e2", "e3", "e4", "e5", "e6", "e7", "e8", "e9", "e10", "e11", "e12", "e13",
    "e14", "e15",
];

fn variant_status_line(model: &BoardModel) -> Option<String> {
    let variant = model.variant();
    match variant {
        Variant::Standard | Variant::Chess960 | Variant::Crazyhouse => None,
        Variant::ThreeCheck => {
            if let Some((white, black)) = model.remaining_checks() {
                Some(format!("{} · checks left {white}–{black}", variant.label()))
            } else {
                Some(variant.label().to_owned())
            }
        }
        _ => Some(variant.label().to_owned()),
    }
}

fn piece_rect_fractions(
    square: Square,
    orientation: Orientation,
    is_3d: bool,
) -> (f32, f32, f32, f32) {
    let (column, row) = orientation.grid(square);
    let x = column as f32 / 8.0;
    let y = row as f32 / 8.0;
    if is_3d {
        (
            x + PIECE_3D_LEFT,
            y + PIECE_3D_TOP,
            PIECE_3D_WIDTH,
            PIECE_3D_HEIGHT,
        )
    } else {
        (x, y, 0.125, 0.125)
    }
}

fn lead_digits(lead: u32, metrics: crate::metrics::LayoutMetrics, color: AeroColor) -> Div {
    let mut digits = [0u8; 4];
    let mut len = 0usize;
    let mut value = lead;
    if value == 0 {
        digits[0] = 0;
        len = 1;
    } else {
        while value > 0 && len < digits.len() {
            digits[len] = (value % 10) as u8;
            value /= 10;
            len += 1;
        }
    }
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .font_family(SANS_FAMILY)
        .text_size(px(metrics.typography.px(crate::typography::TextRole::Body)))
        .text_color(aero_rgba(color))
        .child("+");
    for index in (0..len).rev() {
        row = row.child(DIGIT_LABELS[digits[index] as usize]);
    }
    row
}

fn arrow_path(
    from: Point<Pixels>,
    to: Point<Pixels>,
    cell: Pixels,
    scale: f32,
) -> Option<gpui::Path> {
    let dx = f32::from(to.x - from.x);
    let dy = f32::from(to.y - from.y);
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1.0 {
        return None;
    }
    let unit = (dx / length, dy / length);
    let normal = (-unit.1, unit.0);
    let cell = f32::from(cell);
    let shaft = cell * ARROW_SHAFT_RATIO * scale;
    let head_half = cell * ARROW_HEAD_HALF_RATIO * scale;
    let head_len = cell * ARROW_HEAD_LEN_RATIO * scale;
    let at = |along: f32, across: f32| {
        point(
            from.x + px(unit.0 * along + normal.0 * across),
            from.y + px(unit.1 * along + normal.1 * across),
        )
    };
    let start = cell * ARROW_START_RATIO;
    let neck = (length - head_len).max(start + 1.0);
    let mut builder = PathBuilder::fill();
    builder.add_polygon(
        &[
            at(start, -shaft),
            at(neck, -shaft),
            at(neck, -head_half),
            at(length, 0.0),
            at(neck, head_half),
            at(neck, shaft),
            at(start, shaft),
        ],
        true,
    );
    builder.build().ok()
}
