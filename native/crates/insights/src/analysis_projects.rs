//! Deep Analysis project persistence helpers.
//!
//! The SQLite schema, migrations, backups and `AnalysisProjectStore` already
//! live in the `db` crate (`native/crates/db/src/analysis_projects.rs`) and are
//! re-exported here instead of duplicated. This module adds the
//! `DeepAnalysisModal.tsx` mapping from deep-analysis results to
//! [`StoredEvaluation`] rows and the cache key used by the modal.

use coach::deep_analysis::DeepAnalysisNode;
use coach::model::EngineLine;
use coach::score::ScoreValue;
use serde::{Deserialize, Serialize};

pub use db::analysis_projects::{
    ANALYSIS_PROJECTS_FILE, AnalysisProjectStore, ProjectSummary, StoredEvaluation,
    analysis_projects_path,
};
pub use db::DbError as AnalysisProjectError;
pub use db::Result as AnalysisProjectResult;

/// `cacheKey(fen, moves, variant)` from `DeepAnalysisModal.tsx`.
pub fn cache_key(fen: &str, moves: &[String], variant: Option<&str>) -> String {
    coach::deep_analysis::deep_cache_key(fen, moves, variant)
}

/// `scoreToCp` in `DeepAnalysisModal.tsx`: mate scores become ±100000.
pub fn score_to_cp(score: ScoreValue) -> i32 {
    match score {
        ScoreValue::Cp(value) => value,
        ScoreValue::Mate(value) => {
            if value > 0 {
                100_000
            } else {
                -100_000
            }
        }
        ScoreValue::Dtz(value) => value,
    }
}

pub fn score_type(score: ScoreValue) -> &'static str {
    match score {
        ScoreValue::Cp(_) => "cp",
        ScoreValue::Mate(_) => "mate",
        ScoreValue::Dtz(_) => "dtz",
    }
}

fn stored_evaluation(
    position_key: &str,
    fen: &str,
    engine: &str,
    node: &DeepAnalysisNode,
    line: &EngineLine,
    created_at_ms: f64,
) -> StoredEvaluation {
    let score = score_to_cp(line.score);
    let mate = match line.score {
        ScoreValue::Mate(value) => Some(value),
        _ => None,
    };
    let wdl = line.wdl.map(|values| {
        values
            .iter()
            .map(|value| ((*value).max(0)) as u32)
            .collect::<Vec<_>>()
    });
    StoredEvaluation {
        position_key: position_key.to_string(),
        fen: fen.to_string(),
        path: node.path.clone(),
        ply: node.ply as u32,
        engine: engine.to_string(),
        san_moves: line.san_moves.clone(),
        score: Some(score),
        depth: line.depth,
        created_at: created_at_ms,
        score_type: Some(score_type(line.score).to_string()),
        mate,
        wdl,
        uci_moves: line.uci_moves.clone(),
        nodes: Some(line.nodes as f64),
        nps: Some(line.nps as f64),
        seldepth: None,
        multipv: Some(line.multipv as u32),
    }
}

/// All rows `DeepAnalysisModal.appendEvaluations` stores for one engine's
/// result at a position. Every MultiPV line of every node becomes an
/// evaluation with the modal's cache key.
pub fn stored_evaluations_for_nodes(
    position_key: &str,
    fen: &str,
    engine: &str,
    nodes: &[DeepAnalysisNode],
    created_at_ms: f64,
) -> Vec<StoredEvaluation> {
    let mut out = Vec::new();
    for node in nodes {
        for line in &node.best {
            out.push(stored_evaluation(
                position_key,
                fen,
                engine,
                node,
                line,
                created_at_ms,
            ));
        }
    }
    out
}

/// Extracts node/line rows from a `DeepAnalysisResult`-shaped input.
pub fn stored_evaluations_for_result(
    fen: &str,
    moves: &[String],
    variant: Option<&str>,
    engine: &str,
    nodes: &[DeepAnalysisNode],
    created_at_ms: f64,
) -> Vec<StoredEvaluation> {
    let key = cache_key(fen, moves, variant);
    stored_evaluations_for_nodes(&key, fen, engine, nodes, created_at_ms)
}

/// Detached, serializable snapshot used for backups/exports. Mirrors the
/// persisted row fields without an open SQLite connection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisProjectExport {
    pub id: String,
    pub name: String,
    pub updated_at: f64,
    pub evaluations: Vec<StoredEvaluation>,
}

/// Applies the DeepAnalysisModal score/wdl normalization to a raw row.
pub fn normalize_stored_evaluation(mut row: StoredEvaluation) -> StoredEvaluation {
    if let Some(wdl) = row.wdl.take() {
        row.wdl = Some(wdl.into_iter().map(|value| value.max(0)).collect());
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach::deep_analysis::DeepAnalysisNode;
    use coach::model::EngineLine;

    #[test]
    fn cache_key_matches_deep_analysis() {
        assert_eq!(
            cache_key("fen", &["e2e4".into(), "e7e5".into()], None),
            "standard|fen|e2e4 e7e5"
        );
        assert_eq!(
            cache_key("fen", &[], Some("atomic")),
            "atomic|fen|"
        );
    }

    #[test]
    fn maps_deep_analysis_lines_to_stored_evaluations() {
        let nodes = vec![DeepAnalysisNode {
            path: vec!["e4".into()],
            ply: 2,
            best: vec![
                EngineLine {
                    score: ScoreValue::Cp(35),
                    uci_moves: vec!["e7e5".into()],
                    san_moves: vec!["e5".into()],
                    depth: 24,
                    multipv: 1,
                    nodes: 123456,
                    nps: 250000,
                    wdl: Some([450, 400, 150]),
                },
                EngineLine {
                    score: ScoreValue::Mate(-3),
                    uci_moves: vec!["c7c5".into()],
                    san_moves: vec!["c5".into()],
                    depth: 22,
                    multipv: 2,
                    ..EngineLine::default()
                },
            ],
            cut_lines: 0,
        }];
        let rows = stored_evaluations_for_result(
            "start-fen",
            &["e2e4".into()],
            None,
            "Stockfish 17",
            &nodes,
            1_700_000_000_000.0,
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].position_key, "standard|start-fen|e2e4");
        assert_eq!(rows[0].score, Some(35));
        assert_eq!(rows[0].score_type.as_deref(), Some("cp"));
        assert_eq!(rows[0].mate, None);
        assert_eq!(rows[0].wdl, Some(vec![450, 400, 150]));
        assert_eq!(rows[0].nodes, Some(123456.0));
        assert_eq!(rows[0].nps, Some(250000.0));
        assert_eq!(rows[0].ply, 2);
        assert_eq!(rows[1].score, Some(-100_000));
        assert_eq!(rows[1].score_type.as_deref(), Some("mate"));
        assert_eq!(rows[1].mate, Some(-3));
        assert_eq!(rows[1].seldepth, None);
    }

    #[test]
    fn store_round_trip_uses_db_crate() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ANALYSIS_PROJECTS_FILE);
        let mut store = AnalysisProjectStore::open(&path).unwrap();
        let project = store.create_project("Deep Analysis").unwrap();
        let rows = stored_evaluations_for_nodes(
            "standard|fen|",
            "fen",
            "Stockfish",
            &[DeepAnalysisNode {
                path: Vec::new(),
                ply: 0,
                best: vec![EngineLine {
                    score: ScoreValue::Cp(20),
                    uci_moves: vec!["e2e4".into()],
                    san_moves: vec!["e4".into()],
                    depth: 18,
                    multipv: 1,
                    ..EngineLine::default()
                }],
                cut_lines: 0,
            }],
            1000.0,
        );
        let summary = store.append_evaluations(&project.id, &rows).unwrap().unwrap();
        assert_eq!(summary.evaluations, 1);
        let queried = store.query_position(&project.id, "standard|fen|").unwrap();
        assert_eq!(queried.len(), 1);
        assert_eq!(queried[0].san_moves, vec!["e4"]);
        let export = AnalysisProjectExport {
            id: project.id,
            name: project.name,
            updated_at: project.updated_at,
            evaluations: queried,
        };
        let json = serde_json::to_string(&export).unwrap();
        let parsed: AnalysisProjectExport = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, export);
    }
}
