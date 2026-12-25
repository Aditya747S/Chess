//! Arrow/circle annotations with fixed-capacity storage.

use chess_core::Square;

use crate::theme::Color;

/// Default cap for user-drawn arrows and circles.
pub const MAX_USER_SHAPES: usize = 32;
/// Default cap for externally supplied overlay shapes (engine, threats, goals).
pub const MAX_OVERLAY_SHAPES: usize = 64;
/// Normal arrow/circle thickness, in thousandths.
pub const SHAPE_SCALE: u16 = 1000;

/// Keyboard modifiers relevant to board annotations and promotion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        shift: false,
        control: false,
        alt: false,
    };

    /// Lichess-style brush selection: Shift/Ctrl red, Alt blue, both yellow,
    /// none green.
    pub const fn brush(self) -> Brush {
        let red = self.shift || self.control;
        match (red, self.alt) {
            (true, true) => Brush::Yellow,
            (true, false) => Brush::Red,
            (false, true) => Brush::Blue,
            (false, false) => Brush::Green,
        }
    }
}

/// Palette of chessground-compatible annotation brushes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Brush {
    Green,
    Red,
    Blue,
    Yellow,
    PaleBlue,
    PaleGreen,
    Purple,
    Variation,
}

impl Brush {
    pub const ALL: [Self; 8] = [
        Self::Green,
        Self::Red,
        Self::Blue,
        Self::Yellow,
        Self::PaleBlue,
        Self::PaleGreen,
        Self::Purple,
        Self::Variation,
    ];

    /// Brush colour including its usual alpha.
    pub const fn color(self) -> Color {
        match self {
            Self::Green => Color::rgba(21, 120, 27, 0.85),
            Self::Red => Color::rgba(136, 32, 32, 0.85),
            Self::Blue => Color::rgba(0, 48, 136, 0.85),
            Self::Yellow => Color::rgba(230, 143, 0, 0.85),
            Self::PaleBlue => Color::rgba(0, 48, 136, 0.5),
            Self::PaleGreen => Color::rgba(21, 120, 27, 0.5),
            Self::Purple => Color::rgba(155, 89, 182, 0.8),
            Self::Variation => Color::rgba(155, 89, 182, 0.8),
        }
    }

    /// Stable key matching the current app's drawable brushes.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Green => "green",
            Self::Red => "red",
            Self::Blue => "blue",
            Self::Yellow => "yellow",
            Self::PaleBlue => "paleBlue",
            Self::PaleGreen => "paleGreen",
            Self::Purple => "purple",
            Self::Variation => "variation",
        }
    }
}

/// One arrow (`dest = Some`) or circle (`dest = None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub orig: Square,
    pub dest: Option<Square>,
    pub brush: Brush,
    /// Thickness multiplier in thousandths of the default stroke.
    pub scale: u16,
}

impl Shape {
    pub const fn arrow(orig: Square, dest: Square, brush: Brush) -> Self {
        Self {
            orig,
            dest: Some(dest),
            brush,
            scale: SHAPE_SCALE,
        }
    }

    pub const fn circle(square: Square, brush: Brush) -> Self {
        Self {
            orig: square,
            dest: None,
            brush,
            scale: SHAPE_SCALE,
        }
    }

    pub const fn with_scale(mut self, scale: u16) -> Self {
        self.scale = if scale < 250 {
            250
        } else if scale > 2000 {
            2000
        } else {
            scale
        };
        self
    }

    pub const fn is_circle(self) -> bool {
        self.dest.is_none()
    }

    pub const fn is_arrow(self) -> bool {
        self.dest.is_some()
    }
}

/// Fixed-capacity, insertion-ordered shape list. Never allocates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeList<const N: usize> {
    items: [Option<Shape>; N],
    len: usize,
}

impl<const N: usize> Default for ShapeList<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> ShapeList<N> {
    pub fn new() -> Self {
        Self {
            items: [None; N],
            len: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_full(&self) -> bool {
        self.len >= N
    }

    pub fn iter(&self) -> impl Iterator<Item = Shape> + '_ {
        self.items[..self.len].iter().filter_map(|shape| *shape)
    }

    pub fn get(&self, index: usize) -> Option<Shape> {
        if index < self.len {
            self.items[index]
        } else {
            None
        }
    }

    pub fn push(&mut self, shape: Shape) -> bool {
        if self.len >= N {
            return false;
        }
        self.items[self.len] = Some(shape);
        self.len += 1;
        true
    }

    pub fn clear(&mut self) {
        for index in 0..N {
            self.items[index] = None;
        }
        self.len = 0;
    }

    fn remove_at(&mut self, index: usize) {
        if index >= self.len {
            return;
        }
        for current in index..self.len.saturating_sub(1) {
            self.items[current] = self.items[current + 1];
        }
        self.len -= 1;
        self.items[self.len] = None;
    }

    pub fn arrow(&self, from: Square, to: Square) -> Option<Shape> {
        self.iter()
            .find(|shape| shape.orig == from && shape.dest == Some(to))
    }

    pub fn circle(&self, square: Square) -> Option<Shape> {
        self.iter()
            .find(|shape| shape.dest.is_none() && shape.orig == square)
    }

    /// Same brush removes the circle; another brush recolours it. New circles
    /// are dropped once full.
    pub fn toggle_circle(&mut self, square: Square, brush: Brush) -> bool {
        for index in 0..self.len {
            if let Some(shape) = self.items[index]
                && shape.dest.is_none()
                && shape.orig == square
            {
                if shape.brush == brush {
                    self.remove_at(index);
                } else {
                    self.items[index] = Some(Shape { brush, ..shape });
                }
                return true;
            }
        }
        self.push(Shape::circle(square, brush))
    }

    /// Same brush removes the arrow; another brush recolours it. New arrows
    /// are dropped once full. A zero-length arrow is treated as a circle.
    pub fn toggle_arrow(&mut self, from: Square, to: Square, brush: Brush) -> bool {
        if from == to {
            return self.toggle_circle(from, brush);
        }
        for index in 0..self.len {
            if let Some(shape) = self.items[index]
                && shape.orig == from
                && shape.dest == Some(to)
            {
                if shape.brush == brush {
                    self.remove_at(index);
                } else {
                    self.items[index] = Some(Shape { brush, ..shape });
                }
                return true;
            }
        }
        self.push(Shape::arrow(from, to, brush))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chess_core::Square;

    #[test]
    fn modifiers_select_lichess_brushes() {
        let keys = |shift, control, alt| Modifiers { shift, control, alt };
        assert_eq!(keys(false, false, false).brush(), Brush::Green);
        assert_eq!(keys(true, false, false).brush(), Brush::Red);
        assert_eq!(keys(false, true, false).brush(), Brush::Red);
        assert_eq!(keys(false, false, true).brush(), Brush::Blue);
        assert_eq!(keys(true, false, true).brush(), Brush::Yellow);
        assert_eq!(keys(false, true, true).brush(), Brush::Yellow);
    }

    #[test]
    fn shapes_toggle_recolour_and_stay_bounded() {
        let mut shapes: ShapeList<4> = ShapeList::new();
        assert!(shapes.is_empty());
        assert!(shapes.push(Shape::arrow(Square::E2, Square::E4, Brush::Green)));
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes.arrow(Square::E2, Square::E4).map(|s| s.brush), Some(Brush::Green));

        assert!(shapes.toggle_arrow(Square::E2, Square::E4, Brush::Green));
        assert!(shapes.is_empty());

        assert!(shapes.toggle_arrow(Square::E2, Square::E4, Brush::Green));
        assert!(shapes.toggle_arrow(Square::E2, Square::E4, Brush::Red));
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes.arrow(Square::E2, Square::E4).map(|s| s.brush), Some(Brush::Red));

        assert!(shapes.toggle_circle(Square::D5, Brush::Blue));
        assert_eq!(shapes.circle(Square::D5).map(|s| s.brush), Some(Brush::Blue));
        assert!(shapes.toggle_circle(Square::D5, Brush::Green));
        assert_eq!(shapes.circle(Square::D5).map(|s| s.brush), Some(Brush::Green));
        assert!(shapes.toggle_circle(Square::D5, Brush::Green));
        assert!(shapes.circle(Square::D5).is_none());

        // Zero-length arrow behaves as a circle.
        assert!(shapes.toggle_arrow(Square::A1, Square::A1, Brush::Yellow));
        assert!(shapes.circle(Square::A1).is_some());

        // Capacity is a hard bound.
        let mut bounded: ShapeList<3> = ShapeList::new();
        for index in 0..10u32 {
            let square = Square::new(index);
            bounded.toggle_circle(square, Brush::Green);
        }
        assert_eq!(bounded.len(), 3);
        assert!(bounded.is_full());
        assert!(!bounded.push(Shape::arrow(Square::A1, Square::H8, Brush::Red)));

        bounded.clear();
        assert!(bounded.is_empty());
        assert_eq!(bounded.iter().count(), 0);

        assert_eq!(Shape::arrow(Square::A1, Square::H8, Brush::Green).scale, SHAPE_SCALE);
        assert_eq!(
            Shape::arrow(Square::A1, Square::H8, Brush::Green).with_scale(5000).scale,
            2000
        );
        assert_eq!(Brush::Variation.key(), "variation");
        assert!(Brush::Green.color().a > 0.0);
    }
}
