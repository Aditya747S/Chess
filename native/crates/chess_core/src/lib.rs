//! Variant-aware chess domain core: rules, game tree with variations, PGN/FEN/EPD,
//! notation, annotations, material and opening classification. No UI dependencies.
//!
//! Portions adapted from Disservin/fast (GPL-3.0-or-later).

pub mod annotation;
pub mod chess960;
pub mod eco;
pub mod epd;
pub mod material;
pub mod notation;
pub mod pattern;
pub mod pgn;
pub mod position;
pub mod rules;
pub mod sacrifice;
pub mod sample;
pub mod tree;
pub mod variant;

use thiserror::Error;

pub use annotation::{
    MATE_CP, MoveAnnotation, eval_command, move_times, parse_annotation, parse_move_annotation,
    parse_time_control, strip_commands, with_comment_text, with_eval_command,
};
pub use chess960::{back_rank, chess960_number, chess960_position, fen_variant};
pub use eco::{Opening, OpeningTable, classify, classify_depth};
pub use epd::{
    EpdLine, EpdPosition, parse_epd, parse_epd_variant, parse_record, parse_record_variant,
};
pub use material::{MaterialBalance, material_balance, piece_value};
pub use notation::{
    Notation, display_san, format_pv, nag_symbol, numbered, pv_to_san,
};
pub use pattern::PositionPattern;
pub use pgn::{PgnError, parse_pgn, write_pgn, write_pgn_from};
pub use position::{
    DrawReason, GameOutcome, GamePosition, WinReason, position_hash,
};
pub use rules::{GameEnd, game_end};
pub use sacrifice::is_sacrifice;
pub use sample::{NAJDORF_PGN, najdorf};
pub use tree::{Cursor, GameTree, Node, NodeId};
pub use variant::{ParseVariantError, Variant};

/// Errors from parsing or validating positions and moves.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("invalid FEN: {0}")]
    Fen(#[from] shakmaty::fen::ParseFenError),
    #[error("illegal position: {0}")]
    Position(String),
    #[error("illegal move: {0}")]
    Move(String),
    #[error("invalid SAN: {0}")]
    San(String),
    #[error("invalid UCI: {0}")]
    Uci(String),
    #[error("unknown variant: {0}")]
    Variant(String),
}

pub use shakmaty::{
    self, Bitboard, Board, ByColor, ByRole, CastlingMode, CastlingSide, Chess, Color,
    EnPassantMode, KnownOutcome, Move, MoveList, Outcome, Piece, Position, RemainingChecks, Role,
    Square,
};
pub use shakmaty::variant::VariantPosition;
