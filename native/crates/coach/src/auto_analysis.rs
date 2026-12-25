//! Pure parts of v0.3.3 `src/utils/autoAnalysis.ts` and
//! `src/components/boards/AutoAnalysisController.tsx`.

use std::collections::BTreeMap;

use chess_core::{Color, GameTree, NodeId};

use crate::annotated_pgn::{
    AnnotationThresholds, MovesAnnotation, NotationAnnotationInput, compute_move_annotations,
};
use crate::model::EngineLine;

pub const AUTO_ANALYSIS_ENABLED_KEY: &str = "wb-auto-analysis";
pub const AUTO_MULTIPV: u16 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotationMoveEntry {
    pub id: String,
    pub path: Vec<usize>,
    pub ply: u32,
    pub played_san: String,
    pub played_uci: Option<String>,
    pub fen: Option<String>,
    pub color: Option<Color>,
    pub moves_before: Vec<String>,
    pub moves_after: Vec<String>,
}

// perf: append decimal index without per-node temporary strings.
fn push_usize(buf: &mut String, mut n: usize) {
    let mut tmp = [0u8; 20];
    let mut i = tmp.len();
    if n == 0 {
        buf.push('0');
        return;
    }
    while n > 0 {
        i -= 1;
        tmp[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    // SAFETY-free: digits are valid UTF-8.
    if let Ok(s) = std::str::from_utf8(&tmp[i..]) {
        buf.push_str(s);
    }
}

fn walk_notation(
    tree: &GameTree,
    node_id: NodeId,
    path: &mut Vec<usize>,
    moves_after: &mut Vec<String>,
    id_buf: &mut String,
    out: &mut Vec<NotationMoveEntry>,
) {
    let node = tree.node(node_id);
    if node_id != GameTree::ROOT
        && !node.san.is_empty()
        && node.san.as_ref() != "NULL"
    {
        // perf: moves_after is the running root->node UCI line maintained by DFS.
        if moves_after.len() == path.len() {
            let parent_id = node.parent.unwrap_or(GameTree::ROOT);
            let parent = tree.node(parent_id);
            let played_uci = moves_after.last().cloned();
            let moves_before = if moves_after.is_empty() {
                Vec::new()
            } else {
                moves_after[..moves_after.len() - 1].to_vec()
            };
            out.push(NotationMoveEntry {
                id: id_buf.clone(),
                path: path.clone(),
                ply: node.ply,
                played_san: node.san.to_string(),
                played_uci,
                fen: Some(parent.pos.to_fen()),
                color: Some(if node.ply % 2 == 1 {
                    Color::White
                } else {
                    Color::Black
                }),
                moves_before,
                moves_after: moves_after.clone(),
            });
        }
    }
    let mut index = 0usize;
    loop {
        let child = {
            let n = tree.node(node_id);
            if index >= n.children.len() {
                break;
            }
            n.children[index]
        };
        let uci = {
            let child_node = tree.node(child);
            child_node.mv.map(|mv| tree.uci(mv))
        };
        let id_len = id_buf.len();
        if !id_buf.is_empty() {
            id_buf.push('.');
        }
        push_usize(id_buf, index);
        path.push(index);
        let pushed_uci = uci.is_some();
        if let Some(uci) = uci {
            moves_after.push(uci);
        }
        walk_notation(tree, child, path, moves_after, id_buf, out);
        if pushed_uci {
            moves_after.pop();
        }
        path.pop();
        id_buf.truncate(id_len);
        index += 1;
    }
}

/// `collectNotationMoves`: every move in the tree with its path and UCI line.
pub fn collect_notation_moves(tree: &GameTree) -> Vec<NotationMoveEntry> {
    let mut entries = Vec::new();
    let mut path = Vec::new();
    let mut moves_after = Vec::new();
    let mut id_buf = String::new();
    walk_notation(
        tree,
        GameTree::ROOT,
        &mut path,
        &mut moves_after,
        &mut id_buf,
        &mut entries,
    );
    entries
}

/// `annotateNotation`: joins tree moves with engine lines keyed
/// `${rootFen}:${moves}` and returns annotations by node id.
pub fn annotate_notation<F>(
    entries: &[NotationMoveEntry],
    root_fen: &str,
    lines_at: F,
    thresholds: AnnotationThresholds,
) -> BTreeMap<String, MovesAnnotation>
where
    F: Fn(&str) -> Option<Vec<EngineLine>>,
{
    let mut fetched: Vec<(Option<Vec<EngineLine>>, Option<Vec<EngineLine>>)> =
        Vec::with_capacity(entries.len());
    for entry in entries {
        let before_key = format!("{root_fen}:{}", entry.moves_before.join(","));
        let after_key = format!("{root_fen}:{}", entry.moves_after.join(","));
        fetched.push((lines_at(&before_key), lines_at(&after_key)));
    }
    let inputs: Vec<NotationAnnotationInput<'_>> = entries
        .iter()
        .zip(fetched.iter())
        .map(|(entry, (before, after))| NotationAnnotationInput {
            ply: entry.ply,
            id: Some(entry.id.as_str()),
            played_san: &entry.played_san,
            played_uci: entry.played_uci.as_deref(),
            fen: entry.fen.as_deref(),
            color: entry.color,
            lines: before.as_deref(),
            reply_lines: after.as_deref(),
        })
        .collect();
    let annotations = compute_move_annotations(&inputs, thresholds);
    annotations
        .into_iter()
        .map(|annotation| {
            let key = annotation
                .id
                .clone()
                .unwrap_or_else(|| annotation.ply.to_string());
            (key, annotation)
        })
        .collect()
}

/// `autoAnalysisActiveFamily` / auto-analysis setup flags from the controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoAnalysisFlags {
    pub should_run: bool,
    pub can_annotate: bool,
}

pub fn auto_analysis_flags(
    enabled: bool,
    position_setup_active: bool,
    game_over: bool,
    has_kibitzer: bool,
    has_tab: bool,
) -> AutoAnalysisFlags {
    let should_run = enabled
        && !position_setup_active
        && !game_over
        && has_kibitzer
        && has_tab;
    let can_annotate = enabled
        && !position_setup_active
        && has_kibitzer
        && has_tab;
    AutoAnalysisFlags {
        should_run,
        can_annotate,
    }
}

/// `autoAnalysisNeededAtom`: enabled auto analysis on an analysis tab whose
/// active flag is set.
pub fn auto_analysis_needed(
    tab_type: &str,
    enabled: bool,
    active: bool,
) -> bool {
    tab_type == "analysis" && enabled && active
}

fn multipv_value(settings: &[crate::model::EngineOption]) -> Option<f64> {
    let raw = settings
        .iter()
        .find(|option| option.name_matches("multipv"))
        .map(|option| option.value.as_str())
        .unwrap_or("1");
    raw.trim().parse::<f64>().ok().filter(|value| value.is_finite())
}

/// Controller effect: raise MultiPV to at least 3 when below it.
pub fn should_raise_auto_multipv(settings: &[crate::model::EngineOption]) -> bool {
    multipv_value(settings).is_none_or(|current| current < f64::from(AUTO_MULTIPV))
}

/// Cleanup effect: restore the previous settings only while the user has not
/// changed MultiPV away from the auto value.
pub fn restore_auto_multipv_settings(
    latest: &[crate::model::EngineOption],
    previous: &[crate::model::EngineOption],
) -> Vec<crate::model::EngineOption> {
    if multipv_value(latest) == Some(f64::from(AUTO_MULTIPV)) {
        previous.to_vec()
    } else {
        latest.to_vec()
    }
}

/// Apply the controller's MultiPV override to a settings list.
pub fn with_auto_multipv(
    settings: &[crate::model::EngineOption],
) -> Vec<crate::model::EngineOption> {
    let mut next: Vec<crate::model::EngineOption> = settings
        .iter()
        .filter(|option| !option.name_matches("multipv"))
        .cloned()
        .collect();
    next.push(crate::model::EngineOption::new(
        "MultiPV",
        AUTO_MULTIPV.to_string(),
    ));
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::EngineOption;
    use crate::score::ScoreValue;

    fn cp(value: i32) -> ScoreValue {
        ScoreValue::Cp(value)
    }

    fn line(value: i32, uci: &str, san: &str) -> EngineLine {
        EngineLine {
            score: cp(value),
            uci_moves: vec![uci.into()],
            san_moves: vec![san.into()],
            ..EngineLine::default()
        }
    }

    #[test]
    fn collect_notation_walks_tree_with_uci_lines() {
        let mut tree = GameTree::new();
        let e4 = tree.add_san(GameTree::ROOT, "e4").unwrap();
        let _ = tree.add_san(e4, "e5").unwrap();
        let entries = collect_notation_moves(&tree);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, "0");
        assert_eq!(entries[0].path, vec![0]);
        assert_eq!(entries[0].ply, 1);
        assert_eq!(entries[0].played_san, "e4");
        assert_eq!(entries[0].played_uci.as_deref(), Some("e2e4"));
        assert_eq!(entries[0].moves_before, Vec::<String>::new());
        assert_eq!(entries[0].moves_after, vec!["e2e4"]);
        assert_eq!(entries[1].id, "0.0");
        assert_eq!(entries[1].moves_before, vec!["e2e4"]);
        assert_eq!(entries[1].moves_after, vec!["e2e4", "e7e5"]);
    }

    #[test]
    fn annotate_notation_looks_lines_up_by_key_and_ply() {
        let entries = vec![NotationMoveEntry {
            id: "0".into(),
            path: vec![0],
            ply: 1,
            played_san: "e4".into(),
            played_uci: Some("e2e4".into()),
            fen: None,
            color: Some(Color::White),
            moves_before: vec![],
            moves_after: vec!["e2e4".into()],
        }];
        let annotations = annotate_notation(
            &entries,
            "start",
            |key| match key {
                "start:" => Some(vec![line(100, "d2d4", "d4"), line(0, "e2e4", "e4")]),
                _ => None,
            },
            AnnotationThresholds::default(),
        );
        let annotation = annotations.get("0").unwrap();
        assert_eq!(annotation.ply, 1);
        assert_eq!(annotation.delta_cp, 100);
        assert_eq!(annotation.kind, crate::annotated_pgn::MoveAnnotationKind::Mistake);
    }

    #[test]
    fn auto_analysis_flags_and_multipv_helpers() {
        let flags = auto_analysis_flags(true, false, false, true, true);
        assert!(flags.should_run && flags.can_annotate);
        let flags = auto_analysis_flags(true, false, true, true, true);
        assert!(!flags.should_run && flags.can_annotate);
        assert!(!auto_analysis_flags(true, false, false, false, true).can_annotate);
        assert!(auto_analysis_needed("analysis", true, true));
        assert!(!auto_analysis_needed("play", true, true));
        assert!(!auto_analysis_needed("analysis", false, true));

        let settings = vec![EngineOption::new("MultiPV", "1")];
        assert!(should_raise_auto_multipv(&settings));
        let raised = with_auto_multipv(&settings);
        assert_eq!(raised.last().unwrap().value, "3");
        assert!(!should_raise_auto_multipv(&raised));
        assert_eq!(restore_auto_multipv_settings(&raised, &settings), settings);
        let changed = vec![EngineOption::new("MultiPV", "4")];
        assert_eq!(restore_auto_multipv_settings(&changed, &settings), changed);
    }
}
