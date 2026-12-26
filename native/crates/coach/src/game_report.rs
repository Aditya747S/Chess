//! Lucas-style game analysis report ported from v0.3.3
//! `src/utils/gameAnalysisReport.ts`.
//!
//! Inputs are the game tree/PGN main line plus per-position engine lines. The
//! engine lines for `GameReport` are **White-relative** (like the backend's
//! `BestMoves`). [`GameReportBuilder`] folds one ply at a time and keeps only
//! compact per-ply records plus aggregate sums; it never retains PVs.

use chess_core::{Color, GameTree};
use serde::{Deserialize, Serialize};

use crate::annotation_compat::{node_score, QualityAnnotations};
use crate::lucas::{
    analysis_indices, classify_gap, cp_to_wdl, elo_factor, eval_info, evaluate_dif, index_level,
    lucas_accuracy, move_elo, position_phase, AnalysisIndices, GamePhase, IndexLevel, MoveClass,
};
use crate::model::EngineLine;
use crate::score::{
    get_accuracy, get_cp_loss, resolve_mate_score, score_to_cp, ScoreValue,
};

pub const SUMMARY_LABELS: [&str; 9] = [
    "Report.Summary.Brilliant",
    "Report.Summary.Great",
    "Report.Summary.Best",
    "Report.Summary.Interesting",
    "Report.Summary.Playable",
    "Report.Summary.Dubious",
    "Report.Summary.Mistake",
    "Report.Summary.Blunder",
    "Board.Analysis.NotAnalysed",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SummaryGroup {
    Brilliant,
    Great,
    Best,
    Interesting,
    Playable,
    Dubious,
    Mistake,
    Blunder,
    NotAnalyzed,
}

impl SummaryGroup {
    pub const ALL: [Self; 9] = [
        Self::Brilliant,
        Self::Great,
        Self::Best,
        Self::Interesting,
        Self::Playable,
        Self::Dubious,
        Self::Mistake,
        Self::Blunder,
        Self::NotAnalyzed,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Brilliant => "brilliant",
            Self::Great => "great",
            Self::Best => "best",
            Self::Interesting => "interesting",
            Self::Playable => "playable",
            Self::Dubious => "dubious",
            Self::Mistake => "mistake",
            Self::Blunder => "blunder",
            Self::NotAnalyzed => "notAnalyzed",
        }
    }

    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::Brilliant => SUMMARY_LABELS[0],
            Self::Great => SUMMARY_LABELS[1],
            Self::Best => SUMMARY_LABELS[2],
            Self::Interesting => SUMMARY_LABELS[3],
            Self::Playable => SUMMARY_LABELS[4],
            Self::Dubious => SUMMARY_LABELS[5],
            Self::Mistake => SUMMARY_LABELS[6],
            Self::Blunder => SUMMARY_LABELS[7],
            Self::NotAnalyzed => SUMMARY_LABELS[8],
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Brilliant => 0,
            Self::Great => 1,
            Self::Best => 2,
            Self::Interesting => 3,
            Self::Playable => 4,
            Self::Dubious => 5,
            Self::Mistake => 6,
            Self::Blunder => 7,
            Self::NotAnalyzed => 8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameReportMove {
    pub index: usize,
    pub move_number: u32,
    #[serde(with = "crate::model::color_serde")]
    pub color: Color,
    pub san: String,
    pub uci: String,
    pub phase: GamePhase,
    pub best_san: Option<String>,
    pub best_uci: Option<String>,
    /// Evaluation after the move, from White's perspective.
    pub eval_after: Option<ScoreValue>,
    /// Difference in pawns/mate from the mover's perspective.
    pub diff_text: String,
    pub diff_cp: Option<i32>,
    pub accuracy: Option<f64>,
    pub elo: Option<i32>,
    pub elo_avg: Option<i32>,
    pub elo_factor: i32,
    pub classification: Option<MoveClass>,
    pub group: SummaryGroup,
    pub wdl: Option<[i32; 3]>,
    pub indices: Option<AnalysisIndices>,
    pub time_seconds: Option<f64>,
    pub is_analyzed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryCategory {
    pub key: String,
    pub label_key: String,
    pub white: u32,
    pub black: u32,
    pub total: u32,
    pub is_group: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IndexUnit {
    Percent,
    Pws,
}

impl IndexUnit {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Percent => "%",
            Self::Pws => "pws",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexRow {
    pub key: String,
    pub label_key: String,
    pub unit: IndexUnit,
    pub white: f64,
    pub black: f64,
    pub total: f64,
    pub white_label: Option<IndexLevel>,
    pub black_label: Option<IndexLevel>,
    pub total_label: Option<IndexLevel>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EloRow {
    pub label_key: String,
    pub white: i32,
    pub black: i32,
    pub total: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphPoint {
    pub index: usize,
    pub move_number: u32,
    #[serde(with = "crate::model::color_serde")]
    pub color: Color,
    pub label: String,
    pub white_eval_pawns: Option<f64>,
    pub lost_pawns: f64,
    pub elo: Option<i32>,
    pub elo_avg: Option<i32>,
    pub accuracy: Option<f64>,
    pub diff_text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameAnalysisReport {
    pub moves: Vec<GameReportMove>,
    pub summary: Vec<SummaryCategory>,
    pub indexes: Vec<IndexRow>,
    pub elo_rows: Vec<EloRow>,
    pub graph: Vec<GraphPoint>,
    pub analyzed_white: u32,
    pub analyzed_black: u32,
    pub analyzed_total: u32,
}

fn prefix4(text: &str) -> &str {
    text.get(..4).unwrap_or(text)
}

fn matches_move(line: &EngineLine, uci: &str, san: &str) -> bool {
    if !uci.is_empty() {
        if let Some(first) = line.first_uci() {
            if !first.is_empty() && prefix4(first) == prefix4(uci) {
                return true;
            }
        }
    }
    !san.is_empty() && line.first_san() == Some(san)
}

fn to_mover_score(score: ScoreValue, color: Color) -> ScoreValue {
    score.from_perspective(color)
}

fn format_difference(best: ScoreValue, played: ScoreValue) -> (String, i32) {
    if best.is_mate() || played.is_mate() {
        let best_mate = match best {
            ScoreValue::Mate(value) => value,
            _ => 0,
        };
        let played_mate = match played {
            ScoreValue::Mate(value) => value,
            _ => 0,
        };
        let cp = (score_to_cp(best) - score_to_cp(played)).max(0);
        if best_mate != 0 {
            if played_mate != 0 {
                let delta = -best_mate + played_mate;
                let text = if delta == 0 {
                    String::new()
                } else {
                    format!("M↓{}", delta.abs())
                };
                return (text, cp);
            }
            return (format!("M↓{}", best_mate.abs()), cp);
        }
        return ("⨠M".to_owned(), cp);
    }
    let cp = (score_to_cp(best) - score_to_cp(played)).max(0);
    let text = if cp != 0 {
        format!("{:.2}", f64::from(cp) / 100.0)
    } else {
        String::new()
    };
    (text, cp)
}

fn quality_group(
    annotations: QualityAnnotations,
    classification: Option<MoveClass>,
    dif: f64,
    is_best: bool,
) -> SummaryGroup {
    if annotations.brilliant {
        return SummaryGroup::Brilliant;
    }
    if annotations.great {
        return SummaryGroup::Great;
    }
    if annotations.interesting {
        return SummaryGroup::Interesting;
    }
    match classification {
        Some(MoveClass::Blunder) => SummaryGroup::Blunder,
        Some(MoveClass::Mistake) => SummaryGroup::Mistake,
        Some(MoveClass::Inaccuracy) => SummaryGroup::Dubious,
        None => {
            if is_best || dif <= 0.05 {
                SummaryGroup::Best
            } else {
                SummaryGroup::Playable
            }
        }
    }
}

/// One ply of report input. Engine lines are borrowed for the duration of the
/// call only; the builder clones only the compact fields the report keeps.
#[derive(Clone, Copy, Debug)]
pub struct ReportPlyInput<'a> {
    pub index: usize,
    pub move_number: u32,
    pub color: Color,
    pub san: &'a str,
    pub uci: &'a str,
    pub fen_before: &'a str,
    pub annotations: QualityAnnotations,
    pub time_seconds: Option<f64>,
    pub after_score: Option<ScoreValue>,
    /// `None` means no report lines were stored for this ply, so the fallback
    /// `previous_score` is used as a single line (matching `reportLines?.[i] ??`).
    pub lines_before: Option<&'a [EngineLine]>,
    pub previous_score: Option<ScoreValue>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct SideCount {
    white: u32,
    black: u32,
}

impl SideCount {
    fn add(&mut self, color: Color) {
        if color.is_white() {
            self.white += 1;
        } else {
            self.black += 1;
        }
    }

    fn add_counts(&mut self, other: Self) {
        self.white += other.white;
        self.black += other.black;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct EloBucket {
    sum: f64,
    weight: f64,
}

impl EloBucket {
    fn add(&mut self, elo: i32, weight: f64) {
        self.sum += f64::from(elo) * weight;
        self.weight += weight;
    }

    fn value(self) -> i32 {
        if self.weight == 0.0 {
            0
        } else {
            (self.sum / self.weight).round() as i32
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct SideElo {
    opening: EloBucket,
    middlegame: EloBucket,
    endgame: EloBucket,
    all: EloBucket,
}

impl SideElo {
    fn bucket_mut(&mut self, phase: GamePhase) -> &mut EloBucket {
        match phase {
            GamePhase::Opening => &mut self.opening,
            GamePhase::Middlegame => &mut self.middlegame,
            GamePhase::Endgame => &mut self.endgame,
        }
    }

    fn bucket(&self, phase: GamePhase) -> EloBucket {
        match phase {
            GamePhase::Opening => self.opening,
            GamePhase::Middlegame => self.middlegame,
            GamePhase::Endgame => self.endgame,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct IndexSum {
    count: u32,
    values: AnalysisIndices,
}

impl Default for IndexSum {
    fn default() -> Self {
        Self {
            count: 0,
            values: AnalysisIndices::EMPTY,
        }
    }
}

impl IndexSum {
    fn average(&self) -> AnalysisIndices {
        if self.count == 0 {
            AnalysisIndices::EMPTY
        } else {
            self.values.scale(1.0 / f64::from(self.count))
        }
    }
}

/// Streaming fold for the full game report.
///
/// Feed plies in main-line order with [`GameReportBuilder::push_ply`], then call
/// [`GameReportBuilder::finish`]. The builder retains only `GameReportMove`s,
/// `GraphPoint`s and running aggregates; per-ply PVs are never kept.
#[derive(Clone, Debug)]
pub struct GameReportBuilder {
    moves: Vec<GameReportMove>,
    graph: Vec<GraphPoint>,
    elo: [SideElo; 2],
    cumulative_elo: [EloBucket; 2],
    index_sums: [IndexSum; 2],
    lost_score: [f64; 2],
    domination: [u32; 2],
    accuracy_sum: [f64; 2],
    analyzed_white: u32,
    analyzed_black: u32,
    last_phase: GamePhase,
    seen: usize,
}

impl Default for GameReportBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl GameReportBuilder {
    pub fn new() -> Self {
        Self {
            moves: Vec::new(),
            graph: Vec::new(),
            elo: [SideElo::default(); 2],
            cumulative_elo: [EloBucket::default(); 2],
            index_sums: [IndexSum::default(); 2],
            lost_score: [0.0; 2],
            domination: [0; 2],
            accuracy_sum: [0.0; 2],
            analyzed_white: 0,
            analyzed_black: 0,
            last_phase: GamePhase::Opening,
            seen: 0,
        }
    }

    pub fn with_capacity(plies: usize) -> Self {
        let mut builder = Self::new();
        builder.moves.reserve_exact(plies);
        builder.graph.reserve_exact(plies);
        builder
    }

    fn side_index(color: Color) -> usize {
        if color.is_white() { 0 } else { 1 }
    }

    pub fn push_ply(&mut self, input: ReportPlyInput<'_>) {
        let index = input.index;
        let _ = &mut self.seen;
        self.seen += 1;

        let color = input.color;
        let side = Self::side_index(color);
        let move_number = input.move_number;
        let phase = {
            let raw = position_phase(input.fen_before);
            let phase = if raw.order() < self.last_phase.order() {
                self.last_phase
            } else {
                raw
            };
            self.last_phase = phase;
            phase
        };

        let fallback = [EngineLine {
            score: input.previous_score.unwrap_or_default(),
            ..EngineLine::default()
        }];
        let lines_before: &[EngineLine] = match input.lines_before {
            Some(lines) => lines,
            None => {
                if input.previous_score.is_some() {
                    &fallback
                } else {
                    &[]
                }
            }
        };
        let best_line = lines_before.first();
        let is_analyzed = best_line.is_some();
        let after_score = input.after_score;

        let time_seconds = input.time_seconds;
        let mut diff_text = String::new();
        let mut diff_cp = None;
        let mut accuracy = None;
        let mut elo = None;
        let mut elo_avg = None;
        let mut elo_weight = 1;
        let mut classification = None;
        let mut wdl = None;
        let mut indices = None;
        let mut group = if is_analyzed {
            SummaryGroup::Playable
        } else {
            SummaryGroup::NotAnalyzed
        };

        if let Some(best_line) = best_line {
            let played_line = lines_before
                .iter()
                .find(|line| matches_move(line, input.uci, input.san));
            let played_white = played_line.map(|line| line.score).or(after_score);
            if let Some(played_white) = played_white {
                let best_mover = to_mover_score(best_line.score, color);
                let played_mover = to_mover_score(played_white, color);
                let best_info = eval_info(best_mover);
                let played_info = eval_info(played_mover);
                let dif = evaluate_dif(best_info, played_info);
                classification = classify_gap(dif);
                let (text, cp) = format_difference(best_mover, played_mover);
                diff_text = text;
                diff_cp = Some(cp);
                let acc = lucas_accuracy(best_info, played_info);
                accuracy = Some(acc);
                let move_elo_value = move_elo(dif);
                elo = Some(move_elo_value);
                let weight = elo_factor(classification);
                elo_weight = weight;
                let is_best = (matches!(best_line.first_uci(), Some(first) if !first.is_empty())
                    && !input.uci.is_empty()
                    && prefix4(best_line.first_uci().unwrap_or("")) == prefix4(input.uci))
                    || (!input.san.is_empty() && best_line.first_san() == Some(input.san));
                group = quality_group(input.annotations, classification, dif, is_best);
                wdl = Some(cp_to_wdl(
                    f64::from(played_info.cp),
                    played_info.mate,
                    input.fen_before,
                ));
                let scores: Vec<ScoreValue> =
                    lines_before.iter().map(|line| line.score).collect();
                let computed = analysis_indices(input.fen_before, color.is_white(), &scores);
                indices = Some(computed);

                let cumulative = &mut self.cumulative_elo[side];
                cumulative.add(move_elo_value, f64::from(weight));
                elo_avg = if cumulative.weight != 0.0 {
                    Some((cumulative.sum / cumulative.weight).round() as i32)
                } else {
                    None
                };

                self.elo[side].bucket_mut(phase).add(move_elo_value, f64::from(weight));
                self.elo[side].all.add(move_elo_value, f64::from(weight));

                let lost = f64::from((best_info.cp - played_info.cp).max(0)) / 100.0;
                self.lost_score[side] += lost;
                self.accuracy_sum[side] += acc;
                if played_info.cp > 100 {
                    self.domination[side] += 1;
                } else if played_info.cp < -100 {
                    self.domination[1 - side] += 1;
                }

                let sum = &mut self.index_sums[side];
                sum.count += 1;
                sum.values.add(computed);

                let white_eval = if color.is_white() {
                    played_info.cp
                } else {
                    -played_info.cp
                };
                let label = format!(
                    "{}.{}{}",
                    move_number,
                    if color.is_white() { "" } else { ".." },
                    input.san
                );
                self.graph.push(GraphPoint {
                    index,
                    move_number,
                    color,
                    label,
                    white_eval_pawns: Some(f64::from(white_eval) / 100.0),
                    lost_pawns: lost,
                    elo: Some(move_elo_value),
                    elo_avg,
                    accuracy: Some(acc),
                    diff_text: diff_text.clone(),
                });
            }
        }

        let is_analyzed_side = is_analyzed;
        if is_analyzed {
            if color.is_white() {
                self.analyzed_white += 1;
            } else {
                self.analyzed_black += 1;
            }
        }

        self.moves.push(GameReportMove {
            index,
            move_number,
            color,
            san: input.san.to_owned(),
            uci: input.uci.to_owned(),
            phase,
            best_san: best_line.and_then(|line| line.first_san().map(str::to_owned)),
            best_uci: best_line.and_then(|line| line.first_uci().map(str::to_owned)),
            eval_after: after_score,
            diff_text,
            diff_cp,
            accuracy,
            elo,
            elo_avg,
            elo_factor: elo_weight,
            classification,
            group,
            wdl,
            indices,
            time_seconds,
            is_analyzed: is_analyzed_side,
        });
    }

    pub fn finish(self) -> GameAnalysisReport {
        let summary = summarize_moves(&self.moves);
        let white_idx = self.index_sums[0].average();
        let black_idx = self.index_sums[1].average();
        let total_idx = AnalysisIndices::half_sum(white_idx, black_idx);
        let total_count = self.index_sums[0].count + self.index_sums[1].count;
        let side_acc = |side: usize| -> f64 {
            let count = if side == 0 {
                self.analyzed_white
            } else {
                self.analyzed_black
            };
            if count == 0 {
                0.0
            } else {
                self.accuracy_sum[side] / f64::from(count)
            }
        };
        let white_acc = side_acc(0);
        let black_acc = side_acc(1);
        let total_acc = if self.analyzed_white + self.analyzed_black == 0 {
            0.0
        } else {
            (self.accuracy_sum[0] + self.accuracy_sum[1])
                / f64::from(self.analyzed_white + self.analyzed_black)
        };
        let side_lost = |side: usize| -> f64 {
            let count = if side == 0 {
                self.analyzed_white
            } else {
                self.analyzed_black
            };
            if count == 0 {
                0.0
            } else {
                self.lost_score[side] / f64::from(count)
            }
        };
        let white_lost = side_lost(0);
        let black_lost = side_lost(1);
        let pct = |count: u32, total: u32| -> f64 {
            if total == 0 {
                0.0
            } else {
                f64::from(count) * 100.0 / f64::from(total)
            }
        };

        let index_row = |key: &str,
                         label_key: &str,
                         unit: IndexUnit,
                         white: f64,
                         black: f64,
                         total: f64,
                         level: bool|
         -> IndexRow {
            IndexRow {
                key: key.to_owned(),
                label_key: label_key.to_owned(),
                unit,
                white,
                black,
                total,
                white_label: level.then(|| index_level(white)),
                black_label: level.then(|| index_level(black)),
                total_label: level.then(|| index_level(total)),
            }
        };
        let indexes = vec![
            index_row(
                "averageLost",
                "Report.Index.AverageLost",
                IndexUnit::Pws,
                white_lost,
                black_lost,
                (white_lost + black_lost) / 2.0,
                false,
            ),
            index_row(
                "domination",
                "Report.Index.Domination",
                IndexUnit::Percent,
                pct(self.domination[0], total_count),
                pct(self.domination[1], total_count),
                pct(self.domination[0] + self.domination[1], total_count),
                false,
            ),
            index_row(
                "complexity",
                "Report.Index.Complexity",
                IndexUnit::Percent,
                white_idx.complexity,
                black_idx.complexity,
                total_idx.complexity,
                true,
            ),
            index_row(
                "efficientMobility",
                "Report.Index.EfficientMobility",
                IndexUnit::Percent,
                white_idx.efficient_mobility,
                black_idx.efficient_mobility,
                total_idx.efficient_mobility,
                true,
            ),
            index_row(
                "narrowness",
                "Report.Index.Narrowness",
                IndexUnit::Percent,
                white_idx.narrowness,
                black_idx.narrowness,
                total_idx.narrowness,
                true,
            ),
            index_row(
                "piecesActivity",
                "Report.Index.PiecesActivity",
                IndexUnit::Percent,
                white_idx.pieces_activity,
                black_idx.pieces_activity,
                total_idx.pieces_activity,
                true,
            ),
            index_row(
                "exchangeTendency",
                "Report.Index.ExchangeTendency",
                IndexUnit::Percent,
                white_idx.exchange_tendency,
                black_idx.exchange_tendency,
                total_idx.exchange_tendency,
                true,
            ),
            index_row(
                "accuracy",
                "Board.Analysis.Accuracy",
                IndexUnit::Percent,
                white_acc,
                black_acc,
                total_acc,
                false,
            ),
        ];

        let bucket_value = |side: usize, phase: GamePhase| -> i32 {
            self.elo[side].bucket(phase).value()
        };
        let total_elo = |phase: GamePhase| -> i32 {
            let white = bucket_value(0, phase);
            let black = bucket_value(1, phase);
            if white == 0 && black == 0 {
                0
            } else if white == 0 {
                black
            } else if black == 0 {
                white
            } else {
                ((white + black) as f64 / 2.0).round() as i32
            }
        };
        let all_total = {
            let w = self.elo[0].all.value();
            let b = self.elo[1].all.value();
            if w == 0 && b == 0 {
                0
            } else if w == 0 {
                b
            } else if b == 0 {
                w
            } else {
                ((w + b) as f64 / 2.0).round() as i32
            }
        };
        let elo_rows = vec![
            EloRow {
                label_key: "Report.Elo.Performance".to_owned(),
                white: self.elo[0].all.value(),
                black: self.elo[1].all.value(),
                total: all_total,
            },
            EloRow {
                label_key: "Report.Phase.Opening".to_owned(),
                white: bucket_value(0, GamePhase::Opening),
                black: bucket_value(1, GamePhase::Opening),
                total: total_elo(GamePhase::Opening),
            },
            EloRow {
                label_key: "Report.Phase.Middlegame".to_owned(),
                white: bucket_value(0, GamePhase::Middlegame),
                black: bucket_value(1, GamePhase::Middlegame),
                total: total_elo(GamePhase::Middlegame),
            },
            EloRow {
                label_key: "Report.Phase.Endgame".to_owned(),
                white: bucket_value(0, GamePhase::Endgame),
                black: bucket_value(1, GamePhase::Endgame),
                total: total_elo(GamePhase::Endgame),
            },
        ];

        let analyzed_total = self.analyzed_white + self.analyzed_black;
        GameAnalysisReport {
            moves: self.moves,
            summary,
            indexes,
            elo_rows,
            graph: self.graph,
            analyzed_white: self.analyzed_white,
            analyzed_black: self.analyzed_black,
            analyzed_total,
        }
    }
}

/// Lucas GridSummary rows for a set of moves (optionally phase-filtered).
pub fn summarize_moves(moves: &[GameReportMove]) -> Vec<SummaryCategory> {
    let mut counts = [SideCount::default(); 9];
    for mv in moves {
        counts[mv.group.index()].add(mv.color);
    }
    let analyzed_white = moves
        .iter()
        .filter(|mv| mv.is_analyzed && mv.color.is_white())
        .count() as u32;
    let analyzed_black = moves
        .iter()
        .filter(|mv| mv.is_analyzed && mv.color.is_black())
        .count() as u32;
    let sum_groups = |indices: &[usize]| -> SideCount {
        let mut total = SideCount::default();
        for &index in indices {
            total.add_counts(counts[index]);
        }
        total
    };
    let row = |key: &str, label_key: &str, counts: SideCount, is_group: bool| {
        SummaryCategory {
            key: key.to_owned(),
            label_key: label_key.to_owned(),
            white: counts.white,
            black: counts.black,
            total: counts.white + counts.black,
            is_group,
        }
    };
    let good = sum_groups(&[0, 1, 2, 3, 4]);
    let bad = sum_groups(&[5, 6, 7]);
    vec![
        row("good", "Report.Summary.Good", good, true),
        row("brilliant", SUMMARY_LABELS[0], counts[0], false),
        row("great", SUMMARY_LABELS[1], counts[1], false),
        row("best", SUMMARY_LABELS[2], counts[2], false),
        row("interesting", SUMMARY_LABELS[3], counts[3], false),
        row("playable", SUMMARY_LABELS[4], counts[4], false),
        row("bad", "Report.Summary.Bad", bad, true),
        row("dubious", SUMMARY_LABELS[5], counts[5], false),
        row("mistake", SUMMARY_LABELS[6], counts[6], false),
        row("blunder", SUMMARY_LABELS[7], counts[7], false),
        row(
            "total",
            "Report.Summary.Total",
            SideCount {
                white: analyzed_white,
                black: analyzed_black,
            },
            true,
        ),
        row("notAnalyzed", SUMMARY_LABELS[8], counts[8], false),
    ]
}

/// Coarse turning-point view used by report/annotation consumers: moves that
/// lost a full pawn or more (matching the annotation module's default critical
/// threshold). v0.3.3 itself only exposes `critical` flags through
/// `annotatedPgn.ts`.
pub fn turning_points(moves: &[GameReportMove]) -> Vec<&GameReportMove> {
    moves
        .iter()
        .filter(|mv| mv.diff_cp.is_some_and(|cp| cp >= 150))
        .collect()
}

/// Builds the full report from a `GameTree` main line and per-ply lines (White
/// POV, same as v0.3.3 `reportLines`). Missing `reportLines` falls back to
/// node comment evaluations/clock just like the tree-based TS builder.
pub fn build_game_analysis_report(
    tree: &GameTree,
    report_lines: Option<&[Vec<EngineLine>]>,
) -> GameAnalysisReport {
    let mainline = tree.mainline();
    let mut builder = GameReportBuilder::with_capacity(mainline.len());
    let mut previous_id = GameTree::ROOT;
    for (index, node_id) in mainline.iter().copied().enumerate() {
        let node = tree.node(node_id);
        let parent = tree.node(previous_id);
        let color = if node.ply % 2 == 1 {
            Color::White
        } else {
            Color::Black
        };
        let move_number = node.ply.div_ceil(2);
        let uci = node.mv.map(|mv| tree.uci(mv)).unwrap_or_default();
        let time_seconds = crate::annotation_compat::move_time(&node.comment, &parent.comment);
        let current_score = node_score(node);
        let after_score = current_score.or_else(|| {
            report_lines
                .and_then(|all| all.get(index + 1))
                .and_then(|lines| lines.first())
                .map(|line| line.score)
        });
        let previous_score = node_score(parent);
        let lines_before = report_lines.and_then(|all| all.get(index)).map(Vec::as_slice);
        let annotations = QualityAnnotations::from_nags(&node.nags);
        builder.push_ply(ReportPlyInput {
            index,
            move_number,
            color,
            san: &node.san,
            uci: &uci,
            fen_before: &parent.pos.to_fen(),
            annotations,
            time_seconds,
            after_score,
            lines_before,
            previous_score,
        });
        previous_id = node_id;
    }
    builder.finish()
}

pub fn build_game_analysis_report_from_pgn(
    pgn: &str,
    report_lines: Option<&[Vec<EngineLine>]>,
) -> Result<GameAnalysisReport, chess_core::PgnError> {
    let games = chess_core::parse_pgn(pgn)?;
    let game = games.first().ok_or(chess_core::PgnError::Move {
        game: 0,
        san: String::new(),
        reason: "PGN contains no games".to_owned(),
    })?;
    Ok(build_game_analysis_report(game, report_lines))
}

/// One compact JSON/text export of a report's aggregate sections (the full
/// `moves`/`graph` arrays are included by `serde_json::to_string` on
/// [`GameAnalysisReport`] itself).
pub fn report_to_json(report: &GameAnalysisReport) -> Result<String, serde_json::Error> {
    serde_json::to_string(report)
}

/// Main-line UCI moves for a native tree (helper matching `getMainLine`).
pub fn mainline_uci(tree: &GameTree) -> Vec<String> {
    tree.mainline()
        .into_iter()
        .map(|id| {
            tree.node(id)
                .mv
                .map(|mv| tree.uci(mv))
                .unwrap_or_default()
        })
        .collect()
}

/// Basic move-quality annotation counts per side (`getGameStats`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationCounts {
    pub brilliant: u32,
    pub good: u32,
    pub interesting: u32,
    pub dubious: u32,
    pub mistake: u32,
    pub blunder: u32,
}

impl AnnotationCounts {
    fn add_nag(&mut self, nag: u8) {
        match nag {
            3 => self.brilliant += 1,
            1 => self.good += 1,
            5 => self.interesting += 1,
            6 => self.dubious += 1,
            2 => self.mistake += 1,
            4 => self.blunder += 1,
            _ => {}
        }
    }
}

/// `getGameStats(root)` from `chess.ts`, used by ReportPanel/GameReport.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameStats {
    pub total_moves: u32,
    pub evaluated_moves: u32,
    pub white_cpl: f64,
    pub black_cpl: f64,
    pub white_accuracy: f64,
    pub black_accuracy: f64,
    pub white_annotations: AnnotationCounts,
    pub black_annotations: AnnotationCounts,
}

fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.iter().sum::<f64>() / values.len() as f64
}

fn harmonic_mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let sum: f64 = values.iter().map(|value| 1.0 / value.max(1.0)).sum();
    values.len() as f64 / sum
}

/// `getGameStats`: resolves mate-zero scores from the actual position,
/// initializing an unannotated standard start with the app's +0.15 score.
pub fn get_game_stats(tree: &GameTree) -> GameStats {
    let root = tree.node(GameTree::ROOT);
    let mut white_annotations = AnnotationCounts::default();
    let mut black_annotations = AnnotationCounts::default();
    let mut total_moves = 0u32;
    let mut evaluated_moves = 0u32;
    let initial = node_score(root).or_else(|| {
        if root.pos.to_fen() == crate::annotated_pgn::INITIAL_FEN {
            Some(ScoreValue::Cp(15))
        } else {
            None
        }
    });
    let mut prev_score = initial.map(|score| resolve_mate_score(score, &root.pos.to_fen(), None));
    let mut white_cpl = Vec::new();
    let mut black_cpl = Vec::new();
    let mut white_acc = Vec::new();
    let mut black_acc = Vec::new();
    for node_id in tree.mainline() {
        let node = tree.node(node_id);
        for &nag in &node.nags {
            if node.ply % 2 == 1 {
                white_annotations.add_nag(nag);
            } else {
                black_annotations.add_nag(nag);
            }
        }
        let color = if node.ply % 2 == 1 {
            Color::White
        } else {
            Color::Black
        };
        total_moves += 1;
        let score = node_score(node).map(|score| resolve_mate_score(score, &node.pos.to_fen(), None));
        if score.is_some() {
            evaluated_moves += 1;
        }
        if let (Some(next), Some(prev)) = (score, prev_score) {
            let cp_loss = get_cp_loss(prev, next, color);
            let accuracy = get_accuracy(prev, next, color);
            if color.is_white() {
                white_cpl.push(f64::from(cp_loss));
                white_acc.push(accuracy);
            } else {
                black_cpl.push(f64::from(cp_loss));
                black_acc.push(accuracy);
            }
        }
        prev_score = score;
    }
    GameStats {
        total_moves,
        evaluated_moves,
        white_cpl: mean(&white_cpl),
        black_cpl: mean(&black_cpl),
        white_accuracy: harmonic_mean(&white_acc),
        black_accuracy: harmonic_mean(&black_acc),
        white_annotations,
        black_annotations,
    }
}

/// `MoveAnalysis` result shape returned by backend `analyze_game`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveAnalysisResult {
    pub best: Vec<EngineLine>,
    pub novelty: bool,
    pub is_sacrifice: bool,
}

/// Pure mapping from `analyzeGame` results to the per-ply `reportLines` used
/// by `GameReport`/`annotateGame`.
pub fn report_lines_from_analysis(
    analysis: &[MoveAnalysisResult],
) -> Vec<Vec<EngineLine>> {
    analysis.iter().map(|item| item.best.clone()).collect()
}

/// `getChartEvaluation` from `components/common/evalChartScore.ts`.
pub fn chart_evaluation(
    score: Option<ScoreValue>,
    fen: &str,
    has_children: bool,
    variant: Option<chess_core::Variant>,
) -> Option<f64> {
    if let Some(score) = score {
        let score = resolve_mate_score(score, fen, variant);
        let cp = match score {
            ScoreValue::Mate(0) => return None,
            ScoreValue::Mate(value) => {
                if value > 0 {
                    return Some(1.0);
                }
                return Some(-1.0);
            }
            ScoreValue::Cp(value) | ScoreValue::Dtz(value) => f64::from(value),
        };
        return Some(2.0 / (1.0 + (-0.004 * cp).exp()) - 1.0);
    }
    if !has_children {
        let variant_name = variant.map(chess_core::Variant::key);
        let Ok(pos) = crate::engines::parse_position(fen, variant_name) else {
            return None;
        };
        if pos.is_checkmate() {
            return Some(if pos.turn().is_white() { -1.0 } else { 1.0 });
        }
        if pos.is_stalemate() {
            return Some(0.0);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::EngineLine;
    use crate::score::ScoreValue;

    fn line(score: i32, uci: &str, san: &str) -> EngineLine {
        EngineLine {
            score: ScoreValue::Cp(score),
            uci_moves: vec![uci.to_owned()],
            san_moves: vec![san.to_owned()],
            ..EngineLine::default()
        }
    }

    fn game_tree() -> GameTree {
        let mut tree = GameTree::new();
        let e4 = tree.add_san(GameTree::ROOT, "e4").unwrap();
        let e5 = tree.add_san(e4, "e5").unwrap();
        let _ = e5;
        tree
    }

    #[test]
    fn builds_moves_summary_indexes_elo_and_graph() {
        let tree = game_tree();
        let report_lines = vec![
            vec![line(30, "e2e4", "e4"), line(10, "d2d4", "d4")],
            vec![line(20, "e7e5", "e5"), line(0, "c7c5", "c5")],
            vec![line(15, "g1f3", "Nf3")],
        ];
        let report = build_game_analysis_report(&tree, Some(&report_lines));
        assert_eq!(report.moves.len(), 2);
        let first = &report.moves[0];
        assert_eq!(first.san, "e4");
        assert_eq!(first.color, Color::White);
        assert_eq!(first.phase, GamePhase::Opening);
        assert_eq!(first.best_san.as_deref(), Some("e4"));
        assert_eq!(first.group, SummaryGroup::Best);
        assert_eq!(first.accuracy, Some(100.0));
        assert_eq!(first.elo, Some(3300));
        let second = &report.moves[1];
        assert_eq!(second.san, "e5");
        assert_eq!(second.color, Color::Black);
        assert_eq!(second.group, SummaryGroup::Best);
        assert_eq!(second.accuracy, Some(100.0));
        assert_eq!(second.elo, Some(3300));
        assert_eq!(report.analyzed_white, 1);
        assert_eq!(report.analyzed_black, 1);
        assert_eq!(report.graph.len(), 2);
        let accuracy = report.indexes.iter().find(|row| row.key == "accuracy").unwrap();
        assert!((accuracy.total - 100.0).abs() < 1e-9);
        assert_eq!(report.elo_rows[0].white, 3300);
        assert_eq!(report.elo_rows[0].black, 3300);
        let total = report.summary.iter().find(|row| row.key == "total").unwrap();
        assert_eq!((total.white, total.black, total.total), (1, 1, 2));
    }

    #[test]
    fn classifies_a_blunder_and_reports_the_loss() {
        let tree = game_tree();
        let report_lines = vec![
            vec![line(100, "d2d4", "d4"), line(-400, "e2e4", "e4")],
            vec![line(-400, "e7e5", "e5")],
        ];
        let report = build_game_analysis_report(&tree, Some(&report_lines));
        let mv = &report.moves[0];
        assert_eq!(mv.classification, Some(MoveClass::Blunder));
        assert_eq!(mv.group, SummaryGroup::Blunder);
        assert!(mv.accuracy.unwrap() < 50.0);
        assert!(mv.elo.unwrap() < 2000);
        assert_eq!(mv.diff_text, "5.00");
        let blunder = summarize_moves(&report.moves)
            .into_iter()
            .find(|row| row.key == "blunder")
            .unwrap();
        assert_eq!((blunder.white, blunder.total), (1, 1));
    }

    #[test]
    fn streaming_builder_matches_tree_builder_and_annotations_override() {
        let tree = game_tree();
        let report_lines = vec![
            vec![line(30, "e2e4", "e4")],
            vec![line(20, "e7e5", "e5")],
        ];
        let full = build_game_analysis_report(&tree, Some(&report_lines));

        let mut builder = GameReportBuilder::new();
        let mainline = tree.mainline();
        let parent = tree.node(GameTree::ROOT).pos.to_fen();
        let e4_fen = tree.fen(mainline[0]);
        builder.push_ply(ReportPlyInput {
            index: 0,
            move_number: 1,
            color: Color::White,
            san: "e4",
            uci: "e2e4",
            fen_before: &parent,
            annotations: QualityAnnotations::default(),
            time_seconds: None,
            after_score: None,
            lines_before: Some(&report_lines[0]),
            previous_score: None,
        });
        builder.push_ply(ReportPlyInput {
            index: 1,
            move_number: 1,
            color: Color::Black,
            san: "e5",
            uci: "e7e5",
            fen_before: &e4_fen,
            annotations: QualityAnnotations {
                brilliant: true,
                great: false,
                interesting: false,
            },
            time_seconds: None,
            after_score: None,
            lines_before: Some(&report_lines[1]),
            previous_score: None,
        });
        let streamed = builder.finish();
        assert_eq!(full.moves.len(), streamed.moves.len());
        assert_eq!(streamed.moves[1].group, SummaryGroup::Brilliant);
        assert_eq!(streamed.summary.iter().find(|r| r.key == "brilliant").unwrap().black, 1);
    }

    #[test]
    fn mate_losses_use_mate_difference_text() {
        let tree = game_tree();
        let report_lines = vec![
            vec![
                EngineLine {
                    score: ScoreValue::Mate(3),
                    uci_moves: vec!["d2d4".into()],
                    san_moves: vec!["d4".into()],
                    ..EngineLine::default()
                },
                EngineLine {
                    score: ScoreValue::Cp(50),
                    uci_moves: vec!["e2e4".into()],
                    san_moves: vec!["e4".into()],
                    ..EngineLine::default()
                },
            ],
            vec![line(50, "e7e5", "e5")],
        ];
        let report = build_game_analysis_report(&tree, Some(&report_lines));
        assert_eq!(report.moves[0].classification, Some(MoveClass::Blunder));
        assert!(report.moves[0].diff_text.starts_with("M↓") || report.moves[0].diff_text == "⨠M");
        assert!(report.moves[0].diff_cp.unwrap() > 9000);
        assert_eq!(report.moves[0].wdl, Some([128, 869, 3]));
    }

    #[test]
    fn report_serializes_and_turning_points_filter_diffs() {
        let tree = game_tree();
        let lines = vec![
            vec![line(100, "d2d4", "d4"), line(-400, "e2e4", "e4")],
            vec![line(-400, "e7e5", "e5")],
        ];
        let report = build_game_analysis_report(&tree, Some(&lines));
        assert_eq!(turning_points(&report.moves).len(), 1);
        let json = report_to_json(&report).unwrap();
        assert!(json.contains("\"group\":\"blunder\""));
    }
}
