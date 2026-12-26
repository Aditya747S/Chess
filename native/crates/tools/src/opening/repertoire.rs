//! Repertoire/opening deck builders ported from `src/components/files/opening.ts`
//! and the opening FEN helper from `src/utils/tournament.ts`.

use std::collections::HashMap;

use chess_core::{GameTree, NodeId};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeckColor {
    White,
    Black,
    Both,
}

impl DeckColor {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "white" => Some(DeckColor::White),
            "black" => Some(DeckColor::Black),
            "both" => Some(DeckColor::Both),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PracticePosition {
    pub fen: String,
    pub answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<Vec<String>>,
    /// FSRS card state; kept as a JSON object so all persisted fields survive.
    pub card: Value,
}

pub fn is_answer_correct(position: &PracticePosition, san: &str) -> bool {
    if let Some(answers) = &position.answers
        && !answers.is_empty()
    {
        return answers.iter().any(|answer| answer == san);
    }
    position.answer == san
}

fn is_prefix(prefix: &[usize], path: &[usize]) -> bool {
    prefix.len() <= path.len() && prefix.iter().zip(path.iter()).all(|(a, b)| a == b)
}

struct Entry {
    node: NodeId,
    path: Vec<usize>,
}

fn collect_preorder(tree: &GameTree, node: NodeId, path: Vec<usize>, out: &mut Vec<Entry>) {
    out.push(Entry {
        node,
        path: path.clone(),
    });
    for (index, &child) in tree.node(node).children.iter().enumerate() {
        let mut child_path = path.clone();
        child_path.push(index);
        collect_preorder(tree, child, child_path, out);
    }
}

// shortcut: card starts as an empty JSON object; the caller's FSRS layer
// initializes schedule fields (matching createEmptyCard in the TS app).
fn empty_card() -> Value {
    Value::Object(serde_json::Map::new())
}

/// Builds one practice position per position with branches below `start`,
/// filtering by the side the user trains. Transpositions (same FEN) merge
/// their answers.
pub fn build_from_tree(
    tree: &GameTree,
    color: DeckColor,
    start: &[usize],
) -> Vec<PracticePosition> {
    let mut entries = Vec::new();
    collect_preorder(tree, GameTree::ROOT, Vec::new(), &mut entries);
    let mut cards: Vec<PracticePosition> = Vec::new();
    let mut by_fen: HashMap<String, usize> = HashMap::new();
    for entry in entries {
        let node = tree.node(entry.node);
        if node.children.is_empty() {
            continue;
        }
        let below_start = start.is_empty()
            || (is_prefix(start, &entry.path) && entry.path.len() > start.len());
        if !below_start {
            continue;
        }
        let side_matches = match color {
            DeckColor::Both => true,
            DeckColor::White => node.ply % 2 == 0,
            DeckColor::Black => node.ply % 2 == 1,
        };
        if !side_matches {
            continue;
        }
        let child_sans: Vec<String> = node
            .children
            .iter()
            .map(|&child| tree.node(child).san.to_string())
            .filter(|san| !san.is_empty())
            .collect();
        if child_sans.is_empty() {
            continue;
        }
        let fen = node.pos.to_fen();
        if let Some(&index) = by_fen.get(&fen) {
            let existing = &mut cards[index];
            let fallback = existing.answer.clone();
            let merged = existing.answers.get_or_insert_with(|| vec![fallback]);
            for san in child_sans {
                if !merged.contains(&san) {
                    merged.push(san);
                }
            }
            continue;
        }
        by_fen.insert(fen.clone(), cards.len());
        cards.push(PracticePosition {
            fen,
            answer: child_sans[0].clone(),
            answers: Some(child_sans),
            card: empty_card(),
        });
    }
    cards
}

pub struct SyncDeckResult {
    pub positions: Vec<PracticePosition>,
    pub added: usize,
    pub removed: usize,
}

/// Preserves existing cards and merges updated branches.
pub fn sync_deck(
    existing: &[PracticePosition],
    tree: &GameTree,
    color: DeckColor,
    start: &[usize],
) -> SyncDeckResult {
    let fresh = build_from_tree(tree, color, start);
    let existing_by_fen: HashMap<&str, &PracticePosition> = existing
        .iter()
        .map(|position| (position.fen.as_str(), position))
        .collect();
    let mut added = 0usize;
    let mut merged = Vec::with_capacity(fresh.len());
    for position in &fresh {
        if let Some(previous) = existing_by_fen.get(position.fen.as_str()) {
            merged.push(PracticePosition {
                fen: position.fen.clone(),
                answer: position.answer.clone(),
                answers: position.answers.clone(),
                card: previous.card.clone(),
            });
        } else {
            merged.push(position.clone());
            added += 1;
        }
    }
    let fresh_fens: std::collections::HashSet<&str> =
        fresh.iter().map(|position| position.fen.as_str()).collect();
    let removed = existing
        .iter()
        .filter(|position| !fresh_fens.contains(position.fen.as_str()))
        .count();
    SyncDeckResult {
        positions: merged,
        added,
        removed,
    }
}

/// `createTournamentInitialFen` opening branch: a chosen opening replaces the
/// standard start position; other variants ignore it and use their start FEN.
pub fn create_tournament_initial_fen(
    variant: chess_core::Variant,
    opening_fen: Option<&str>,
) -> String {
    if variant == chess_core::Variant::Standard
        && let Some(opening_fen) = opening_fen
    {
        return complete_opening_fen(opening_fen);
    }
    variant.start_fen()
}

/// `createTournamentInitialFen` opening branch for standard chess: completes
/// a 4-field EPD/FEN with `0 1`, keeping an already complete FEN untouched.
pub fn complete_opening_fen(opening_fen: &str) -> String {
    let fen = opening_fen.trim();
    let fields: Vec<&str> = fen.split_whitespace().collect();
    if fields.len() >= 6 {
        fen.to_owned()
    } else {
        format!("{} 0 1", fields.iter().take(4).copied().collect::<Vec<_>>().join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chess_core::GameTree;

    fn sample_tree() -> (GameTree, NodeId, NodeId, NodeId) {
        let mut tree = GameTree::new();
        let mv = tree.node(GameTree::ROOT).pos.parse_san("e4").unwrap();
        let e4 = tree.add_move(GameTree::ROOT, mv);
        let mv = tree.node(e4).pos.parse_san("e5").unwrap();
        let e5 = tree.add_move(e4, mv);
        let mv = tree.node(e5).pos.parse_san("Nf3").unwrap();
        tree.add_move(e5, mv);
        let mv = tree.node(e5).pos.parse_san("Bc4").unwrap();
        tree.add_move(e5, mv);
        let mv = tree.node(e4).pos.parse_san("c5").unwrap();
        let c5 = tree.add_move(e4, mv);
        (tree, e4, e5, c5)
    }

    #[test]
    fn builds_cards_for_colors_merges_branches_and_syncs() {
        let (tree, e4, e5, c5) = sample_tree();
        let white = build_from_tree(&tree, DeckColor::White, &[]);
        let black = build_from_tree(&tree, DeckColor::Black, &[]);
        let both = build_from_tree(&tree, DeckColor::Both, &[]);
        assert!(white.iter().any(|card| card.fen == tree.node(e5).pos.to_fen()));
        assert!(black.iter().any(|card| card.fen == tree.node(e4).pos.to_fen()));
        assert!(both.len() >= white.len() + black.len());
        let e5_fen = tree.node(e5).pos.to_fen();
        let e5_card = white.iter().find(|card| card.fen == e5_fen).unwrap();
        assert_eq!(e5_card.answers.as_ref().unwrap(), &vec!["Nf3".to_owned(), "Bc4".to_owned()]);
        assert!(is_answer_correct(e5_card, "Nf3"));
        assert!(is_answer_correct(e5_card, "Bc4"));
        assert!(!is_answer_correct(e5_card, "Qh5"));

        let initial = build_from_tree(&tree, DeckColor::Both, &[]);
        let synced = sync_deck(&initial, &tree, DeckColor::Both, &[]);
        assert_eq!(synced.added, 0);
        assert_eq!(synced.removed, 0);
        assert_eq!(synced.positions.len(), initial.len());

        let c5_fen = tree.node(c5).pos.to_fen();
        // `c5` is a leaf node in `sample_tree()` with no reply moves, so it is excluded.
        assert!(!both.iter().any(|card| card.fen == c5_fen));
        assert!(!c5_fen.is_empty());
    }

    #[test]
    fn drills_only_below_start_path() {
        let (tree, _e4, _e5, _c5) = sample_tree();
        let cards = build_from_tree(&tree, DeckColor::Black, &[0]);
        // After e4 (path [0]), black to move; only e4 itself is below? The
        // source requires item.position.length > start.length, so [0] is not
        // drilled; black replies at depth 2 are white's turn, so only e5/c5
        // have black children? In this sample e5 has white children -> black
        // positions below start are empty.
        assert!(cards.is_empty());
    }

    #[test]
    fn completes_epd_opening_fens() {
        assert_eq!(
            complete_opening_fen("r1bq1rk1/2p1bppp/p7/1p1nn3/8/1BP5/PP1P1PPP/RNBQR1K1 w - -"),
            "r1bq1rk1/2p1bppp/p7/1p1nn3/8/1BP5/PP1P1PPP/RNBQR1K1 w - - 0 1"
        );
        let complete = "r2q1rk1/2p1bppp/p1np1n2/1p6/3pP1b1/1BP1BN2/PP3PPP/RN1QR1K1 w - - 0 14";
        assert_eq!(complete_opening_fen(complete), complete);
        assert!(create_tournament_initial_fen(
            chess_core::Variant::Atomic,
            Some("r1bq1rk1/2p1bppp/p7/1p1nn3/8/1BP5/PP1P1PPP/RNBQR1K1 w - -")
        )
        .contains("rnbqkbnr"));
        assert!(create_tournament_initial_fen(chess_core::Variant::Standard, None)
            .contains("rnbqkbnr"));
    }
}
