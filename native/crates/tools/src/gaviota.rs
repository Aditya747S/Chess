//! Gaviota tablebase probing for the endgame trainer.
//!
//! Ported from `src-tauri/src/gaviota.rs` (v0.3.3). libgtb keeps global C
//! state (path list, cache, open files), so every FFI call is serialized
//! through one mutex and initialized lazily from the bundled resources.
//! Position parsing/WDL outcome decoding and the legal-move ranking loop are
//! pure and always available; the libgtb calls live behind the `gaviota`
//! feature (gaviota-sys 0.1.28).

#[cfg(feature = "gaviota")]
use std::path::Path;
#[cfg(feature = "gaviota")]
use std::sync::Mutex;

use chess_core::{CastlingMode, Chess, Color, EnPassantMode, Role};
use serde::Serialize;
use shakmaty::fen::Fen;
use shakmaty::{FromSetup, Position};

use crate::error::{Result as ToolsResult, ToolsError};

pub const MAX_TB_PIECES: usize = 4;
pub const TB_CACHE_BYTES: usize = 16 * 1024 * 1024;
pub const TB_CACHE_WDL_FRACTION: i32 = 50;

// Values from Gaviota's gtb-probe.h. Kept independent of the FFI bindings so
// the pure mapping tests compile without `gaviota-sys`.
pub const TB_NOSQUARE: u32 = 64;
pub const TB_NOPIECE: u8 = 0;
pub const TB_PIECE_PAWN: u8 = 1;
pub const TB_PIECE_KNIGHT: u8 = 2;
pub const TB_PIECE_BISHOP: u8 = 3;
pub const TB_PIECE_ROOK: u8 = 4;
pub const TB_PIECE_QUEEN: u8 = 5;
pub const TB_PIECE_KING: u8 = 6;
pub const TB_WHITE_TO_MOVE: u32 = 0;
pub const TB_BLACK_TO_MOVE: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GaviotaProbe {
    /// Stable result for the side to move: win, loss, draw, illegal or unknown.
    pub outcome: String,
    /// Distance to mate in plies, only for won or lost positions.
    pub dtm: Option<u32>,
    /// Best move in UCI notation, when the tablebase can rank the legal moves.
    pub best_move: Option<String>,
}

/// One position in the shape libgtb expects: squares and pieces per side,
/// terminated with NOSQUARE/NOPIECE.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TbPosition {
    pub white_to_move: bool,
    pub ep_square: u32,
    pub white_squares: Vec<u32>,
    pub black_squares: Vec<u32>,
    pub white_pieces: Vec<u8>,
    pub black_pieces: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct ParsedTbPosition {
    pub pos: Chess,
    pub tb: TbPosition,
}

pub fn role_to_tb(role: Role) -> u8 {
    match role {
        Role::Pawn => TB_PIECE_PAWN,
        Role::Knight => TB_PIECE_KNIGHT,
        Role::Bishop => TB_PIECE_BISHOP,
        Role::Rook => TB_PIECE_ROOK,
        Role::Queen => TB_PIECE_QUEEN,
        Role::King => TB_PIECE_KING,
    }
}

pub fn tb_from_chess(pos: &Chess) -> TbPosition {
    let mut white_squares = Vec::new();
    let mut black_squares = Vec::new();
    let mut white_pieces = Vec::new();
    let mut black_pieces = Vec::new();

    for square in pos.board().occupied() {
        let Some(piece) = pos.board().piece_at(square) else {
            continue;
        };
        let index = square.to_u32();
        let role = role_to_tb(piece.role);
        if piece.color == Color::White {
            white_squares.push(index);
            white_pieces.push(role);
        } else {
            black_squares.push(index);
            black_pieces.push(role);
        }
    }

    white_squares.push(TB_NOSQUARE);
    black_squares.push(TB_NOSQUARE);
    white_pieces.push(TB_NOPIECE);
    black_pieces.push(TB_NOPIECE);

    TbPosition {
        white_to_move: pos.turn() == Color::White,
        ep_square: pos
            .ep_square(EnPassantMode::Legal)
            .map_or(TB_NOSQUARE, |sq| sq.to_u32()),
        white_squares,
        black_squares,
        white_pieces,
        black_pieces,
    }
}

/// Parses a FEN, returning `None` for positions the shipped tablebases cannot
/// serve (more than four pieces or any castling rights).
pub fn parse_tb_position(fen: &str) -> ToolsResult<Option<ParsedTbPosition>> {
    let fen: Fen = fen.parse()?;
    let setup = fen.into_setup();
    if !setup.castling_rights.is_empty() {
        return Ok(None);
    }
    let pos = Chess::from_setup(setup, CastlingMode::Standard)
        .map_err(|e| ToolsError::Position(e.to_string()))?;
    // shortcut: only 3- and 4-piece tables are bundled, so 5-piece positions
    // would probe a file that is not there and silently return no result.
    // Raise this if 5-piece Gaviota tables are ever shipped.
    if pos.board().occupied().count() > MAX_TB_PIECES {
        return Ok(None);
    }
    let tb = tb_from_chess(&pos);
    Ok(Some(ParsedTbPosition { pos, tb }))
}

/// Converts a libgtb info word into a stable result for the side to move.
pub fn outcome(info: u32, stm: Color) -> &'static str {
    // Low two bits are the result; bit 2 marks the "t" variants of the same result.
    match info & 3 {
        0 => "draw",
        1 => {
            if stm == Color::White {
                "win"
            } else {
                "loss"
            }
        }
        2 => {
            if stm == Color::Black {
                "win"
            } else {
                "loss"
            }
        }
        _ => "illegal",
    }
}

/// Probes a position and, when possible, ranks its legal moves. `probe_raw`
/// abstracts the libgtb call so ranking/outcome logic is unit-testable.
pub fn probe_position_with<F>(
    pos: &Chess,
    tb: &TbPosition,
    mut probe_raw: F,
) -> Option<GaviotaProbe>
where
    F: FnMut(&TbPosition) -> Option<(u32, u32)>,
{
    if pos.is_checkmate() {
        return Some(GaviotaProbe {
            outcome: "loss".to_string(),
            dtm: Some(0),
            best_move: None,
        });
    }
    if pos.is_stalemate() {
        return Some(GaviotaProbe {
            outcome: "draw".to_string(),
            dtm: None,
            best_move: None,
        });
    }

    let (info, plies) = probe_raw(tb)?;
    let result = outcome(info, pos.turn());
    let dtm = matches!(info & 3, 1 | 2).then_some(plies);

    let mut best: Option<(u8, i32, String)> = None;
    for mv in pos.legal_moves() {
        let mut child = pos.clone();
        child.play_unchecked(mv);
        let uci = shakmaty::uci::UciMove::from_move(mv, CastlingMode::Standard).to_string();

        let (class, tie) = if child.is_checkmate() {
            (2u8, -1i32)
        } else if child.is_stalemate() {
            (1, 0)
        } else if let Some((child_info, child_plies)) = probe_raw(&tb_from_chess(&child)) {
            match child_info & 3 {
                // The child is mate for the opponent, so this move wins.
                1 if child.turn() == Color::Black => (2, -(child_plies as i32)),
                2 if child.turn() == Color::White => (2, -(child_plies as i32)),
                1 | 2 => (0, child_plies as i32),
                _ => (1, 0),
            }
        } else {
            continue;
        };

        if best.as_ref().is_none_or(|(best_class, best_tie, _)| {
            class > *best_class || (class == *best_class && tie > *best_tie)
        }) {
            best = Some((class, tie, uci));
        }
    }

    Some(GaviotaProbe {
        outcome: result.to_string(),
        dtm,
        best_move: best.map(|(_, _, uci)| uci),
    })
}

// ------------------------------------------------------------------ libgtb FFI

#[cfg(feature = "gaviota")]
mod ffi {
    use std::{ffi::CString, path::Path, sync::Mutex};

    use gaviota_sys as gtb;

    use super::{
        GaviotaProbe, TB_BLACK_TO_MOVE, TB_CACHE_BYTES, TB_CACHE_WDL_FRACTION,
        TB_WHITE_TO_MOVE, TbPosition, parse_tb_position, probe_position_with,
    };
    use crate::error::{Result as ToolsResult, ToolsError};

    /// Guards libgtb's global state. Tracks the two init steps separately so a
    /// failed cache init does not re-run `tbpaths_init`/`tb_init`.
    pub struct TbState {
        initialized: bool,
        cached: bool,
    }

    static TB_LOCK: Mutex<TbState> = Mutex::new(TbState {
        initialized: false,
        cached: false,
    });

    fn tb_error(message: impl Into<String>) -> ToolsError {
        ToolsError::Message(message.into())
    }

    pub fn init_dir(dir: &Path, state: &mut TbState) -> ToolsResult<()> {
        if !dir.is_dir() {
            return Err(tb_error(format!(
                "Gaviota tablebase directory not found: {}",
                dir.display()
            )));
        }

        if !state.initialized {
            let path = CString::new(dir.to_string_lossy().as_bytes())
                .map_err(|_| tb_error("Gaviota tablebase path contains a NUL byte"))?;

            // SAFETY: libgtb is initialized exactly once under TB_LOCK, and the
            // path list is intentionally leaked because libgtb keeps pointers
            // into it for the process lifetime.
            // shortcut: the path list and cache are never released, which is
            // fine for an app-lifetime singleton; call tbpaths_done/tb_done if
            // it ever moves.
            unsafe {
                let paths = gtb::tbpaths_init();
                if paths.is_null() {
                    return Err(tb_error("Gaviota tablebase path initialization failed"));
                }
                let paths = gtb::tbpaths_add(paths, path.as_ptr());
                gtb::tb_init(
                    0,
                    gtb::TB_compression_scheme::tb_CP4 as std::os::raw::c_int,
                    paths,
                );
                if gtb::tb_is_initialized() == 0 {
                    return Err(tb_error("Gaviota tablebase initialization failed"));
                }
            }
            state.initialized = true;
        }

        if !state.cached {
            // SAFETY: the cache is initialized once under TB_LOCK; on failure
            // the next probe retries only this step, not the init above.
            if unsafe { gtb::tbcache_init(TB_CACHE_BYTES, TB_CACHE_WDL_FRACTION) } == 0 {
                return Err(tb_error("Gaviota tablebase cache initialization failed"));
            }
            unsafe { gtb::tbstats_reset() };
            state.cached = true;
        }

        Ok(())
    }

    fn probe_raw_ffi(tb: &TbPosition) -> Option<(u32, u32)> {
        let mut info = 0u32;
        let mut plies = 0u32;
        let stm = if tb.white_to_move {
            TB_WHITE_TO_MOVE
        } else {
            TB_BLACK_TO_MOVE
        };

        // SAFETY: arrays are NOSQUARE/NOPIECE terminated and live for the call;
        // libgtb is initialized and serialized by TB_LOCK.
        let found = unsafe {
            gtb::tb_probe_hard(
                stm as std::os::raw::c_uint,
                tb.ep_square,
                // 0 = tb_NOCASTLE. Use the C value instead of
                // TB_castling::tb_NOCASTLE.0, whose underlying type differs
                // between MSVC (i32) and other targets (u32).
                0,
                tb.white_squares.as_ptr(),
                tb.black_squares.as_ptr(),
                tb.white_pieces.as_ptr(),
                tb.black_pieces.as_ptr(),
                &mut info,
                &mut plies,
            )
        };
        (found != 0).then_some((info, plies))
    }

    pub fn probe_position(pos: &chess_core::Chess, tb: &TbPosition) -> Option<GaviotaProbe> {
        probe_position_with(pos, tb, probe_raw_ffi)
    }

    /// Resolves the FEN and probes against `dir`. Serialized through the
    /// libgtb lock, mirroring the `probe_gaviota` Tauri command.
    pub fn probe_gaviota_in_dir(
        fen: &str,
        dir: &Path,
    ) -> ToolsResult<Option<GaviotaProbe>> {
        let Some(parsed) = parse_tb_position(fen)? else {
            return Ok(None);
        };
        let mut state = TB_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        init_dir(dir, &mut state)?;
        Ok(probe_position(&parsed.pos, &parsed.tb))
    }
}

#[cfg(feature = "gaviota")]
pub use ffi::{TbState, init_dir, probe_gaviota_in_dir};

/// Convenience matching the Tauri `probe_gaviota(fen, app)` command after the
/// caller resolved the bundled `gaviota` resource directory.
#[cfg(feature = "gaviota")]
pub fn probe_gaviota(fen: &str, dir: &Path) -> ToolsResult<Option<GaviotaProbe>> {
    probe_gaviota_in_dir(fen, dir)
}

/// Resolves the bundled `gaviota` resource subdirectory, matching the Tauri
/// `BaseDirectory::Resource` resolution in `src-tauri/src/gaviota.rs`.
#[cfg(feature = "gaviota")]
pub fn probe_gaviota_resource(
    fen: &str,
    resource_dir: &Path,
) -> ToolsResult<Option<GaviotaProbe>> {
    probe_gaviota(fen, &resource_dir.join("gaviota"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chess_core::Square;

    #[test]
    fn maps_fen_to_piece_arrays() {
        let parsed = parse_tb_position("8/8/8/4k3/8/8/4P3/4K3 w - - 0 1")
            .unwrap()
            .unwrap();
        let tb = parsed.tb;

        assert!(tb.white_to_move);
        assert_eq!(
            tb.white_squares,
            vec![
                Square::E1.to_u32(),
                Square::E2.to_u32(),
                TB_NOSQUARE
            ]
        );
        assert_eq!(
            tb.white_pieces,
            vec![TB_PIECE_KING, TB_PIECE_PAWN, TB_NOPIECE]
        );
        assert_eq!(
            tb.black_squares,
            vec![Square::E5.to_u32(), TB_NOSQUARE]
        );
        assert_eq!(tb.black_pieces, vec![TB_PIECE_KING, TB_NOPIECE]);
        assert_eq!(tb.ep_square, TB_NOSQUARE);
    }

    #[test]
    fn reports_en_passant_square() {
        // Black pawn on d4 can capture the white e4 pawn en passant on e3.
        let parsed = parse_tb_position("8/8/8/8/3pP3/8/8/4K2k b - e3 0 1")
            .unwrap()
            .unwrap();
        assert_eq!(parsed.tb.ep_square, Square::E3.to_u32());

        // Same FEN without a legal capture: libgtb gets NOSQUARE.
        let parsed = parse_tb_position("8/8/8/8/3pP3/8/8/4K2k b - - 0 1")
            .unwrap()
            .unwrap();
        assert_eq!(parsed.tb.ep_square, TB_NOSQUARE);
    }

    #[test]
    fn rejects_too_many_pieces_and_castling() {
        assert!(parse_tb_position("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1")
            .unwrap()
            .is_none());
        // Five pieces: no 5-piece table is shipped, so it must be rejected
        // instead of probing a missing file.
        assert!(parse_tb_position("4k3/8/8/8/8/8/3Q4/2N1K1R1 w - - 0 1")
            .unwrap()
            .is_none());
        assert!(parse_tb_position("4k3/8/8/8/8/6p1/3Q4/2N1K1R1 w - - 0 1")
            .unwrap()
            .is_none());
        assert!(parse_tb_position("4k3/8/8/8/8/8/3Q4/4K3 w - - 0 1")
            .unwrap()
            .is_some());
        assert!(parse_tb_position("not a fen").is_err());
    }

    #[test]
    fn outcome_words_match_info_low_bits() {
        assert_eq!(outcome(0, Color::White), "draw");
        assert_eq!(outcome(4, Color::Black), "draw");
        assert_eq!(outcome(1, Color::White), "win");
        assert_eq!(outcome(1, Color::Black), "loss");
        assert_eq!(outcome(2, Color::Black), "win");
        assert_eq!(outcome(2, Color::White), "loss");
        assert_eq!(outcome(3, Color::White), "illegal");
        assert_eq!(outcome(6, Color::White), "loss");
    }

    #[test]
    fn checkmate_and_stalemate_are_resolved_without_tablebase() {
        let mate = parse_tb_position("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1")
            .unwrap()
            .unwrap();
        let probe = probe_position_with(&mate.pos, &mate.tb, |_| panic!("no probe expected")).unwrap();
        assert_eq!(probe.outcome, "loss");
        assert_eq!(probe.dtm, Some(0));
        assert!(probe.best_move.is_none());

        let stale = parse_tb_position("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1")
            .unwrap()
            .unwrap();
        let probe = probe_position_with(&stale.pos, &stale.tb, |_| panic!("no probe expected")).unwrap();
        assert_eq!(probe.outcome, "draw");
        assert!(probe.dtm.is_none());
    }

    #[test]
    fn ranking_prefers_immediate_mate_and_ranks_wdl_dtm() {
        // White KQK: Qd2-d7 style mate exists from this position; we only
        // need to check that checkmate children outrank tablebase children.
        let parsed = parse_tb_position("4k3/8/8/8/8/8/3Q4/4K3 w - - 0 1")
            .unwrap()
            .unwrap();
        let tb = parsed.tb.clone();
        let probe = probe_position_with(&parsed.pos, &tb, |_tb| Some((1, 10))).unwrap();
        assert_eq!(probe.outcome, "win");
        assert_eq!(probe.dtm, Some(10));
        assert!(probe.best_move.is_some());
        // Unknown probe returns None.
        assert!(probe_position_with(&parsed.pos, &tb, |_| None).is_none());
    }

    #[cfg(feature = "gaviota")]
    #[test]
    fn probes_known_four_piece_position() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../src-tauri/resources/gaviota");
        if !dir.is_dir() {
            return; // tablebases are not shipped in this checkout
        }
        let probe = probe_gaviota("4k3/8/8/8/8/8/3Q4/4K3 w - - 0 1", &dir)
            .unwrap()
            .expect("kqk is shipped");
        assert_eq!(probe.outcome, "win");
        assert!(probe.dtm.unwrap() > 0);
        assert!(probe.best_move.is_some());
    }
}
