//! Pure board look and asset lookup: current board presets, piece set metadata,
//! custom square colours/textures, palette derivation from [`ThemeTokens`] and
//! public asset paths matching `public/board*` and `public/piece*`.

use chess_core::{Color as PieceColor, Piece, Role};

use crate::metrics::LayoutMetrics;
use crate::theme::{Color, ThemeTokens};
use crate::typography::{FontScale, TextRole};

use super::geometry::square_is_light;
use super::model::CoordinateStyle;
use super::texture::{coord_color_for_square, TexturePalette};

/// Match/castling geometry from `chessgroundBaseOverride.css` `.is3d` rules.
/// The 3D wrapper uses `padding-bottom: 91%` and board artwork shifts up
/// 0.7307% with height 103.2%.
pub const BOARD_3D_ASPECT_RATIO: f32 = 0.91;
pub const BOARD_3D_IMAGE_TOP: f32 = -0.007307;
pub const BOARD_3D_IMAGE_HEIGHT: f32 = 1.032;
/// `.is3d.cg-wrap piece { width: 16.741%; height: 23.563%; left: -1.85%; top: -9.1%; }`
pub const PIECE_3D_LEFT: f32 = -0.0185;
pub const PIECE_3D_TOP: f32 = -0.091;
pub const PIECE_3D_WIDTH: f32 = 0.16741;
pub const PIECE_3D_HEIGHT: f32 = 0.23563;
/// `.is3d.cg-wrap coords.files { bottom: 2%; }`
pub const COORDS_3D_FILES_BOTTOM: f32 = 0.02;

/// Board-preset coordinate colours from `Chessground.tsx`
/// `BOARD_COORDINATE_COLORS` (values are white/dark-square text colours).
pub fn board_coordinate_colors(file: &str) -> (Color, Color) {
    let key = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let (white, dark) = match key {
        "aero-blue" => (0xf1f5fb, 0x4b6290),
        "blue" => (0xdee3e6, 0x788a94),
        "blue2" => (0x97b2c7, 0x546f82),
        "blue3" => (0xd9e0e6, 0x315991),
        "blue4" => (0xe9e9d1, 0x4e7293),
        "blue-marble" => (0xeae6dd, 0x7c7f87),
        "canvas2" => (0xd7daeb, 0x547388),
        "wood" => (0xd8a45b, 0x9b4d0f),
        "wood2" => (0xa38b5d, 0x6c5017),
        "wood3" => (0xd0ceca, 0x755839),
        "wood4" => (0xcaaf7d, 0x7b5330),
        "maple" => (0xe8ceab, 0xbc7944),
        "maple2" => (0xe2c89f, 0x996633),
        "leather" => (0xd1d1c9, 0xc28e16),
        "green" => (0xffffdd, 0x6d8753),
        "brown" => (0xf0d9b5, 0x946f51),
        "pink-pyramid" => (0xe8e9b7, 0xed7272),
        "marble" => (0x93ab91, 0x4f644e),
        "green-plastic" => (0xf2f9bb, 0x59935d),
        "grey" => (0xb8b8b8, 0x7d7d7d),
        "metal" => (0xc9c9c9, 0x727272),
        "olive" => (0xb8b19f, 0x6d6655),
        "newspaper" => (0xffffff, 0x8d8d8d),
        "purple" => (0x9f90b0, 0x7d4a8d),
        "purple-diag" => (0xe5daf0, 0x957ab0),
        "ic" => (0xececec, 0xc1c18e),
        "horsey" => (0xf0d9b5, 0x946f51),
        "gray" => (0xe9ecef, 0x868e96),
        _ => (0xff_ffff, 0x48_4848),
    };
    if key == "aero-blue" || key == "blue" || key == "blue2" || key == "blue3"
        || key == "blue4" || key == "blue-marble" || key == "canvas2" || key == "wood"
        || key == "wood2" || key == "wood3" || key == "wood4" || key == "maple"
        || key == "maple2" || key == "leather" || key == "green" || key == "brown"
        || key == "pink-pyramid" || key == "marble" || key == "green-plastic"
        || key == "grey" || key == "metal" || key == "olive" || key == "newspaper"
        || key == "purple" || key == "purple-diag" || key == "ic" || key == "horsey"
        || key == "gray"
    {
        (Color::hex(white), Color::hex(dark))
    } else {
        (
            Color::rgba(255, 255, 255, 0.8),
            Color::rgba(72, 72, 72, 0.8),
        )
    }
}

/// 2D board image presets from `src/utils/boardAssets.ts`.
pub const BOARD_IMAGES_2D: [&str; 28] = [
    "aero-blue.svg",
    "blue.png",
    "blue2.jpg",
    "blue3.jpg",
    "blue4.svg",
    "blue-marble.jpg",
    "canvas2.jpg",
    "wood.jpg",
    "wood2.jpg",
    "wood3.jpg",
    "wood4.jpg",
    "maple.jpg",
    "maple2.jpg",
    "leather.jpg",
    "green.png",
    "brown.png",
    "pink-pyramid.png",
    "marble.jpg",
    "green-plastic.png",
    "grey.jpg",
    "metal.jpg",
    "olive.jpg",
    "newspaper.svg",
    "purple.png",
    "purple-diag.png",
    "ic.png",
    "horsey.jpg",
    "gray.svg",
];

/// 3D board image presets from `src/utils/boardAssets.ts`.
pub const BOARD_IMAGES_3D: [&str; 20] = [
    "Black-White-Aluminium.png",
    "Brushed-Aluminium.png",
    "China-Blue.png",
    "China-Green.png",
    "China-Grey.png",
    "China-Scarlet.png",
    "China-Yellow.png",
    "Classic-Blue.png",
    "Glass.png",
    "Gold-Silver.png",
    "Green-Glass.png",
    "Jade.png",
    "Light-Wood.png",
    "Marble.png",
    "Power-Coated.png",
    "Purple-Black.png",
    "Rosewood.png",
    "Wax.png",
    "Wood-Glass.png",
    "Woodi.png",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceSetOption {
    pub label: &'static str,
    pub value: &'static str,
}

/// Bundled 2D piece sets, in Settings/gallery order.
pub const PIECE_SETS_2D: [PieceSetOption; 32] = [
    PieceSetOption { label: "Alpha", value: "alpha" },
    PieceSetOption { label: "Anarcandy", value: "anarcandy" },
    PieceSetOption { label: "Blindfold", value: "blindfold" },
    PieceSetOption { label: "California", value: "california" },
    PieceSetOption { label: "Cardinal", value: "cardinal" },
    PieceSetOption { label: "Cburnett", value: "cburnett" },
    PieceSetOption { label: "Chess7", value: "chess7" },
    PieceSetOption { label: "Chessnut", value: "chessnut" },
    PieceSetOption { label: "Companion", value: "companion" },
    PieceSetOption { label: "Disguised", value: "disguised" },
    PieceSetOption { label: "Dubrovny", value: "dubrovny" },
    PieceSetOption { label: "Fantasy", value: "fantasy" },
    PieceSetOption { label: "Fresca", value: "fresca" },
    PieceSetOption { label: "Gioco", value: "gioco" },
    PieceSetOption { label: "Governor", value: "governor" },
    PieceSetOption { label: "Horsey", value: "horsey" },
    PieceSetOption { label: "ICpieces", value: "icpieces" },
    PieceSetOption { label: "Kiwen Suwi", value: "kiwen-suwi" },
    PieceSetOption { label: "Kosal", value: "kosal" },
    PieceSetOption { label: "Leipzig", value: "leipzig" },
    PieceSetOption { label: "Letter", value: "letter" },
    PieceSetOption { label: "Libra", value: "libra" },
    PieceSetOption { label: "Maestro", value: "maestro" },
    PieceSetOption { label: "Merida", value: "merida" },
    PieceSetOption { label: "Pirouetti", value: "pirouetti" },
    PieceSetOption { label: "Pixel", value: "pixel" },
    PieceSetOption { label: "Reillycraig", value: "reillycraig" },
    PieceSetOption { label: "Riohacha", value: "riohacha" },
    PieceSetOption { label: "Shapes", value: "shapes" },
    PieceSetOption { label: "Spatial", value: "spatial" },
    PieceSetOption { label: "Staunty", value: "staunty" },
    PieceSetOption { label: "Tatiana", value: "tatiana" },
];

/// Bundled 3D piece sets, in Settings/gallery order.
pub const PIECE_SETS_3D: [PieceSetOption; 11] = [
    PieceSetOption { label: "Basic", value: "Basic" },
    PieceSetOption { label: "CubesAndPi", value: "CubesAndPi" },
    PieceSetOption { label: "Experimental", value: "Experimental" },
    PieceSetOption { label: "Glass", value: "Glass" },
    PieceSetOption { label: "Metal", value: "Metal" },
    PieceSetOption { label: "ModernJade", value: "ModernJade" },
    PieceSetOption { label: "ModernWood", value: "ModernWood" },
    PieceSetOption { label: "RedVBlue", value: "RedVBlue" },
    PieceSetOption { label: "Staunton", value: "Staunton" },
    PieceSetOption { label: "Trimmed", value: "Trimmed" },
    PieceSetOption { label: "Wood", value: "Wood" },
];

pub const CUSTOM_PIECE_PREFIX: &str = "custom-";

pub fn is_custom_piece_set_id(value: &str) -> bool {
    value.starts_with(CUSTOM_PIECE_PREFIX)
}

pub fn normalize_board_image(board: Option<&str>, is_3d: bool) -> &'static str {
    let images: &[&str] = if is_3d {
        &BOARD_IMAGES_3D
    } else {
        &BOARD_IMAGES_2D
    };
    if let Some(board) = board
        && let Some(found) = images.iter().find(|&&image| image == board)
    {
        return found;
    }
    if is_3d { "Classic-Blue.png" } else { "aero-blue.svg" }
}

pub fn normalize_piece_set(piece_set: Option<&str>, is_3d: bool) -> &'static str {
    let sets: &[PieceSetOption] = if is_3d {
        &PIECE_SETS_3D
    } else {
        &PIECE_SETS_2D
    };
    if let Some(piece_set) = piece_set
        && let Some(found) = sets.iter().find(|set| set.value == piece_set)
    {
        return found.value;
    }
    if is_3d { "Staunton" } else { "merida" }
}

/// Current app public asset layout, relative to the web/public root.
pub mod asset_paths {
    use chess_core::{Color, Piece, Role, Square};

    use super::BoardSquareTexture;

    pub const BOARD_DIR: &str = "/board";
    pub const BOARD_3D_DIR: &str = "/board-3d";
    pub const PIECES_DIR: &str = "/pieces";
    pub const PIECES_3D_DIR: &str = "/pieces-3d";
    pub const BOARD_TEXTURES_DIR: &str = "/board-textures";

    /// `/board/<file>` or `/board-3d/<file>`.
    pub fn board_asset_path(file: &str, is_3d: bool) -> String {
        format!("{}/{}", if is_3d { BOARD_3D_DIR } else { BOARD_DIR }, file)
    }

    /// SVG boards use the asset itself; bitmap boards have `.thumbnail.` files.
    pub fn board_thumbnail_path(file: &str, is_3d: bool) -> String {
        let thumbnail = if file.ends_with(".svg") {
            file.to_owned()
        } else {
            file.replacen('.', ".thumbnail.", 1)
        };
        board_asset_path(&thumbnail, is_3d)
    }

    /// Bundled piece sets are shipped as CSS classes with embedded images:
    /// `/pieces/<set>.css` and `/pieces-3d/<set>.css`.
    pub fn piece_stylesheet_path(set: &str, is_3d: bool) -> String {
        format!("{}/{}.css", if is_3d { PIECES_3D_DIR } else { PIECES_DIR }, set)
    }

    pub fn board_texture_path(texture: BoardSquareTexture) -> Option<&'static str> {
        texture.asset_path()
    }

    /// Short piece stem (`wK`, `bP`, ...) used in image-set asset layouts.
    pub const fn piece_asset_name(piece: Piece) -> &'static str {
        match (piece.color, piece.role) {
            (Color::White, Role::King) => "wK",
            (Color::White, Role::Queen) => "wQ",
            (Color::White, Role::Rook) => "wR",
            (Color::White, Role::Bishop) => "wB",
            (Color::White, Role::Knight) => "wN",
            (Color::White, Role::Pawn) => "wP",
            (Color::Black, Role::King) => "bK",
            (Color::Black, Role::Queen) => "bQ",
            (Color::Black, Role::Rook) => "bR",
            (Color::Black, Role::Bishop) => "bB",
            (Color::Black, Role::Knight) => "bN",
            (Color::Black, Role::Pawn) => "bP",
        }
    }

    pub const fn piece_css_color(piece: Piece) -> &'static str {
        match piece.color {
            Color::White => "white",
            Color::Black => "black",
        }
    }

    pub const fn piece_css_role(piece: Piece) -> &'static str {
        match piece.role {
            Role::Pawn => "pawn",
            Role::Knight => "knight",
            Role::Bishop => "bishop",
            Role::Rook => "rook",
            Role::Queen => "queen",
            Role::King => "king",
        }
    }

    /// Current bundle rule prefix `.pawn.white`, `.knight.black`, ...
    pub const fn piece_css_selector(piece: Piece) -> &'static str {
        match (piece.color, piece.role) {
            (Color::White, Role::Pawn) => ".pawn.white",
            (Color::White, Role::Knight) => ".knight.white",
            (Color::White, Role::Bishop) => ".bishop.white",
            (Color::White, Role::Rook) => ".rook.white",
            (Color::White, Role::Queen) => ".queen.white",
            (Color::White, Role::King) => ".king.white",
            (Color::Black, Role::Pawn) => ".pawn.black",
            (Color::Black, Role::Knight) => ".knight.black",
            (Color::Black, Role::Bishop) => ".bishop.black",
            (Color::Black, Role::Rook) => ".rook.black",
            (Color::Black, Role::Queen) => ".queen.black",
            (Color::Black, Role::King) => ".king.black",
        }
    }

    /// Unicode fallback glyph for a piece.
    pub const fn piece_glyph(piece: Piece) -> &'static str {
        match (piece.color, piece.role) {
            (Color::White, Role::King) => "♔",
            (Color::White, Role::Queen) => "♕",
            (Color::White, Role::Rook) => "♖",
            (Color::White, Role::Bishop) => "♗",
            (Color::White, Role::Knight) => "♘",
            (Color::White, Role::Pawn) => "♙",
            (Color::Black, Role::King) => "♚",
            (Color::Black, Role::Queen) => "♛",
            (Color::Black, Role::Rook) => "♜",
            (Color::Black, Role::Bishop) => "♝",
            (Color::Black, Role::Knight) => "♞",
            (Color::Black, Role::Pawn) => "♟",
        }
    }

    /// Stable 0..12 index for provider tables matching [`super::ALL_PIECES`]
    /// (white K,Q,R,B,N,P then black K,Q,R,B,N,P).
    pub const fn piece_index(piece: Piece) -> usize {
        let color = match piece.color {
            Color::White => 0,
            Color::Black => 6,
        };
        let role = match piece.role {
            Role::King => 0,
            Role::Queen => 1,
            Role::Rook => 2,
            Role::Bishop => 3,
            Role::Knight => 4,
            Role::Pawn => 5,
        };
        color + role
    }

    /// Parse a two-character square name (`"e4"`) without allocating.
    pub fn parse_square(name: &str) -> Option<Square> {
        let bytes = name.as_bytes();
        Square::from_ascii(bytes).ok()
    }
}

/// Board square texture presets from `BoardSquareTexture` / `boardTextures.ts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BoardSquareTexture {
    #[default]
    Flat,
    Glossy,
    Dull,
    Wood,
    Marble,
    Leather,
    Linen,
    Metallic,
}

impl BoardSquareTexture {
    pub const ALL: [Self; 8] = [
        Self::Flat,
        Self::Glossy,
        Self::Dull,
        Self::Wood,
        Self::Marble,
        Self::Leather,
        Self::Linen,
        Self::Metallic,
    ];

    /// Bitmap grain masks shipped under `public/board-textures`.
    pub const fn asset_path(self) -> Option<&'static str> {
        match self {
            Self::Wood => Some("/board-textures/wood.png"),
            Self::Marble => Some("/board-textures/marble.png"),
            Self::Leather => Some("/board-textures/leather.png"),
            Self::Metallic => Some("/board-textures/metallic.png"),
            Self::Linen => Some("/board-textures/linen.png"),
            Self::Flat | Self::Glossy | Self::Dull => None,
        }
    }

    pub const fn is_bitmap(self) -> bool {
        self.asset_path().is_some()
    }
}

/// Custom light/dark square colours and textures, like `customBoardColorsAtom`
/// + `customBoardTexturesAtom` in v0.3.3.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CustomBoardColors {
    pub light: Color,
    pub dark: Color,
    pub light_texture: BoardSquareTexture,
    pub dark_texture: BoardSquareTexture,
}

impl Default for CustomBoardColors {
    fn default() -> Self {
        let board = crate::theme::BoardTokens::default();
        Self {
            light: board.custom_light_square,
            dark: board.custom_dark_square,
            light_texture: BoardSquareTexture::Flat,
            dark_texture: BoardSquareTexture::Flat,
        }
    }
}

/// What is painted underneath the highlights and pieces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoardFace {
    /// A bundled board image; the renderer paints the app-supplied image over
    /// the fallback palette when available.
    Image { file: &'static str, is_3d: bool },
    /// Custom solid colours with per-side square textures.
    Custom(CustomBoardColors),
}

impl Default for BoardFace {
    fn default() -> Self {
        Self::Image {
            file: "aero-blue.svg",
            is_3d: false,
        }
    }
}

impl BoardFace {
    pub fn aero() -> Self {
        Self::Image {
            file: "aero-blue.svg",
            is_3d: false,
        }
    }

    pub fn from_board_file(file: Option<&str>, is_3d: bool) -> Self {
        Self::Image {
            file: normalize_board_image(file, is_3d),
            is_3d,
        }
    }

    pub fn asset_path(self) -> Option<String> {
        match self {
            Self::Image { file, is_3d } => {
                Some(asset_paths::board_asset_path(file, is_3d))
            }
            Self::Custom(_) => None,
        }
    }

    pub const fn is_3d(self) -> bool {
        matches!(self, Self::Image { is_3d: true, .. })
    }

    pub const fn is_custom(self) -> bool {
        matches!(self, Self::Custom(_))
    }

    /// Height / width ratio of the board rectangle (`padding-bottom: 91%` in
    /// `is3d` mode, square otherwise).
    pub const fn aspect_ratio(self) -> f32 {
        if self.is_3d() {
            BOARD_3D_ASPECT_RATIO
        } else {
            1.0
        }
    }
}

/// Concrete colours for painting one square, derived from the texture palette
/// of `ColorPickers.tsx::squareTextureDefs`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SquarePaint {
    pub top: Color,
    pub mid: Color,
    pub bottom: Color,
    pub sheen: Option<Color>,
    pub texture: BoardSquareTexture,
    pub edge_light: Color,
    pub edge_dark: Color,
}

/// Resolved board palette including the active theme's board tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoardPalette {
    pub frame: Color,
    pub light_top: Color,
    pub light_bottom: Color,
    pub dark_top: Color,
    pub dark_bottom: Color,
    pub light_texture: BoardSquareTexture,
    pub dark_texture: BoardSquareTexture,
    pub coordinate_light: Color,
    pub coordinate_dark: Color,
    pub selected: Color,
    pub dest: Color,
    pub check: Color,
    pub premove: Color,
    pub last_move: Color,
    pub goal: Color,
    pub racing_band: Color,
    pub arrow: Color,
    pub promotion_scrim: Color,
    pub promotion_disc: Color,
}

impl BoardPalette {
    pub fn from_style(style: &BoardStyle) -> Self {
        let board = style.tokens.board;
        let (light_top, light_bottom, dark_top, dark_bottom, light_texture, dark_texture) =
            match style.face {
                BoardFace::Image { file, .. } => {
                    if file == "aero-blue.svg" {
                        (
                            board.aero_light_start,
                            board.aero_light_end,
                            board.aero_dark_start,
                            board.aero_dark_end,
                            BoardSquareTexture::Flat,
                            BoardSquareTexture::Flat,
                        )
                    } else {
                        (
                            board.custom_light_square,
                            board.custom_light_square,
                            board.custom_dark_square,
                            board.custom_dark_square,
                            BoardSquareTexture::Flat,
                            BoardSquareTexture::Flat,
                        )
                    }
                }
                BoardFace::Custom(custom) => (
                    custom.light,
                    custom.light,
                    custom.dark,
                    custom.dark,
                    custom.light_texture,
                    custom.dark_texture,
                ),
            };
        let (coordinate_light, coordinate_dark) = match style.face {
            BoardFace::Image { file, .. } => board_coordinate_colors(file),
            BoardFace::Custom(custom) => (
                coord_color_for_square(custom.dark),
                coord_color_for_square(custom.light),
            ),
        };
        Self {
            frame: style.tokens.board_frame,
            light_top,
            light_bottom,
            dark_top,
            dark_bottom,
            light_texture,
            dark_texture,
            coordinate_light,
            coordinate_dark,
            selected: Color::rgba(20, 85, 30, 0.5),
            dest: Color::rgba(20, 85, 30, 0.5),
            check: Color::rgba(217, 54, 54, 0.72),
            premove: Color::rgba(20, 30, 85, 0.5),
            last_move: style.tokens.accent.with_alpha(if style.tokens.scheme.is_dark() {
                0.40
            } else {
                0.26
            }),
            goal: style.tokens.accent.with_alpha(0.22),
            racing_band: style.tokens.accent.with_alpha(0.14),
            arrow: Color::rgba(21, 120, 27, 0.85),
            promotion_scrim: Color::rgba(11, 13, 17, 0.6),
            promotion_disc: Color::rgb(255, 255, 255),
        }
    }

    pub fn square_paint(&self, square: chess_core::Square) -> SquarePaint {
        let light = square_is_light(square);
        let (base, texture) = if light {
            (self.light_top, self.light_texture)
        } else {
            (self.dark_top, self.dark_texture)
        };
        let palette = TexturePalette::new(base);
        let stops = palette.stops(texture);
        let (top, mid, bottom) = if texture == BoardSquareTexture::Flat
            && self.light_top != self.light_bottom
        {
            let (a, b) = if light {
                (self.light_top, self.light_bottom)
            } else {
                (self.dark_top, self.dark_bottom)
            };
            (a, a.mix(b, 0.5), b)
        } else {
            (stops[0], stops[1], stops[2])
        };
        SquarePaint {
            top,
            mid,
            bottom,
            sheen: palette.sheen(texture),
            texture,
            edge_light: palette.bevel_top,
            edge_dark: palette.bevel_bottom,
        }
    }

    /// Coordinate text contrasts with the square it sits on.
    pub fn coordinate_color(&self, square: chess_core::Square) -> Color {
        if square_is_light(square) {
            self.coordinate_dark
        } else {
            self.coordinate_light
        }
    }
}

/// Subtle texture highlight/shade laid over the flat square colour.
pub fn texture_sheen(texture: BoardSquareTexture, light_square: bool) -> Option<Color> {
    match texture {
        BoardSquareTexture::Flat => None,
        BoardSquareTexture::Glossy => Some(Color::rgba(
            255,
            255,
            255,
            if light_square { 0.38 } else { 0.24 },
        )),
        BoardSquareTexture::Dull => Some(Color::rgba(0, 0, 0, 0.10)),
        BoardSquareTexture::Metallic => Some(Color::rgba(
            255,
            255,
            255,
            if light_square { 0.26 } else { 0.16 },
        )),
        BoardSquareTexture::Wood
        | BoardSquareTexture::Marble
        | BoardSquareTexture::Leather
        | BoardSquareTexture::Linen => Some(Color::rgba(0, 0, 0, 0.05)),
    }
}

/// Board appearance bound to Aero tokens and adaptive metrics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoardStyle {
    pub tokens: ThemeTokens,
    pub face: BoardFace,
    pub metrics: LayoutMetrics,
}

impl Default for BoardStyle {
    fn default() -> Self {
        Self {
            tokens: ThemeTokens::light(),
            face: BoardFace::default(),
            metrics: LayoutMetrics::from_scale(FontScale::default()),
        }
    }
}

impl BoardStyle {
    pub fn new(tokens: ThemeTokens, face: BoardFace, metrics: LayoutMetrics) -> Self {
        Self {
            tokens,
            face,
            metrics,
        }
    }

    pub fn from_tokens(tokens: ThemeTokens, metrics: LayoutMetrics) -> Self {
        Self {
            tokens,
            face: BoardFace::default(),
            metrics,
        }
    }

    pub fn with_face(mut self, face: BoardFace) -> Self {
        self.face = face;
        self
    }

    pub fn with_custom_colors(mut self, colors: CustomBoardColors) -> Self {
        self.face = BoardFace::Custom(colors);
        self
    }

    pub fn palette(&self) -> BoardPalette {
        BoardPalette::from_style(self)
    }

    /// Gutter reserved for outside coordinates; inside/off styles need none.
    pub fn coordinate_margin(&self, style: CoordinateStyle) -> f32 {
        match style {
            CoordinateStyle::Outside => {
                self.metrics.line_height(TextRole::Micro) + self.metrics.spacing.xs
            }
            CoordinateStyle::Off | CoordinateStyle::Inside | CoordinateStyle::InsideAll => 0.0,
        }
    }

    /// Crazyhouse pocket rail width, derived from the adaptive spacing scale
    /// (87.5px at the 100% baseline; old CSS was 88px + 14px margin).
    pub fn pocket_rail_width(&self) -> f32 {
        self.metrics.spacing.mantine_lg * 3.5
    }

    pub fn pocket_rail_gap(&self) -> f32 {
        self.metrics.spacing.md
    }
}

/// The twelve pieces in canonical index order for provider tables.
pub const ALL_PIECES: [Piece; 12] = [
    Piece { color: PieceColor::White, role: Role::King },
    Piece { color: PieceColor::White, role: Role::Queen },
    Piece { color: PieceColor::White, role: Role::Rook },
    Piece { color: PieceColor::White, role: Role::Bishop },
    Piece { color: PieceColor::White, role: Role::Knight },
    Piece { color: PieceColor::White, role: Role::Pawn },
    Piece { color: PieceColor::Black, role: Role::King },
    Piece { color: PieceColor::Black, role: Role::Queen },
    Piece { color: PieceColor::Black, role: Role::Rook },
    Piece { color: PieceColor::Black, role: Role::Bishop },
    Piece { color: PieceColor::Black, role: Role::Knight },
    Piece { color: PieceColor::Black, role: Role::Pawn },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeTokens;
    use chess_core::Square;

    #[test]
    fn board_and_piece_lists_match_current_app() {
        assert_eq!(BOARD_IMAGES_2D.len(), 28);
        assert_eq!(BOARD_IMAGES_2D[0], "aero-blue.svg");
        assert_eq!(BOARD_IMAGES_3D.len(), 20);
        assert_eq!(BOARD_IMAGES_3D[7], "Classic-Blue.png");
        assert_eq!(PIECE_SETS_2D.len(), 32);
        assert_eq!(PIECE_SETS_2D[23].value, "merida");
        assert_eq!(PIECE_SETS_3D.len(), 11);
        assert_eq!(PIECE_SETS_3D[8].value, "Staunton");

        assert_eq!(normalize_board_image(Some("wood.jpg"), false), "wood.jpg");
        assert_eq!(normalize_board_image(Some("nope"), false), "aero-blue.svg");
        assert_eq!(normalize_board_image(None, true), "Classic-Blue.png");
        assert_eq!(normalize_piece_set(Some("cburnett"), false), "cburnett");
        assert_eq!(normalize_piece_set(Some("missing"), false), "merida");
        assert_eq!(normalize_piece_set(None, true), "Staunton");
        assert!(is_custom_piece_set_id("custom-123"));
        assert!(!is_custom_piece_set_id("merida"));
    }

    #[test]
    fn asset_paths_match_public_layout() {
        assert_eq!(
            asset_paths::board_asset_path("aero-blue.svg", false),
            "/board/aero-blue.svg"
        );
        assert_eq!(
            asset_paths::board_asset_path("Classic-Blue.png", true),
            "/board-3d/Classic-Blue.png"
        );
        assert_eq!(
            asset_paths::board_thumbnail_path("aero-blue.svg", false),
            "/board/aero-blue.svg"
        );
        assert_eq!(
            asset_paths::board_thumbnail_path("blue.png", false),
            "/board/blue.thumbnail.png"
        );
        assert_eq!(
            asset_paths::board_thumbnail_path("Classic-Blue.png", true),
            "/board-3d/Classic-Blue.thumbnail.png"
        );
        assert_eq!(
            asset_paths::piece_stylesheet_path("merida", false),
            "/pieces/merida.css"
        );
        assert_eq!(
            asset_paths::piece_stylesheet_path("Staunton", true),
            "/pieces-3d/Staunton.css"
        );
        assert_eq!(
            asset_paths::board_texture_path(BoardSquareTexture::Wood),
            Some("/board-textures/wood.png")
        );
        assert_eq!(asset_paths::board_texture_path(BoardSquareTexture::Flat), None);
        assert!(BoardSquareTexture::Metallic.is_bitmap());

        let white_king = Piece { color: PieceColor::White, role: Role::King };
        assert_eq!(asset_paths::piece_asset_name(white_king), "wK");
        assert_eq!(asset_paths::piece_css_selector(white_king), ".king.white");
        assert_eq!(asset_paths::piece_glyph(white_king), "♔");
        assert_eq!(asset_paths::piece_index(white_king), 0);
        let black_pawn = Piece { color: PieceColor::Black, role: Role::Pawn };
        assert_eq!(asset_paths::piece_asset_name(black_pawn), "bP");
        assert_eq!(asset_paths::piece_index(black_pawn), 11);
        assert_eq!(asset_paths::parse_square("e4"), Some(Square::E4));
        assert_eq!(asset_paths::parse_square("z9"), None);

        let mut seen = [false; 12];
        for piece in ALL_PIECES {
            let index = asset_paths::piece_index(piece);
            assert!(index < 12);
            assert!(!seen[index]);
            seen[index] = true;
        }
        assert!(seen.into_iter().all(|v| v));
    }

    #[test]
    fn palette_uses_aero_tokens_and_custom_colours() {
        let tokens = ThemeTokens::light();
        let metrics = LayoutMetrics::from_scale(FontScale::default());
        let style = BoardStyle::new(tokens, BoardFace::aero(), metrics);
        let palette = style.palette();
        assert_eq!(palette.light_top, tokens.board.aero_light_start);
        assert_eq!(palette.light_bottom, tokens.board.aero_light_end);
        assert_eq!(palette.dark_top, tokens.board.aero_dark_start);
        assert_eq!(palette.dark_bottom, tokens.board.aero_dark_end);
        assert_eq!(palette.frame, tokens.board_frame);
        let (coord_white, coord_dark) = board_coordinate_colors("aero-blue.svg");
        assert_eq!(palette.coordinate_color(Square::A1), coord_white);
        assert_eq!(palette.coordinate_color(Square::H1), coord_dark);
        assert_eq!(palette.square_paint(Square::A1).top, palette.dark_top);
        assert_eq!(palette.square_paint(Square::H1).top, palette.light_top);

        let custom = CustomBoardColors {
            light: Color::hex(0x112233),
            dark: Color::hex(0x445566),
            light_texture: BoardSquareTexture::Wood,
            dark_texture: BoardSquareTexture::Glossy,
        };
        let custom_style = style.with_custom_colors(custom);
        let custom_palette = custom_style.palette();
        let light_paint = custom_palette.square_paint(Square::H1);
        assert_eq!(light_paint.top, custom.light);
        assert_eq!(light_paint.bottom, custom.light);
        assert_eq!(light_paint.texture, BoardSquareTexture::Wood);
        assert!(light_paint.sheen.is_some());
        let dark_paint = custom_palette.square_paint(Square::A1);
        assert_eq!(dark_paint.top, custom.dark);
        assert_eq!(dark_paint.texture, BoardSquareTexture::Glossy);
        assert_eq!(
            texture_sheen(BoardSquareTexture::Flat, true),
            None
        );
        assert!(texture_sheen(BoardSquareTexture::Dull, false).is_some());
        assert_eq!(style.face.asset_path().as_deref(), Some("/board/aero-blue.svg"));
        assert_eq!(custom_style.face.asset_path(), None);
        assert_eq!(style.coordinate_margin(CoordinateStyle::Inside), 0.0);
        assert!(style.coordinate_margin(CoordinateStyle::Outside) > 0.0);
        assert_eq!(style.pocket_rail_gap(), metrics.spacing.md);
        assert!(style.coordinate_margin(CoordinateStyle::Outside) > 0.0);
        assert!(style.pocket_rail_width() > 0.0);

        // Preset coordinate colours, custom luminance colours and 3D metadata.
        assert_eq!(board_coordinate_colors("wood.jpg"), (Color::hex(0xd8a45b), Color::hex(0x9b4d0f)));
        assert_eq!(board_coordinate_colors("unknown.png"), (Color::rgba(255, 255, 255, 0.8), Color::rgba(72, 72, 72, 0.8)));
        assert_eq!(custom_palette.coordinate_color(Square::A1), coord_color_for_square(custom.dark));
        assert_eq!(custom_palette.coordinate_color(Square::H1), coord_color_for_square(custom.light));
        let flat = BoardFace::from_board_file(Some("Classic-Blue.png"), true);
        assert!(flat.is_3d());
        assert_eq!(flat.aspect_ratio(), BOARD_3D_ASPECT_RATIO);
        assert!(!BoardFace::aero().is_3d());
        assert!(!custom_style.face.is_3d());
        assert_eq!(custom_style.face.aspect_ratio(), 1.0);
        assert!(flat.is_3d());
    }

    #[test]
    fn dark_theme_and_metrics_scale_with_font_scale() {
        let tokens = ThemeTokens::dark();
        let small = BoardStyle::new(
            tokens,
            BoardFace::default(),
            LayoutMetrics::from_scale(FontScale::new(70)),
        );
        let large = BoardStyle::new(
            tokens,
            BoardFace::default(),
            LayoutMetrics::from_scale(FontScale::new(150)),
        );
        assert!(large.pocket_rail_width() > small.pocket_rail_width());
        assert!(large.coordinate_margin(CoordinateStyle::Outside) > small.coordinate_margin(CoordinateStyle::Outside));
        assert_eq!(large.palette().frame, tokens.board_frame);
        assert_eq!(small.palette().frame, tokens.board_frame);
    }
}
