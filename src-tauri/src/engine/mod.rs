mod process;
mod types;
mod uci;

pub use process::{kill_all_engines, BaseEngine, EngineLog, EngineReader};
pub use types::*;
pub use uci::*;

use vampirc_uci::{
    parse_one,
    uci::{UciMove, UciPiece},
    UciMessage,
};

fn encode_drop(token: &str) -> Option<String> {
    let bytes = token.as_bytes();
    if bytes.len() != 4 || bytes[1] != b'@' {
        return None;
    }
    let square = &token[2..4];
    match bytes[0].to_ascii_uppercase() {
        b'P' => Some(format!("{square}{square}")),
        b'N' => Some(format!("{square}{square}n")),
        b'B' => Some(format!("{square}{square}b")),
        b'R' => Some(format!("{square}{square}r")),
        b'Q' => Some(format!("{square}{square}q")),
        b'K' => Some(format!("{square}{square}k")),
        _ => None,
    }
}

/// Rewrites Crazyhouse-style drops (`Q@e4`) into the same-square pseudo-moves
/// vampirc-uci can parse (`e4e4q`, pawn `e4e4`). Normal UCI moves are untouched.
pub fn sanitize_uci_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while !rest.is_empty() {
        let start = rest
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(rest.len());
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        if rest.is_empty() {
            break;
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let token = &rest[..end];
        out.push_str(&encode_drop(token).unwrap_or_else(|| token.to_string()));
        rest = &rest[end..];
    }
    out
}

/// Undoes [`sanitize_uci_line`] for a move vampirc-uci parsed back.
pub fn engine_move_to_uci(m: UciMove) -> String {
    if m.from != m.to {
        return m.to_string();
    }
    let role = match m.promotion {
        None | Some(UciPiece::Pawn) => "P",
        Some(UciPiece::Knight) => "N",
        Some(UciPiece::Bishop) => "B",
        Some(UciPiece::Rook) => "R",
        Some(UciPiece::Queen) => "Q",
        Some(UciPiece::King) => "K",
    };
    format!("{role}@{}", m.to)
}

/// Parses one engine output line, drop moves included.
pub fn parse_uci_line(line: &str) -> UciMessage {
    if line.starts_with("info") || line.starts_with("bestmove") {
        // Only rewrite when a Crazyhouse drop is actually present; engine
        // output is hot and sanitizing allocates a new string.
        let has_drop = line
            .split_whitespace()
            .any(|token| token.len() == 4 && token.as_bytes()[1] == b'@');
        if has_drop {
            parse_one(&sanitize_uci_line(line))
        } else {
            parse_one(line)
        }
    } else {
        parse_one(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_moves_survive_a_parse_round_trip() {
        let line = "info depth 12 score cp 24 pv Q@e4 N@f3 e2e4 P@a2";
        let UciMessage::Info(attrs) = parse_uci_line(line) else {
            panic!("line should parse");
        };
        let pv: Vec<String> = attrs
            .into_iter()
            .find_map(|attr| match attr {
                vampirc_uci::UciInfoAttribute::Pv(pv) => {
                    Some(pv.into_iter().map(engine_move_to_uci).collect())
                }
                _ => None,
            })
            .expect("pv attribute");
        assert_eq!(pv, ["Q@e4", "N@f3", "e2e4", "P@a2"]);
    }

    #[test]
    fn drop_bestmove_is_decoded() {
        let UciMessage::BestMove { best_move, .. } = parse_uci_line("bestmove R@d1 ponder e7e5")
        else {
            panic!("bestmove should parse");
        };
        assert_eq!(engine_move_to_uci(best_move), "R@d1");
    }
}
