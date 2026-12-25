//! Typed parsing of UCI protocol lines written by an engine to stdout.
//!
//! Adapted from Disservin/fast `crates/engine/src/uci.rs` (GPL-3.0-or-later)
//! with attribution; Crazyhouse drop moves (`N@f3`, `P@a2`) are accepted in
//! `pv` lines and `bestmove` strings are preserved verbatim.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Score {
    /// Centipawns from the side to move's point of view.
    Cp(i32),
    Mate(i32),
}

impl Score {
    pub fn negate(self) -> Self {
        match self {
            Self::Cp(cp) => Self::Cp(-cp),
            Self::Mate(mate) => Self::Mate(-mate),
        }
    }

    pub fn sort_key(self) -> i32 {
        match self {
            Self::Cp(cp) => cp,
            Self::Mate(mate) if mate > 0 => 100_000 - mate,
            Self::Mate(mate) => -100_000 - mate,
        }
    }

    pub fn display(self) -> String {
        match self {
            Self::Cp(cp) => format!("{:+.2}", f64::from(cp) / 100.0),
            Self::Mate(mate) => format!("#{mate}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wdl {
    pub win: u32,
    pub draw: u32,
    pub loss: u32,
}

impl Wdl {
    pub fn flip(self) -> Self {
        Self {
            win: self.loss,
            draw: self.draw,
            loss: self.win,
        }
    }
}

/// One parsed `info` line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisInfo {
    pub depth: u32,
    pub seldepth: Option<u32>,
    pub multipv: u32,
    pub score: Option<Score>,
    pub wdl: Option<Wdl>,
    pub nodes: Option<u64>,
    pub nps: Option<u64>,
    pub tbhits: Option<u64>,
    /// Transposition table use in permille.
    pub hashfull: Option<u32>,
    pub time_ms: Option<u64>,
    /// The score is only an upper or lower bound.
    pub bound: bool,
    pub pv: Vec<String>,
}

impl Default for AnalysisInfo {
    fn default() -> Self {
        Self {
            depth: 0,
            seldepth: None,
            multipv: 1,
            score: None,
            wdl: None,
            nodes: None,
            nps: None,
            tbhits: None,
            hashfull: None,
            time_ms: None,
            bound: false,
            pv: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OptionKind {
    Check { default: bool },
    Spin { default: i64, min: i64, max: i64 },
    Combo { default: String, choices: Vec<String> },
    Button,
    String { default: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UciOption {
    pub name: String,
    pub kind: OptionKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInfo {
    pub name: String,
    pub author: String,
    pub options: Vec<UciOption>,
}

impl EngineInfo {
    /// The engine's self-description from `UCI_EngineAbout`, if offered.
    pub fn about(&self) -> Option<&str> {
        self.options.iter().find_map(|option| match &option.kind {
            OptionKind::String { default } if option.name == "UCI_EngineAbout" => {
                Some(default.as_str()).filter(|text| !text.trim().is_empty())
            }
            _ => None,
        })
    }
}

/// Parsed engine output. Unknown lines become `Other` and are still logged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UciLine {
    Id {
        key: String,
        value: String,
    },
    Option(UciOption),
    UciOk,
    ReadyOk,
    BestMove {
        best: Option<String>,
        ponder: Option<String>,
    },
    Info(AnalysisInfo),
    Other,
}

pub fn parse_line(line: &str) -> UciLine {
    let line = line.trim();
    let mut tokens = line.split_ascii_whitespace();
    match tokens.next() {
        Some("uciok") => UciLine::UciOk,
        Some("readyok") => UciLine::ReadyOk,
        Some("id") => {
            let Some(key) = tokens.next() else {
                return UciLine::Other;
            };
            UciLine::Id {
                key: key.to_owned(),
                value: tokens.collect::<Vec<_>>().join(" "),
            }
        }
        Some("option") => parse_option(line).map_or(UciLine::Other, UciLine::Option),
        Some("bestmove") => {
            let best = tokens
                .next()
                .filter(|mv| !matches!(*mv, "(none)" | "0000"))
                .map(str::to_owned);
            let ponder = match tokens.next() {
                Some("ponder") => tokens
                    .next()
                    .filter(|mv| !matches!(*mv, "(none)" | "0000"))
                    .map(str::to_owned),
                _ => None,
            };
            UciLine::BestMove { best, ponder }
        }
        Some("info") => parse_info(line).map_or(UciLine::Other, UciLine::Info),
        _ => UciLine::Other,
    }
}

/// Every field an `info` line can carry; unknown fields are skipped.
const INFO_KEYWORDS: [&str; 20] = [
    "depth",
    "seldepth",
    "time",
    "nodes",
    "pv",
    "multipv",
    "score",
    "wdl",
    "currmove",
    "currmovenumber",
    "hashfull",
    "nps",
    "tbhits",
    "sbhits",
    "cpuload",
    "string",
    "refutation",
    "currline",
    "upperbound",
    "lowerbound",
];

/// UCI move including promotions, Chess960 king-takes-rook castling, the null
/// move and Crazyhouse drops such as `N@f3` / `P@a2`.
fn is_uci_move(token: &str) -> bool {
    let bytes = token.as_bytes();
    let square =
        |file: u8, rank: u8| (b'a'..=b'h').contains(&file) && (b'1'..=b'8').contains(&rank);
    match bytes {
        b"0000" => true,
        [piece, b'@', file, rank] => b"PNBRQKpnbrqk".contains(piece) && square(*file, *rank),
        [from_file, from_rank, to_file, to_rank] => {
            square(*from_file, *from_rank) && square(*to_file, *to_rank)
        }
        [from_file, from_rank, to_file, to_rank, promotion] => {
            square(*from_file, *from_rank)
                && square(*to_file, *to_rank)
                && b"qrbnkQRBNK".contains(promotion)
        }
        _ => false,
    }
}

fn parse_number<T: std::str::FromStr + TryFrom<i64>>(token: &str) -> Option<T> {
    token.parse().ok().or_else(|| {
        let value: f64 = token.parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        T::try_from(value.round() as i64).ok()
    })
}

fn parse_info(line: &str) -> Option<AnalysisInfo> {
    // perf: avoid heap Vec for typical info lines; fall back for very long PVs.
    let mut inline: [&str; 128] = [""; 128];
    let mut len = 0usize;
    let mut overflow: Vec<&str> = Vec::new();
    let mut use_overflow = false;
    for token in line.split_ascii_whitespace().skip(1) {
        if !use_overflow {
            if len < inline.len() {
                inline[len] = token;
                len += 1;
            } else {
                overflow.reserve(len + 32);
                overflow.extend_from_slice(&inline[..len]);
                overflow.push(token);
                use_overflow = true;
            }
        } else {
            overflow.push(token);
        }
    }
    let tokens: &[&str] = if use_overflow {
        overflow.as_slice()
    } else {
        &inline[..len]
    };
    let mut update = AnalysisInfo::default();
    let mut index = 0;
    let value = |index: usize| {
        tokens
            .get(index)
            .copied()
            .filter(|token| !INFO_KEYWORDS.contains(token))
    };
    let moves_from = |mut index: usize| {
        while tokens.get(index).is_some_and(|token| is_uci_move(token)) {
            index += 1;
        }
        index
    };
    while index < tokens.len() {
        let key = tokens[index];
        index += 1;
        match key {
            "depth" | "seldepth" | "multipv" | "nodes" | "nps" | "tbhits" | "hashfull" | "time"
            | "sbhits" | "cpuload" | "currmovenumber" | "currmove" => {
                let Some(text) = value(index) else { continue };
                index += 1;
                match key {
                    "depth" => update.depth = parse_number(text).unwrap_or(update.depth),
                    "seldepth" => update.seldepth = parse_number(text),
                    "multipv" => update.multipv = parse_number(text).unwrap_or(1).max(1),
                    "nodes" => update.nodes = parse_number(text),
                    "nps" => update.nps = parse_number(text),
                    "tbhits" => update.tbhits = parse_number(text),
                    "hashfull" => update.hashfull = parse_number(text),
                    "time" => update.time_ms = parse_number(text),
                    _ => {}
                }
            }
            "score" => {
                while let Some(part) = tokens.get(index).copied() {
                    match part {
                        "cp" | "mate" => {
                            index += 1;
                            let Some(number) = tokens.get(index).and_then(|n| parse_number(n))
                            else {
                                continue;
                            };
                            index += 1;
                            update.score = Some(if part == "cp" {
                                Score::Cp(number)
                            } else {
                                Score::Mate(number)
                            });
                        }
                        "upperbound" | "lowerbound" => {
                            index += 1;
                            update.bound = true;
                        }
                        _ => break,
                    }
                }
            }
            "upperbound" | "lowerbound" => update.bound = true,
            "wdl" => {
                // perf: fixed-size parse avoids a temporary Vec for the common WDL triple.
                let mut numbers = [0u32; 3];
                let mut count = 0usize;
                for token in tokens[index..].iter().take(3) {
                    let Some(value) = parse_number(token) else {
                        break;
                    };
                    numbers[count] = value;
                    count += 1;
                }
                index += count;
                if count == 3 {
                    update.wdl = Some(Wdl {
                        win: numbers[0],
                        draw: numbers[1],
                        loss: numbers[2],
                    });
                }
            }
            "pv" => {
                let end = moves_from(index);
                update.pv = tokens[index..end].iter().map(|&mv| mv.to_owned()).collect();
                index = end;
            }
            "refutation" => index = moves_from(index),
            "currline" => {
                if value(index).is_some_and(|token| token.parse::<u32>().is_ok()) {
                    index += 1;
                }
                index = moves_from(index);
            }
            "string" => break,
            _ => {
                while value(index).is_some() {
                    index += 1;
                }
            }
        }
    }
    let progress = update.nodes.is_some()
        || update.nps.is_some()
        || update.tbhits.is_some()
        || update.hashfull.is_some()
        || update.time_ms.is_some()
        || update.score.is_some()
        || update.wdl.is_some()
        || update.bound
        || update.depth > 0
        || update.seldepth.is_some();
    (!update.pv.is_empty() || progress).then_some(update)
}

const OPTION_KEYWORDS: [&str; 7] = ["name", "type", "default", "min", "max", "var", "option"];

fn parse_option(line: &str) -> Option<UciOption> {
    let tokens: Vec<&str> = line.split_ascii_whitespace().skip(1).collect();
    let mut name = None;
    let mut kind = None;
    let mut default = None;
    let mut min = None;
    let mut max = None;
    let mut vars = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let key = tokens[index];
        let start = index + 1;
        let mut end = start;
        while end < tokens.len() && !OPTION_KEYWORDS.contains(&tokens[end]) {
            end += 1;
        }
        let value = tokens[start..end].join(" ");
        match key {
            "name" => name = Some(value),
            "type" => kind = Some(value),
            "default" => default = Some(value),
            "min" => min = value.parse().ok(),
            "max" => max = value.parse().ok(),
            "var" => vars.push(value),
            _ => {}
        }
        index = end;
    }
    let default_text = default.unwrap_or_default();
    let kind = match kind?.as_str() {
        "check" => OptionKind::Check {
            default: default_text == "true",
        },
        "spin" => OptionKind::Spin {
            default: default_text.parse().unwrap_or(0),
            min: min.unwrap_or(i64::MIN),
            max: max.unwrap_or(i64::MAX),
        },
        "combo" => OptionKind::Combo {
            default: default_text,
            choices: vars,
        },
        "button" => OptionKind::Button,
        "string" => OptionKind::String {
            default: if default_text == "<empty>" {
                String::new()
            } else {
                default_text
            },
        },
        _ => return None,
    };
    Some(UciOption { name: name?, kind })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_info_line() {
        let line = "info depth 34 seldepth 48 multipv 2 score cp 42 wdl 345 512 143 nodes 1000 nps 58000000 hashfull 12 tbhits 7 time 100 pv f3f4 a7a5 f4f5";
        let UciLine::Info(info) = parse_line(line) else {
            panic!("not info");
        };
        assert_eq!(info.depth, 34);
        assert_eq!(info.seldepth, Some(48));
        assert_eq!(info.multipv, 2);
        assert_eq!(info.score, Some(Score::Cp(42)));
        assert_eq!(
            info.wdl,
            Some(Wdl {
                win: 345,
                draw: 512,
                loss: 143
            })
        );
        assert_eq!(info.nps, Some(58_000_000));
        assert_eq!(info.tbhits, Some(7));
        assert_eq!(info.hashfull, Some(12));
        assert_eq!(info.time_ms, Some(100));
        assert_eq!(info.pv, vec!["f3f4", "a7a5", "f4f5"]);
    }

    #[test]
    fn crazyhouse_drops_survive_parsing() {
        let UciLine::Info(info) =
            parse_line("info depth 12 score cp 24 pv Q@e4 N@f3 e2e4 P@a2")
        else {
            panic!("not info");
        };
        assert_eq!(info.pv, vec!["Q@e4", "N@f3", "e2e4", "P@a2"]);
        let UciLine::BestMove { best, ponder } = parse_line("bestmove R@d1 ponder e7e5") else {
            panic!("not bestmove");
        };
        assert_eq!(best.as_deref(), Some("R@d1"));
        assert_eq!(ponder.as_deref(), Some("e7e5"));
    }

    #[test]
    fn parses_known_fields_and_keeps_bad_field_out() {
        let UciLine::Info(info) =
            parse_line("info depth x seldepth -1 multipv score cp 5 pv e7e8q e1h1 N@f3 string done")
        else {
            panic!("not info");
        };
        assert_eq!(info.depth, 0);
        assert_eq!(info.seldepth, None);
        assert_eq!(info.multipv, 1);
        assert_eq!(info.score, Some(Score::Cp(5)));
        assert_eq!(info.pv, vec!["e7e8q", "e1h1", "N@f3"]);
        assert_eq!(parse_line("info currmove e2e4"), UciLine::Other);
        assert_eq!(parse_line("not a uci line at all"), UciLine::Other);
    }

    #[test]
    fn parses_options_and_bestmove_variants() {
        let UciLine::Option(spin) =
            parse_line("option name Skill Level type spin default 20 min 0 max 20")
        else {
            panic!();
        };
        assert_eq!(
            spin.kind,
            OptionKind::Spin {
                default: 20,
                min: 0,
                max: 20
            }
        );
        let UciLine::Option(combo) =
            parse_line("option name Style type combo default Normal var Solid var Very Risky")
        else {
            panic!();
        };
        assert_eq!(
            combo.kind,
            OptionKind::Combo {
                default: "Normal".to_owned(),
                choices: vec!["Solid".to_owned(), "Very Risky".to_owned()],
            }
        );
        assert_eq!(
            parse_line("bestmove (none)"),
            UciLine::BestMove {
                best: None,
                ponder: None
            }
        );
        assert_eq!(
            parse_line("bestmove 0000"),
            UciLine::BestMove {
                best: None,
                ponder: None
            }
        );
        assert_eq!(
            parse_line("bestmove e2e4 ponder (none)"),
            UciLine::BestMove {
                best: Some("e2e4".to_owned()),
                ponder: None
            }
        );
        assert_eq!(
            parse_line("bestmove e2e4 ponder 0000"),
            UciLine::BestMove {
                best: Some("e2e4".to_owned()),
                ponder: None
            }
        );
    }
}
