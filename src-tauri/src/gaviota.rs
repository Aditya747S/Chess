//! Gaviota tablebase probing for the endgame trainer.
//!
//! libgtb keeps global C state (path list, cache, open files), so every call is
//! serialized through one mutex and initialized lazily from the bundled
//! resources.

use std::{ffi::CString, path::Path, sync::Mutex};

use gaviota_sys as gtb;
use serde::Serialize;
use shakmaty::{fen::Fen, CastlingMode, Chess, Color, EnPassantMode, FromSetup, Position, Role};
use specta::Type;
use tauri::{AppHandle, Manager};

use crate::error::Error;

#[derive(Clone, Debug, Serialize, Type)]
pub struct GaviotaProbe {
    /// Stable result for the side to move: win, loss, draw, illegal or unknown.
    pub outcome: String,
    /// Distance to mate in plies, only for won or lost positions.
    pub dtm: Option<u32>,
    /// Best move in UCI notation, when the tablebase can rank the legal moves.
    pub best_move: Option<String>,
}

/// Guards libgtb's global state. Tracks the two init steps separately so a
/// failed cache init does not re-run `tbpaths_init`/`tb_init`.
struct TbState {
    initialized: bool,
    cached: bool,
}

static TB_LOCK: Mutex<TbState> = Mutex::new(TbState {
    initialized: false,
    cached: false,
});

fn tb_error(message: impl Into<String>) -> Error {
    Error::Io(Box::new(std::io::Error::new(
        std::io::ErrorKind::Other,
        message.into(),
    )))
}

/// One position in the shape libgtb expects: squares and pieces per side,
/// terminated with NOSQUARE/NOPIECE.
struct TbPosition {
    white_to_move: bool,
    ep_square: u32,
    white_squares: Vec<u32>,
    black_squares: Vec<u32>,
    white_pieces: Vec<u8>,
    black_pieces: Vec<u8>,
}

fn role_to_tb(role: Role) -> u8 {
    let piece = match role {
        Role::Pawn => gtb::TB_pieces::tb_PAWN,
        Role::Knight => gtb::TB_pieces::tb_KNIGHT,
        Role::Bishop => gtb::TB_pieces::tb_BISHOP,
        Role::Rook => gtb::TB_pieces::tb_ROOK,
        Role::Queen => gtb::TB_pieces::tb_QUEEN,
        Role::King => gtb::TB_pieces::tb_KING,
    };
    piece as u8
}

fn tb_from_chess(pos: &Chess) -> TbPosition {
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

    white_squares.push(gtb::TB_squares::tb_NOSQUARE as u32);
    black_squares.push(gtb::TB_squares::tb_NOSQUARE as u32);
    white_pieces.push(gtb::TB_pieces::tb_NOPIECE as u8);
    black_pieces.push(gtb::TB_pieces::tb_NOPIECE as u8);

    TbPosition {
        white_to_move: pos.turn() == Color::White,
        ep_square: pos
            .ep_square(EnPassantMode::Legal)
            .map_or(gtb::TB_squares::tb_NOSQUARE as u32, |sq| sq.to_u32()),
        white_squares,
        black_squares,
        white_pieces,
        black_pieces,
    }
}

/// Parses a FEN, returning `None` for positions the shipped tablebases cannot
/// serve (more than four pieces or any castling rights).
fn parse_tb_position(fen: &str) -> Result<Option<(Chess, TbPosition)>, Error> {
    let fen: Fen = fen.parse()?;
    let setup = fen.into_setup();
    if !setup.castling_rights.is_empty() {
        return Ok(None);
    }
    let pos = Chess::from_setup(setup, CastlingMode::Standard)?;
    // shortcut: only 3- and 4-piece tables are bundled, so 5-piece positions
    // would probe a file that is not there and silently return no result.
    // Raise this if 5-piece Gaviota tables are ever shipped.
    if pos.board().occupied().count() > 4 {
        return Ok(None);
    }
    let tb = tb_from_chess(&pos);
    Ok(Some((pos, tb)))
}

fn init_dir(dir: &Path, state: &mut TbState) -> Result<(), Error> {
    if !dir.is_dir() {
        return Err(tb_error(format!(
            "Gaviota tablebase directory not found: {}",
            dir.display()
        )));
    }

    if !state.initialized {
        let path = CString::new(dir.to_string_lossy().as_bytes())
            .map_err(|_| tb_error("Gaviota tablebase path contains a NUL byte"))?;

        // SAFETY: libgtb is initialized exactly once under TB_LOCK, and the path
        // list is intentionally leaked because libgtb keeps pointers into it for
        // the process lifetime.
        // shortcut: the path list and cache are never released, which is fine for
        // an app-lifetime singleton; call tbpaths_done/tb_done if it ever moves.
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
        // SAFETY: the cache is initialized once under TB_LOCK; on failure the
        // next probe retries only this step, not the path/tablebase init above.
        if unsafe { gtb::tbcache_init(16 * 1024 * 1024, 50) } == 0 {
            return Err(tb_error("Gaviota tablebase cache initialization failed"));
        }
        unsafe { gtb::tbstats_reset() };
        state.cached = true;
    }

    Ok(())
}

/// Probes one position. The caller must hold `TB_LOCK`.
fn probe_raw(tb: &TbPosition) -> Option<(u32, u32)> {
    let mut info = 0u32;
    let mut plies = 0u32;
    let stm = if tb.white_to_move {
        gtb::TB_sides::tb_WHITE_TO_MOVE
    } else {
        gtb::TB_sides::tb_BLACK_TO_MOVE
    };

    // SAFETY: arrays are NOSQUARE/NOPIECE terminated and live for the call;
    // libgtb is initialized and serialized by TB_LOCK.
    let found = unsafe {
        gtb::tb_probe_hard(
            stm as std::os::raw::c_uint,
            tb.ep_square,
            // 0 = tb_NOCASTLE. Use the C value instead of TB_castling::tb_NOCASTLE.0,
            // whose underlying type differs between MSVC (i32) and other targets (u32).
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

/// Converts a libgtb info word into a stable result for the side to move.
fn outcome(info: u32, stm: Color) -> &'static str {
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
        3 => "illegal",
        _ => "unknown",
    }
}

/// Probes a position and, when possible, ranks its legal moves. The caller must
/// hold `TB_LOCK`.
fn probe_position(pos: &Chess, tb: &TbPosition) -> Option<GaviotaProbe> {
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

#[tauri::command]
#[specta::specta]
pub async fn probe_gaviota(fen: String, app: AppHandle) -> Result<Option<GaviotaProbe>, Error> {
    let Some((pos, tb)) = parse_tb_position(&fen)? else {
        return Ok(None);
    };

    let dir = app
        .path()
        .resolve("gaviota", tauri::path::BaseDirectory::Resource)
        .map_err(|e| tb_error(format!("Gaviota tablebase directory not found: {e}")))?;

    // Probing does disk I/O, so keep it off the IPC thread and let the lock
    // serialize concurrent probes on the blocking pool.
    tokio::task::spawn_blocking(move || {
        let mut state = TB_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        init_dir(&dir, &mut state)?;
        Ok(probe_position(&pos, &tb))
    })
    .await
    .map_err(|e| tb_error(format!("Gaviota probe task failed: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::Square;

    #[test]
    fn maps_fen_to_piece_arrays() {
        let (_, tb) = parse_tb_position("8/8/8/4k3/8/8/4P3/4K3 w - - 0 1")
            .unwrap()
            .unwrap();

        assert!(tb.white_to_move);
        assert_eq!(
            tb.white_squares,
            vec![
                Square::E1.to_u32(),
                Square::E2.to_u32(),
                gtb::TB_squares::tb_NOSQUARE as u32
            ]
        );
        assert_eq!(
            tb.white_pieces,
            vec![
                gtb::TB_pieces::tb_KING as u8,
                gtb::TB_pieces::tb_PAWN as u8,
                gtb::TB_pieces::tb_NOPIECE as u8
            ]
        );
        assert_eq!(
            tb.black_squares,
            vec![Square::E5.to_u32(), gtb::TB_squares::tb_NOSQUARE as u32]
        );
        assert_eq!(
            tb.black_pieces,
            vec![
                gtb::TB_pieces::tb_KING as u8,
                gtb::TB_pieces::tb_NOPIECE as u8
            ]
        );
        assert_eq!(tb.ep_square, gtb::TB_squares::tb_NOSQUARE as u32);
    }

    #[test]
    fn reports_en_passant_square() {
        // Black pawn on d4 can capture the white e4 pawn en passant on e3.
        let (_, tb) = parse_tb_position("8/8/8/8/3pP3/8/8/4K2k b - e3 0 1")
            .unwrap()
            .unwrap();
        assert_eq!(tb.ep_square, Square::E3.to_u32());

        // Same FEN without a legal capture: libgtb gets NOSQUARE.
        let (_, tb) = parse_tb_position("8/8/8/8/3pP3/8/8/4K2k b - - 0 1")
            .unwrap()
            .unwrap();
        assert_eq!(tb.ep_square, gtb::TB_squares::tb_NOSQUARE as u32);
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
    }

    #[test]
    fn probes_known_four_piece_position() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/gaviota");
        if !dir.is_dir() {
            return; // tablebases are not shipped in this checkout
        }
        let (pos, tb) = parse_tb_position("4k3/8/8/8/8/8/3Q4/4K3 w - - 0 1")
            .unwrap()
            .unwrap();

        let probe = {
            let mut state = TB_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            init_dir(&dir, &mut state).unwrap();
            probe_position(&pos, &tb)
        }
        .expect("kqk is shipped");

        assert_eq!(probe.outcome, "win");
        assert!(probe.dtm.unwrap() > 0);
        assert!(probe.best_move.is_some());
    }
}
