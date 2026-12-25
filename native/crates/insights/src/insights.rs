use chess_core::{Color, GamePosition, Role, Variant};
use serde::{Deserialize, Serialize};

const CP_CEILING: f64 = 1000.0;
/// TS `INITIAL_SCORE` centipawns, used as the evaluation before the first move.
const INITIAL_CP: i32 = 15;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsightGameInput {
    pub id: i64,
    pub moves: String,
    pub fen: String,
    pub variant: Option<String>,
}

/// Mirrors the TS `ScoreValue` (`{ type: "cp" | "mate", value }`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InsightScore {
    #[serde(rename = "type")]
    pub score_type: String,
    pub value: i32,
}

/// Lucas Chess' summary indices for one position, computed by the frontend.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsightIndices {
    pub complexity: Option<f64>,
    pub efficient_mobility: Option<f64>,
    pub narrowness: Option<f64>,
    pub pieces_activity: Option<f64>,
    pub exchange_tendency: Option<f64>,
    pub win_probability: Option<f64>,
    pub positional_pressure: Option<f64>,
    pub material_asymmetry: Option<f64>,
    pub game_stage: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsightPly {
    pub ply: u32,
    pub color: String,
    pub san: String,
    pub eval_after: Option<InsightScore>,
    pub quality: Option<String>,
    pub clock_sec: Option<f64>,
    pub piece: String,
    pub to_square: Option<String>,
    pub phase: String,
    pub cp_loss: Option<f64>,
    pub accuracy: Option<f64>,
    pub win_chance_after: Option<f64>,
    pub depth: Option<u32>,
    pub nodes: Option<u64>,
    pub nps: Option<u64>,
    pub multipv: Option<u32>,
    pub engine: Option<String>,
    pub best_move: Option<String>,
    pub best_san: Option<String>,
    pub wdl: Option<Vec<f64>>,
    pub wdl_engine: Option<Vec<f64>>,
    pub class: Option<String>,
    pub elo_factor: Option<u32>,
    pub move_elo: Option<u32>,
    pub indices: InsightIndices,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsightGamePlies {
    pub id: i64,
    pub plies: Vec<InsightPly>,
}

struct RawPly {
    color: Color,
    san: String,
    quality: Option<String>,
    eval_after: Option<InsightScore>,
    clock_sec: Option<f64>,
    depth: Option<u32>,
    nodes: Option<u64>,
    nps: Option<u64>,
    multipv: Option<u32>,
    engine: Option<String>,
    best_move: Option<String>,
    best_san: Option<String>,
    wdl: Option<[f64; 3]>,
    wdl_engine: Option<[f64; 3]>,
    class: Option<String>,
    elo_factor: Option<u32>,
    move_elo: Option<u32>,
    indices: InsightIndices,
}

fn is_result_token(token: &str) -> bool {
    matches!(token, "1-0" | "0-1" | "1/2-1/2" | "*")
}

fn nag_to_quality(token: &str) -> Option<&'static str> {
    Some(match token {
        "$3" | "!!" => "brilliant",
        "$1" | "!" => "good",
        "$5" | "!?" => "interesting",
        "$6" | "?!" => "inaccuracy",
        "$2" | "?" => "mistake",
        "$4" | "??" => "blunder",
        _ => return None,
    })
}

fn split_san_quality(token: &str) -> (String, Option<String>) {
    for suffix in ["!!", "??", "!?", "?!", "!", "?"] {
        if let Some(san) = token.strip_suffix(suffix) {
            if !san.is_empty() {
                return (san.to_string(), nag_to_quality(suffix).map(str::to_string));
            }
        }
    }
    (token.to_string(), None)
}

fn parse_eval_tag(comment: &str) -> Option<InsightScore> {
    let lower = comment.to_ascii_lowercase();
    let start = lower.find("[%eval")? + "[%eval".len();
    let rest = comment[start..].trim_start();
    let token = rest
        .split(|c: char| c.is_whitespace() || c == ']' || c == '}')
        .next()?;
    let raw = token.split(',').next()?.trim();
    if raw.is_empty() {
        return None;
    }
    let (sign, digits) = match raw.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, raw.strip_prefix('+').unwrap_or(raw)),
    };
    let mate = digits
        .strip_prefix('#')
        .or_else(|| digits.strip_prefix('M'))
        .or_else(|| digits.strip_prefix('m'));
    if let Some(mate) = mate {
        let value: i32 = mate.parse().ok()?;
        let signed = if value < 0 { value } else { value * sign };
        return Some(InsightScore {
            score_type: "mate".to_string(),
            value: signed,
        });
    }
    let pawns: f64 = raw.parse().ok()?;
    Some(InsightScore {
        score_type: "cp".to_string(),
        value: (pawns * 100.0).round() as i32,
    })
}

fn parse_clock_tag(comment: &str) -> Option<f64> {
    let lower = comment.to_ascii_lowercase();
    let start = lower.find("[%clk")? + "[%clk".len();
    let end = comment[start..].find(']')? + start;
    let mut parts = comment[start..end].trim().split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

/// Value of a `[%wbKey ...]` tag, read up to `]` and trimmed. The key must match
/// exactly, so `wbBest` does not match `wbBestSan`.
fn parse_wb_tag(comment: &str, key: &str) -> Option<String> {
    let marker = format!("[%{key}");
    let mut from = 0;
    while let Some(offset) = comment[from..].find(&marker) {
        let start = from + offset + marker.len();
        let rest = &comment[start..];
        if rest.starts_with(|c: char| c.is_whitespace() || c == ']') {
            let end = rest.find(']')?;
            let value = rest[..end].trim();
            return (!value.is_empty()).then(|| value.to_string());
        }
        from = start;
    }
    None
}

fn parse_wb_f64(comment: &str, key: &str) -> Option<f64> {
    let value: f64 = parse_wb_tag(comment, key)?.parse().ok()?;
    value.is_finite().then_some(value)
}

fn parse_wdl_tag(comment: &str, key: &str) -> Option<[f64; 3]> {
    let raw = parse_wb_tag(comment, key)?;
    let mut parts = raw.split(',');
    let mut values = [0.0f64; 3];
    for value in values.iter_mut() {
        let parsed: f64 = parts.next()?.trim().parse().ok()?;
        if !parsed.is_finite() {
            return None;
        }
        *value = parsed;
    }
    if parts.next().is_some() {
        return None;
    }
    Some(values)
}

fn parse_moves(moves: &str) -> Vec<RawPly> {
    let mut plies: Vec<RawPly> = Vec::new();
    let mut next_color = Color::White;
    let mut variation_depth = 0usize;
    let bytes = moves.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let ch = bytes[i] as char;
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '{' {
            let end = moves[i + 1..].find('}').map(|offset| i + 1 + offset);
            let comment = match end {
                Some(end) => &moves[i + 1..end],
                None => &moves[i + 1..],
            };
            if variation_depth == 0 {
                if let Some(last) = plies.last_mut() {
                    if let Some(score) = parse_eval_tag(comment) {
                        last.eval_after = Some(score);
                    }
                    if let Some(clock) = parse_clock_tag(comment) {
                        last.clock_sec = Some(clock);
                    }
                    if let Some(value) = parse_wb_tag(comment, "wbDepth").and_then(|v| v.parse().ok())
                    {
                        last.depth = Some(value);
                    }
                    if let Some(value) = parse_wb_tag(comment, "wbNodes").and_then(|v| v.parse().ok())
                    {
                        last.nodes = Some(value);
                    }
                    if let Some(value) = parse_wb_tag(comment, "wbNps").and_then(|v| v.parse().ok()) {
                        last.nps = Some(value);
                    }
                    if let Some(value) =
                        parse_wb_tag(comment, "wbMultiPv").and_then(|v| v.parse().ok())
                    {
                        last.multipv = Some(value);
                    }
                    if let Some(value) = parse_wb_tag(comment, "wbEngine") {
                        last.engine = Some(value);
                    }
                    if let Some(value) = parse_wb_tag(comment, "wbBest") {
                        last.best_move = Some(value);
                    }
                    if let Some(value) = parse_wb_tag(comment, "wbBestSan") {
                        last.best_san = Some(value);
                    }
                    if let Some(value) = parse_wdl_tag(comment, "wbWdl") {
                        last.wdl = Some(value);
                    }
                    if let Some(value) = parse_wdl_tag(comment, "wbWdlEngine") {
                        last.wdl_engine = Some(value);
                    }
                    last.class = parse_wb_tag(comment, "wbClass");
                    last.elo_factor = parse_wb_tag(comment, "wbEloFactor")
                        .and_then(|value| value.parse().ok());
                    last.move_elo = parse_wb_tag(comment, "wbMoveElo")
                        .and_then(|value| value.parse().ok());
                    last.indices = InsightIndices {
                        complexity: parse_wb_f64(comment, "wbComplexity"),
                        efficient_mobility: parse_wb_f64(comment, "wbEfficientMobility"),
                        narrowness: parse_wb_f64(comment, "wbNarrowness"),
                        pieces_activity: parse_wb_f64(comment, "wbPiecesActivity"),
                        exchange_tendency: parse_wb_f64(comment, "wbExchangeTendency"),
                        win_probability: parse_wb_f64(comment, "wbWinProbability"),
                        positional_pressure: parse_wb_f64(comment, "wbPositionalPressure"),
                        material_asymmetry: parse_wb_f64(comment, "wbMaterialAsymmetry"),
                        game_stage: parse_wb_f64(comment, "wbGameStage"),
                    };
                }
            }
            i = end.map(|end| end + 1).unwrap_or(len);
            continue;
        }
        if ch == '(' {
            variation_depth += 1;
            i += 1;
            continue;
        }
        if ch == ')' {
            variation_depth = variation_depth.saturating_sub(1);
            i += 1;
            continue;
        }
        if variation_depth > 0 {
            i += 1;
            continue;
        }
        if ch == ';' {
            i = moves[i..]
                .find('\n')
                .map(|offset| i + offset + 1)
                .unwrap_or(len);
            continue;
        }
        if ch == '[' {
            i = moves[i..]
                .find(']')
                .map(|offset| i + offset + 1)
                .unwrap_or(len);
            continue;
        }

        let start = i;
        while i < len
            && !matches!(
                bytes[i] as char,
                ' ' | '\t' | '\n' | '\r' | '{' | '}' | '(' | ')' | '[' | ']' | ';'
            )
        {
            i += 1;
        }
        let token = &moves[start..i];
        if token.is_empty() || is_result_token(token) {
            continue;
        }

        let only_digits = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
        if let Some(number) = token.strip_suffix("...") {
            if only_digits(number) {
                next_color = Color::Black;
                continue;
            }
        }
        if let Some(number) = token.strip_suffix('.') {
            if only_digits(number) {
                next_color = Color::White;
                continue;
            }
        }

        let mut move_token = token;
        if let Some(dot) = token.find("...") {
            if only_digits(&token[..dot]) {
                next_color = Color::Black;
                move_token = &token[dot + 3..];
            }
        } else if let Some(dot) = token.find('.') {
            if only_digits(&token[..dot]) {
                next_color = Color::White;
                move_token = &token[dot + 1..];
            }
        }

        if move_token.starts_with('$') {
            if let Some(last) = plies.last_mut() {
                if last.quality.is_none() {
                    last.quality = nag_to_quality(move_token).map(str::to_string);
                }
            }
            continue;
        }
        if is_result_token(move_token) || move_token == "..." {
            continue;
        }

        let (san, quality) = split_san_quality(move_token);
        if san.is_empty() {
            continue;
        }
        plies.push(RawPly {
            color: next_color,
            san,
            quality,
            eval_after: None,
            clock_sec: None,
            depth: None,
            nodes: None,
            nps: None,
            multipv: None,
            engine: None,
            best_move: None,
            best_san: None,
            wdl: None,
            wdl_engine: None,
            class: None,
            elo_factor: None,
            move_elo: None,
            indices: InsightIndices::default(),
        });
        next_color = if next_color == Color::White {
            Color::Black
        } else {
            Color::White
        };
    }
    plies
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::King => "king",
        Role::Queen => "queen",
        Role::Rook => "rook",
        Role::Bishop => "bishop",
        Role::Knight => "knight",
        Role::Pawn => "pawn",
    }
}

fn piece_from_san(san: &str) -> &'static str {
    if san.starts_with("O-O") {
        return "king";
    }
    match san.chars().next() {
        Some('K') => "king",
        Some('Q') => "queen",
        Some('R') => "rook",
        Some('B') => "bishop",
        Some('N') => "knight",
        _ => "pawn",
    }
}

fn phase_for_ply(ply: u32) -> &'static str {
    if ply <= 24 {
        "opening"
    } else if ply <= 60 {
        "middlegame"
    } else {
        "endgame"
    }
}

pub(crate) fn resolve_mate_zero(score: InsightScore, color: Color) -> InsightScore {
    if score.score_type == "mate" && score.value == 0 {
        return InsightScore {
            score_type: "mate".to_string(),
            value: if color == Color::White { 1 } else { -1 },
        };
    }
    score
}

/// Side-to-move POV centipawns: mate scores become a signed ceiling.
pub(crate) fn normalized_cp(score: &InsightScore, color: Color) -> f64 {
    let mut cp = score.value as f64;
    if color == Color::Black {
        cp = -cp;
    }
    if score.score_type == "mate" {
        cp = CP_CEILING * cp.signum();
    }
    cp.clamp(-CP_CEILING, CP_CEILING)
}

pub(crate) fn win_chance(centipawns: f64) -> f64 {
    50.0 + 50.0 * (2.0 / (1.0 + (-0.00368208 * centipawns).exp()) - 1.0)
}

pub(crate) fn accuracy(prev: &InsightScore, next: &InsightScore, color: Color) -> f64 {
    let prev_cp = normalized_cp(prev, color);
    let next_cp = normalized_cp(next, color);
    (103.1668 * (-0.04354 * (win_chance(prev_cp) - win_chance(next_cp))).exp() - 3.1669 + 1.0)
        .clamp(0.0, 100.0)
}

pub(crate) fn cp_loss(prev: &InsightScore, next: &InsightScore, color: Color) -> f64 {
    (normalized_cp(prev, color) - normalized_cp(next, color)).max(0.0)
}

pub(crate) fn classify_by_win_chance_drop(
    prev: &InsightScore,
    next: &InsightScore,
    color: Color,
) -> Option<&'static str> {
    let drop = win_chance(normalized_cp(prev, color)) - win_chance(normalized_cp(next, color));
    if drop > 20.0 {
        Some("blunder")
    } else if drop > 10.0 {
        Some("mistake")
    } else if drop > 5.0 {
        Some("inaccuracy")
    } else {
        None
    }
}

/// Resolves a PGN variant label the way v0.3.3's `variant_from_name` did:
/// Chess960 keeps standard shakmaty rules and lets castling rights in the FEN
/// select Chess960 castling.
pub fn resolve_variant(name: Option<&str>) -> Variant {
    match name.and_then(Variant::from_name) {
        Some(Variant::Chess960) => Variant::Standard,
        Some(variant) => variant,
        None => Variant::Standard,
    }
}

/// Parses a game from borrowed inputs; used by the streaming dataset fold so
/// large game lists are not cloned just to replay their mainline.
pub fn parse_insight_game_parts(
    id: i64,
    moves: &str,
    fen: &str,
    variant_label: Option<&str>,
) -> InsightGamePlies {
    let variant = resolve_variant(variant_label);
    let mut position = GamePosition::from_fen_variant(fen, variant).ok();
    let raws = parse_moves(moves);

    let mut plies = Vec::with_capacity(raws.len());
    let mut prev_eval: Option<InsightScore> = None;

    for (index, raw) in raws.into_iter().enumerate() {
        let (piece, to_square) = match position
            .as_mut()
            .and_then(|pos| pos.play_san(&raw.san).ok())
        {
            Some(mv) => (role_name(mv.role()).to_string(), Some(mv.to().to_string())),
            None => (piece_from_san(&raw.san).to_string(), None),
        };

        let eval_after = raw
            .eval_after
            .map(|score| resolve_mate_zero(score, raw.color));
        let eval_before = prev_eval.clone().or_else(|| {
            if index == 0 && eval_after.is_some() {
                Some(InsightScore {
                    score_type: "cp".to_string(),
                    value: INITIAL_CP,
                })
            } else {
                None
            }
        });

        let (loss, acc, chance) = match (&eval_before, &eval_after) {
            (Some(before), Some(after)) => (
                Some(cp_loss(before, after, raw.color)),
                Some(accuracy(before, after, raw.color)),
                Some(win_chance(normalized_cp(after, raw.color))),
            ),
            _ => (None, None, None),
        };
        // Annotated quality wins unless a winning position was thrown away.
        let mut quality = raw.quality;
        if let (Some(before), Some(after)) = (&eval_before, &eval_after) {
            let before_win = win_chance(normalized_cp(before, raw.color));
            let after_win = win_chance(normalized_cp(after, raw.color));
            let can_relabel = quality.is_none()
                || matches!(
                    quality.as_deref(),
                    Some("inaccuracy" | "mistake" | "blunder")
                );
            if can_relabel && before_win >= 70.0 && after_win < 50.0 {
                quality = Some("miss".to_string());
            } else if quality.is_none() {
                quality = classify_by_win_chance_drop(before, after, raw.color).map(str::to_string);
            }
        }
        let ply = (index + 1) as u32;
        plies.push(InsightPly {
            ply,
            color: if raw.color == Color::White {
                "white".to_string()
            } else {
                "black".to_string()
            },
            san: raw.san,
            eval_after,
            quality,
            clock_sec: raw.clock_sec,
            piece,
            to_square,
            phase: phase_for_ply(ply).to_string(),
            cp_loss: loss,
            accuracy: acc,
            win_chance_after: chance,
            depth: raw.depth,
            nodes: raw.nodes,
            nps: raw.nps,
            multipv: raw.multipv,
            engine: raw.engine,
            best_move: raw.best_move,
            best_san: raw.best_san,
            wdl: raw.wdl.map(|values| values.to_vec()),
            wdl_engine: raw.wdl_engine.map(|values| values.to_vec()),
            class: raw.class,
            elo_factor: raw.elo_factor,
            move_elo: raw.move_elo,
            indices: raw.indices,
        });
        prev_eval = plies.last().and_then(|row| row.eval_after.clone());
    }

    InsightGamePlies { id, plies }
}

pub fn parse_insight_game(game: InsightGameInput) -> InsightGamePlies {
    parse_insight_game_parts(
        game.id,
        &game.moves,
        &game.fen,
        game.variant.as_deref(),
    )
}

pub fn parse_insight_games(games: Vec<InsightGameInput>) -> Vec<InsightGamePlies> {
    games.into_iter().map(parse_insight_game).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsightRatingGame {
    pub index: u32,
    pub date: String,
    pub opponent_elo: f64,
    pub score: f64,
    pub eval_score: Option<f64>,
    pub accuracy: Option<f64>,
    pub player_elo: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsightRatingPoint {
    pub index: u32,
    pub date: String,
    pub opponent_elo: f64,
    pub player_elo: Option<f64>,
    pub score: f64,
    pub expected: f64,
    pub performance: i32,
    pub eval_score: Option<f64>,
    pub accuracy: Option<f64>,
    pub rolling_score: f64,
    pub rolling_expected: f64,
    pub rolling_performance: i32,
    pub rolling_perf_error: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsightRatingResult {
    pub curve: Vec<InsightRatingPoint>,
    pub estimated_rating: Option<i32>,
}

const ROLLING_WINDOW: usize = 10;
/// How much an analyzed game's win expectancy counts against its result.
const ANALYSIS_WEIGHT: f64 = 0.5;
/// Games of prior weight given to the player's own rating when shrinking.
const PRIOR_GAMES: f64 = 10.0;

/// Chronologically comparable key for the database's `YYYY.MM.DD` dates.
fn insight_date_key(date: &str) -> i64 {
    let mut parts = date.split('.');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return 0;
    };
    let (Ok(year), Ok(month), Ok(day)) = (
        year.parse::<i64>(),
        month.parse::<i64>(),
        day.parse::<i64>(),
    ) else {
        return 0;
    };
    year * 10_000 + month * 100 + day
}

fn expected_score(opponent_elo: f64, rating: f64) -> f64 {
    1.0 / (1.0 + 10f64.powf((opponent_elo - rating) / 400.0))
}

/// An analyzed game's average win expectancy is a second estimate of the
/// player's score; blending it with the result damps single-game noise.
fn effective_rating_score(game: &InsightRatingGame) -> f64 {
    match game.eval_score {
        None => game.score,
        Some(eval_score) => (1.0 - ANALYSIS_WEIGHT) * game.score + ANALYSIS_WEIGHT * eval_score,
    }
}

/// Elo whose expected score against `games` matches `scores` (bisection).
fn fit_elo(games: &[InsightRatingGame], scores: &[f64]) -> f64 {
    if games.is_empty() {
        return 0.0;
    }
    let total_score: f64 = scores.iter().sum();
    let mut lo = games
        .iter()
        .map(|game| game.opponent_elo)
        .fold(f64::INFINITY, f64::min)
        - 1000.0;
    let mut hi = games
        .iter()
        .map(|game| game.opponent_elo)
        .fold(f64::NEG_INFINITY, f64::max)
        + 1000.0;
    for _ in 0..100 {
        let mid = (lo + hi) / 2.0;
        let expected_total: f64 = games
            .iter()
            .map(|game| expected_score(game.opponent_elo, mid))
            .sum();
        if expected_total < total_score {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

/// Standard error of a window's Elo, from the variance of its mean score.
fn elo_standard_error(scores: &[f64]) -> f64 {
    let n = scores.len() as f64;
    if n == 0.0 {
        return 0.0;
    }
    let mean = scores.iter().sum::<f64>() / n;
    let p = mean.clamp(0.01, 0.99);
    400.0 / (std::f64::consts::LN_10 * (n * p * (1.0 - p)).sqrt())
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// Elo fit by matching total expected score, plus a rolling performance curve.
pub fn build_rating_curve(games: &[InsightRatingGame]) -> InsightRatingResult {
    if games.is_empty() {
        return InsightRatingResult {
            curve: Vec::new(),
            estimated_rating: None,
        };
    }

    // The database query is newest-first; the curve is chronological.
    let mut ordered = games.to_vec();
    ordered.sort_by_key(|game| (insight_date_key(&game.date), game.index));

    let scores: Vec<f64> = ordered.iter().map(effective_rating_score).collect();
    let estimated_rating = fit_elo(&ordered, &scores).round() as i32;
    let expected = |opponent_elo: f64| expected_score(opponent_elo, estimated_rating as f64);

    let curve = ordered
        .iter()
        .enumerate()
        .map(|(index, game)| {
            let window = &ordered[index.saturating_sub(ROLLING_WINDOW - 1)..=index];
            let window_scores: Vec<f64> = window.iter().map(effective_rating_score).collect();

            // MLE of this window, shrunk toward the player's own rating.
            let local_elo = fit_elo(window, &window_scores);
            let player_elos: Vec<f64> = window.iter().filter_map(|item| item.player_elo).collect();
            let prior_elo = if player_elos.is_empty() {
                None
            } else {
                Some(player_elos.iter().sum::<f64>() / player_elos.len() as f64)
            };
            let weight = if prior_elo.is_none() {
                1.0
            } else {
                window.len() as f64 / (window.len() as f64 + PRIOR_GAMES)
            };
            let rolling_performance = match prior_elo {
                None => local_elo,
                Some(prior) => weight * local_elo + (1.0 - weight) * prior,
            };

            let effective = effective_rating_score(game);
            let clamped = effective.clamp(0.01, 0.99);
            let performance = game.opponent_elo + 400.0 * (clamped / (1.0 - clamped)).log10();

            InsightRatingPoint {
                index: (index + 1) as u32,
                date: game.date.clone(),
                opponent_elo: game.opponent_elo,
                player_elo: game.player_elo,
                score: game.score,
                expected: round3(expected(game.opponent_elo)),
                performance: performance.round() as i32,
                eval_score: game.eval_score.map(round3),
                accuracy: game.accuracy.map(round3),
                rolling_score: round3(
                    window.iter().map(|item| item.score).sum::<f64>() / window.len() as f64,
                ),
                rolling_expected: round3(
                    window
                        .iter()
                        .map(|item| expected(item.opponent_elo))
                        .sum::<f64>()
                        / window.len() as f64,
                ),
                rolling_performance: rolling_performance.round() as i32,
                rolling_perf_error: (1.96 * weight * elo_standard_error(&window_scores)).round()
                    as i32,
            }
        })
        .collect();

    InsightRatingResult {
        curve,
        estimated_rating: Some(estimated_rating),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_evals_clocks_and_nags() {
        let plies = parse_moves(
            "1. e4 {[%eval 0.28] [%clk 0:03:00]} e5 {[%eval 0.30]} (1... c5 {[%eval 0.10] $3}) 2. Nf3! {[%eval 0.35,18]} Nc6 $6 {[%eval 1.10]} 3. Bb5?? {[%eval -4.50]} 1-0",
        );
        assert_eq!(plies.len(), 5);
        assert_eq!(plies[0].san, "e4");
        assert_eq!(plies[0].eval_after.as_ref().unwrap().value, 28);
        assert_eq!(plies[0].clock_sec, Some(180.0));
        assert_eq!(plies[1].eval_after.as_ref().unwrap().value, 30);
        assert_eq!(plies[2].san, "Nf3");
        assert_eq!(plies[2].quality.as_deref(), Some("good"));
        assert_eq!(plies[3].quality.as_deref(), Some("inaccuracy"));
        assert_eq!(plies[4].quality.as_deref(), Some("blunder"));
    }

    #[test]
    fn parses_engine_metadata_tags() {
        let comment = "{[%eval 0.34] [%clk 0:03:00] [%wbEngine Stockfish 17] [%wbDepth 22] [%wbNodes 1234567] [%wbNps 250000] [%wbMultiPv 3] [%wbBest e2e4] [%wbBestSan e4] [%wbBestCp 40] [%wbPlayedCp 34] [%wbCpLoss 6] [%wbAccuracy 94.2] [%wbWinChance 52.3] [%wbWdl 450,400,150] [%wbWdlEngine 500,300,200] [%wbClass mistake] [%wbEloFactor 6] [%wbMoveElo 1800] [%wbComplexity 12.5] [%wbNarrowness 4.25]}";
        let plies = parse_moves(&format!("1. e4 {comment}"));
        let ply = &plies[0];
        assert_eq!(ply.depth, Some(22));
        assert_eq!(ply.nodes, Some(1_234_567));
        assert_eq!(ply.nps, Some(250_000));
        assert_eq!(ply.multipv, Some(3));
        assert_eq!(ply.engine.as_deref(), Some("Stockfish 17"));
        assert_eq!(ply.best_move.as_deref(), Some("e2e4"));
        assert_eq!(ply.best_san.as_deref(), Some("e4"));
        assert_eq!(ply.wdl, Some(vec![450.0, 400.0, 150.0]));
        assert_eq!(ply.wdl_engine, Some(vec![500.0, 300.0, 200.0]));
        assert_eq!(ply.class.as_deref(), Some("mistake"));
        assert_eq!(ply.elo_factor, Some(6));
        assert_eq!(ply.move_elo, Some(1800));
        assert_eq!(ply.indices.complexity, Some(12.5));
        assert_eq!(ply.indices.narrowness, Some(4.25));
    }

    #[test]
    fn leaves_engine_metadata_empty_without_tags() {
        let plies = parse_moves("1. e4 e5");
        for ply in &plies {
            assert_eq!(ply.depth, None);
            assert_eq!(ply.nodes, None);
            assert_eq!(ply.nps, None);
            assert_eq!(ply.multipv, None);
            assert_eq!(ply.engine, None);
            assert_eq!(ply.best_move, None);
            assert_eq!(ply.best_san, None);
            assert_eq!(ply.wdl, None);
        }
    }

    #[test]
    fn score_math_matches_the_frontend() {
        let prev = InsightScore {
            score_type: "cp".into(),
            value: 20,
        };
        let next = InsightScore {
            score_type: "cp".into(),
            value: -150,
        };
        let loss = cp_loss(&prev, &next, Color::White);
        assert!((loss - 170.0).abs() < 1e-9);
        let acc = accuracy(&prev, &next, Color::White);
        assert!(acc > 0.0 && acc < 100.0);
        // Same move from Black's POV is a gain, so no loss.
        assert_eq!(cp_loss(&prev, &next, Color::Black), 0.0);
    }

    fn rating_game(
        index: u32,
        date: &str,
        opponent_elo: f64,
        score: f64,
        eval_score: Option<f64>,
    ) -> InsightRatingGame {
        InsightRatingGame {
            index,
            date: date.into(),
            opponent_elo,
            score,
            eval_score,
            accuracy: None,
            player_elo: None,
        }
    }

    #[test]
    fn builds_a_rolling_rating_curve() {
        let games = vec![
            rating_game(0, "2024.01.03", 2000.0, 0.0, None),
            rating_game(1, "2024.01.02", 2000.0, 0.5, None),
            rating_game(2, "2024.01.01", 2000.0, 1.0, None),
        ];
        let result = build_rating_curve(&games);
        assert_eq!(result.curve.len(), 3);
        assert_eq!(result.curve[0].date, "2024.01.01");
        assert!((result.curve[2].rolling_score - 0.5).abs() < 1e-9);
        assert!(result.estimated_rating.is_some());
    }

    #[test]
    fn engine_analysis_shifts_the_effective_score() {
        let plain = build_rating_curve(&[rating_game(0, "2024.01.01", 2000.0, 0.0, None)]);
        let analyzed = build_rating_curve(&[rating_game(0, "2024.01.01", 2000.0, 0.0, Some(0.8))]);
        assert!(analyzed.curve[0].performance > plain.curve[0].performance);
        assert!((analyzed.curve[0].eval_score.unwrap() - 0.8).abs() < 1e-9);
    }

    #[test]
    fn replays_a_game_and_attributes_pieces() {
        let game = InsightGameInput {
            id: 7,
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into(),
            moves: "1. e4 {[%eval 0.20]} e5 {[%eval 0.25]} 2. Nf3 {[%eval 0.25]} Nc6 {[%eval 1.50]} 1-0".into(),
            variant: None,
        };
        let rows = parse_insight_game(game).plies;
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].piece, "pawn");
        assert_eq!(rows[0].to_square.as_deref(), Some("e4"));
        assert_eq!(rows[2].piece, "knight");
        assert_eq!(rows[2].phase, "opening");
        assert!(rows[3].cp_loss.is_some());
        assert_eq!(rows[3].quality.as_deref(), Some("mistake"));
    }
}
