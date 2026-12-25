//! Annotated PGN generation ported from v0.3.3 `src/utils/annotatedPgn.ts`.
//!
//! Classification, cp-loss thresholds, NAGs, critical flags, comments and PGN
//! layout match the baseline. User-facing comment prose is built from
//! [`Message`] keys and rendered through a caller-supplied translator so the
//! crate has no hardcoded UI strings.

use chess_core::{Color, GamePosition, Variant};
use serde::{Deserialize, Serialize};

use crate::coach::MoveReason;
use crate::i18n::Message;
use crate::model::EngineLine;
use crate::score::{format_score, score_to_cp, ScoreValue};

pub const INITIAL_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
pub const DEFAULT_INACCURACY_CP: i32 = 50;
pub const DEFAULT_MISTAKE_CP: i32 = 100;
pub const DEFAULT_BLUNDER_CP: i32 = 200;
pub const DEFAULT_CRITICAL_CP: i32 = 150;
pub const MATE_THRESHOLD: i32 = 9000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MoveClassification {
    Brilliant,
    Good,
    Best,
    Ok,
    Inaccuracy,
    Mistake,
    Blunder,
    #[default]
    Unrated,
}

impl MoveClassification {
    pub const ALL: [Self; 8] = [
        Self::Brilliant,
        Self::Good,
        Self::Best,
        Self::Ok,
        Self::Inaccuracy,
        Self::Mistake,
        Self::Blunder,
        Self::Unrated,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Brilliant => "brilliant",
            Self::Good => "good",
            Self::Best => "best",
            Self::Ok => "ok",
            Self::Inaccuracy => "inaccuracy",
            Self::Mistake => "mistake",
            Self::Blunder => "blunder",
            Self::Unrated => "unrated",
        }
    }

    pub const fn nag(self) -> Option<u16> {
        match self {
            Self::Brilliant => Some(3),
            Self::Good => Some(1),
            Self::Inaccuracy => Some(6),
            Self::Mistake => Some(2),
            Self::Blunder => Some(4),
            Self::Best | Self::Ok | Self::Unrated => None,
        }
    }

    pub const fn label_key(self) -> Option<&'static str> {
        match self {
            Self::Brilliant => Some("Coach.Comment.BrilliantSacrifice"),
            Self::Good => Some("Coach.Comment.GoodMove"),
            Self::Inaccuracy => Some("Coach.Comment.Inaccuracy"),
            Self::Mistake => Some("Coach.Comment.Mistake"),
            Self::Blunder => Some("Coach.Comment.Blunder"),
            Self::Best | Self::Ok | Self::Unrated => None,
        }
    }
}

/// Partial threshold overrides matching `AnnotatedGameInput.thresholds`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThresholdOverrides {
    pub inaccuracy: Option<i32>,
    pub mistake: Option<i32>,
    pub blunder: Option<i32>,
    pub critical: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnnotatedThresholds {
    pub inaccuracy: i32,
    pub mistake: i32,
    pub blunder: i32,
    pub critical: i32,
}

impl Default for AnnotatedThresholds {
    fn default() -> Self {
        Self {
            inaccuracy: DEFAULT_INACCURACY_CP,
            mistake: DEFAULT_MISTAKE_CP,
            blunder: DEFAULT_BLUNDER_CP,
            critical: DEFAULT_CRITICAL_CP,
        }
    }
}

impl AnnotatedThresholds {
    pub fn with_overrides(overrides: Option<ThresholdOverrides>) -> Self {
        let mut thresholds = Self::default();
        if let Some(overrides) = overrides {
            if let Some(value) = overrides.inaccuracy {
                thresholds.inaccuracy = value;
            }
            if let Some(value) = overrides.mistake {
                thresholds.mistake = value;
            }
            if let Some(value) = overrides.blunder {
                thresholds.blunder = value;
            }
            if let Some(value) = overrides.critical {
                thresholds.critical = value;
            }
        }
        thresholds
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotatedPly {
    pub san: String,
    #[serde(default)]
    pub uci: Option<String>,
    #[serde(default)]
    pub lines: Option<Vec<EngineLine>>,
    #[serde(default)]
    pub score_after: Option<ScoreValue>,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub nags: Vec<u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotatedGameInput {
    /// PGN headers in insertion order.
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub start_fen: Option<String>,
    pub plies: Vec<AnnotatedPly>,
    #[serde(default)]
    pub thresholds: Option<ThresholdOverrides>,
    /// Detect sacrifices for the `!!` annotation. Defaults to true.
    #[serde(default = "default_true")]
    pub sacrifices: bool,
}

fn default_true() -> bool {
    true
}

impl Default for AnnotatedGameInput {
    fn default() -> Self {
        Self {
            headers: Vec::new(),
            start_fen: None,
            plies: Vec::new(),
            thresholds: None,
            sacrifices: true,
        }
    }
}

/// Structured comment pieces. `Generated` messages are translated at export /
/// display time; `Existing` preserves the imported comment verbatim.
#[derive(Clone, Debug, PartialEq)]
pub enum CommentPart {
    Message(Message),
    Reason(crate::coach::MoveReason),
    Existing(String),
}

impl CommentPart {
    pub fn render(&self, translate: &dyn Fn(&Message) -> String) -> String {
        match self {
            Self::Message(message) => message.render(translate),
            Self::Reason(reason) => reason.render(translate),
            Self::Existing(text) => text.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnnotatedMove {
    pub index: usize,
    pub move_number: u32,
    pub color: Color,
    pub san: String,
    pub best_san: Option<String>,
    pub classification: MoveClassification,
    pub nag: Option<u16>,
    pub nags: Vec<u16>,
    pub cp_loss: Option<i32>,
    pub eval_before: Option<ScoreValue>,
    pub eval_after: Option<ScoreValue>,
    pub critical: bool,
    /// Comment parts; render with [`AnnotatedMove::comment_text`].
    pub comment: Vec<CommentPart>,
}

impl AnnotatedMove {
    pub fn comment_text(&self, translate: &dyn Fn(&Message) -> String) -> String {
        self.comment
            .iter()
            .map(|part| part.render(translate))
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_owned()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassificationCounts {
    pub brilliant: u32,
    pub good: u32,
    pub best: u32,
    pub ok: u32,
    pub inaccuracy: u32,
    pub mistake: u32,
    pub blunder: u32,
    pub unrated: u32,
}

impl ClassificationCounts {
    pub fn increment(&mut self, classification: MoveClassification) {
        match classification {
            MoveClassification::Brilliant => self.brilliant += 1,
            MoveClassification::Good => self.good += 1,
            MoveClassification::Best => self.best += 1,
            MoveClassification::Ok => self.ok += 1,
            MoveClassification::Inaccuracy => self.inaccuracy += 1,
            MoveClassification::Mistake => self.mistake += 1,
            MoveClassification::Blunder => self.blunder += 1,
            MoveClassification::Unrated => self.unrated += 1,
        }
    }

    pub fn count(&self, classification: MoveClassification) -> u32 {
        match classification {
            MoveClassification::Brilliant => self.brilliant,
            MoveClassification::Good => self.good,
            MoveClassification::Best => self.best,
            MoveClassification::Ok => self.ok,
            MoveClassification::Inaccuracy => self.inaccuracy,
            MoveClassification::Mistake => self.mistake,
            MoveClassification::Blunder => self.blunder,
            MoveClassification::Unrated => self.unrated,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnnotatedGame {
    pub moves: Vec<AnnotatedMove>,
    /// Indices into `moves` whose `critical` flag is set (bounded list, avoids
    /// duplicating move records).
    pub critical_indices: Vec<usize>,
    pub counts: ClassificationCounts,
    pub pgn: String,
}

impl AnnotatedGame {
    pub fn critical_moves(&self) -> impl Iterator<Item = &AnnotatedMove> {
        self.critical_indices
            .iter()
            .filter_map(|&index| self.moves.get(index))
    }

    /// `useGameReport().annotatedMoves`: moves with a NAG or critical flag.
    pub fn annotated_moves(&self) -> impl Iterator<Item = &AnnotatedMove> {
        self.moves
            .iter()
            .filter(|mv| mv.nag.is_some() || mv.critical)
    }
}

/// Score text for an annotation; mates collapse to `+M`/`-M`.
pub fn format_annotation_score(cp: i32) -> String {
    if cp.abs() >= MATE_THRESHOLD {
        if cp >= 0 {
            "+M".to_owned()
        } else {
            "-M".to_owned()
        }
    } else {
        format_score(ScoreValue::Cp(cp))
    }
}

/// `estimateMoveElo` from `autoAnalysis.ts`.
pub fn estimate_move_elo(best_cp: i32, played_cp: i32) -> i32 {
    crate::lucas::move_elo(crate::lucas::evaluate_dif(
        crate::lucas::EvalInfo {
            cp: best_cp,
            mate: 0,
        },
        crate::lucas::EvalInfo {
            cp: played_cp,
            mate: 0,
        },
    ))
}

fn prefix4(text: &str) -> &str {
    text.get(..4).unwrap_or(text)
}

fn matches_line(line: &EngineLine, ply: &AnnotatedPly) -> bool {
    if let Some(uci) = ply.uci.as_deref() {
        if let Some(first) = line.first_uci() {
            if !first.is_empty() && prefix4(first) == prefix4(uci) {
                return true;
            }
        }
    }
    !ply.san.is_empty() && line.first_san() == Some(ply.san.as_str())
}

fn to_white_score(score: ScoreValue, color: Color) -> ScoreValue {
    score.from_perspective(color)
}

fn eval_tag(score: Option<ScoreValue>) -> Option<String> {
    match score? {
        ScoreValue::Cp(value) => Some(format!("[%eval {:.2}]", f64::from(value) / 100.0)),
        ScoreValue::Mate(value) => Some(format!("[%eval #{value}]")),
        ScoreValue::Dtz(_) => None,
    }
}

fn escape_header(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' | '\n' => {
                while matches!(chars.peek(), Some('\r' | '\n')) {
                    chars.next();
                }
                out.push(' ');
            }
            other => out.push(other),
        }
    }
    out
}

fn escape_comment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '{' => out.push('('),
            '}' => out.push(')'),
            '\r' | '\n' => {
                while matches!(chars.peek(), Some('\r' | '\n')) {
                    chars.next();
                }
                out.push(' ');
            }
            other => out.push(other),
        }
    }
    out.trim().to_owned()
}

fn classify(
    cp_loss: Option<i32>,
    is_best: bool,
    sharp: bool,
    sacrificial: bool,
    thresholds: AnnotatedThresholds,
) -> MoveClassification {
    let Some(cp_loss) = cp_loss else {
        return MoveClassification::Unrated;
    };
    if sacrificial && is_best {
        return MoveClassification::Brilliant;
    }
    if cp_loss >= thresholds.blunder {
        return MoveClassification::Blunder;
    }
    if cp_loss >= thresholds.mistake {
        return MoveClassification::Mistake;
    }
    if cp_loss >= thresholds.inaccuracy {
        return MoveClassification::Inaccuracy;
    }
    if is_best && sharp {
        return MoveClassification::Good;
    }
    if is_best {
        return MoveClassification::Best;
    }
    MoveClassification::Ok
}

fn piece_weight(role: chess_core::Role) -> i32 {
    chess_core::piece_value(role)
}

fn build_comment(
    classification: MoveClassification,
    best_san: Option<&str>,
    san: &str,
    eval_before: Option<ScoreValue>,
    eval_after: Option<ScoreValue>,
    cp_loss: Option<i32>,
    inaccuracy_cp: i32,
    reason: Option<&crate::coach::MoveReason>,
    existing: Option<&str>,
) -> Vec<CommentPart> {
    let mut parts = Vec::new();
    if let Some(key) = classification.label_key() {
        parts.push(CommentPart::Message(Message::new(key)));
    }
    if let Some(best) = best_san {
        if best != san {
            parts.push(CommentPart::Message(
                Message::new("Coach.Comment.BestWas").param("best", best),
            ));
        }
    }
    if let (Some(before), Some(after)) = (eval_before, eval_after) {
        parts.push(CommentPart::Message(
            Message::new("Coach.Comment.EvalChange")
                .param("before", format_score(before))
                .param("after", format_score(after)),
        ));
    }
    if let Some(loss) = cp_loss {
        if loss >= inaccuracy_cp {
            parts.push(CommentPart::Message(
                Message::new("Coach.Comment.Loss")
                    .param("score", format_annotation_score(-loss))
                    .param("pawns", format!("{:.2}", f64::from(loss) / 100.0)),
            ));
        }
    }
    if matches!(
        classification,
        MoveClassification::Inaccuracy
            | MoveClassification::Mistake
            | MoveClassification::Blunder
    ) {
        if let Some(reason) = reason {
            if !reason.is_empty() {
                parts.push(CommentPart::Reason(reason.clone()));
            }
        }
    }
    if let Some(existing) = existing {
        if !existing.is_empty() {
            parts.push(CommentPart::Existing(existing.to_owned()));
        }
    }
    parts
}

fn set_header(headers: &mut Vec<(String, String)>, name: &str, value: String) {
    if let Some(entry) = headers.iter_mut().find(|(key, _)| key == name) {
        entry.1 = value;
    } else {
        headers.push((name.to_owned(), value));
    }
}

fn ensure_header(headers: &mut Vec<(String, String)>, name: &str, value: String) {
    if !headers.iter().any(|(key, _)| key == name) {
        headers.push((name.to_owned(), value));
    }
}

/// Builds move annotations and the annotated PGN.
pub fn annotate_game(
    input: &AnnotatedGameInput,
    translate: &dyn Fn(&Message) -> String,
) -> AnnotatedGame {
    let thresholds = AnnotatedThresholds::with_overrides(input.thresholds);
    let detect_sacrifices = input.sacrifices;
    let start_fen = input.start_fen.as_deref().unwrap_or(INITIAL_FEN);
    let start_position = GamePosition::from_fen_variant(start_fen, Variant::Standard).ok();
    let mut pos = start_position.clone();
    let mut move_number = start_position
        .as_ref()
        .map(|position| position.fullmoves().get())
        .unwrap_or(1);

    let best_scores: Vec<Option<i32>> = input
        .plies
        .iter()
        .map(|ply| {
            ply.lines
                .as_ref()
                .and_then(|lines| lines.first())
                .map(|line| score_to_cp(line.score))
        })
        .collect();

    let mut moves = Vec::with_capacity(input.plies.len());
    let mut counts = ClassificationCounts::default();

    for (index, ply) in input.plies.iter().enumerate() {
        let color = pos
            .as_ref()
            .map(GamePosition::turn)
            .unwrap_or(if index % 2 == 0 {
                Color::White
            } else {
                Color::Black
            });
        let best_line = ply.lines.as_ref().and_then(|lines| lines.first());
        let best_cp = best_scores[index];
        let next_best = best_scores.get(index + 1).copied().flatten();

        let mut played_score: Option<ScoreValue> = None;
        let mut played_cp: Option<i32> = None;
        if let Some(lines) = ply.lines.as_ref() {
            if let Some(matching) = lines.iter().find(|line| matches_line(line, ply)) {
                played_score = Some(matching.score);
                played_cp = Some(score_to_cp(matching.score));
            }
        }
        if played_score.is_none() {
            if let Some(score_after) = ply.score_after {
                played_score = Some(score_after.negate());
                played_cp = Some(-score_to_cp(score_after));
            } else if let Some(next_best) = next_best {
                if let Some(reply) = input
                    .plies
                    .get(index + 1)
                    .and_then(|next| next.lines.as_ref())
                    .and_then(|lines| lines.first())
                {
                    played_score = Some(reply.score.negate());
                    played_cp = Some(-next_best);
                }
            }
        }

        let cp_loss = match (best_cp, played_cp) {
            (Some(best), Some(played)) => Some(((best - played) as f64).round().max(0.0) as i32),
            _ => None,
        };

        let mut descriptor_reason: Option<crate::coach::MoveReason> = None;
        let mut leaves_piece_hanging = false;
        let mut moved_piece_worth = 0;
        let mut clear_pos = false;
        if let Some(current) = pos.as_mut() {
            if ply.san == "NULL" {
                clear_pos = true;
            } else {
                match current.parse_san(&ply.san) {
                    Ok(mv) => {
                        if let Some(descriptor) = crate::coach::try_describe_move(current, mv) {
                            descriptor_reason = Some(descriptor.reason.clone());
                            leaves_piece_hanging = descriptor.leaves_piece_hanging;
                            moved_piece_worth = piece_weight(descriptor.piece);
                        }
                        current.play_unchecked(mv);
                    }
                    Err(_) => clear_pos = true,
                }
            }
        }
        if clear_pos {
            pos = None;
        }

        let second_cp = ply
            .lines
            .as_ref()
            .and_then(|lines| lines.get(1))
            .map(|line| score_to_cp(line.score));
        let sharp = match (best_cp, second_cp) {
            (Some(best), Some(second)) => best - second >= 150,
            _ => false,
        };
        let is_best = cp_loss.is_some_and(|loss| loss <= 15);
        let sacrificial =
            detect_sacrifices && is_best && leaves_piece_hanging && moved_piece_worth >= 3;
        let classification = classify(cp_loss, is_best, sharp, sacrificial, thresholds);
        let nag = classification.nag();
        let mut nags: Vec<u16> = ply.nags.clone();
        nags.sort_unstable();
        nags.dedup();
        if let Some(nag) = nag {
            if !nags.contains(&nag) {
                nags.push(nag);
            }
        }
        let eval_before = best_line.map(|line| to_white_score(line.score, color));
        let eval_after = played_score.map(|score| to_white_score(score, color));
        let best_san = best_line.and_then(|line| line.first_san().map(str::to_owned));
        let comment = build_comment(
            classification,
            best_san.as_deref(),
            &ply.san,
            eval_before,
            eval_after,
            cp_loss,
            thresholds.inaccuracy,
            descriptor_reason.as_ref(),
            ply.comment.as_deref(),
        );
        let move_record = AnnotatedMove {
            index,
            move_number,
            color,
            san: ply.san.clone(),
            best_san,
            classification,
            nag,
            nags,
            cp_loss,
            eval_before,
            eval_after,
            critical: cp_loss.is_some_and(|loss| loss >= thresholds.critical),
            comment,
        };
        counts.increment(classification);
        moves.push(move_record);
        if color.is_black() {
            move_number += 1;
        }
    }

    let critical_indices = moves
        .iter()
        .filter(|mv| mv.critical)
        .map(|mv| mv.index)
        .collect();
    let pgn = to_annotated_pgn(input, &moves, translate);
    AnnotatedGame {
        moves,
        critical_indices,
        counts,
        pgn,
    }
}

/// `toAnnotatedPgn`: renders headers, SAN/NAGs, and `[%eval]`/comment tags.
pub fn to_annotated_pgn(
    input: &AnnotatedGameInput,
    moves: &[AnnotatedMove],
    translate: &dyn Fn(&Message) -> String,
) -> String {
    let mut headers = input.headers.clone();
    let result = headers
        .iter()
        .find(|(key, _)| key == "Result")
        .map(|(_, value)| value.clone())
        .unwrap_or_else(|| "*".to_owned());
    set_header(&mut headers, "Result", result.clone());
    if let Some(start_fen) = input.start_fen.as_deref() {
        if !start_fen.is_empty() && start_fen != INITIAL_FEN {
            ensure_header(&mut headers, "SetUp", "1".to_owned());
            ensure_header(&mut headers, "FEN", start_fen.to_owned());
        }
    }

    // perf: pre-size and write tokens directly to avoid an intermediate Vec<String>.
    let mut pgn = String::with_capacity(headers.len() * 24 + moves.len() * 12 + 16);
    for (tag, value) in &headers {
        pgn.push('[');
        pgn.push_str(tag);
        pgn.push_str(" \"");
        pgn.push_str(&escape_header(value));
        pgn.push_str("\"]\n");
    }
    pgn.push('\n');

    let mut wrote_token = false;
    for mv in moves {
        if mv.color.is_white() {
            if wrote_token {
                pgn.push(' ');
            }
            use std::fmt::Write as _;
            let _ = write!(pgn, "{}.", mv.move_number);
            wrote_token = true;
        } else if mv.index == 0 {
            if wrote_token {
                pgn.push(' ');
            }
            use std::fmt::Write as _;
            let _ = write!(pgn, "{}...", mv.move_number);
            wrote_token = true;
        }
        if wrote_token {
            pgn.push(' ');
        }
        pgn.push_str(&mv.san);
        wrote_token = true;
        for nag in &mv.nags {
            pgn.push(' ');
            use std::fmt::Write as _;
            let _ = write!(pgn, "${nag}");
        }
        let comment_text = mv.comment_text(translate);
        let tag = if comment_text.contains("[%eval") {
            None
        } else {
            eval_tag(mv.eval_after)
        };
        let body = escape_comment(&comment_text);
        if tag.is_some() || !body.is_empty() {
            pgn.push_str(" {");
            if let Some(tag) = tag {
                pgn.push_str(tag);
                if !body.is_empty() {
                    pgn.push(' ');
                }
            }
            if !body.is_empty() {
                pgn.push_str(&body);
            }
            pgn.push('}');
        }
    }

    if wrote_token {
        pgn.push(' ');
        pgn.push_str(&result);
    }
    pgn.trim().to_owned()
}

/// Convenience wrapper building a tree's PGN into `AnnotatedGameInput` plies,
/// matching how `GameReport.tsx` calls `annotateGame`.
pub fn annotated_input_from_tree(
    tree: &chess_core::GameTree,
    report_lines: Option<&[Vec<EngineLine>]>,
) -> AnnotatedGameInput {
    let mainline = tree.mainline();
    let headers = tree.headers.clone();
    let start_fen = tree.fen(chess_core::GameTree::ROOT);
    let mut plies = Vec::with_capacity(mainline.len());
    for (index, node_id) in mainline.iter().copied().enumerate() {
        let node = tree.node(node_id);
        let uci = node.mv.map(|mv| tree.uci(mv));
        let annotations = &node.nags;
        let mut nags: Vec<u16> = annotations.iter().map(|&nag| u16::from(nag)).collect();
        nags.retain(|nag| *nag != 0);
        plies.push(AnnotatedPly {
            san: node.san.to_string(),
            uci,
            lines: report_lines
                .and_then(|all| all.get(index))
                .map(|lines| lines.to_vec()),
            score_after: crate::annotation_compat::node_score(node),
            comment: if node.comment.is_empty() {
                None
            } else {
                Some(node.comment.to_string())
            },
            nags,
        });
    }
    AnnotatedGameInput {
        headers,
        start_fen: if start_fen == INITIAL_FEN {
            None
        } else {
            Some(start_fen)
        },
        plies,
        thresholds: None,
        sacrifices: true,
    }
}

/// `autoAnalysis.ts::AnnotationInput` and `MoveAnnotation` (per-move engine
/// annotations for notation).
#[derive(Clone, Debug)]
pub struct NotationAnnotationInput<'a> {
    pub ply: u32,
    pub id: Option<&'a str>,
    pub played_san: &'a str,
    pub played_uci: Option<&'a str>,
    pub fen: Option<&'a str>,
    pub color: Option<Color>,
    pub lines: Option<&'a [EngineLine]>,
    pub reply_lines: Option<&'a [EngineLine]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MoveAnnotationKind {
    Better,
    Mistake,
    Blunder,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MovesAnnotation {
    pub id: Option<String>,
    pub ply: u32,
    pub played_san: String,
    pub best_san: String,
    pub best_score: i32,
    pub played_score: i32,
    pub delta_cp: i32,
    pub kind: MoveAnnotationKind,
    pub accuracy: f64,
    pub win_chance_before: f64,
    pub win_chance_after: f64,
    pub estimated_elo: i32,
    pub classification: Option<crate::lucas::MoveClass>,
    pub elo_factor: i32,
    pub wdl: Option<[i32; 3]>,
    pub indices: Option<crate::lucas::AnalysisIndices>,
}

const DEFAULT_IMPROVEMENT_CP: i32 = 50;
const DEFAULT_MISTAKE_CP: i32 = 100;
const DEFAULT_BLUNDER_CP: i32 = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnnotationThresholds {
    pub improvement_threshold: Option<i32>,
    pub mistake_threshold: Option<i32>,
    pub blunder_threshold: Option<i32>,
}

fn played_score_of(input: &NotationAnnotationInput<'_>) -> Option<ScoreValue> {
    let lines = input.lines.unwrap_or(&[]);
    let line = lines.iter().find(|item| {
        (input.played_uci.is_some()
            && item.first_uci().is_some_and(|first| {
                !first.is_empty()
                    && !input.played_uci.unwrap_or("").is_empty()
                    && prefix4(first) == prefix4(input.played_uci.unwrap_or(""))
            }))
            || (item.first_san() == Some(input.played_san) && !input.played_san.is_empty())
    });
    if let Some(line) = line {
        return Some(line.score);
    }
    input.reply_lines.and_then(|lines| lines.first()).map(|reply| reply.score.negate())
}

/// `computeMoveAnnotations` from `autoAnalysis.ts`.
pub fn compute_move_annotations(
    entries: &[NotationAnnotationInput<'_>],
    thresholds: AnnotationThresholds,
) -> Vec<MovesAnnotation> {
    let improvement = thresholds.improvement_threshold.unwrap_or(DEFAULT_IMPROVEMENT_CP);
    let mistake = thresholds.mistake_threshold.unwrap_or(DEFAULT_MISTAKE_CP);
    let blunder = thresholds.blunder_threshold.unwrap_or(DEFAULT_BLUNDER_CP);

    let mut by_key: std::collections::BTreeMap<String, MovesAnnotation> =
        std::collections::BTreeMap::new();
    for entry in entries {
        let Some(best_line) = entry.lines.and_then(|lines| lines.first()) else {
            continue;
        };
        let Some(played_value) = played_score_of(entry) else {
            continue;
        };
        let best_score = score_to_cp(best_line.score);
        let played_score = score_to_cp(played_value);
        let delta_cp = (best_score - played_score).max(0);
        if delta_cp < improvement {
            continue;
        }
        let best_info = crate::lucas::eval_info(best_line.score);
        let played_info = crate::lucas::eval_info(played_value);
        let dif = crate::lucas::evaluate_dif(best_info, played_info);
        let classification = crate::lucas::classify_gap(dif);
        let line_scores: Vec<ScoreValue> = entry
            .lines
            .unwrap_or(&[])
            .iter()
            .map(|line| line.score)
            .collect();
        let annotation = MovesAnnotation {
            id: entry.id.map(str::to_owned),
            ply: entry.ply,
            played_san: entry.played_san.to_owned(),
            best_san: best_line.first_san().unwrap_or("").to_owned(),
            best_score,
            played_score,
            delta_cp,
            kind: if delta_cp >= blunder {
                MoveAnnotationKind::Blunder
            } else if delta_cp >= mistake {
                MoveAnnotationKind::Mistake
            } else {
                MoveAnnotationKind::Better
            },
            accuracy: crate::score::move_accuracy(f64::from(best_score), f64::from(played_score)),
            win_chance_before: crate::score::get_win_chance(f64::from(best_score)),
            win_chance_after: crate::score::get_win_chance(f64::from(played_score)),
            estimated_elo: crate::lucas::move_elo(dif),
            classification,
            elo_factor: crate::lucas::elo_factor(classification),
            wdl: entry.fen.map(|fen| {
                crate::lucas::cp_to_wdl(
                    f64::from(played_info.cp),
                    played_info.mate,
                    fen,
                )
            }),
            indices: entry.fen.map(|fen| {
                crate::lucas::analysis_indices(
                    fen,
                    entry.color.map_or(true, |color| color.is_white()),
                    &line_scores,
                )
            }),
        };
        let key = entry
            .id
            .map(str::to_owned)
            .unwrap_or_else(|| entry.ply.to_string());
        match by_key.get(&key) {
            Some(previous) if previous.delta_cp >= annotation.delta_cp => {}
            _ => {
                by_key.insert(key, annotation);
            }
        }
    }
    let mut out: Vec<MovesAnnotation> = by_key.into_values().collect();
    out.sort_by_key(|annotation| annotation.ply);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::EngineLine;
    use crate::score::ScoreValue;

    fn line(cp: i32, uci: &str, san: &str) -> EngineLine {
        EngineLine {
            score: ScoreValue::Cp(cp),
            uci_moves: vec![uci.to_owned()],
            san_moves: vec![san.to_owned()],
            ..EngineLine::default()
        }
    }

    fn english(message: &Message) -> String {
        match message.key.as_str() {
            "Coach.Comment.BrilliantSacrifice" => "Brilliant sacrifice.".into(),
            "Coach.Comment.GoodMove" => "Good move.".into(),
            "Coach.Comment.Inaccuracy" => "Inaccuracy.".into(),
            "Coach.Comment.Mistake" => "Mistake.".into(),
            "Coach.Comment.Blunder" => "Blunder.".into(),
            "Coach.Comment.BestWas" => {
                format!("Best was {}.", message.params.get("best").cloned().unwrap_or_default())
            }
            "Coach.Comment.EvalChange" => format!(
                "Eval {} → {}.",
                message.params.get("before").cloned().unwrap_or_default(),
                message.params.get("after").cloned().unwrap_or_default()
            ),
            "Coach.Comment.Loss" => format!(
                "{} ({}).",
                message.params.get("score").cloned().unwrap_or_default(),
                message.params.get("pawns").cloned().unwrap_or_default()
            ),
            _ => format!("{} {:?}", message.key, message.params),
        }
    }

    fn losing_ply(loss: i32, san: &str, uci: &str) -> AnnotatedPly {
        AnnotatedPly {
            san: san.into(),
            uci: Some(uci.into()),
            lines: Some(vec![line(100, "g1f3", "Nf3"), line(100 - loss, uci, san)]),
            ..AnnotatedPly::default()
        }
    }

    #[test]
    fn classifies_thresholds_and_sets_nags() {
        for (loss, expected, nag) in [
            (49, MoveClassification::Ok, None),
            (50, MoveClassification::Inaccuracy, Some(6)),
            (99, MoveClassification::Inaccuracy, Some(6)),
            (100, MoveClassification::Mistake, Some(2)),
            (199, MoveClassification::Mistake, Some(2)),
            (200, MoveClassification::Blunder, Some(4)),
        ] {
            let input = AnnotatedGameInput {
                plies: vec![losing_ply(loss, "e4", "e2e4")],
                ..AnnotatedGameInput::default()
            };
            let game = annotate_game(&input, &english);
            assert_eq!(game.moves[0].classification, expected);
            assert_eq!(game.moves[0].nag, nag);
            assert_eq!(game.moves[0].cp_loss, Some(loss));
        }
    }

    #[test]
    fn good_move_needs_a_best_move_in_a_sharp_position() {
        let sharp = annotate_game(
            &AnnotatedGameInput {
                plies: vec![AnnotatedPly {
                    san: "e4".into(),
                    uci: Some("e2e4".into()),
                    lines: Some(vec![line(200, "e2e4", "e4"), line(0, "d2d4", "d4")]),
                    ..AnnotatedPly::default()
                }],
                ..AnnotatedGameInput::default()
            },
            &english,
        );
        assert_eq!(sharp.moves[0].classification, MoveClassification::Good);
        assert_eq!(sharp.moves[0].nag, Some(1));
        assert!(sharp.pgn.contains("$1"));

        let quiet = annotate_game(
            &AnnotatedGameInput {
                plies: vec![AnnotatedPly {
                    san: "e4".into(),
                    uci: Some("e2e4".into()),
                    lines: Some(vec![line(30, "e2e4", "e4"), line(0, "d2d4", "d4")]),
                    ..AnnotatedPly::default()
                }],
                ..AnnotatedGameInput::default()
            },
            &english,
        );
        assert_eq!(quiet.moves[0].classification, MoveClassification::Best);
        assert_eq!(quiet.moves[0].nag, None);
    }

    #[test]
    fn hanging_piece_offered_by_best_move_is_brilliant() {
        let game = annotate_game(
            &AnnotatedGameInput {
                start_fen: Some("4k3/8/8/8/8/8/4p3/K6Q w - - 0 1".into()),
                plies: vec![AnnotatedPly {
                    san: "Qd1".into(),
                    uci: Some("h1d1".into()),
                    lines: Some(vec![line(120, "h1d1", "Qd1"), line(40, "a1b1", "Kb1")]),
                    ..AnnotatedPly::default()
                }],
                ..AnnotatedGameInput::default()
            },
            &english,
        );
        assert_eq!(game.moves[0].classification, MoveClassification::Brilliant);
        assert_eq!(game.moves[0].nag, Some(3));
        assert!(game.pgn.contains("$3"));
    }

    #[test]
    fn critical_positions_are_moves_with_a_large_eval_swing() {
        let game = annotate_game(
            &AnnotatedGameInput {
                plies: vec![
                    losing_ply(149, "e4", "e2e4"),
                    losing_ply(150, "Nf3", "g1f3"),
                ],
                ..AnnotatedGameInput::default()
            },
            &english,
        );
        assert_eq!(
            game.moves.iter().map(|mv| mv.critical).collect::<Vec<_>>(),
            vec![false, true]
        );
        assert_eq!(game.critical_moves().count(), 1);
    }

    #[test]
    fn mate_sign_and_color_handling() {
        let mate = annotate_game(
            &AnnotatedGameInput {
                plies: vec![AnnotatedPly {
                    san: "e4".into(),
                    lines: Some(vec![
                        EngineLine {
                            score: ScoreValue::Mate(3),
                            uci_moves: vec!["g1f3".into()],
                            san_moves: vec!["Nf3".into()],
                            ..EngineLine::default()
                        },
                        line(-50, "e2e4", "e4"),
                    ]),
                    ..AnnotatedPly::default()
                }],
                ..AnnotatedGameInput::default()
            },
            &english,
        );
        assert_eq!(mate.moves[0].eval_before, Some(ScoreValue::Mate(3)));
        assert_eq!(mate.moves[0].classification, MoveClassification::Blunder);
        assert!(mate.pgn.contains("Eval +M3"));

        let black = annotate_game(
            &AnnotatedGameInput {
                start_fen: Some(
                    "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1".into(),
                ),
                plies: vec![AnnotatedPly {
                    san: "e5".into(),
                    uci: Some("e7e5".into()),
                    lines: Some(vec![line(50, "e7e5", "e5")]),
                    ..AnnotatedPly::default()
                }],
                ..AnnotatedGameInput::default()
            },
            &english,
        );
        assert_eq!(black.moves[0].color, Color::Black);
        assert_eq!(black.moves[0].move_number, 1);
        assert_eq!(black.moves[0].eval_before, Some(ScoreValue::Cp(-50)));
    }

    #[test]
    fn move_numbers_alternate_from_the_start() {
        let plies = ["e4", "e5", "Nf3", "Nc6"]
            .into_iter()
            .map(|san| AnnotatedPly {
                san: san.into(),
                lines: Some(vec![line(20, "a2a3", san)]),
                ..AnnotatedPly::default()
            })
            .collect();
        let game = annotate_game(
            &AnnotatedGameInput {
                plies,
                ..AnnotatedGameInput::default()
            },
            &english,
        );
        assert_eq!(
            game.moves.iter().map(|mv| mv.move_number).collect::<Vec<_>>(),
            vec![1, 1, 2, 2]
        );
        assert!(game.pgn.contains("1. e4"));
        assert!(game.pgn.contains("2. Nf3"));
    }

    #[test]
    fn headers_comments_and_escaping_are_preserved() {
        let game = annotate_game(
            &AnnotatedGameInput {
                headers: vec![
                    ("Event".into(), "Club night".into()),
                    ("White".into(), "A \"quoted\" name".into()),
                    ("Result".into(), "1-0".into()),
                ],
                plies: vec![AnnotatedPly {
                    san: "e4".into(),
                    comment: Some("notes {a}\nline [b]".into()),
                    ..AnnotatedPly::default()
                }],
                ..AnnotatedGameInput::default()
            },
            &english,
        );
        assert!(game.pgn.contains("[Event \"Club night\"]"));
        assert!(game.pgn.contains("[White \"A \\\"quoted\\\" name\"]"));
        assert!(game.pgn.contains("[Result \"1-0\"]"));
        assert!(!game.pgn.contains("{a}"));
        assert!(game.pgn.contains("notes (a) line [b]"));
        assert!(game.pgn.trim().ends_with("1-0"));
    }

    #[test]
    fn auto_annotations_read_side_to_move_and_thresholds() {
        let lines = vec![line(120, "d7d5", "d5"), line(20, "e7e5", "e5")];
        let annotations = compute_move_annotations(
            &[NotationAnnotationInput {
                ply: 10,
                id: None,
                played_san: "e5",
                played_uci: Some("e7e5"),
                fen: None,
                color: None,
                lines: Some(&lines),
                reply_lines: None,
            }],
            AnnotationThresholds::default(),
        );
        assert_eq!(annotations.len(), 1);
        assert_eq!(annotations[0].delta_cp, 100);
        assert_eq!(annotations[0].kind, MoveAnnotationKind::Mistake);
        assert_eq!(annotations[0].best_san, "d5");

        let missed_mate = compute_move_annotations(
            &[NotationAnnotationInput {
                ply: 20,
                id: None,
                played_san: "a3",
                played_uci: Some("a2a3"),
                fen: None,
                color: None,
                lines: Some(&[
                    EngineLine {
                        score: ScoreValue::Mate(3),
                        uci_moves: vec!["d8h4".into()],
                        san_moves: vec!["Qh4#".into()],
                        ..EngineLine::default()
                    },
                    line(50, "a2a3", "a3"),
                ]),
                reply_lines: None,
            }],
            AnnotationThresholds::default(),
        );
        assert_eq!(missed_mate[0].kind, MoveAnnotationKind::Blunder);
        assert!(missed_mate[0].delta_cp > 9000);
        assert_eq!(format_annotation_score(35), "+0.35");
        assert!(estimate_move_elo(100, 100) == 3300);
    }
}
