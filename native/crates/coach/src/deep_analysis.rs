//! Pure helpers from v0.3.3 `DeepAnalysisModal.tsx` and the backend
//! `deep_analyze` queue/budget rules in `src-tauri/src/chess.rs`.
//!
//! The supervisor/process orchestration remains external I/O; options,
//! budgets, go-mode derivation, merging, cache keys, steering and row
//! backpropagation are pure.

use chess_core::Variant;
use serde::{Deserialize, Serialize};

use crate::engines::rules_from_variant;
use crate::model::{EngineLine, EngineOption, GoMode};
use crate::score::{format_score, ScoreValue};

pub const MAX_DEEP_NODES: usize = 2_000;
pub const MAX_DEEP_VARIATION_LENGTH: u8 = 12;
pub const MAX_EVAL_WINDOW_CP: u32 = 5_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DeepAnalysisOptions {
    pub branch_factors: Vec<u8>,
    pub branch_side: String,
    pub variation_length: u8,
    pub eval_window_cp: u32,
    pub cut_bad_lines: bool,
    pub search_mode: String,
    pub total_time_minutes: u32,
    pub time_seconds: u32,
    pub depth_moves: u32,
    pub root_extra_time_seconds: u32,
    pub root_extra_depth_moves: u32,
    pub ignore_paths: Vec<String>,
    pub force_expand_paths: Vec<String>,
}

impl Default for DeepAnalysisOptions {
    fn default() -> Self {
        Self {
            branch_factors: vec![5, 3, 2, 1],
            branch_side: "both".into(),
            variation_length: 6,
            eval_window_cp: 80,
            cut_bad_lines: false,
            search_mode: "time".into(),
            total_time_minutes: 480,
            time_seconds: 300,
            depth_moves: 11,
            root_extra_time_seconds: 0,
            root_extra_depth_moves: 0,
            ignore_paths: Vec::new(),
            force_expand_paths: Vec::new(),
        }
    }
}

impl DeepAnalysisOptions {
    /// `deep_analyze` option validation.
    pub fn is_valid(&self) -> bool {
        self.branch_factors.len() >= 4
            && self.variation_length > 0
            && self.variation_length <= MAX_DEEP_VARIATION_LENGTH
            && self.eval_window_cp <= MAX_EVAL_WINDOW_CP
    }

    /// Dry-run override from `run()`: depth 1, one position, one branch.
    pub fn dry_run(&self) -> Self {
        Self {
            search_mode: "depth".into(),
            depth_moves: 1,
            total_time_minutes: 1,
            time_seconds: 1,
            root_extra_time_seconds: 0,
            root_extra_depth_moves: 0,
            variation_length: 1,
            branch_factors: vec![1, 1, 1, 1],
            ignore_paths: Vec::new(),
            force_expand_paths: Vec::new(),
            ..self.clone()
        }
    }

    /// Effective options for a run with live steering sets.
    pub fn with_steering(&self, ignore: &[String], force: &[String]) -> Self {
        Self {
            ignore_paths: ignore.to_vec(),
            force_expand_paths: force.to_vec(),
            ..self.clone()
        }
    }

    pub fn branch_factor(&self, ply: u8, turn: chess_core::Color) -> usize {
        let side_can_branch = match self.branch_side.as_str() {
            "white" => turn.is_white(),
            "black" => turn.is_black(),
            _ => true,
        };
        if !side_can_branch {
            return 1;
        }
        usize::from(
            self.branch_factors
                .get(usize::from(ply.min(3)))
                .copied()
                .unwrap_or(1)
                .clamp(1, 10),
        )
    }

    /// `deep_node_budget`/`estimatedPositions`: hard cap 2000.
    pub fn node_budget(&self) -> usize {
        let mut frontier = 1usize;
        let mut total = 1usize;
        for ply in 0..usize::from(self.variation_length.min(MAX_DEEP_VARIATION_LENGTH)) {
            frontier = frontier.saturating_mul(usize::from(
                self.branch_factors
                    .get(ply.min(3))
                    .copied()
                    .unwrap_or(1)
                    .clamp(1, 10),
            ));
            total = total.saturating_add(frontier);
            if total >= MAX_DEEP_NODES {
                return MAX_DEEP_NODES;
            }
        }
        total.max(1)
    }

    /// `deep_go_mode` from the backend.
    pub fn go_mode(&self, ply: u8, budget: usize) -> GoMode {
        match self.search_mode.as_str() {
            "totalTime" => {
                let total_ms = u64::from(self.total_time_minutes.max(1)) * 60_000;
                let per_position = (total_ms / budget.max(1) as u64).clamp(50, u64::from(u32::MAX));
                let root_extra = if ply == 0 {
                    u64::from(self.root_extra_time_seconds) * 1_000
                } else {
                    0
                };
                GoMode::Time(
                    per_position
                        .saturating_add(root_extra)
                        .min(u64::from(u32::MAX)) as u32,
                )
            }
            "depth" => {
                let moves = self.depth_moves.max(1)
                    + if ply == 0 {
                        self.root_extra_depth_moves
                    } else {
                        0
                    };
                GoMode::Depth(moves.saturating_mul(2))
            }
            _ => {
                let seconds = self.time_seconds.max(1)
                    + if ply == 0 {
                        self.root_extra_time_seconds
                    } else {
                        0
                    };
                GoMode::Time(seconds.saturating_mul(1_000))
            }
        }
    }
}

/// `cacheKey(fen, moves, variant)`.
pub fn deep_cache_key(fen: &str, moves: &[String], variant: Option<&str>) -> String {
    format!(
        "{}|{}|{}",
        variant.unwrap_or("standard"),
        fen,
        moves.join(" ")
    )
}

/// UCI options prepared by `DeepAnalysisModal` for dry run and real runs:
/// engine settings (non-null values), `Threads`/`Hash` overridden case
/// insensitively, and `UCI_Variant` replaced or appended for non-chess rules.
pub fn prepare_deep_uci_options(
    settings: Option<&[EngineOption]>,
    variant: Option<&str>,
    threads: u32,
    hash_mb: u32,
) -> Vec<EngineOption> {
    let mut options: Vec<EngineOption> = settings
        .unwrap_or(&[])
        .iter()
        .cloned()
        .collect();
    for (name, value) in [("Threads", threads), ("Hash", hash_mb)] {
        let replacement = EngineOption::new(name, value.to_string());
        if let Some(index) = options
            .iter()
            .position(|option| option.name_matches(name))
        {
            options[index] = replacement;
        } else {
            options.push(replacement);
        }
    }
    let rules = rules_from_variant(variant);
    let rules_value = rules.uci_variant();
    let variant_option = EngineOption::new("UCI_Variant", rules_value);
    if let Some(index) = options
        .iter()
        .position(|option| option.name_matches("uci_variant"))
    {
        options[index] = variant_option;
    } else if rules_value != "chess" {
        options.push(variant_option);
    }
    options
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepAnalysisNode {
    pub path: Vec<String>,
    pub ply: u8,
    pub best: Vec<EngineLine>,
    pub cut_lines: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepAnalysisResult {
    pub nodes: Vec<DeepAnalysisNode>,
    pub truncated: bool,
}

/// `mergeNodes`: streamed and final nodes for the same path collapse, later
/// wins; existing order is preserved.
pub fn merge_deep_nodes(
    base: Vec<DeepAnalysisNode>,
    incoming: Vec<DeepAnalysisNode>,
) -> Vec<DeepAnalysisNode> {
    let mut merged = base;
    for node in incoming {
        let key = node.path.join(" ");
        if let Some(existing) = merged
            .iter_mut()
            .find(|existing| existing.path.join(" ") == key)
        {
            *existing = node;
        } else {
            merged.push(node);
        }
    }
    merged
}

/// `formatCp` in `DeepAnalysisModal`.
pub fn format_deep_cp(value: Option<i32>) -> String {
    let Some(value) = value else {
        return "—".to_owned();
    };
    if value.abs() >= 100_000 {
        return (if value > 0 { "#" } else { "-#" }).to_owned();
    }
    format!(
        "{}{:.2}",
        if value > 0 { "+" } else { "" },
        f64::from(value) / 100.0
    )
}

/// `scoreToCp` in `DeepAnalysisModal`: mate folds to ±100000 (mate 0 is a loss).
pub fn deep_score_to_cp(score: ScoreValue) -> i32 {
    match score {
        ScoreValue::Cp(value) => value,
        ScoreValue::Mate(value) => {
            if value > 0 {
                100_000
            } else {
                -100_000
            }
        }
        ScoreValue::Dtz(value) => {
            if value > 0 {
                100_000
            } else {
                -100_000
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeepTreeRow {
    pub key: String,
    pub depth: usize,
    /// `None` means the root row (translated `DeepAnalysis.Root` by the UI).
    pub move_label: Option<String>,
    pub engine_cp: Option<i32>,
    pub line_cp: Option<i32>,
}

/// `treeRows`: minimax backpropagation over result nodes and sibling ordering.
pub fn deep_tree_rows(nodes: &[DeepAnalysisNode]) -> Vec<DeepTreeRow> {
    let mut own = std::collections::BTreeMap::<String, i32>::new();
    let mut ply = std::collections::BTreeMap::<String, u8>::new();
    let mut children = std::collections::BTreeMap::<String, Vec<String>>::new();
    for node in nodes {
        let key = node.path.join(" ");
        ply.insert(key.clone(), node.ply);
        if let Some(best) = node.best.first() {
            own.insert(key.clone(), deep_score_to_cp(best.score));
        }
        if node.path.is_empty() {
            continue;
        }
        let parent = node.path[..node.path.len() - 1].join(" ");
        children.entry(parent).or_default().push(key);
    }
    let mut lines = std::collections::BTreeMap::<String, i32>::new();
    fn line_value(
        key: &str,
        own: &std::collections::BTreeMap<String, i32>,
        ply: &std::collections::BTreeMap<String, u8>,
        children: &std::collections::BTreeMap<String, Vec<String>>,
        lines: &mut std::collections::BTreeMap<String, i32>,
    ) -> Option<i32> {
        if let Some(known) = lines.get(key) {
            return Some(*known);
        }
        let child_values: Vec<i32> = children
            .get(key)
            .map(|keys| {
                keys.iter()
                    .filter_map(|child| line_value(child, own, ply, children, lines))
                    .collect()
            })
            .unwrap_or_default();
        let value = if child_values.is_empty() {
            own.get(key).copied()
        } else if ply.get(key).copied().unwrap_or(0) % 2 == 0 {
            child_values.into_iter().max()
        } else {
            child_values.into_iter().min()
        };
        if let Some(value) = value {
            lines.insert(key.to_owned(), value);
        }
        value
    }
    let mut rows = Vec::new();
    fn walk(
        key: &str,
        own: &std::collections::BTreeMap<String, i32>,
        ply: &std::collections::BTreeMap<String, u8>,
        children: &std::collections::BTreeMap<String, Vec<String>>,
        lines: &mut std::collections::BTreeMap<String, i32>,
        rows: &mut Vec<DeepTreeRow>,
    ) {
        rows.push(DeepTreeRow {
            key: key.to_owned(),
            depth: if key.is_empty() {
                0
            } else {
                key.split(' ').count()
            },
            move_label: key.split(' ').last().filter(|s| !s.is_empty()).map(str::to_owned),
            engine_cp: own.get(key).copied(),
            line_cp: line_value(key, own, ply, children, lines),
        });
        let mut child_keys = children.get(key).cloned().unwrap_or_default();
        child_keys.sort_by(|a, b| {
            let av = line_value(a, own, ply, children, lines).unwrap_or(-1_000_000_000);
            let bv = line_value(b, own, ply, children, lines).unwrap_or(-1_000_000_000);
            bv.cmp(&av)
        });
        for child in child_keys {
            walk(&child, own, ply, children, lines, rows);
        }
    }
    walk("", &own, &ply, &children, &mut lines, &mut rows);
    rows
}

/// Format the notation-panel mirror line for one node line.
pub fn deep_line_text(path: &[String], line: &EngineLine) -> String {
    let prefix = if path.is_empty() {
        String::new()
    } else {
        format!("{} · ", path.join(" "))
    };
    format!(
        "{prefix}{} d{} {}",
        format_score(line.score),
        line.depth,
        line.san_moves.join(" ")
    )
}

/// `deepAnalysisLinesAtom` content derived from results (bounded to 12 nodes
/// and 3 lines, matching the mirror effect).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeepMirrorLine {
    pub text: String,
    pub moves: Vec<String>,
}

pub fn deep_mirror_lines(nodes: &[DeepAnalysisNode]) -> Vec<DeepMirrorLine> {
    let mut out = Vec::new();
    for node in nodes.iter().take(12) {
        for line in node.best.iter().take(3) {
            let mut moves = node.path.clone();
            moves.extend(line.san_moves.iter().cloned());
            out.push(DeepMirrorLine {
                text: deep_line_text(&node.path, line),
                moves,
            });
        }
    }
    out
}

/// Auto-inserted notation lines from a finished run (first line of every node).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeepInsertLine {
    pub moves: Vec<String>,
    pub score: ScoreValue,
    pub comment_engine: String,
    pub comment_depth: u32,
}

impl DeepInsertLine {
    pub fn comment(&self) -> String {
        format!("{} · d{}", self.comment_engine, self.comment_depth)
    }
}

pub fn deep_insert_lines(engine: &str, nodes: &[DeepAnalysisNode]) -> Vec<DeepInsertLine> {
    nodes
        .iter()
        .filter_map(|node| {
            let line = node.best.first()?;
            let mut moves = node.path.clone();
            moves.extend(line.san_moves.iter().cloned());
            Some(DeepInsertLine {
                moves,
                score: line.score,
                comment_engine: engine.to_owned(),
                comment_depth: line.depth,
            })
        })
        .collect()
}

/// `deep_branch_factor` decision for a child line in the backend queue:
/// returns `(keep, cut_lines_increment)` after applying the eval window.
pub fn deep_child_allowed(
    options: &DeepAnalysisOptions,
    force_expand: bool,
    best_score_cp: Option<i32>,
    candidate_score_cp: Option<i32>,
    turn_white: bool,
) -> bool {
    if !options.cut_bad_lines || force_expand {
        return true;
    }
    let (Some(best), Some(candidate)) = (best_score_cp, candidate_score_cp) else {
        return true;
    };
    let loss = if turn_white {
        best.saturating_sub(candidate)
    } else {
        candidate.saturating_sub(best)
    };
    loss <= options.eval_window_cp as i32
}

/// Best score centipawn mapping from the backend (`Mate` folds to ±100000,
/// mate 0 to 0).
pub fn deep_best_score_cp(score: ScoreValue) -> i32 {
    match score {
        ScoreValue::Cp(value) => value,
        ScoreValue::Mate(value) => {
            100_000 * value.signum()
        }
        ScoreValue::Dtz(value) => value,
    }
}

/// Variant rules string used in deep analysis options (`None`/standard ->
/// `"chess"`).
pub fn deep_rules_option_value(variant: Option<&str>) -> &'static str {
    let rules: Variant = rules_from_variant(variant);
    rules.uci_variant()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::ScoreValue;

    fn line(cp: i32, san: &str) -> EngineLine {
        EngineLine {
            score: ScoreValue::Cp(cp),
            uci_moves: Vec::new(),
            san_moves: vec![san.into()],
            depth: 12,
            ..EngineLine::default()
        }
    }

    #[test]
    fn options_defaults_validation_budget_and_go_modes() {
        let options = DeepAnalysisOptions::default();
        assert!(options.is_valid());
        assert_eq!(options.node_budget(), 141);
        assert_eq!(
            options.go_mode(0, 100),
            GoMode::Time(300_000 + 0)
        );
        assert_eq!(options.branch_factor(0, chess_core::Color::White), 5);
        assert_eq!(options.branch_factor(5, chess_core::Color::White), 1);

        let mut depth = options.clone();
        depth.search_mode = "depth".into();
        depth.depth_moves = 3;
        depth.root_extra_depth_moves = 1;
        assert_eq!(depth.go_mode(0, 100), GoMode::Depth(8));
        assert_eq!(depth.go_mode(1, 100), GoMode::Depth(6));

        let mut total = options.clone();
        total.search_mode = "totalTime".into();
        total.total_time_minutes = 10;
        total.root_extra_time_seconds = 2;
        assert_eq!(total.go_mode(0, 100), GoMode::Time(6000 + 2000));
        assert_eq!(total.go_mode(1, 100), GoMode::Time(6000));

        let mut side = options.clone();
        side.branch_side = "white".into();
        assert_eq!(side.branch_factor(0, chess_core::Color::Black), 1);
        assert_eq!(side.branch_factor(0, chess_core::Color::White), 5);

        let mut invalid = options.clone();
        invalid.variation_length = 13;
        assert!(!invalid.is_valid());
        invalid.variation_length = 6;
        invalid.eval_window_cp = 5001;
        assert!(!invalid.is_valid());
        invalid.eval_window_cp = 80;
        invalid.branch_factors = vec![1, 2, 3];
        assert!(!invalid.is_valid());

        let dry = options.dry_run();
        assert_eq!(dry.search_mode, "depth");
        assert_eq!(dry.branch_factors, vec![1, 1, 1, 1]);
        assert_eq!(dry.node_budget(), 2);
    }

    #[test]
    fn uci_options_merge_cache_and_formatting() {
        let settings = vec![
            EngineOption::new("threads", "1"),
            EngineOption::new("Hash", "32"),
            EngineOption::new("UCI_Variant", "chess"),
            EngineOption::new("Contempt", "0"),
        ];
        let options = prepare_deep_uci_options(Some(&settings), Some("Antichess"), 4, 256);
        assert_eq!(
            options,
            vec![
                EngineOption::new("Threads", "4"),
                EngineOption::new("Hash", "256"),
                EngineOption::new("UCI_Variant", "antichess"),
                EngineOption::new("Contempt", "0"),
            ]
        );
        let options = prepare_deep_uci_options(Some(&[EngineOption::new("Hash", "32")]), None, 2, 64);
        assert_eq!(
            options,
            vec![
                EngineOption::new("Hash", "64"),
                EngineOption::new("Threads", "2")
            ]
        );
        assert_eq!(deep_cache_key("fen", &["e2e4".into()], None), "standard|fen|e2e4");
        assert_eq!(format_deep_cp(None), "—");
        assert_eq!(format_deep_cp(Some(35)), "+0.35");
        assert_eq!(format_deep_cp(Some(-35)), "-0.35");
        assert_eq!(format_deep_cp(Some(0)), "0.00");
        assert_eq!(format_deep_cp(Some(100_000)), "#");
        assert_eq!(format_deep_cp(Some(-100_000)), "-#");
        assert_eq!(deep_score_to_cp(ScoreValue::Mate(0)), -100_000);
        assert_eq!(deep_score_to_cp(ScoreValue::Mate(3)), 100_000);
        assert_eq!(deep_best_score_cp(ScoreValue::Mate(0)), 0);
        assert_eq!(deep_rules_option_value(Some("Chess960")), "chess");
    }

    #[test]
    fn node_merge_tree_rows_mirror_and_insert() {
        let base = vec![
            DeepAnalysisNode {
                path: vec![],
                ply: 0,
                best: vec![line(20, "e4")],
                cut_lines: 0,
            },
            DeepAnalysisNode {
                path: vec!["e4".into()],
                ply: 1,
                best: vec![line(10, "e5")],
                cut_lines: 0,
            },
        ];
        let incoming = vec![DeepAnalysisNode {
            path: vec!["e4".into()],
            ply: 1,
            best: vec![line(15, "e5")],
            cut_lines: 1,
        }];
        let merged = merge_deep_nodes(base, incoming);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[1].cut_lines, 1);
        assert_eq!(merged[1].best[0].score, ScoreValue::Cp(15));

        let nodes = vec![
            DeepAnalysisNode {
                path: vec![],
                ply: 0,
                best: vec![line(20, "e4")],
                cut_lines: 0,
            },
            DeepAnalysisNode {
                path: vec!["e4".into()],
                ply: 1,
                best: vec![line(-10, "e5")],
                cut_lines: 0,
            },
            DeepAnalysisNode {
                path: vec!["d4".into()],
                ply: 1,
                best: vec![line(5, "d5")],
                cut_lines: 0,
            },
        ];
        let rows = deep_tree_rows(&nodes);
        // White root uses max of children; children sorted by line value desc.
        assert_eq!(rows[0].key, "");
        assert_eq!(rows[0].move_label, None);
        assert_eq!(rows[0].engine_cp, Some(20));
        assert_eq!(rows[0].line_cp, Some(5));
        assert_eq!(rows[1].key, "d4");
        assert_eq!(rows[2].key, "e4");

        let mirror = deep_mirror_lines(&nodes[1..]);
        assert!(mirror[0].text.contains("12"));
        assert_eq!(mirror[0].moves, vec!["e4", "e5"]);
        let inserts = deep_insert_lines("Stockfish", &nodes);
        assert_eq!(inserts.len(), 3);
        assert_eq!(inserts[0].comment(), "Stockfish · d12");
        assert_eq!(inserts[0].moves, vec!["e4"]);

        let options = DeepAnalysisOptions {
            cut_bad_lines: true,
            eval_window_cp: 80,
            ..DeepAnalysisOptions::default()
        };
        assert!(!deep_child_allowed(&options, false, Some(100), Some(19), true));
        assert!(deep_child_allowed(&options, true, Some(100), Some(20), true));
        assert!(deep_child_allowed(&options, false, Some(100), Some(20), false));
    }
}
