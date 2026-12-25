//! Decoder for the released SQLite game database move encoding.
//!
//! Ported from `src-tauri/src/db/legacy_encoding.rs` (v0.3.3): a legacy
//! `Games.Moves` BLOB stores legal-move indices plus variation/comment/NAG
//! markers encoded as little-endian lengths.

use std::io::{self, ErrorKind};

use shakmaty::{
    fen::Fen, san::SanPlus, CastlingMode, Chess, FromSetup, Move, Position, PositionError,
};

use crate::{DbError, Result};

pub const VARIATION_START_MARKER: u8 = 255;
pub const VARIATION_END_MARKER: u8 = 254;
pub const COMMENT_MARKER: u8 = 253;
pub const NAG_MARKER: u8 = 252;

fn invalid_data(message: &str) -> DbError {
    DbError::InvalidData(message.to_string())
}

pub fn decode_move(byte: u8, chess: &Chess) -> Option<Move> {
    chess.legal_moves().get(byte as usize).cloned()
}

#[cfg(test)]
pub(crate) fn encode_move(m: &Move, chess: &Chess) -> Result<u8> {
    let moves = chess.legal_moves();
    let index = moves
        .iter()
        .position(|x| x == m)
        .ok_or_else(|| invalid_data("move is not legal in position"))?;
    u8::try_from(index).map_err(|_| invalid_data("too many legal moves to encode"))
}

#[cfg(test)]
pub(crate) fn encode_comment(comment: &str, output: &mut Vec<u8>) {
    for chunk in comment.as_bytes().chunks(u16::MAX as usize) {
        output.push(COMMENT_MARKER);
        output.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
        output.extend_from_slice(chunk);
    }
}

#[cfg(test)]
pub(crate) fn encode_nag(nag: &str, output: &mut Vec<u8>) {
    for chunk in nag.as_bytes().chunks(u16::MAX as usize) {
        output.push(NAG_MARKER);
        output.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
        output.extend_from_slice(chunk);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodedGameNode {
    Move(String),
    Nag(String),
    Comment(String),
    Variation(Vec<DecodedGameNode>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedGame {
    pub nodes: Vec<DecodedGameNode>,
}

struct DecodeFrame {
    nodes: Vec<DecodedGameNode>,
    chess: Chess,
    pre_move_positions: Vec<Chess>,
}

pub fn decode_game(moves_bytes: &[u8], initial_fen: Fen) -> Result<DecodedGame> {
    let setup = initial_fen.into_setup();
    let castling_mode = CastlingMode::detect(&setup);
    let root_position = Chess::from_setup(setup, castling_mode)
        .or_else(PositionError::ignore_too_much_material)
        .map_err(|error| invalid_data(&format!("Invalid legacy starting position: {error}")))?;

    let mut stack = vec![DecodeFrame {
        nodes: Vec::new(),
        chess: root_position,
        pre_move_positions: Vec::new(),
    }];

    let mut cursor = 0usize;
    while cursor < moves_bytes.len() {
        let byte = moves_bytes[cursor];
        cursor += 1;

        match byte {
            VARIATION_START_MARKER => {
                let parent_position = stack
                    .last()
                    .map(|frame| {
                        frame
                            .pre_move_positions
                            .last()
                            .cloned()
                            .unwrap_or_else(|| frame.chess.clone())
                    })
                    .ok_or_else(|| invalid_data("Missing parent frame while opening variation"))?;
                stack.push(DecodeFrame {
                    nodes: Vec::new(),
                    chess: parent_position,
                    pre_move_positions: Vec::new(),
                });
            }
            VARIATION_END_MARKER => {
                if stack.len() == 1 {
                    return Err(invalid_data("Unbalanced variation end marker"));
                }
                let frame = stack
                    .pop()
                    .ok_or_else(|| invalid_data("Missing variation frame while closing variation"))?;
                if let Some(parent) = stack.last_mut() {
                    parent.nodes.push(DecodedGameNode::Variation(frame.nodes));
                }
            }
            COMMENT_MARKER => {
                if cursor + 2 > moves_bytes.len() {
                    return Err(invalid_data("Truncated comment length marker"));
                }
                let len =
                    u16::from_le_bytes([moves_bytes[cursor], moves_bytes[cursor + 1]]) as usize;
                cursor += 2;
                if cursor + len > moves_bytes.len() {
                    return Err(invalid_data("Truncated comment payload"));
                }
                let payload = &moves_bytes[cursor..cursor + len];
                cursor += len;
                let comment = String::from_utf8_lossy(payload).to_string();
                if let Some(frame) = stack.last_mut() {
                    frame.nodes.push(DecodedGameNode::Comment(comment));
                }
            }
            NAG_MARKER => {
                if cursor + 2 > moves_bytes.len() {
                    return Err(invalid_data("Truncated NAG length marker"));
                }
                let len =
                    u16::from_le_bytes([moves_bytes[cursor], moves_bytes[cursor + 1]]) as usize;
                cursor += 2;
                if cursor + len > moves_bytes.len() {
                    return Err(invalid_data("Truncated NAG payload"));
                }
                let payload = &moves_bytes[cursor..cursor + len];
                cursor += len;
                let nag = String::from_utf8_lossy(payload).to_string();
                if let Some(frame) = stack.last_mut() {
                    frame.nodes.push(DecodedGameNode::Nag(nag));
                }
            }
            move_idx => {
                let frame = stack
                    .last_mut()
                    .ok_or_else(|| invalid_data("Missing frame while decoding move"))?;
                let pre_move_position = frame.chess.clone();
                let m = decode_move(move_idx, &frame.chess)
                    .ok_or_else(|| invalid_data("Invalid move index for current position"))?;
                let san = SanPlus::from_move_and_play_unchecked(&mut frame.chess, m).to_string();
                frame.pre_move_positions.push(pre_move_position);
                frame.nodes.push(DecodedGameNode::Move(san));
            }
        }
    }

    if stack.len() != 1 {
        return Err(invalid_data("Unclosed variation markers in encoded game"));
    }

    let root = stack
        .pop()
        .ok_or_else(|| invalid_data("Missing root decode frame at end of parsing"))?;
    Ok(DecodedGame { nodes: root.nodes })
}

#[derive(Clone, Copy)]
struct RenderState {
    move_number: u32,
    white_to_move: bool,
}

fn parse_initial_render_state(initial_fen: &Fen) -> RenderState {
    let fen_string = initial_fen.to_string();
    let mut fields = fen_string.split_whitespace();

    let _board = fields.next();
    let side_to_move = fields.next().unwrap_or("w");
    let move_number = fields
        .nth(3)
        .and_then(|field| field.parse::<u32>().ok())
        .unwrap_or(1);

    RenderState {
        move_number,
        white_to_move: side_to_move == "w",
    }
}

fn render_nodes(nodes: &[DecodedGameNode], state: &mut RenderState) -> String {
    let mut out = String::new();
    let mut prev_was_move = false;
    let mut last_pre_move_state = None;
    let mut has_emitted_move = false;
    let mut force_black_prefix = false;
    for node in nodes {
        match node {
            DecodedGameNode::Move(san) => {
                if !out.is_empty() {
                    out.push(' ');
                }

                let pre_move_state = *state;

                if state.white_to_move {
                    out.push_str(&state.move_number.to_string());
                    out.push_str(". ");
                    out.push_str(san);
                    state.white_to_move = false;
                } else {
                    if !has_emitted_move || force_black_prefix {
                        out.push_str(&state.move_number.to_string());
                        out.push_str("... ");
                    }
                    out.push_str(san);
                    state.white_to_move = true;
                    state.move_number = state.move_number.saturating_add(1);
                }

                last_pre_move_state = Some(pre_move_state);
                has_emitted_move = true;
                force_black_prefix = false;
                prev_was_move = true;
            }
            DecodedGameNode::Nag(nag) => {
                let rendered_nag = match nag.as_str() {
                    "$1" => "!",
                    "$2" => "?",
                    "$3" => "!!",
                    "$4" => "??",
                    "$5" => "!?",
                    "$6" => "?!",
                    _ => nag,
                };

                if rendered_nag.starts_with('$') {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(rendered_nag);
                } else if prev_was_move {
                    out.push_str(rendered_nag);
                } else {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(rendered_nag);
                }
                prev_was_move = false;
            }
            DecodedGameNode::Comment(comment) => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push('{');
                out.push_str(comment);
                out.push('}');
                prev_was_move = false;
            }
            DecodedGameNode::Variation(children) => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push('(');
                let mut variation_state = last_pre_move_state.unwrap_or(*state);
                out.push_str(&render_nodes(children, &mut variation_state));
                out.push(')');
                force_black_prefix = true;
                prev_was_move = false;
            }
        }
    }
    out
}

pub fn decode_game_to_movetext(moves_bytes: &[u8], initial_fen: Fen) -> Result<String> {
    let render_state = parse_initial_render_state(&initial_fen);
    let decoded = decode_game(moves_bytes, initial_fen)?;
    let mut state = render_state;
    Ok(render_nodes(&decoded.nodes, &mut state))
}

/// Convenience wrapper matching `legacy.rs`: `fen` is the optional custom
/// starting position stored in the legacy `Games.FEN` column.
pub fn decode_legacy_movetext(bytes: &[u8], fen: Option<&str>) -> Result<String> {
    let initial = match fen.filter(|fen| !fen.is_empty()) {
        Some(fen) => fen
            .parse::<Fen>()
            .map_err(|error| DbError::InvalidData(error.to_string()))?,
        None => Fen::default(),
    };
    decode_game_to_movetext(bytes, initial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::{Role, Square};

    #[test]
    fn test_encoding() {
        let mut chess = Chess::default();
        let m = Move::Normal {
            role: Role::Pawn,
            from: Square::E2,
            to: Square::E4,
            capture: None,
            promotion: None,
        };
        let byte = encode_move(&m, &chess).unwrap();
        let m2 = decode_move(byte, &chess).unwrap();
        assert_eq!(m, m2);

        chess.play_unchecked(m);
        let m = Move::Normal {
            role: Role::Pawn,
            from: Square::E7,
            to: Square::E5,
            capture: None,
            promotion: None,
        };
        let byte = encode_move(&m, &chess).unwrap();
        assert_eq!(decode_move(byte, &chess).unwrap(), m);
    }

    #[test]
    fn test_decode_game_with_nags() {
        let mut bytes = Vec::new();
        let mut chess = Chess::default();
        let m = decode_move(12, &chess).unwrap();
        bytes.push(encode_move(&m, &chess).unwrap());
        chess.play_unchecked(m);

        encode_nag("!", &mut bytes);
        bytes.push(VARIATION_START_MARKER);

        let mut variation = Chess::default();
        let v = decode_move(12, &variation).unwrap();
        bytes.push(encode_move(&v, &variation).unwrap());
        variation.play_unchecked(v);
        encode_nag("$2", &mut bytes);
        bytes.push(VARIATION_END_MARKER);

        let m2 = decode_move(12, &chess).unwrap();
        bytes.push(encode_move(&m2, &chess).unwrap());
        encode_nag("$1", &mut bytes);

        let movetext = decode_game_to_movetext(&bytes, Fen::default()).unwrap();
        assert_eq!(movetext, "1. e4! (1. e4?) 1... e5!");
    }

    #[test]
    fn test_decode_game_plain_mainline() {
        let mut chess = Chess::default();
        let mut bytes = Vec::new();
        let moves = [
            Move::Normal {
                role: Role::Pawn,
                from: Square::E2,
                to: Square::E4,
                capture: None,
                promotion: None,
            },
            Move::Normal {
                role: Role::Pawn,
                from: Square::E7,
                to: Square::E5,
                capture: None,
                promotion: None,
            },
            Move::Normal {
                role: Role::Knight,
                from: Square::G1,
                to: Square::F3,
                capture: None,
                promotion: None,
            },
            Move::Normal {
                role: Role::Knight,
                from: Square::B8,
                to: Square::C6,
                capture: None,
                promotion: None,
            },
        ];
        for mv in moves {
            bytes.push(encode_move(&mv, &chess).unwrap());
            chess.play_unchecked(mv);
        }
        let movetext = decode_game_to_movetext(&bytes, Fen::default()).unwrap();
        assert_eq!(movetext, "1. e4 e5 2. Nf3 Nc6");
    }

    #[test]
    fn test_decode_game_starts_with_black_move_numbering() {
        let initial_fen: Fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQkq - 0 1"
            .parse()
            .unwrap();
        let chess = Chess::from_setup(initial_fen.clone().into(), CastlingMode::Chess960)
            .or_else(PositionError::ignore_too_much_material)
            .unwrap();
        let black_pawn_push = Move::Normal {
            role: Role::Pawn,
            from: Square::E7,
            to: Square::E5,
            capture: None,
            promotion: None,
        };
        let bytes = vec![encode_move(&black_pawn_push, &chess).unwrap()];
        let movetext = decode_game_to_movetext(&bytes, initial_fen).unwrap();
        assert_eq!(movetext, "1... e5");
    }

    #[test]
    fn test_decode_game_nested_variations_and_comments() {
        let mut bytes = Vec::new();
        let mut root = Chess::default();
        let branch_root = root.clone();
        let m_e4 = decode_move(12, &root).unwrap();
        bytes.push(encode_move(&m_e4, &root).unwrap());
        root.play_unchecked(m_e4);

        encode_comment("hello", &mut bytes);
        bytes.push(VARIATION_START_MARKER);
        let mut var = branch_root.clone();
        let var_branch_root = var.clone();
        let m_var_first = decode_move(12, &var).unwrap();
        bytes.push(encode_move(&m_var_first, &var).unwrap());
        var.play_unchecked(m_var_first);

        bytes.push(VARIATION_START_MARKER);
        let m_var_nested = decode_move(0, &var_branch_root).unwrap();
        bytes.push(encode_move(&m_var_nested, &var_branch_root).unwrap());
        bytes.push(VARIATION_END_MARKER);

        encode_comment("nest", &mut bytes);
        bytes.push(VARIATION_END_MARKER);

        let m_mainline_second = decode_move(12, &root).unwrap();
        bytes.push(encode_move(&m_mainline_second, &root).unwrap());

        let decoded = decode_game(&bytes, Fen::default()).unwrap();
        let expected_first = SanPlus::from_move(Chess::default(), m_e4).to_string();
        let expected_var_first = SanPlus::from_move(root.clone(), m_var_first).to_string();
        let expected_nested = SanPlus::from_move(var_branch_root, m_var_nested).to_string();
        let expected_mainline_second = SanPlus::from_move(root, m_mainline_second).to_string();
        assert_eq!(
            decoded.nodes,
            vec![
                DecodedGameNode::Move(expected_first),
                DecodedGameNode::Comment("hello".to_string()),
                DecodedGameNode::Variation(vec![
                    DecodedGameNode::Move(expected_var_first),
                    DecodedGameNode::Variation(vec![DecodedGameNode::Move(expected_nested)]),
                    DecodedGameNode::Comment("nest".to_string()),
                ]),
                DecodedGameNode::Move(expected_mainline_second),
            ]
        );
    }

    #[test]
    fn truncated_payloads_are_reported() {
        let error = decode_legacy_movetext(&[COMMENT_MARKER, 10, 0], None).unwrap_err();
        assert!(error.to_string().contains("Truncated"));
        assert!(decode_legacy_movetext(&[VARIATION_START_MARKER], None).is_err());
    }
}
