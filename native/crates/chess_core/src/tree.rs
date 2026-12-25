//! Arena-allocated game tree with mainline, variations, comments, NAGs and a
//! navigation cursor. Portions adapted from Disservin/fast (GPL-3.0-or-later).

use std::sync::Arc;

use shakmaty::{CastlingMode, Move};

use crate::{CoreError, GamePosition, Variant};

/// Compact arena index inside a [`GameTree`].
pub type NodeId = u32;

/// One position in the game tree. `children[0]` is the main continuation.
#[derive(Clone, Debug)]
pub struct Node {
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    /// Move that led here (`None` only for the root).
    pub mv: Option<Move>,
    pub san: Arc<str>,
    pub pos: GamePosition,
    /// Ply from the start: 0 before White's first move, odd after White moves.
    pub ply: u32,
    pub comment: Arc<str>,
    pub nags: Vec<u8>,
}

/// A game: headers plus an arena-allocated tree of positions.
#[derive(Clone, Debug)]
pub struct GameTree {
    nodes: Vec<Node>,
    pub headers: Vec<(String, String)>,
    pub variant: Variant,
}

impl Default for GameTree {
    fn default() -> Self {
        Self::new()
    }
}

impl GameTree {
    pub const ROOT: NodeId = 0;

    /// New standard chess game from the initial position.
    pub fn new() -> Self {
        Self::from_position(GamePosition::start(Variant::Standard))
    }

    /// New game from `variant`'s initial position.
    pub fn from_variant(variant: Variant) -> Self {
        match variant {
            Variant::Chess960 => Self::chess960(518),
            _ => Self::from_position(GamePosition::start(variant)),
        }
    }

    /// Builds a tree rooted at `pos`.
    pub fn from_position(pos: GamePosition) -> Self {
        let variant = pos.variant();
        let ply = {
            let base = (pos.fullmoves().get() - 1) * 2;
            if pos.turn().is_black() {
                base + 1
            } else {
                base
            }
        };
        let root = Node {
            parent: None,
            children: Vec::new(),
            mv: None,
            san: Arc::from(""),
            pos,
            ply,
            comment: Arc::from(""),
            nags: Vec::new(),
        };
        let mut tree = Self {
            nodes: vec![root],
            headers: Vec::new(),
            variant,
        };
        if variant != Variant::Standard {
            tree.set_header("Variant", variant.pgn_header());
        }
        if variant == Variant::Chess960 || tree.fen(Self::ROOT) != variant.start_fen() {
            tree.set_header("SetUp", "1");
            let fen = tree.fen(Self::ROOT);
            tree.set_header("FEN", &fen);
        }
        tree
    }

    /// Builds a tree rooted at the given FEN, detecting Chess960 from castling
    /// rights and Crazyhouse/Three-check from FEN extensions.
    pub fn from_fen(fen: &str) -> Result<Self, CoreError> {
        let variant = Variant::from_fen(fen).unwrap_or_default();
        Self::from_fen_variant(fen, variant)
    }

    /// Builds a tree rooted at the given FEN with the castling/rules of `variant`.
    pub fn from_fen_variant(fen: &str, variant: Variant) -> Result<Self, CoreError> {
        let pos = GamePosition::from_fen_variant(fen, variant)?;
        let is_start = variant != Variant::Chess960 && pos.to_fen() == variant.start_fen();
        let mut tree = Self::from_position(pos);
        if variant == Variant::Chess960 || !is_start {
            tree.set_header("SetUp", "1");
            tree.set_header("FEN", fen.trim());
        }
        Ok(tree)
    }

    /// A new Chess960 game from position `number` (0–959).
    pub fn chess960(number: u16) -> Self {
        let fen = crate::chess960::start_fen(number);
        let pos = GamePosition::from_fen_variant(&fen, Variant::Chess960)
            .expect("every Chess960 start position is legal");
        let mut tree = Self::from_position(pos);
        tree.set_header("SetUp", "1");
        tree.set_header("FEN", &fen);
        tree
    }

    /// Number of nodes in the arena (including detached nodes).
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Always false; a tree has at least a root node.
    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id as usize]
    }

    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id as usize]
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn set_header(&mut self, name: &str, value: &str) {
        if let Some(entry) = self.headers.iter_mut().find(|(key, _)| key == name) {
            entry.1 = value.to_owned();
        } else {
            self.headers.push((name.to_owned(), value.to_owned()));
        }
    }

    /// Removes a header, returning its old value.
    pub fn remove_header(&mut self, name: &str) -> Option<String> {
        let index = self.headers.iter().position(|(key, _)| key == name)?;
        Some(self.headers.remove(index).1)
    }

    /// Castling notation mode of this game.
    pub fn castling_mode(&self) -> CastlingMode {
        self.nodes[Self::ROOT as usize].pos.castling_mode()
    }

    /// UCI move text in this game: Chess960 castling is king-takes-rook.
    pub fn uci(&self, mv: Move) -> String {
        shakmaty::uci::UciMove::from_move(mv, self.castling_mode()).to_string()
    }

    pub fn fen(&self, id: NodeId) -> String {
        self.node(id).pos.to_fen()
    }

    /// Plays `mv` from `parent`, reusing an existing child with the same move.
    /// The caller guarantees the move is legal in the parent's position.
    pub fn add_move(&mut self, parent: NodeId, mv: Move) -> NodeId {
        let parent_index = parent as usize;
        if let Some(&existing) = self.nodes[parent_index]
            .children
            .iter()
            .find(|&&child| self.nodes[child as usize].mv == Some(mv))
        {
            return existing;
        }
        let mut pos = self.nodes[parent_index].pos.clone();
        debug_assert!(pos.is_legal(mv), "add_move called with illegal move");
        let san = pos.play_and_san(mv);
        let id = self.nodes.len() as NodeId;
        let ply = self.nodes[parent_index].ply + 1;
        self.nodes.push(Node {
            parent: Some(parent),
            children: Vec::new(),
            mv: Some(mv),
            san: Arc::from(san),
            pos,
            ply,
            comment: Arc::from(""),
            nags: Vec::new(),
        });
        self.nodes[parent_index].children.push(id);
        id
    }

    /// Plays a SAN string from `parent`, including Crazyhouse drops.
    pub fn add_san(&mut self, parent: NodeId, san: &str) -> Result<NodeId, CoreError> {
        let mv = self.nodes[parent as usize].pos.parse_san(san)?;
        Ok(self.add_move(parent, mv))
    }

    /// Plays a UCI string from `parent`, including Crazyhouse drops.
    pub fn add_uci(&mut self, parent: NodeId, uci: &str) -> Result<NodeId, CoreError> {
        let mv = self.nodes[parent as usize].pos.parse_uci(uci)?;
        Ok(self.add_move(parent, mv))
    }

    /// Detaches `id` and everything after it. Returns the node to select next.
    pub fn delete_from(&mut self, id: NodeId) -> NodeId {
        let Some(parent) = self.nodes[id as usize].parent else {
            return id;
        };
        self.nodes[parent as usize]
            .children
            .retain(|&child| child != id);
        parent
    }

    /// Removes every sideline, preserving node ids and mainline annotations.
    /// Returns the closest surviving ancestor of the selected position.
    pub fn delete_all_sidelines(&mut self, selected: NodeId) -> NodeId {
        let mut surviving = Self::ROOT;
        for id in self.path_to(selected) {
            if self.nodes[surviving as usize].children.first() != Some(&id) {
                break;
            }
            surviving = id;
        }
        let mut current = Self::ROOT;
        loop {
            self.nodes[current as usize].children.truncate(1);
            let Some(&next) = self.nodes[current as usize].children.first() else {
                break;
            };
            current = next;
        }
        surviving
    }

    /// Moves the variation containing `id` one rank closer to the main line.
    pub fn promote(&mut self, id: NodeId) -> bool {
        let mut current = id;
        while let Some(parent) = self.nodes[current as usize].parent {
            let siblings = &mut self.nodes[parent as usize].children;
            if let Some(index) = siblings.iter().position(|&sibling| sibling == current)
                && index > 0
            {
                siblings.swap(index, index - 1);
                return true;
            }
            current = parent;
        }
        false
    }

    /// Nodes from the root (exclusive) to `id` (inclusive).
    pub fn path_to(&self, id: NodeId) -> Vec<NodeId> {
        let mut path = Vec::new();
        let mut current = id;
        while let Some(parent) = self.nodes[current as usize].parent {
            path.push(current);
            current = parent;
        }
        path.reverse();
        path
    }

    /// The main line after the root, as node ids.
    pub fn mainline(&self) -> Vec<NodeId> {
        self.line_from(Self::ROOT)
    }

    /// Follows first children from `id` (exclusive).
    pub fn line_from(&self, id: NodeId) -> Vec<NodeId> {
        let mut line = Vec::new();
        let mut current = id;
        while let Some(&next) = self.nodes[current as usize].children.first() {
            line.push(next);
            current = next;
        }
        line
    }

    /// The full line through `id`: its ancestors, then first children to the end.
    pub fn line_through(&self, id: NodeId) -> Vec<NodeId> {
        let mut line = self.path_to(id);
        line.extend(self.line_from(id));
        line
    }

    pub fn is_on_mainline(&self, id: NodeId) -> bool {
        let mut current = id;
        while let Some(parent) = self.nodes[current as usize].parent {
            if self.nodes[parent as usize].children.first() != Some(&current) {
                return false;
            }
            current = parent;
        }
        true
    }

    /// Toggles a NAG. Move-quality NAGs (1–6) are mutually exclusive.
    pub fn toggle_nag(&mut self, id: NodeId, nag: u8) {
        let nags = &mut self.nodes[id as usize].nags;
        if let Some(index) = nags.iter().position(|&existing| existing == nag) {
            nags.remove(index);
            return;
        }
        if (1..=6).contains(&nag) {
            nags.retain(|existing| !(1..=6).contains(existing));
        }
        nags.push(nag);
        nags.sort_unstable();
    }

    /// "13…Ne8" / "14.f4" label for a node, ignoring annotations.
    pub fn move_label(&self, id: NodeId) -> String {
        let node = &self.nodes[id as usize];
        crate::notation::numbered(node.ply, &node.san)
    }

    /// Cursor at the root.
    pub fn cursor(&self) -> Cursor {
        Cursor::new()
    }

    /// Positions from the root to `id`, both included.
    pub fn history(&self, id: NodeId) -> Vec<GamePosition> {
        let path = self.path_to(id);
        let mut history = Vec::with_capacity(path.len() + 1);
        history.push(self.node(Self::ROOT).pos.clone());
        history.extend(path.into_iter().map(|node| self.node(node).pos.clone()));
        history
    }

}

/// Cursor over a [`GameTree`] for keyboard/board navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    node: NodeId,
}

impl Default for Cursor {
    fn default() -> Self {
        Self::new()
    }
}

impl Cursor {
    /// Fresh cursor at the root.
    pub fn new() -> Self {
        Self {
            node: GameTree::ROOT,
        }
    }

    /// Cursor at an existing node.
    pub fn at(tree: &GameTree, node: NodeId) -> Option<Self> {
        ((node as usize) < tree.len()).then_some(Self { node })
    }

    /// Current node id.
    pub fn node(self) -> NodeId {
        self.node
    }

    /// Moves to `node` if it exists.
    pub fn goto(&mut self, tree: &GameTree, node: NodeId) -> bool {
        if (node as usize) < tree.len() {
            self.node = node;
            true
        } else {
            false
        }
    }

    /// Moves to the main continuation (first child).
    pub fn next(&mut self, tree: &GameTree) -> bool {
        let Some(&child) = tree.node(self.node).children.first() else {
            return false;
        };
        self.node = child;
        true
    }

    /// Moves to the parent position.
    pub fn prev(&mut self, tree: &GameTree) -> bool {
        let Some(parent) = tree.node(self.node).parent else {
            return false;
        };
        self.node = parent;
        true
    }

    /// Moves to child variation `index` (`0` is the main continuation).
    pub fn variation(&mut self, tree: &GameTree, index: usize) -> bool {
        let Some(&child) = tree.node(self.node).children.get(index) else {
            return false;
        };
        self.node = child;
        true
    }

    /// Moves to sibling `index` among the current node's parent's children.
    pub fn sibling(&mut self, tree: &GameTree, index: usize) -> bool {
        let Some(parent) = tree.node(self.node).parent else {
            return false;
        };
        let Some(&child) = tree.node(parent).children.get(index) else {
            return false;
        };
        self.node = child;
        true
    }

    /// Nodes from the root (exclusive) to the cursor.
    pub fn path(self, tree: &GameTree) -> Vec<NodeId> {
        tree.path_to(self.node)
    }

    /// Move label at the cursor, or `None` at the root.
    pub fn label(self, tree: &GameTree) -> Option<String> {
        if self.node == GameTree::ROOT {
            None
        } else {
            Some(tree.move_label(self.node))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use crate::{GamePosition, Variant};

    fn tree(moves: &[&str]) -> (GameTree, Vec<NodeId>) {
        let mut tree = GameTree::new();
        let mut ids = Vec::new();
        let mut current = GameTree::ROOT;
        for san in moves {
            current = tree.add_san(current, san).unwrap();
            ids.push(current);
        }
        (tree, ids)
    }

    #[test]
    fn chess960_castling_with_king_and_rook_side_by_side() {
        // King on f1 next to its rook on g1 (and on e1 for the long side).
        let fen = "bqnbrkrn/pppppppp/8/8/8/8/PPPPPPPP/BQNBRKRN w GEge - 0 1";
        let mut game = GameTree::from_fen(fen).unwrap();
        assert_eq!(game.variant, Variant::Chess960);
        assert_eq!(game.header("Variant"), Some("Chess960"));
        // Clear the squares between: knight away, then short castling.
        let n = game.add_san(GameTree::ROOT, "Ng3").unwrap();
        let reply = game.add_san(n, "Ng6").unwrap();
        let castle = game.add_san(reply, "O-O").unwrap();
        let mv = game.node(castle).mv.unwrap();
        assert_eq!(game.uci(mv), "f1g1");
        let pos = &game.node(castle).pos;
        assert_eq!(
            pos.board().piece_at(shakmaty::Square::G1).map(|p| p.role),
            Some(shakmaty::Role::King)
        );
        assert_eq!(
            pos.board().piece_at(shakmaty::Square::F1).map(|p| p.role),
            Some(shakmaty::Role::Rook)
        );
        // Engines answer castling as king-takes-rook.
        let parsed = "f1g1"
            .parse::<shakmaty::uci::UciMove>()
            .unwrap()
            .to_move(game.node(reply).pos.as_position())
            .unwrap();
        assert_eq!(parsed, mv);
    }

    #[test]
    fn chess960_castling_with_the_king_already_on_its_castled_square() {
        // King on g1 with the rook on h1: castling short moves only the rook.
        let fen = "4k3/8/8/8/8/8/8/R5KR w HA - 0 1";
        let mut game = GameTree::from_fen(fen).unwrap();
        assert_eq!(game.variant, Variant::Chess960);
        let castle = game.add_san(GameTree::ROOT, "O-O").unwrap();
        let pos = &game.node(castle).pos;
        assert_eq!(
            pos.board().piece_at(shakmaty::Square::G1).map(|p| p.role),
            Some(shakmaty::Role::King)
        );
        assert_eq!(
            pos.board().piece_at(shakmaty::Square::F1).map(|p| p.role),
            Some(shakmaty::Role::Rook)
        );
        assert_eq!(game.uci(game.node(castle).mv.unwrap()), "g1h1");
    }

    #[test]
    fn standard_games_keep_the_two_square_castling_step() {
        let (game, ids) = tree(&["e4", "e5", "Nf3", "Nc6", "Bc4", "Bc5", "O-O"]);
        assert_eq!(game.variant, Variant::Standard);
        assert_eq!(game.uci(game.node(ids[6]).mv.unwrap()), "e1g1");
        assert!(game.header("Variant").is_none());
    }

    #[test]
    fn add_move_reuses_existing_child() {
        let (mut game, ids) = tree(&["e4", "c5"]);
        assert_eq!(game.add_san(ids[0], "c5").unwrap(), ids[1]);
        assert_eq!(game.node(ids[0]).children.len(), 1);
    }

    #[test]
    fn variations_promote_and_delete() {
        let (mut game, ids) = tree(&["e4", "c5", "Nf3"]);
        let var = game.add_san(ids[0], "e5").unwrap();
        assert!(!game.is_on_mainline(var));
        assert!(game.promote(var));
        assert!(game.is_on_mainline(var));
        assert!(!game.is_on_mainline(ids[1]));
        assert_eq!(game.mainline(), vec![ids[0], var]);
        assert_eq!(game.delete_from(var), ids[0]);
        assert_eq!(game.mainline(), vec![ids[0], ids[1], ids[2]]);
    }

    #[test]
    fn promote_walks_up_from_inside_a_variation() {
        let (mut game, ids) = tree(&["e4", "c5"]);
        let var = game.add_san(ids[0], "e5").unwrap();
        let deep = game.add_san(var, "Nf3").unwrap();
        assert!(game.promote(deep));
        assert!(game.is_on_mainline(deep));
        assert!(!game.promote(deep));
    }

    #[test]
    fn delete_all_sidelines_preserves_mainline_and_selects_surviving_ancestor() {
        let (mut game, ids) = tree(&["e4", "e5", "Nf3"]);
        let alternative = game.add_san(GameTree::ROOT, "d4").unwrap();
        let variation = game.add_san(ids[0], "c5").unwrap();
        let nested = game.add_san(variation, "Nf3").unwrap();
        game.node_mut(ids[2]).comment = Arc::from("keep");
        assert_eq!(game.delete_all_sidelines(nested), ids[0]);
        assert_eq!(game.mainline(), ids);
        assert_eq!(game.node(GameTree::ROOT).children, vec![ids[0]]);
        assert_eq!(game.node(ids[0]).children, vec![ids[1]]);
        assert_eq!(&*game.node(ids[2]).comment, "keep");
        assert!(!game.node(GameTree::ROOT).children.contains(&alternative));
        assert_eq!(game.delete_all_sidelines(ids[2]), ids[2]);
    }

    #[test]
    fn quality_nags_are_exclusive_but_evaluation_nags_stack() {
        let (mut game, ids) = tree(&["e4"]);
        game.toggle_nag(ids[0], 1);
        game.toggle_nag(ids[0], 5);
        game.toggle_nag(ids[0], 10);
        assert_eq!(game.node(ids[0]).nags, vec![5, 10]);
        game.toggle_nag(ids[0], 5);
        assert_eq!(game.node(ids[0]).nags, vec![10]);
    }

    #[test]
    fn transpositions_share_a_hash() {
        let (first, a) = tree(&["Nf3", "Nf6", "Nc3"]);
        let (second, b) = tree(&["Nc3", "Nf6", "Nf3"]);
        assert_eq!(
            crate::position_hash(&first.node(a[2]).pos),
            crate::position_hash(&second.node(b[2]).pos)
        );
    }

    #[test]
    fn labels_use_move_numbers() {
        let (game, ids) = tree(&["e4", "c5"]);
        assert_eq!(game.move_label(ids[0]), "1.e4");
        assert_eq!(game.move_label(ids[1]), "1…c5");
    }

    #[test]
    fn from_fen_keeps_setup_headers() {
        let fen = "8/8/8/8/8/4k3/4p3/4K3 w - - 0 60";
        let game = GameTree::from_fen(fen).unwrap();
        assert_eq!(game.header("FEN"), Some(fen));
        assert!(GameTree::from_fen("not a fen").is_err());
    }

    #[test]
    fn cursor_navigates_mainline_and_variations() {
        let (mut game, ids) = tree(&["e4", "e5", "Nf3"]);
        let variation = game.add_san(ids[0], "c5").unwrap();
        let mut cursor = game.cursor();
        assert_eq!(cursor.node(), GameTree::ROOT);
        assert!(cursor.next(&game));
        assert_eq!(cursor.node(), ids[0]);
        assert_eq!(cursor.label(&game).as_deref(), Some("1.e4"));
        assert!(cursor.prev(&game));
        assert_eq!(cursor.node(), GameTree::ROOT);
        assert!(cursor.variation(&game, 0));
        assert_eq!(cursor.node(), ids[0]);
        // Move between sibling variations from the variation itself.
        assert!(cursor.goto(&game, variation));
        assert!(cursor.sibling(&game, 0));
        assert_eq!(cursor.node(), ids[1]);
        assert!(cursor.sibling(&game, 1));
        assert_eq!(cursor.node(), variation);
        assert_eq!(cursor.path(&game), vec![ids[0], variation]);
        assert!(cursor.prev(&game));
        assert_eq!(cursor.node(), ids[0]);
        assert!(cursor.next(&game));
        assert_eq!(cursor.node(), ids[1]);
        assert!(cursor.goto(&game, GameTree::ROOT));
        assert!(!cursor.prev(&game));
        assert!(Cursor::at(&game, 999).is_none());
    }

    #[test]
    fn every_variant_has_a_start_tree() {
        for variant in Variant::ALL {
            let mut game = GameTree::from_variant(variant);
            assert_eq!(game.variant, variant);
            let expected_header = if variant == Variant::Standard {
                None
            } else {
                Some(variant.pgn_header())
            };
            assert_eq!(game.header("Variant"), expected_header);
            assert_eq!(game.len(), 1);
            assert!(game.add_san(GameTree::ROOT, "").is_err());
            assert_eq!(game.game_end(GameTree::ROOT), None);
            let fen_header = game.header("FEN");
            let pos = match fen_header {
                Some(fen) => GamePosition::from_fen_variant(fen, variant).unwrap(),
                None => GamePosition::start(variant),
            };
            assert_eq!(pos.variant(), variant);
            assert!(!pos.legal_moves().is_empty());
        }
    }

    #[test]
    fn variant_setup_headers_round_trip() {
        let fen = "4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1";
        let game = GameTree::from_fen_variant(fen, Variant::Crazyhouse).unwrap();
        assert_eq!(game.header("Variant"), Some("Crazyhouse"));
        assert_eq!(game.header("SetUp"), Some("1"));
        assert_eq!(game.header("FEN"), Some(fen));
        let mut game = GameTree::from_fen_variant(fen, Variant::Crazyhouse).unwrap();
        let id = game.add_san(GameTree::ROOT, "Q@a1").unwrap();
        assert_eq!(&*game.node(id).san, "Q@a1");
        assert_eq!(
            game.node(id).pos.piece_at(shakmaty::Square::A1).map(|p| p.role),
            Some(shakmaty::Role::Queen)
        );
    }
}
