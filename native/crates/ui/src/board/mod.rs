//! Chess board foundation: a pure, variant-aware interaction model, pure
//! geometry/style/asset helpers and an optional GPUI rendering/input layer.
//!
//! Rules are never duplicated here: legal moves, outcomes, pockets, check
//! counters, Chess960 castling rights and drops all come from
//! `chess_core::GamePosition` / `chess_core::Move`.
//!
//! The pure modules compile and test without GPUI. The `gpui-ui` feature adds
//! [`gpui_board`] with a `PieceProvider` contract, fallback glyph pieces,
//! theming, textures, pockets, promotion/drag overlays and pointer input.

pub mod animation;
pub mod editing;
pub mod geometry;
pub mod material;
pub mod model;
pub mod shapes;
pub mod style;
pub mod texture;

#[cfg(feature = "gpui-ui")]
pub mod gpui_board;

pub use animation::{
    ANIMATION_FAST_MS, ANIMATION_NORMAL_MS, ANIMATION_SLOW_MS, AnimationPlan, AnimationSettings,
    AnimationSpeed, ExplosionState, EXPLOSION_STAGE_MS, EXPLOSION_TOTAL_MS, FadingPiece,
    MAX_ANIMATIONS, MAX_FADINGS, MIN_ANIMATION_MS, MoveAnimation, compute_plan,
};
pub use editing::EditBoard;
pub use geometry::{
    BoardGeometry, BoardRect, Orientation, arrow_distance, arrow_hit, fit_board_size,
    piece_z_index, snap_board_size, square_is_light,
};
pub use material::{
    MaterialDiff, MaterialDisplayMode, MaterialRow, PieceCounts, material_row_for,
};
pub use model::{
    BOARD_SQUARES, BoardModel, BoardOptions, CoordinateStyle, DragState, InputMode, LastMove,
    Movable, POCKET_ROLES, PROMOTION_ROLES, PointerButton, Premove, PromotionRoles,
    PromotionState, atomic_blast_for_move, atomic_blast_squares, board_target, castle_rook_to,
    makes_move, premove_move, premove_targets, supports_premoves, unambiguous_target,
    variant_goal_squares,
};
pub use shapes::{
    Brush, MAX_OVERLAY_SHAPES, MAX_USER_SHAPES, Modifiers, SHAPE_SCALE, Shape, ShapeList,
};
pub use style::{
    ALL_PIECES, BOARD_3D_ASPECT_RATIO, BOARD_3D_IMAGE_HEIGHT, BOARD_3D_IMAGE_TOP,
    BOARD_IMAGES_2D, BOARD_IMAGES_3D, BoardFace, BoardPalette, BoardSquareTexture, BoardStyle,
    COORDS_3D_FILES_BOTTOM, CUSTOM_PIECE_PREFIX, CustomBoardColors, PIECE_3D_HEIGHT,
    PIECE_3D_LEFT, PIECE_3D_TOP, PIECE_3D_WIDTH, PIECE_SETS_2D, PIECE_SETS_3D, PieceSetOption,
    SquarePaint, asset_paths, board_coordinate_colors, is_custom_piece_set_id,
    normalize_board_image, normalize_piece_set, texture_sheen,
};
pub use texture::{
    GrainMask, TexturePalette, apply_dynamic_grain, coord_color_for_square, desaturate,
    grain_orientation, grain_strength, luminance_01, relative_luminance,
};

#[cfg(feature = "gpui-ui")]
pub use gpui_board::{
    BoardEvent, BoardView, GlyphPieceProvider, PieceProvider, TablePieceProvider,
};
