//! Pure board geometry: orientation-aware grid mapping, square hit testing,
//! arrow hit testing and logical-pixel sizing. No GPUI dependency.

use chess_core::{Color, Square};
use chess_core::shakmaty::{File, Rank};

/// Which side is at the bottom of the board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Orientation {
    #[default]
    White,
    Black,
}

impl Orientation {
    pub const fn is_flipped(self) -> bool {
        matches!(self, Self::Black)
    }

    pub const fn flip(self) -> Self {
        match self {
            Self::White => Self::Black,
            Self::Black => Self::White,
        }
    }

    pub const fn from_color(color: Color) -> Self {
        match color {
            Color::White => Self::White,
            Color::Black => Self::Black,
        }
    }

    pub const fn color(self) -> Color {
        match self {
            Self::White => Color::White,
            Self::Black => Color::Black,
        }
    }

    /// Grid position as `(column, row)` from the top-left, both `0..8`.
    pub fn grid(self, square: Square) -> (u32, u32) {
        let file = square.file().to_u32();
        let rank = square.rank().to_u32();
        if self.is_flipped() {
            (7 - file, rank)
        } else {
            (file, 7 - rank)
        }
    }

    /// Inverse of [`Orientation::grid`]; out-of-range coordinates are `None`.
    pub fn square_at_grid(self, column: u32, row: u32) -> Option<Square> {
        if column >= 8 || row >= 8 {
            return None;
        }
        let (file, rank) = if self.is_flipped() {
            (7 - column, row)
        } else {
            (column, 7 - row)
        };
        Some(Square::from_coords(File::new(file), Rank::new(rank)))
    }
}

/// Whether `square` is a light square (`a1` is dark, `h1` is light).
pub const fn square_is_light(square: Square) -> bool {
    (square.file().to_u32() + square.rank().to_u32()) % 2 == 1
}

/// Axis-aligned rectangle in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoardRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl BoardRect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x
            && y >= self.y
            && x < self.x + self.width
            && y < self.y + self.height
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width * 0.5, self.y + self.height * 0.5)
    }
}

/// A board laid out in logical pixels: square in 2D mode, or the `91%` tall
/// 3D board rectangle. `size` is the width; `height` equals `size` for 2D.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoardGeometry {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub height: f32,
    pub orientation: Orientation,
}

impl Default for BoardGeometry {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            size: 0.0,
            height: 0.0,
            orientation: Orientation::White,
        }
    }
}

impl BoardGeometry {
    pub fn new(x: f32, y: f32, size: f32, orientation: Orientation) -> Self {
        let size = size.max(0.0);
        Self {
            x,
            y,
            size,
            height: size,
            orientation,
        }
    }

    pub fn new_rect(
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        orientation: Orientation,
    ) -> Self {
        Self {
            x,
            y,
            size: width.max(0.0),
            height: height.max(0.0),
            orientation,
        }
    }

    pub fn new_with_aspect(
        x: f32,
        y: f32,
        width: f32,
        aspect_ratio: f32,
        orientation: Orientation,
    ) -> Self {
        let width = width.max(0.0);
        let aspect = if aspect_ratio.is_finite() && aspect_ratio > 0.0 {
            aspect_ratio
        } else {
            1.0
        };
        Self {
            x,
            y,
            size: width,
            height: width * aspect,
            orientation,
        }
    }

    pub fn cell_size(&self) -> f32 {
        self.size / 8.0
    }

    pub fn cell_height(&self) -> f32 {
        self.height / 8.0
    }

    pub fn is_square(&self) -> bool {
        (self.size - self.height).abs() < 0.01
    }

    pub fn grid(&self, square: Square) -> (u32, u32) {
        self.orientation.grid(square)
    }

    pub fn square_rect(&self, square: Square) -> BoardRect {
        let cell_width = self.cell_size();
        let cell_height = self.cell_height();
        let (column, row) = self.grid(square);
        BoardRect::new(
            self.x + column as f32 * cell_width,
            self.y + row as f32 * cell_height,
            cell_width,
            cell_height,
        )
    }

    pub fn square_center(&self, square: Square) -> (f32, f32) {
        self.square_rect(square).center()
    }

    /// Squares are half-open on the right/bottom edges so borders never overlap.
    pub fn hit_square(&self, point: (f32, f32)) -> Option<Square> {
        if self.size <= 0.0
            || self.height <= 0.0
            || !point.0.is_finite()
            || !point.1.is_finite()
        {
            return None;
        }
        let dx = point.0 - self.x;
        let dy = point.1 - self.y;
        if dx < 0.0 || dy < 0.0 || dx >= self.size || dy >= self.height {
            return None;
        }
        let column = ((dx / self.size) * 8.0).floor().clamp(0.0, 7.0) as u32;
        let row = ((dy / self.height) * 8.0).floor().clamp(0.0, 7.0) as u32;
        self.orientation.square_at_grid(column, row)
    }

    pub fn arrow_distance(&self, point: (f32, f32), from: Square, to: Square) -> Option<f32> {
        arrow_distance(
            point,
            self.square_center(from),
            self.square_center(to),
            self.cell_size().min(self.cell_height()),
        )
    }

    pub fn arrow_hit(&self, point: (f32, f32), from: Square, to: Square) -> bool {
        self.arrow_distance(point, from, to).is_some()
    }
}

/// Chessground `addPieceZIndex()` used for 3D sprites: back ranks paint first,
/// front ranks on top (`minZ=3`; white POV: rank1=10..rank8=3).
pub const fn piece_z_index(square: Square, orientation: Orientation) -> i32 {
    let rank = square.rank().to_u32() as i32;
    let min_z = 3;
    if matches!(orientation, Orientation::White) && !orientation.is_flipped() {
        min_z + 7 - rank
    } else {
        min_z + rank
    }
}

/// Largest square up to `available` whose 8 cells are whole device pixels,
/// leaving one device pixel on each side for the board border. Unsnapped,
/// eight fractional cells blur or come out uneven at the edges.
pub fn snap_board_size(available: f32, scale: f32) -> f32 {
    if !available.is_finite() || !scale.is_finite() || available <= 0.0 || scale <= 0.0 {
        return 0.0;
    }
    if available < 10.0 {
        return available;
    }
    let device = (available * scale).floor();
    let cell = ((device - 2.0) / 8.0).floor().max(1.0);
    ((cell * 8.0 + 2.0) / scale).min(available)
}

/// Fits a square board inside a rectangle and snaps it to device pixels.
pub fn fit_board_size(available_width: f32, available_height: f32, scale: f32) -> f32 {
    snap_board_size(available_width.min(available_height), scale)
}

/// Whether a point lies on an arrow drawn between two square centres, in
/// logical pixels. See [`arrow_distance`].
pub fn arrow_hit(point: (f32, f32), from: (f32, f32), to: (f32, f32), cell: f32) -> bool {
    arrow_distance(point, from, to, cell).is_some()
}

/// How far a point is from an arrow's centre line as a share of the allowed
/// band, or `None` when it misses. The band is wider than the drawn arrow and
/// includes the head, but leaves out the origin square where the piece stands.
pub fn arrow_distance(
    point: (f32, f32),
    from: (f32, f32),
    to: (f32, f32),
    cell: f32,
) -> Option<f32> {
    if !(cell > 0.0) || !cell.is_finite() {
        return None;
    }
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1.0 {
        return None;
    }
    let (ux, uy) = (dx / length, dy / length);
    let (px, py) = (point.0 - from.0, point.1 - from.1);
    let along = px * ux + py * uy;
    let across = (px * -uy + py * ux).abs();
    if along < cell * 0.5 || along > length + cell * 0.3 {
        return None;
    }
    let head_len = cell * 0.56;
    let reach = if along >= length - head_len {
        cell * 0.36
    } else {
        cell * 0.25
    };
    (across <= reach).then_some(across / reach)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chess_core::Square;

    #[test]
    fn orientation_grid_round_trips_every_square() {
        for orientation in [Orientation::White, Orientation::Black] {
            for index in 0u32..64 {
                let square = Square::new(index);
                let (column, row) = orientation.grid(square);
                assert!(column < 8 && row < 8);
                assert_eq!(orientation.square_at_grid(column, row), Some(square));
                assert_eq!(
                    BoardGeometry::new(0.0, 0.0, 64.0, orientation)
                        .square_rect(square)
                        .center(),
                    {
                        let cell = 64.0 / 8.0;
                        (
                            column as f32 * cell + cell * 0.5,
                            row as f32 * cell + cell * 0.5,
                        )
                    }
                );
            }
        }
        assert_eq!(Orientation::White.grid(Square::A1), (0, 7));
        assert_eq!(Orientation::White.grid(Square::H8), (7, 0));
        assert_eq!(Orientation::Black.grid(Square::A1), (7, 0));
        assert_eq!(Orientation::Black.grid(Square::H8), (0, 7));
        assert_eq!(Orientation::White.flip(), Orientation::Black);
        assert_eq!(Orientation::Black.flip(), Orientation::White);
        assert_eq!(Orientation::from_color(Color::White), Orientation::White);
        assert_eq!(Orientation::from_color(Color::Black), Orientation::Black);
        assert_eq!(Orientation::Black.color(), Color::Black);
        assert_eq!(Orientation::Black.square_at_grid(8, 0), None);
        assert_eq!(Orientation::Black.square_at_grid(0, 8), None);
    }

    #[test]
    fn square_color_alternates_with_a1_dark() {
        assert!(!square_is_light(Square::A1));
        assert!(square_is_light(Square::B1));
        assert!(square_is_light(Square::H1));
        assert!(square_is_light(Square::A8));
        assert!(!square_is_light(Square::H8));
    }

    #[test]
    fn hit_testing_maps_both_orientations_and_respects_edges() {
        let white = BoardGeometry::new(10.0, 20.0, 400.0, Orientation::White);
        assert_eq!(white.hit_square((10.0, 20.0)), Some(Square::A8));
        assert_eq!(white.hit_square((409.99, 419.99)), Some(Square::H1));
        assert_eq!(white.hit_square((10.0 + 50.0, 20.0 + 350.0)), Some(Square::A1));
        assert_eq!(white.hit_square((410.0, 100.0)), None);
        assert_eq!(white.hit_square((9.99, 100.0)), None);
        assert_eq!(white.hit_square((100.0, 420.0)), None);

        let black = BoardGeometry::new(0.0, 0.0, 800.0, Orientation::Black);
        assert_eq!(black.hit_square((0.0, 0.0)), Some(Square::H8));
        assert_eq!(black.hit_square((799.99, 0.0)), Some(Square::A8));
        assert_eq!(black.hit_square((0.0, 799.99)), Some(Square::H1));
        assert_eq!(black.hit_square((799.99, 799.99)), Some(Square::A1));
        assert_eq!(
            BoardGeometry::new(0.0, 0.0, 0.0, Orientation::White).hit_square((0.0, 0.0)),
            None
        );
    }

    #[test]
    fn board_size_snaps_to_whole_device_pixel_cells() {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            for available in [249.0f32, 320.0, 561.0, 562.0, 577.3, 1003.0] {
                let size = snap_board_size(available, scale);
                assert!(size <= available + 1e-3, "{available} at {scale}");
                let squares = (size * scale - 2.0) / 8.0;
                assert!(
                    (squares - squares.round()).abs() < 1e-2,
                    "{available} at {scale}"
                );
            }
        }
        assert!((snap_board_size(562.0, 1.0) - 562.0).abs() < 1e-3);
        assert!((snap_board_size(249.0, 1.0) - 242.0).abs() < 1e-3);
        assert_eq!(snap_board_size(0.0, 2.0), 0.0);
        assert_eq!(snap_board_size(f32::NAN, 2.0), 0.0);
        assert_eq!(fit_board_size(900.0, 120.0, 2.0), snap_board_size(120.0, 2.0));
    }

    #[test]
    fn arrows_hit_along_shaft_and_head_but_not_origin() {
        let cell = 100.0;
        let (from, to) = ((450.0, 650.0), (450.0, 450.0));
        assert!(arrow_hit((450.0, 450.0), from, to, cell), "head");
        assert!(arrow_hit((470.0, 470.0), from, to, cell), "wide head");
        assert!(arrow_hit((455.0, 550.0), from, to, cell), "shaft");
        assert!(arrow_hit((472.0, 560.0), from, to, cell), "off-centre shaft");
        assert!(arrow_hit((450.0, 425.0), from, to, cell), "just past tip");
        assert!(!arrow_hit((450.0, 640.0), from, to, cell), "origin square");
        assert!(!arrow_hit((490.0, 550.0), from, to, cell), "beside shaft");
        assert!(!arrow_hit((450.0, 300.0), from, to, cell), "past head");
        assert!(!arrow_hit((0.0, 0.0), from, from, cell), "no length");

        let geometry = BoardGeometry::new(0.0, 0.0, 800.0, Orientation::White);
        let center = geometry.square_center(Square::E2);
        let tip = geometry.square_center(Square::E4);
        assert!(geometry.arrow_hit((center.0, center.1 - 50.0), Square::E2, Square::E4));
        assert!(!geometry.arrow_hit(tip, Square::E2, Square::E2));
        assert_eq!(arrow_distance((0.0, 0.0), from, to, 0.0), None);
    }

    #[test]
    fn three_d_rectangular_geometry_and_piece_z_order() {
        let geometry = BoardGeometry::new_with_aspect(0.0, 0.0, 400.0, 0.91, Orientation::White);
        assert_eq!(geometry.size, 400.0);
        assert!((geometry.height - 364.0).abs() < 1e-4);
        assert!(!geometry.is_square());
        assert!((geometry.cell_size() - 50.0).abs() < 1e-4);
        assert!((geometry.cell_height() - 45.5).abs() < 1e-4);
        // 3D board hit testing divides by width and height separately.
        assert_eq!(geometry.hit_square((0.0, 0.0)), Some(Square::A8));
        assert_eq!(geometry.hit_square((399.99, 363.99)), Some(Square::H1));
        assert_eq!(geometry.hit_square((200.0, 364.0)), None);
        assert_eq!(geometry.square_rect(Square::A1).height, 45.5);
        assert_eq!(
            BoardGeometry::new_rect(0.0, 0.0, 400.0, 364.0, Orientation::Black)
                .hit_square((399.99, 0.0)),
            Some(Square::A1)
        );

        // addPieceZIndex: front rank has the highest z for both POVs.
        assert_eq!(piece_z_index(Square::A1, Orientation::White), 10);
        assert_eq!(piece_z_index(Square::A8, Orientation::White), 3);
        assert_eq!(piece_z_index(Square::A1, Orientation::Black), 3);
        assert_eq!(piece_z_index(Square::A8, Orientation::Black), 10);
    }
}
