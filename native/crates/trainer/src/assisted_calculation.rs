//! Assisted calculation drill tree: legal candidate moves from engine lines,
//! per-move traffic-light ratings, move/drop navigation and notation export.
//! Engine search and UI rendering stay in the host.

use std::collections::BTreeMap;

use chess_core::{Color, GamePosition, Role, Square, Variant};
use serde::{Deserialize, Serialize};

pub const REASON_ENGINE_BEST: &str = "Calculation.Reason.EngineBestMove";
pub const REASON_NOT_TOP_LINE: &str = "Calculation.Reason.NotTopLine";
pub const REASON_NO_EVALUATION: &str = "Calculation.Reason.NoEvaluation";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssistedMoveRating {
    Green,
    Yellow,
    Red,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssistedHintLevel {
    #[default]
    None,
    Square,
    Move,
}

impl AssistedHintLevel {
    pub fn cycle(self) -> Self {
        match self {
            AssistedHintLevel::None => AssistedHintLevel::Square,
            AssistedHintLevel::Square => AssistedHintLevel::Move,
            AssistedHintLevel::Move => AssistedHintLevel::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssistedCalcNode {
    pub id: u32,
    pub parent_id: Option<u32>,
    pub from: String,
    pub to: String,
    pub uci: String,
    pub san: String,
    pub fen: String,
    pub legal: bool,
    pub rating: AssistedMoveRating,
    pub reason: String,
    pub children: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssistedCandidate {
    pub from: String,
    pub dest: String,
    pub san: String,
    pub rating: AssistedMoveRating,
    pub reason: String,
    pub drop_role: Option<Role>,
}

/// Engine line shape needed by the calculation tree (engine I/O stays outside).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssistedEngineLine {
    pub uci_moves: Vec<String>,
    pub san_moves: Vec<String>,
}

fn root_node(fen: &str) -> AssistedCalcNode {
    AssistedCalcNode {
        id: 0,
        parent_id: None,
        from: String::new(),
        to: String::new(),
        uci: String::new(),
        san: String::new(),
        fen: fen.to_owned(),
        legal: true,
        rating: AssistedMoveRating::Yellow,
        reason: String::new(),
        children: Vec::new(),
    }
}

fn role_from_uci_char(ch: char) -> Option<Role> {
    match ch.to_ascii_lowercase() {
        'p' => Some(Role::Pawn),
        'n' => Some(Role::Knight),
        'b' => Some(Role::Bishop),
        'r' => Some(Role::Rook),
        'q' => Some(Role::Queen),
        'k' => Some(Role::King),
        _ => None,
    }
}

fn role_uci_char(role: Role) -> char {
    match role {
        Role::Pawn => 'P',
        Role::Knight => 'N',
        Role::Bishop => 'B',
        Role::Rook => 'R',
        Role::Queen => 'Q',
        Role::King => 'K',
    }
}

pub fn rate_assisted_move(
    best_lines: &[AssistedEngineLine],
    uci: &str,
) -> (AssistedMoveRating, String) {
    let key: String = uci.chars().take(4).collect();
    let line_index = best_lines.iter().position(|line| {
        line.uci_moves
            .first()
            .is_some_and(|first| first.chars().take(4).collect::<String>() == key)
    });
    let rating = match line_index {
        Some(0) => AssistedMoveRating::Green,
        Some(_index) => AssistedMoveRating::Yellow,
        None if !best_lines.is_empty() => AssistedMoveRating::Red,
        None => AssistedMoveRating::Yellow,
    };
    let reason = if best_lines.is_empty() {
        REASON_NO_EVALUATION.to_owned()
    } else if line_index == Some(0) {
        REASON_ENGINE_BEST.to_owned()
    } else if let Some(index) = line_index {
        format!("Calculation.Reason.EngineLine:{}", index + 1)
    } else {
        REASON_NOT_TOP_LINE.to_owned()
    };
    (rating, reason)
}

pub fn assisted_candidates(best_lines: &[AssistedEngineLine]) -> Vec<AssistedCandidate> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for (index, line) in best_lines.iter().take(3).enumerate() {
        let Some(uci) = line.uci_moves.first() else {
            continue;
        };
        if uci.len() < 4 {
            continue;
        }
        let drop_role = if uci.as_bytes().get(1) == Some(&b'@') {
            uci.chars().next().and_then(role_from_uci_char)
        } else {
            None
        };
        let from = if let Some(role) = drop_role {
            format!("@{}", crate::calculation::role_name(role))
        } else {
            uci[..2].to_owned()
        };
        let dest = uci[2..4].to_owned();
        let key = format!("{from}{dest}");
        if !seen.insert(key) {
            continue;
        }
        out.push(AssistedCandidate {
            from,
            dest,
            san: line.san_moves.first().cloned().unwrap_or_else(|| uci.clone()),
            rating: if index == 0 {
                AssistedMoveRating::Green
            } else {
                AssistedMoveRating::Yellow
            },
            reason: if index == 0 {
                REASON_ENGINE_BEST.to_owned()
            } else {
                format!("Calculation.Reason.EngineLine:{}", index + 1)
            },
            drop_role,
        });
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssistedCalculationTree {
    pub start_fen: String,
    pub variant: Option<String>,
    pub nodes: BTreeMap<u32, AssistedCalcNode>,
    pub current_id: u32,
    pub next_id: u32,
}

impl AssistedCalculationTree {
    pub fn new(fen: &str, variant: Option<String>) -> Self {
        let mut nodes = BTreeMap::new();
        nodes.insert(0, root_node(fen));
        Self {
            start_fen: fen.to_owned(),
            variant,
            nodes,
            current_id: 0,
            next_id: 1,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(&self.start_fen, self.variant.clone());
    }

    pub fn current(&self) -> &AssistedCalcNode {
        self.nodes
            .get(&self.current_id)
            .or_else(|| self.nodes.get(&0))
            .expect("calculation tree always has a root node")
    }

    fn parse_fen(&self, fen: &str) -> Option<GamePosition> {
        match self.variant.as_deref().and_then(Variant::from_name) {
            Some(variant) => GamePosition::from_fen_variant(fen, variant).ok(),
            None => GamePosition::from_fen(fen).ok(),
        }
    }

    pub fn candidates(&self, best_lines: &[AssistedEngineLine]) -> Vec<AssistedCandidate> {
        assisted_candidates(best_lines)
    }

    pub fn strong_candidates(
        &self,
        best_lines: &[AssistedEngineLine],
    ) -> Vec<AssistedCandidate> {
        self.candidates(best_lines)
            .into_iter()
            .filter(|candidate| candidate.rating != AssistedMoveRating::Red)
            .collect()
    }

    pub fn unexplored_strong(
        &self,
        best_lines: &[AssistedEngineLine],
    ) -> Vec<AssistedCandidate> {
        let current = self.current();
        self.strong_candidates(best_lines)
            .into_iter()
            .filter(|candidate| {
                !current.children.iter().any(|id| {
                    self.nodes.get(id).is_some_and(|child| {
                        child.from == candidate.from && child.to == candidate.dest
                    })
                })
            })
            .collect()
    }

    pub fn hint_target(
        &self,
        best_lines: &[AssistedEngineLine],
    ) -> Option<AssistedCandidate> {
        self.unexplored_strong(best_lines)
            .into_iter()
            .next()
            .or_else(|| self.strong_candidates(best_lines).into_iter().next())
    }

    pub fn hint_squares(&self, best_lines: &[AssistedEngineLine]) -> Vec<String> {
        let mut set = std::collections::BTreeSet::new();
        for candidate in self.strong_candidates(best_lines) {
            set.insert(if candidate.drop_role.is_some() {
                candidate.dest
            } else {
                candidate.from
            });
        }
        set.into_iter().collect()
    }

    pub fn step_back(&mut self) -> bool {
        let current = self.current();
        if let Some(parent) = current.parent_id {
            self.current_id = parent;
            true
        } else {
            false
        }
    }

    pub fn step_forward(&mut self) -> bool {
        let current = self.current();
        if let Some(child) = current.children.first().copied() {
            self.current_id = child;
            true
        } else {
            false
        }
    }

    fn existing_child(&self, from: &str, to: &str) -> Option<u32> {
        self.current().children.iter().copied().find(|id| {
            self.nodes
                .get(id)
                .is_some_and(|child| child.from == from && child.to == to)
        })
    }

    fn insert_child(&mut self, node: AssistedCalcNode) -> u32 {
        let parent_id = node.parent_id.expect("child has a parent");
        let id = node.id;
        if let Some(parent) = self.nodes.get_mut(&parent_id) {
            parent.children.push(id);
        }
        self.nodes.insert(id, node);
        self.current_id = id;
        id
    }

    /// Adds a normal move from the current node, reusing an existing child.
    pub fn commit_move(
        &mut self,
        orig: &str,
        dest: &str,
        promotion: Option<Role>,
        best_lines: &[AssistedEngineLine],
    ) -> Option<u32> {
        if let Some(existing) = self.existing_child(orig, dest) {
            self.current_id = existing;
            return Some(existing);
        }
        let parent_fen = self.current().fen.clone();
        let mut pos = self.parse_fen(&parent_fen)?;
        let from_sq = orig.to_lowercase().parse::<Square>().ok()?;
        let to_sq = dest.to_lowercase().parse::<Square>().ok()?;
        let promotes = pos
            .piece_at(from_sq)
            .is_some_and(|piece| piece.role == Role::Pawn)
            && matches!(to_sq.rank().to_u32(), 0 | 7);
        let promotion = if promotes {
            promotion.unwrap_or(Role::Queen)
        } else {
            Role::Queen
        };
        let suffix = if promotes {
            match promotion {
                Role::Knight => "n",
                Role::Bishop => "b",
                Role::Rook => "r",
                _ => "q",
            }
        } else {
            ""
        };
        let move_uci = format!("{}{}{}", from_sq, to_sq, suffix);
        let mv = pos.parse_uci(&move_uci).ok()?;
        if !pos.is_legal(mv) {
            return None;
        }
        let san = pos.san(mv);
        let uci = pos.uci(mv);
        pos.play_unchecked(mv);
        let (rating, reason) = rate_assisted_move(best_lines, &format!("{orig}{dest}"));
        let id = self.next_id;
        self.next_id += 1;
        let parent_id = self.current_id;
        Some(self.insert_child(AssistedCalcNode {
            id,
            parent_id: Some(parent_id),
            from: orig.to_owned(),
            to: dest.to_owned(),
            uci,
            san,
            fen: pos.to_fen(),
            legal: true,
            rating,
            reason,
            children: Vec::new(),
        }))
    }

    /// Adds a Crazyhouse-style drop from the pocket.
    pub fn add_drop(
        &mut self,
        role: Role,
        to: &str,
        best_lines: &[AssistedEngineLine],
    ) -> Option<u32> {
        let from = format!("@{}", crate::calculation::role_name(role));
        if let Some(existing) = self.existing_child(&from, to) {
            self.current_id = existing;
            return Some(existing);
        }
        let parent_fen = self.current().fen.clone();
        let mut pos = self.parse_fen(&parent_fen)?;
        let to_sq = to.to_lowercase().parse::<Square>().ok()?;
        let move_uci = format!("{}@{}", role_uci_char(role), to_sq);
        let mv = pos.parse_uci(&move_uci).ok()?;
        if !pos.is_legal(mv) {
            return None;
        }
        let san = pos.san(mv);
        let uci = pos.uci(mv);
        pos.play_unchecked(mv);
        let (rating, reason) = rate_assisted_move(best_lines, &move_uci);
        let id = self.next_id;
        self.next_id += 1;
        let parent_id = self.current_id;
        Some(self.insert_child(AssistedCalcNode {
            id,
            parent_id: Some(parent_id),
            from,
            to: to.to_owned(),
            uci,
            san,
            fen: pos.to_fen(),
            legal: true,
            rating,
            reason,
            children: Vec::new(),
        }))
    }

    /// Path from the root to the current node, inclusive.
    pub fn current_path(&self) -> Vec<&AssistedCalcNode> {
        let mut path = Vec::new();
        let mut id = Some(self.current_id);
        while let Some(node_id) = id {
            let Some(node) = self.nodes.get(&node_id) else {
                break;
            };
            path.push(node);
            id = node.parent_id;
        }
        path.reverse();
        path
    }

    pub fn leaves(&self) -> Vec<Vec<&AssistedCalcNode>> {
        let mut leaves: Vec<u32> = self
            .nodes
            .values()
            .filter(|node| node.parent_id.is_some() && node.children.is_empty())
            .map(|node| node.id)
            .collect();
        leaves.sort_unstable();
        leaves
            .into_iter()
            .map(|leaf| {
                let mut path = Vec::new();
                let mut id = Some(leaf);
                while let Some(node_id) = id {
                    let Some(node) = self.nodes.get(&node_id) else {
                        break;
                    };
                    path.push(node);
                    id = node.parent_id;
                }
                path.reverse();
                path
            })
            .collect()
    }

    pub fn copy_line(&self) -> String {
        let start = self
            .parse_fen(&self.start_fen)
            .unwrap_or_else(|| GamePosition::start(Variant::Standard));
        let start_fullmove = start.fullmoves().get();
        let ply_offset = if start.turn() == Color::Black { 1 } else { 0 };
        let mut parts = Vec::new();
        for (index, node) in self.current_path().into_iter().enumerate() {
            if node.parent_id.is_none() {
                continue;
            }
            let move_index = index - 1;
            let ply = move_index + ply_offset;
            let move_no = start_fullmove + (ply / 2) as u32;
            if ply % 2 == 0 {
                parts.push(format!("{move_no}. {}", node.san));
            } else {
                parts.push(node.san.clone());
            }
        }
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    fn lines() -> Vec<AssistedEngineLine> {
        vec![
            AssistedEngineLine {
                uci_moves: vec!["e2e4".into()],
                san_moves: vec!["e4".into()],
            },
            AssistedEngineLine {
                uci_moves: vec!["d2d4".into()],
                san_moves: vec!["d4".into()],
            },
        ]
    }

    #[test]
    fn candidates_rate_top_and_alternate_lines() {
        let candidates = assisted_candidates(&lines());
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].san, "e4");
        assert_eq!(candidates[0].rating, AssistedMoveRating::Green);
        assert_eq!(candidates[1].rating, AssistedMoveRating::Yellow);
        let (rating, reason) = rate_assisted_move(&lines(), "a2a3");
        assert_eq!(rating, AssistedMoveRating::Red);
        assert_eq!(reason, REASON_NOT_TOP_LINE);
        let (rating, reason) = rate_assisted_move(&[], "a2a3");
        assert_eq!(rating, AssistedMoveRating::Yellow);
        assert_eq!(reason, REASON_NO_EVALUATION);
        assert_eq!(AssistedHintLevel::None.cycle(), AssistedHintLevel::Square);
        assert_eq!(AssistedHintLevel::Square.cycle(), AssistedHintLevel::Move);
        assert_eq!(AssistedHintLevel::Move.cycle(), AssistedHintLevel::None);
    }

    #[test]
    fn tree_commits_navigates_reuses_children_and_copies_line() {
        let mut tree = AssistedCalculationTree::new(START, None);
        let lines = lines();
        assert_eq!(tree.hint_squares(&lines), vec!["d2", "e2"]);
        assert_eq!(tree.hint_target(&lines).unwrap().san, "e4");
        let first = tree.commit_move("e2", "e4", None, &lines).unwrap();
        assert_eq!(first, 1);
        assert_eq!(tree.current().san, "e4");
        assert_eq!(tree.current().rating, AssistedMoveRating::Green);
        let black_lines = vec![AssistedEngineLine {
            uci_moves: vec!["e7e5".into()],
            san_moves: vec!["e5".into()],
        }];
        let second = tree.commit_move("e7", "e5", None, &black_lines).unwrap();
        assert_eq!(second, 2);
        assert_eq!(tree.copy_line(), "1. e4 e5");
        assert_eq!(tree.leaves().len(), 1);
        assert_eq!(tree.leaves()[0].len(), 3);
        assert!(tree.step_back());
        assert_eq!(tree.current_id, 1);
        assert_eq!(tree.commit_move("e7", "e5", None, &black_lines).unwrap(), 2);
        assert_eq!(tree.nodes.len(), 3);
        assert!(tree.step_back());
        assert_eq!(tree.current_id, 1);
        assert!(tree.step_forward());
        assert_eq!(tree.current_id, 2);
        assert!(tree.step_back());
        assert!(tree.step_back());
        assert!(!tree.step_back());
        assert!(tree.commit_move("d2", "d5", None, &lines).is_none());
        let third = tree.step_forward();
        assert!(third);
        tree.reset();
        assert_eq!(tree.nodes.len(), 1);
        assert_eq!(tree.current_id, 0);
    }

    #[test]
    fn copies_line_with_black_start_and_promotion() {
        let black_start = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
        let mut tree = AssistedCalculationTree::new(black_start, None);
        let lines = vec![AssistedEngineLine {
            uci_moves: vec!["e7e5".into()],
            san_moves: vec!["e5".into()],
        }];
        tree.commit_move("e7", "e5", None, &lines).unwrap();
        assert_eq!(tree.copy_line(), "e5");
        let promo_fen = "4k3/P7/8/8/8/8/8/4K3 w - - 0 1";
        let mut promo = AssistedCalculationTree::new(promo_fen, None);
        let lines = vec![AssistedEngineLine {
            uci_moves: vec!["a7a8q".into()],
            san_moves: vec!["a8=Q+".into()],
        }];
        promo.commit_move("a7", "a8", None, &lines).unwrap();
        assert_eq!(promo.current().uci, "a7a8q");
        assert_eq!(promo.current().to, "a8");
    }
}
