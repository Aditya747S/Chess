//! Lucas Chess' analysis indexes as a Rust port of
//! `bin/Code/Analysis/AnalysisShow/AnalysisIndexes.py`.
//!
//! The formula files are loaded by the frontend (`src/utils/lucasFormulas.ts`)
//! and passed in together with the games. Positions are replayed with
//! shakmaty, using the app's existing PGN annotation parser for `[%eval]`.
//!
//! Exactness notes:
//! - `xmov` is the legal move count, so a promotion counts as four moves.
//! - `xplm` is `(fullmove number - 1) * 2 + (0 if White to move else 1)`.
//! - `xeval` is `EngineResponse.centipawns_abs()`: side-to-move centipawns with
//!   mates folded into +-30000.
//! - `xgmo` needs the MultiPV spread of one position. PGN annotations carry a
//!   single score, so formulas that need it are omitted rather than fed one
//!   invented line. `compute_gmo` is the exact rule for callers that have lines.
//! - Every analysed move is summed per color (the side to move), divided by the
//!   analysed moves of that color, then the two colors are averaged. A color
//!   with no analysed moves keeps 0.0, as in `gen_indexes`.
//! - `calc_formula` catches evaluation errors and returns 0.0, so a formula
//!   error is folded in as 0.0. Moves without an evaluation are skipped.
//! - `eloperformance` is not ported: its `xlost` variable is defined nowhere in
//!   Lucas, so Lucas itself always evaluates it to 0.0.

use std::collections::HashMap;

use chess_core::{Color, GamePosition, Role, Variant};
use serde::{Deserialize, Serialize};

use crate::insights::{parse_insight_game_parts, InsightScore};

const DEFAULT_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// The formula files the frontend loads. Keep in sync with the TS list.
pub const LUCAS_FORMULA_DIR: &str = "training/library/IntFiles/Formulas";

/// The formula files the frontend loads. Keep in sync with the TS list.
pub const LUCAS_FORMULAS: [&str; 9] = [
    "complexity",
    "efficientmobility",
    "gamestage",
    "materialasymmetry",
    "narrowness",
    "piecesactivity",
    "positionalpressure",
    "simplification",
    "winprobability",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LucasGameInput {
    pub fen: String,
    pub moves: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LucasMetric {
    pub name: String,
    pub label: String,
    pub value: f64,
    /// Lucas' `lb_levels` band, or the phase label for gamestage.
    pub level: String,
    /// Number of analysed positions behind the average.
    pub samples: u32,
}

fn formula_label(name: &str) -> &'static str {
    match name {
        "complexity" => "Complexity",
        "efficientmobility" => "Efficient mobility",
        "gamestage" => "Game stage",
        "materialasymmetry" => "Material asymmetry",
        "narrowness" => "Narrowness",
        "piecesactivity" => "Pieces activity",
        "positionalpressure" => "Positional pressure",
        "simplification" => "Exchange tendency",
        "winprobability" => "Win probability",
        _ => "Lucas index",
    }
}

/// Lucas' `lb_levels` bands.
pub fn lucas_level(value: f64) -> &'static str {
    if value < 0.0 {
        "Extremely low"
    } else if value < 5.0 {
        "Very low"
    } else if value < 15.0 {
        "Low"
    } else if value < 35.0 {
        "Moderate"
    } else if value < 55.0 {
        "High"
    } else if value < 85.0 {
        "Very high"
    } else {
        "Extreme"
    }
}

/// Lucas' `get_gamestage` phase labels for a gamestage.formula value.
pub fn gamestage_phase(value: f64) -> &'static str {
    if value >= 50.0 {
        "Opening"
    } else if value >= 40.0 {
        "Transition to middlegame"
    } else if value >= 10.0 {
        "Middlegame"
    } else if value >= 5.0 {
        "Transition to endgame"
    } else {
        "Endgame"
    }
}

// ------------------------------------------------------------------ parsing

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Op(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

#[derive(Debug, Clone)]
enum Node {
    Number(f64),
    Variable(String),
    Unary {
        negative: bool,
        arg: Box<Node>,
    },
    Binary {
        op: BinOp,
        left: Box<Node>,
        right: Box<Node>,
    },
    Call {
        name: String,
        args: Vec<Node>,
    },
}

fn tokenize(text: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let raw: String = chars[start..i].iter().collect();
            tokens.push(Token::Number(raw.parse().ok()?));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            tokens.push(Token::Name(chars[start..i].iter().collect()));
            continue;
        }
        if ch == '*' && chars.get(i + 1) == Some(&'*') {
            tokens.push(Token::Op("**".into()));
            i += 2;
            continue;
        }
        if "+-*/(),".contains(ch) {
            tokens.push(Token::Op(ch.to_string()));
            i += 1;
            continue;
        }
        return None;
    }
    Some(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    index: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.index)
    }

    fn is_op(&self, value: &str) -> bool {
        matches!(self.peek(), Some(Token::Op(op)) if op == value)
    }

    fn expect_op(&mut self, value: &str) -> Option<()> {
        if !self.is_op(value) {
            return None;
        }
        self.index += 1;
        Some(())
    }

    fn parse_primary(&mut self) -> Option<Node> {
        match self.peek()?.clone() {
            Token::Number(value) => {
                self.index += 1;
                Some(Node::Number(value))
            }
            Token::Name(name) => {
                self.index += 1;
                if !self.is_op("(") {
                    return Some(Node::Variable(name));
                }
                self.index += 1;
                let mut args = Vec::new();
                if !self.is_op(")") {
                    args.push(self.parse_expression()?);
                    while self.is_op(",") {
                        self.index += 1;
                        args.push(self.parse_expression()?);
                    }
                }
                self.expect_op(")")?;
                Some(Node::Call { name, args })
            }
            Token::Op(_) => {
                self.expect_op("(")?;
                let inner = self.parse_expression()?;
                self.expect_op(")")?;
                Some(inner)
            }
        }
    }

    /// Python precedence: ** binds tighter than unary minus on its left
    /// (-2**2 == -4), is right-associative, and its right side may be unary.
    fn parse_power(&mut self) -> Option<Node> {
        let base = self.parse_primary()?;
        if self.is_op("**") {
            self.index += 1;
            let right = self.parse_unary()?;
            Some(Node::Binary {
                op: BinOp::Pow,
                left: Box::new(base),
                right: Box::new(right),
            })
        } else {
            Some(base)
        }
    }

    fn parse_unary(&mut self) -> Option<Node> {
        if self.is_op("-") {
            self.index += 1;
            return Some(Node::Unary {
                negative: true,
                arg: Box::new(self.parse_unary()?),
            });
        }
        if self.is_op("+") {
            self.index += 1;
            return self.parse_unary();
        }
        self.parse_power()
    }

    fn parse_multiplicative(&mut self) -> Option<Node> {
        let mut node = self.parse_unary()?;
        loop {
            let op = if self.is_op("*") {
                BinOp::Mul
            } else if self.is_op("/") {
                BinOp::Div
            } else {
                break;
            };
            self.index += 1;
            let right = self.parse_unary()?;
            node = Node::Binary {
                op,
                left: Box::new(node),
                right: Box::new(right),
            };
        }
        Some(node)
    }

    fn parse_expression(&mut self) -> Option<Node> {
        let mut node = self.parse_multiplicative()?;
        loop {
            let op = if self.is_op("+") {
                BinOp::Add
            } else if self.is_op("-") {
                BinOp::Sub
            } else {
                break;
            };
            self.index += 1;
            let right = self.parse_multiplicative()?;
            node = Node::Binary {
                op,
                left: Box::new(node),
                right: Box::new(right),
            };
        }
        Some(node)
    }
}

fn parse_formula(text: &str) -> Option<Node> {
    let tokens = tokenize(text)?;
    let mut parser = Parser { tokens, index: 0 };
    let ast = parser.parse_expression()?;
    if parser.index != parser.tokens.len() {
        return None;
    }
    Some(ast)
}

// ---------------------------------------------------------------- evaluation

/// Python's round(): nearest integer, ties to even.
fn python_round(value: f64) -> f64 {
    let floor = value.floor();
    let diff = value - floor;
    if diff > 0.5 {
        floor + 1.0
    } else if diff < 0.5 {
        floor
    } else if (floor as i64) % 2 == 0 {
        floor
    } else {
        floor + 1.0
    }
}

/// Python returns a complex number for a negative base with a fractional
/// exponent; keep the sign so `abs()` matches its magnitude.
fn power(base: f64, exponent: f64) -> f64 {
    if base < 0.0 && exponent.fract() != 0.0 {
        -(base.abs().powf(exponent))
    } else {
        base.powf(exponent)
    }
}

fn call_function(name: &str, args: &[f64]) -> Option<f64> {
    if args.is_empty() {
        return None;
    }
    Some(match name {
        "abs" => args[0].abs(),
        "round" => python_round(args[0]),
        "min" => args.iter().copied().fold(f64::INFINITY, f64::min),
        "max" => args.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        "pow" => power(*args.first()?, *args.get(1)?),
        "sqrt" => args[0].sqrt(),
        "log" => args[0].ln(),
        "exp" => args[0].exp(),
        _ => return None,
    })
}

fn evaluate_node(node: &Node, resolve: &dyn Fn(&str) -> Option<f64>) -> Option<f64> {
    match node {
        Node::Number(value) => Some(*value),
        Node::Variable(name) => resolve(name),
        Node::Unary { negative, arg } => {
            let value = evaluate_node(arg, resolve)?;
            Some(if *negative { -value } else { value })
        }
        Node::Binary { op, left, right } => {
            let left = evaluate_node(left, resolve)?;
            let right = evaluate_node(right, resolve)?;
            Some(match op {
                BinOp::Add => left + right,
                BinOp::Sub => left - right,
                BinOp::Mul => left * right,
                // Python raises ZeroDivisionError, which calc_formula turns into 0.0.
                BinOp::Div => {
                    if right == 0.0 {
                        return None;
                    }
                    left / right
                }
                BinOp::Pow => power(left, right),
            })
        }
        Node::Call { name, args } => {
            let mut values = Vec::with_capacity(args.len());
            for arg in args {
                values.push(evaluate_node(arg, resolve)?);
            }
            call_function(name, &values)
        }
    }
}

/// Evaluates a formula. Unknown variables and non-finite results are `None`.
pub fn evaluate_formula(text: &str, resolve: &dyn Fn(&str) -> Option<f64>) -> Option<f64> {
    let ast = parse_formula(text)?;
    let value = evaluate_node(&ast, resolve)?;
    value.is_finite().then_some(value)
}

type Context = HashMap<String, f64>;

/// Evaluates one named formula, resolving `xcompl` through complexity.formula.
fn evaluate_named(
    name: &str,
    formulas: &HashMap<String, String>,
    context: &Context,
    stack: &[String],
) -> Option<f64> {
    if stack.iter().any(|entry| entry == name) {
        return None;
    }
    let text = formulas.get(name)?;
    let xcompl = if text.contains("xcompl") {
        let mut next = stack.to_vec();
        next.push(name.to_string());
        evaluate_named("complexity", formulas, context, &next)
    } else {
        None
    };
    let resolve = |key: &str| -> Option<f64> {
        if key == "xcompl" {
            xcompl
        } else {
            context.get(key).copied()
        }
    };
    evaluate_formula(text, &resolve)
}

/// True when a formula (or the complexity it pulls in) uses a variable.
fn needs_variable(
    name: &str,
    formulas: &HashMap<String, String>,
    variable: &str,
    stack: &[String],
) -> bool {
    if stack.iter().any(|entry| entry == name) {
        return false;
    }
    let Some(text) = formulas.get(name) else {
        return false;
    };
    if text.contains(variable) {
        return true;
    }
    if text.contains("xcompl") {
        let mut next = stack.to_vec();
        next.push(name.to_string());
        return needs_variable("complexity", formulas, variable, &next);
    }
    false
}

// ------------------------------------------------------------- context values

fn piece_value(role: Role) -> f64 {
    match role {
        Role::King => 3.0,
        Role::Queen => 9.9,
        Role::Rook => 5.5,
        Role::Bishop => 3.5,
        Role::Knight => 3.1,
        Role::Pawn => 1.0,
    }
}

/// Lucas' `_compute_context_variables` (xgmo and xeval come from the analysis).
fn position_context(pos: &GamePosition) -> Context {
    let board = pos.board();
    let mut total = 0.0;
    let mut white = 0.0;
    let mut black = 0.0;
    for square in board.occupied() {
        let Some(piece) = board.piece_at(square) else {
            continue;
        };
        let value = piece_value(piece.role);
        total += value;
        if piece.color == Color::White {
            white += value;
        } else {
            black += value;
        }
    }
    let white_pieces = board.by_color(Color::White).count() as f64;
    let black_pieces = board.by_color(Color::Black).count() as f64;
    let is_white = pos.turn() == Color::White;

    let mut context = Context::new();
    context.insert(
        "xpiec".into(),
        if is_white { white_pieces } else { black_pieces },
    );
    context.insert("xpie".into(), white_pieces + black_pieces);
    context.insert("xmov".into(), pos.legal_moves_len() as f64);
    context.insert("xstm".into(), if is_white { 1.0 } else { -1.0 });
    context.insert(
        "xplm".into(),
        (pos.fullmoves().get() as f64 - 1.0) * 2.0
            + if is_white { 0.0 } else { 1.0 },
    );
    context.insert("xshow".into(), if is_white { 0.01 } else { -0.01 });
    context.insert("xmat".into(), total);
    context.insert("xpow".into(), if is_white { white } else { black });
    context
}

/// Lucas' `_compute_gmo`: MultiPV scores of one position, spread around the
/// best line. Returns 0.0 when there are no lines.
pub fn compute_gmo(scores: &[f64]) -> f64 {
    let Some(&base) = scores.first() else {
        return 0.0;
    };
    let (mut near34, mut near68, mut near100) = (0u32, 0u32, 0u32);
    for value in scores {
        let diff = (value - base).abs();
        if diff < 34.0 {
            near34 += 1;
        } else if diff < 68.0 {
            near68 += 1;
        } else if diff < 101.0 {
            near100 += 1;
        }
    }
    near34 as f64 + (near68 as f64).powf(0.8) + (near100 as f64).powf(0.5)
}

/// `EngineResponse.centipawns_abs()` for a PGN score, from the side to move.
pub fn lucas_eval_cp(score: &InsightScore, side_to_move: Color) -> f64 {
    let mut mate = if score.score_type == "mate" {
        score.value as f64
    } else {
        0.0
    };
    let mut cp = if score.score_type == "cp" {
        score.value as f64
    } else {
        0.0
    };
    if side_to_move == Color::Black {
        cp = -cp;
        mate = -mate;
    }
    if mate != 0.0 {
        if mate < 0.0 {
            -30000.0 - (mate + 1.0) * 10.0
        } else {
            30000.0 - (mate - 1.0) * 10.0
        }
    } else {
        cp
    }
}

// ----------------------------------------------------------------- aggregation

fn ordered_names(formulas: &HashMap<String, String>) -> Vec<String> {
    let mut names: Vec<String> = LUCAS_FORMULAS
        .iter()
        .filter(|name| formulas.contains_key(**name))
        .map(|name| name.to_string())
        .collect();
    let mut extras: Vec<String> = formulas
        .keys()
        .filter(|name| !LUCAS_FORMULAS.contains(&name.as_str()))
        .cloned()
        .collect();
    extras.sort();
    names.extend(extras);
    names
}

pub fn compute_metrics(
    games: &[LucasGameInput],
    formulas: &HashMap<String, String>,
) -> Vec<LucasMetric> {
    let names = ordered_names(formulas);
    if names.is_empty() || games.is_empty() {
        return Vec::new();
    }
    // MultiPV spreads are not in PGN annotations, so formulas that need xgmo
    // cannot be computed without inventing lines.
    let active: Vec<String> = names
        .into_iter()
        .filter(|name| !needs_variable(name, formulas, "xgmo", &[]))
        .collect();
    if active.is_empty() {
        return Vec::new();
    }

    let mut sums: Vec<(f64, f64)> = vec![(0.0, 0.0); active.len()];
    let mut counts = (0u32, 0u32);

    for game in games {
        let fen = if game.fen.trim().is_empty() {
            DEFAULT_FEN
        } else {
            game.fen.as_str()
        };
        let Ok(mut pos) = GamePosition::from_fen_variant(fen, Variant::Standard) else {
            continue;
        };
        let plies = parse_insight_game_parts(0, &game.moves, fen, None).plies;
        for ply in plies {
            if pos.play_san(&ply.san).is_err() {
                break;
            }
            let Some(score) = ply.eval_after.as_ref() else {
                continue;
            };
            let mut context = position_context(&pos);
            context.insert("xeval".into(), lucas_eval_cp(score, pos.turn()));
            let color = if pos.turn() == Color::White { 0 } else { 1 };
            if color == 0 {
                counts.0 += 1;
            } else {
                counts.1 += 1;
            }
            for (index, name) in active.iter().enumerate() {
                // Lucas' calc_formula catches evaluation errors and returns 0.0.
                let value = evaluate_named(name, formulas, &context, &[]).unwrap_or(0.0);
                if color == 0 {
                    sums[index].0 += value;
                } else {
                    sums[index].1 += value;
                }
            }
        }
    }

    let samples = counts.0 + counts.1;
    if samples == 0 {
        return Vec::new();
    }
    let mean = |sum: f64, count: u32| if count == 0 { 0.0 } else { sum / count as f64 };

    active
        .into_iter()
        .zip(sums)
        .map(|(name, (white, black))| {
            // gen_indexes averages each color, then averages the two colors; a
            // color with no analysed moves keeps its 0.0.
            let value = (mean(white, counts.0) + mean(black, counts.1)) / 2.0;
            let level = if name == "gamestage" {
                gamestage_phase(value).to_string()
            } else {
                lucas_level(value).to_string()
            };
            LucasMetric {
                label: formula_label(&name).to_string(),
                name,
                value,
                level,
                samples,
            }
        })
        .collect()
}

pub async fn compute_lucas_metrics(
    games: Vec<LucasGameInput>,
    formulas: HashMap<String, String>,
) -> Vec<LucasMetric> {
    // Async so Tauri runs this off the main thread: averaging a large database
    // replays every game.
    compute_metrics(&games, &formulas)
}


/// Loads the shipped `.formula` files from a caller-supplied reader. Mirrors
/// `loadLucasFormulas` in `src/utils/lucasFormulas.ts`: missing/failed/empty
/// files simply yield fewer entries. The browser `fetch` call itself is a
/// platform adapter; native callers read feature-package resources.
pub fn load_lucas_formulas_with<F>(base_url: &str, mut read: F) -> HashMap<String, String>
where
    F: FnMut(&str) -> Option<String>,
{
    let root = base_url.trim_end_matches('/');
    let mut formulas = HashMap::new();
    for name in LUCAS_FORMULAS {
        let url = format!("{root}/{LUCAS_FORMULA_DIR}/{name}.formula");
        if let Some(text) = read(&url) {
            let text = text.trim();
            if !text.is_empty() {
                formulas.insert(name.to_owned(), text.to_owned());
            }
        }
    }
    formulas
}

/// Filesystem adapter for [`load_lucas_formulas_with`].
pub fn load_lucas_formulas_from_dir(root: &std::path::Path) -> HashMap<String, String> {
    load_lucas_formulas_with("", |relative| {
        let path = root.join(relative.trim_start_matches('/'));
        std::fs::read_to_string(path).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> Option<f64> {
        None
    }

    fn formula_map(entries: &[(&str, &str)]) -> HashMap<String, String> {
        entries
            .iter()
            .map(|(name, text)| (name.to_string(), text.to_string()))
            .collect()
    }

    fn game(pgn: &str) -> LucasGameInput {
        LucasGameInput {
            fen: String::new(),
            moves: pgn.to_string(),
        }
    }

    fn position(fen: &str) -> GamePosition {
        GamePosition::from_fen_variant(fen, Variant::Standard).unwrap()
    }

    #[test]
    fn parses_with_python_precedence() {
        assert_eq!(evaluate_formula("(1+2)*3", &none), Some(9.0));
        assert_eq!(evaluate_formula("-2**2", &none), Some(-4.0));
        assert_eq!(evaluate_formula("2**3**2", &none), Some(512.0));
        assert_eq!(evaluate_formula("2**-1", &none), Some(0.5));
        assert_eq!(evaluate_formula("10/4", &none), Some(2.5));
    }

    #[test]
    fn supports_lucas_functions() {
        let resolve = |name: &str| (name == "xeval").then_some(-100.0);
        assert!((evaluate_formula("abs (xeval**0.8)", &resolve).unwrap() - 39.81).abs() < 0.01);
        assert_eq!(evaluate_formula("min(3, 1, 2)", &none), Some(1.0));
        assert_eq!(evaluate_formula("max(3, 1, 2)", &none), Some(3.0));
        assert_eq!(evaluate_formula("sqrt(16)+pow(2, 3)", &none), Some(12.0));
    }

    #[test]
    fn rounds_like_python_half_to_even() {
        assert_eq!(evaluate_formula("round(0.5)", &none), Some(0.0));
        assert_eq!(evaluate_formula("round(1.5)", &none), Some(2.0));
        assert_eq!(evaluate_formula("round(2.5)", &none), Some(2.0));
        assert_eq!(evaluate_formula("round(-1.5)", &none), Some(-2.0));
        assert_eq!(evaluate_formula("round(-2.5)", &none), Some(-2.0));
    }

    #[test]
    fn rejects_unknown_variables_bad_syntax_and_non_finite_results() {
        assert_eq!(evaluate_formula("xmissing*2", &none), None);
        assert_eq!(evaluate_formula("1+", &none), None);
        assert_eq!(evaluate_formula("unknownfn(1)", &none), None);
        let one = |_: &str| Some(1.0);
        assert_eq!(evaluate_formula("1/(xgmo-1)", &one), None);
        assert_eq!(evaluate_formula("sqrt(-1)", &none), None);
    }

    #[test]
    fn resolves_xcompl_through_complexity() {
        let formulas = formula_map(&[("complexity", "xpie*2"), ("derived", "xcompl+1")]);
        let mut context = Context::new();
        context.insert("xpie".into(), 5.0);
        assert_eq!(evaluate_named("derived", &formulas, &context, &[]), Some(11.0));
        let looped = formula_map(&[("complexity", "xcompl+1")]);
        assert_eq!(evaluate_named("complexity", &looped, &context, &[]), None);
    }

    #[test]
    fn aggregates_multipv_lines_like_compute_gmo() {
        assert_eq!(compute_gmo(&[]), 0.0);
        assert_eq!(compute_gmo(&[0.0]), 1.0);
        assert_eq!(compute_gmo(&[0.0, 10.0, 50.0, 90.0]), 4.0);
        // Bucket boundaries are strict (<), so 34/68/101 fall to the next bucket.
        assert_eq!(compute_gmo(&[0.0, 34.0, 68.0, 101.0]), 3.0);
        assert_eq!(compute_gmo(&[0.0, 33.0, 67.0, 100.0]), 4.0);
    }

    #[test]
    fn counts_promotions_as_four_legal_moves() {
        assert_eq!(position(DEFAULT_FEN).legal_moves_len(), 20);
        // 4 promotions on a8 plus 5 king moves
        assert_eq!(position("4k3/P7/8/8/8/8/8/4K3 w - - 0 1").legal_moves_len(), 9);
    }

    #[test]
    fn folds_mates_like_centipawns_abs() {
        let cp = InsightScore {
            score_type: "cp".into(),
            value: 100,
        };
        assert_eq!(lucas_eval_cp(&cp, Color::White), 100.0);
        assert_eq!(lucas_eval_cp(&cp, Color::Black), -100.0);
        let mate = InsightScore {
            score_type: "mate".into(),
            value: 3,
        };
        assert_eq!(lucas_eval_cp(&mate, Color::White), 29980.0);
        assert_eq!(lucas_eval_cp(&mate, Color::Black), -29980.0);
        let negative = InsightScore {
            score_type: "mate".into(),
            value: -3,
        };
        assert_eq!(lucas_eval_cp(&negative, Color::Black), 29980.0);
    }

    #[test]
    fn labels_gamestage_phases() {
        assert_eq!(gamestage_phase(60.0), "Opening");
        assert_eq!(gamestage_phase(50.0), "Opening");
        assert_eq!(gamestage_phase(49.9), "Transition to middlegame");
        assert_eq!(gamestage_phase(40.0), "Transition to middlegame");
        assert_eq!(gamestage_phase(39.9), "Middlegame");
        assert_eq!(gamestage_phase(10.0), "Middlegame");
        assert_eq!(gamestage_phase(9.9), "Transition to endgame");
        assert_eq!(gamestage_phase(5.0), "Transition to endgame");
        assert_eq!(gamestage_phase(4.9), "Endgame");
    }

    const PGN: &str = "1. e4 { [%eval 0] } e5 { [%eval 0] } 2. Nf3 { [%eval 0] }";

    #[test]
    fn averages_per_color_then_across_colors() {
        let games = [game(PGN)];
        let metrics = compute_metrics(&games, &formula_map(&[("xstm", "xstm")]));
        // White mean +1, Black mean -1 -> 0; pooling all plies would give -1/3.
        assert_eq!(metrics[0].value, 0.0);
        assert_eq!(metrics[0].samples, 3);

        // plm 1,2,3 -> White mean 1/2, Black mean (1+1/3)/2 = 2/3 -> 7/12.
        let metrics = compute_metrics(&games, &formula_map(&[("inv", "1/xplm")]));
        assert!((metrics[0].value - 7.0 / 12.0).abs() < 1e-12);
    }

    #[test]
    fn keeps_zero_for_a_color_without_analysed_moves() {
        let metrics = compute_metrics(
            &[game("1. e4 { [%eval 0] }")],
            &formula_map(&[("xstm", "xstm")]),
        );
        // Only Black-to-move positions: (-1 + 0) / 2.
        assert_eq!(metrics[0].value, -0.5);
        assert_eq!(metrics[0].samples, 1);
    }

    #[test]
    fn skips_moves_without_an_evaluation() {
        let metrics = compute_metrics(
            &[game("1. e4 { [%eval 0] } e5 2. Nf3 { [%eval 0] }")],
            &formula_map(&[("xplm", "xplm")]),
        );
        assert_eq!(metrics[0].samples, 2);
    }

    #[test]
    fn folds_formula_errors_in_as_zero() {
        let metrics = compute_metrics(
            &[game(PGN)],
            &formula_map(&[("broken", "1/(xstm-xstm)")]),
        );
        assert_eq!(metrics[0].value, 0.0);
        assert_eq!(metrics[0].samples, 3);
    }

    #[test]
    fn omits_formulas_that_need_multipv() {
        let complexity = "((xgmo*xmov*xpie)/200)*(0.5*xmat/xpow)";
        assert!(compute_metrics(&[game(PGN)], &formula_map(&[("complexity", complexity)]))
            .is_empty());
        // xcompl pulls complexity in, so a derived formula is omitted too.
        assert!(compute_metrics(
            &[game(PGN)],
            &formula_map(&[("complexity", "xgmo"), ("derived", "xcompl+1")])
        )
        .is_empty());
    }

    #[test]
    fn returns_labelled_metrics_and_the_gamestage_phase() {
        let formulas = formula_map(&[
            ("gamestage", "(xpie*xmat)/(3*(xplm+0.001))"),
            ("winprobability", "abs(100*(xeval/(2*xmat)))**0.9"),
        ]);
        let metrics = compute_metrics(&[game(PGN)], &formulas);
        assert_eq!(
            metrics.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
            vec!["gamestage", "winprobability"]
        );
        for metric in &metrics {
            assert!(metric.samples > 0);
            assert!(metric.value.is_finite());
            assert!(!metric.label.is_empty());
        }
        let stage = metrics.iter().find(|m| m.name == "gamestage").unwrap();
        assert_eq!(stage.level, gamestage_phase(stage.value));
    }

    #[test]
    fn returns_nothing_without_formulas_or_games() {
        assert!(compute_metrics(&[game(PGN)], &HashMap::new()).is_empty());
        assert!(compute_metrics(&[], &formula_map(&[("xplm", "xplm")])).is_empty());
    }

    #[test]
    fn stops_at_the_first_unplayable_move() {
        let metrics = compute_metrics(
            &[game("1. e4 { [%eval 0] } e5 { [%eval 0] } 2. Qh9 { [%eval 0] }")],
            &formula_map(&[("xplm", "xplm")]),
        );
        assert_eq!(metrics[0].samples, 2);
    }
}
