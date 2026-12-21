use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use shakmaty::{fen::Fen, san::SanPlus, variant::Variant, CastlingMode, Color, Position, Role};
use specta::Type;
use vampirc_uci::{
    uci::{Score, ScoreValue},
    UciInfoAttribute, UciMessage,
};

use crate::engine::{
    engine_move_to_uci, parse_uci_line, variant_from_options, BaseEngine, EngineOption,
    GamePosition, GoMode,
};
use crate::error::Error;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CoachMoveAnalysis {
    pub uci: String,
    pub san: String,
    pub multipv: u16,
    pub depth: u32,
    #[specta(type = f64)]
    pub nodes: u64,
    pub score_type: String,
    pub score_value: i32,
    pub san_moves: Vec<String>,
    pub uci_moves: Vec<String>,
    pub is_capture: bool,
    pub is_check: bool,
    pub is_checkmate: bool,
    pub is_promotion: bool,
    pub is_castling: bool,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExplainAllMovesResult {
    pub fen: String,
    pub total_legal_moves: u32,
    pub analyzed_count: u32,
    pub depth: u32,
    pub moves: Vec<CoachMoveAnalysis>,
}

fn invert_score_value(value: ScoreValue) -> ScoreValue {
    match value {
        ScoreValue::Cp(cp) => ScoreValue::Cp(-cp),
        ScoreValue::Mate(m) => ScoreValue::Mate(-m),
    }
}

fn extract_score_pair(score: &Score, turn: Color) -> (String, i32) {
    let val = if turn == Color::Black {
        invert_score_value(score.value.clone())
    } else {
        score.value.clone()
    };
    match val {
        ScoreValue::Cp(cp) => ("cp".to_string(), cp),
        ScoreValue::Mate(m) => ("mate".to_string(), m),
    }
}

fn describe_move_facts<P: Position + Clone>(
    pos: &P,
    uci_str: &str,
    royal_king: bool,
) -> (String, bool, bool, bool, bool, bool, Vec<String>) {
    let Ok(uci) = uci_str.parse::<shakmaty::uci::UciMove>() else {
        return (uci_str.to_string(), false, false, false, false, false, vec![]);
    };
    let Ok(mv) = uci.to_move(pos) else {
        return (uci_str.to_string(), false, false, false, false, false, vec![]);
    };

    let san_plus = SanPlus::from_move_and_play_unchecked(&mut pos.clone(), mv.clone());
    let san = san_plus.to_string();
    let is_capture = mv.is_capture();
    let is_promotion = mv.promotion().is_some();
    let is_castling = mv.is_castle();

    let mut next = pos.clone();
    next.play_unchecked(mv.clone());
    let is_check = next.is_check();
    let is_checkmate = royal_king && next.is_checkmate();

    let mut tags = Vec::new();
    if is_checkmate {
        tags.push("checkmate".to_string());
    } else if is_check {
        tags.push("check".to_string());
    }
    if is_capture {
        tags.push("capture".to_string());
    }
    if is_promotion {
        tags.push("promotion".to_string());
    }
    if is_castling {
        tags.push("castle".to_string());
    }
    if let Some(Role::Pawn) = mv.role().into() {
        let _ = mv.to();
    }

    (
        san,
        is_capture,
        is_check,
        is_checkmate,
        is_promotion,
        is_castling,
        tags,
    )
}

#[tauri::command]
#[specta::specta]
pub async fn analyze_all_moves(
    fen: String,
    engine_path: String,
    options: Vec<EngineOption>,
    limit: Option<u16>,
    movetime_ms: Option<u32>,
    depth: Option<u32>,
) -> Result<ExplainAllMovesResult, Error> {
    let variant = variant_from_options(&options);
    let pos = GamePosition::parse_fen_with_variant(&fen, variant)?;
    let total_legal_moves = pos.legal_moves_len() as u32;
    if total_legal_moves == 0 {
        return Ok(ExplainAllMovesResult {
            fen,
            total_legal_moves: 0,
            analyzed_count: 0,
            depth: 0,
            moves: Vec::new(),
        });
    }

    let max_pv = limit.unwrap_or(10).clamp(1, 20).min(total_legal_moves as u16);

    let mut engine = BaseEngine::spawn(PathBuf::from(engine_path)).await?;
    engine.init_uci().await?;

    for opt in &options {
        if opt.name.eq_ignore_ascii_case("MultiPV")
            || opt.name.eq_ignore_ascii_case("UCI_Chess960")
            || opt.name.eq_ignore_ascii_case("UCI_Variant")
        {
            continue;
        }
        let _ = engine.set_option(&opt.name, &opt.value).await;
    }

    let castling_mode = fen
        .parse::<Fen>()
        .map(|f| CastlingMode::detect(f.as_setup()))
        .unwrap_or(CastlingMode::Standard);
    if variant == Variant::Chess {
        let _ = engine
            .set_option(
                "UCI_Chess960",
                if castling_mode.is_chess960() { "true" } else { "false" },
            )
            .await;
    } else {
        let _ = engine.set_option("UCI_Variant", variant.uci()).await;
        let _ = engine.set_option("UCI_Chess960", "false").await;
    }
    engine.set_option("MultiPV", max_pv.to_string()).await?;
    engine.set_position(&fen, &[], variant).await?;

    let go_mode = if let Some(d) = depth {
        GoMode::Depth(d.clamp(1, 20))
    } else {
        GoMode::Time(movetime_ms.unwrap_or(1200).clamp(200, 10_000))
    };
    engine.go(&go_mode).await?;

    let mut by_pv: BTreeMap<u16, CoachMoveAnalysis> = BTreeMap::new();
    let mut max_depth: u32 = 0;

    if let Some(reader) = engine.reader_mut() {
        while let Ok(Some(line)) = reader.next_line().await {
            if line.starts_with("bestmove") {
                break;
            }
            if !line.starts_with("info") {
                continue;
            }
            if let UciMessage::Info(attrs) = parse_uci_line(&line) {
                let mut multipv: u16 = 1;
                let mut cur_depth: u32 = 0;
                let mut nodes: u64 = 0;
                let mut score_type = "cp".to_string();
                let mut score_value: i32 = 0;
                let mut uci_moves: Vec<String> = Vec::new();
                let mut has_score = false;

                for attr in attrs {
                    match attr {
                        UciInfoAttribute::MultiPv(mpv) => multipv = mpv,
                        UciInfoAttribute::Depth(d) => cur_depth = d as u32,
                        UciInfoAttribute::Nodes(n) => nodes = n,
                        UciInfoAttribute::Score(s) => {
                            let (st, sv) = extract_score_pair(&s, pos.turn());
                            score_type = st;
                            score_value = sv;
                            has_score = true;
                        }
                        UciInfoAttribute::Pv(pv) => {
                            uci_moves = pv.iter().map(|m| engine_move_to_uci(*m)).collect();
                        }
                        _ => {}
                    }
                }

                if !has_score || uci_moves.is_empty() {
                    continue;
                }
                if cur_depth > max_depth {
                    max_depth = cur_depth;
                }

                let first_uci = uci_moves[0].clone();
                let (san, is_capture, is_check, is_checkmate, is_promotion, is_castling, tags) =
                    describe_move_facts(
                        pos.as_position(),
                        &first_uci,
                        variant != Variant::Antichess,
                    );

                // Convert PV UCI moves to SAN sequence
                let mut san_moves = Vec::new();
                let mut pv_pos = pos.clone();
                for u in uci_moves.iter().take(6) {
                    let Ok(parsed) = u.parse::<shakmaty::uci::UciMove>() else {
                        break;
                    };
                    let Ok(sp) = pv_pos.uci_to_san_and_play(&parsed) else {
                        break;
                    };
                    san_moves.push(sp.to_string());
                }

                by_pv.insert(
                    multipv,
                    CoachMoveAnalysis {
                        uci: first_uci,
                        san,
                        multipv,
                        depth: cur_depth,
                        nodes,
                        score_type,
                        score_value,
                        san_moves,
                        uci_moves,
                        is_capture,
                        is_check,
                        is_checkmate,
                        is_promotion,
                        is_castling,
                        tags,
                    },
                );
            }
        }
    }

    let _ = engine.quit().await;

    let moves: Vec<CoachMoveAnalysis> = by_pv.into_values().collect();
    let analyzed_count = moves.len() as u32;

    Ok(ExplainAllMovesResult {
        fen,
        total_legal_moves,
        analyzed_count,
        depth: max_depth,
        moves,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::parse_fen_to_position;

    #[test]
    fn describes_capture_and_checkmate_facts() {
        let pos = parse_fen_to_position(
            "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
        )
        .unwrap();
        let (san, is_capture, is_check, is_checkmate, is_promotion, is_castling, tags) =
            describe_move_facts(&pos, "h5f7", true);
        assert_eq!(san, "Qxf7#");
        assert!(is_capture);
        assert!(is_check);
        assert!(is_checkmate);
        assert!(!is_promotion);
        assert!(!is_castling);
        assert!(tags.contains(&"checkmate".to_string()));
        assert!(tags.contains(&"capture".to_string()));
    }

    #[test]
    fn inverts_black_score_to_white_perspective() {
        let score = Score {
            value: ScoreValue::Cp(120),
            wdl: None,
            lower_bound: None,
            upper_bound: None,
        };
        assert_eq!(extract_score_pair(&score, Color::White), ("cp".into(), 120));
        assert_eq!(extract_score_pair(&score, Color::Black), ("cp".into(), -120));
    }
}
