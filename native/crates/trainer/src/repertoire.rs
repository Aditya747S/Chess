//! Variant-aware repertoire arena: lines, transposition-aware cards, coverage,
//! gaps, drills and review submission.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use chess_core::{Color, CoreError, GamePosition, GameTree, Variant};
use serde::{Deserialize, Serialize};

use crate::review::{Attempt, PracticeMode, PracticeSession, ReviewEvent};
use crate::scheduler::{Card, Grade, Scheduler, State, Timestamp};
use crate::TrainerError;

/// Arena index of a repertoire node.
pub type RepNodeId = u32;

/// The side that owns the repertoire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    White,
    Black,
}

impl Side {
    pub const fn color(self) -> Color {
        match self {
            Side::White => Color::White,
            Side::Black => Color::Black,
        }
    }

    pub const fn is_user_turn(self, turn: Color) -> bool {
        matches!(
            (self, turn),
            (Side::White, Color::White) | (Side::Black, Color::Black)
        )
    }
}

impl From<Color> for Side {
    fn from(color: Color) -> Self {
        match color {
            Color::White => Side::White,
            Color::Black => Side::Black,
        }
    }
}

/// Exact, variant-aware position identity used for transposition lookup.
/// Move counters are ignored; board, pockets, turn, castling, en passant and
/// Three-check counters are retained.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PositionKey {
    pub variant: Variant,
    pub epd: Arc<str>,
}

impl PositionKey {
    pub fn from_position(pos: &GamePosition) -> Self {
        let fen = pos.to_fen();
        let fields: Vec<&str> = fen.split_whitespace().collect();
        // shakmaty puts pockets in field 0 and Three-check counters in field 4;
        // the final two fields are the half-move clock and full-move number.
        let keep = fields.len().saturating_sub(2);
        let epd = fields[..keep].join(" ");
        Self {
            variant: pos.variant(),
            epd: Arc::from(epd),
        }
    }

    /// Stable map-key string.
    pub fn encode(&self) -> String {
        format!("{}\x1f{}", self.variant.key(), self.epd)
    }
}

/// Clean SAN used for matching and card keys (strips check/annotation marks).
pub(crate) fn clean_san(san: &str) -> &str {
    san.trim_end_matches(['+', '#', '!', '?'])
}

/// Card key: source position plus the expected user move.
pub fn card_key(position: &PositionKey, san: &str) -> String {
    format!("{}\x1f{}", position.encode(), clean_san(san))
}

/// One node in the repertoire arena. The root holds the start position.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepNode {
    pub parent: Option<RepNodeId>,
    pub children: Vec<RepNodeId>,
    pub san: Arc<str>,
    pub uci: Arc<str>,
    pub ply: u32,
    /// Position after this node's move (the root's start position for root).
    pub position: PositionKey,
    /// Whether the repertoire owner is to move at this position.
    pub user_turn: bool,
    #[serde(default, skip_serializing_if = "arc_is_empty")]
    pub note: Arc<str>,
    /// Hand-curated tree row; when any node has one only curated rows show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<CuratedRow>,
}

/// Hand-curated tree row metadata (depth and display label).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuratedRow {
    pub depth: usize,
    pub label: String,
}

/// One displayed repertoire tree row after collapsing unbranched chains.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub depth: usize,
    pub label: String,
    pub status: RepStatus,
    pub path: Vec<Arc<str>>,
}

fn arc_is_empty(value: &Arc<str>) -> bool {
    value.is_empty()
}

/// Displayed practice status of a move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepStatus {
    Known,
    Learning,
    Due,
    New,
}

/// Whole-number repertoire coverage counts (unique positions/answers).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub known: usize,
    pub learning: usize,
    pub new: usize,
}

impl Coverage {
    pub fn total(&self) -> usize {
        self.known + self.learning + self.new
    }

    pub fn percents(&self) -> (u32, u32, u32) {
        let total = self.total().max(1) as f32;
        let pct = |count: usize| (count as f32 * 100.0 / total).round() as u32;
        (pct(self.known), pct(self.learning), pct(self.new))
    }
}

/// A due or new user move to quiz.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drill {
    /// SAN moves leading to the quizzed position (excluding the answer).
    pub path: Vec<Arc<str>>,
    pub answer: Arc<str>,
    pub answer_uci: Arc<str>,
    pub position: PositionKey,
    pub note: Arc<str>,
}

impl Drill {
    /// Transposition-shared card key.
    pub fn key(&self) -> String {
        card_key(&self.position, &self.answer)
    }
}

struct ReplayStep {
    san: Arc<str>,
    uci: Arc<str>,
    position: PositionKey,
    user_turn: bool,
}

/// A move tree for one side, with cards keyed by position and answer so
/// transpositions share scheduling state.
#[derive(Clone, Debug, Serialize)]
pub struct Repertoire {
    pub name: Arc<str>,
    pub side: Side,
    pub variant: Variant,
    pub root_fen: Arc<str>,
    pub root_ply: u32,
    nodes: Vec<RepNode>,
    cards: BTreeMap<String, Card>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<ReviewEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<PracticeSession>,
    #[serde(skip)]
    index: HashMap<PositionKey, Vec<RepNodeId>>,
    #[serde(skip)]
    positions: HashSet<PositionKey>,
}

#[derive(Deserialize)]
struct RepertoireRaw {
    name: Arc<str>,
    side: Side,
    variant: Variant,
    root_fen: Arc<str>,
    root_ply: u32,
    nodes: Vec<RepNode>,
    #[serde(default)]
    cards: BTreeMap<String, Card>,
    #[serde(default)]
    history: Vec<ReviewEvent>,
    #[serde(default)]
    session: Option<PracticeSession>,
}

impl<'de> Deserialize<'de> for Repertoire {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RepertoireRaw::deserialize(deserializer)?;
        let mut repertoire = Repertoire {
            name: raw.name,
            side: raw.side,
            variant: raw.variant,
            root_fen: raw.root_fen,
            root_ply: raw.root_ply,
            nodes: raw.nodes,
            cards: raw.cards,
            history: raw.history,
            session: raw.session,
            index: HashMap::new(),
            positions: HashSet::new(),
        };
        if repertoire.nodes.is_empty() {
            return Err(<D::Error as serde::de::Error>::custom("repertoire has no root node"));
        }
        repertoire.rebuild_index();
        Ok(repertoire)
    }
}

const MAX_REVIEW_HISTORY: usize = 10_000;

impl Repertoire {
    /// New standard-chess repertoire from the initial position.
    pub fn new(name: impl Into<Arc<str>>, side: Side) -> Self {
        Self::from_position(name, side, &GamePosition::start(Variant::Standard))
    }

    /// New repertoire from a variant's initial position.
    pub fn new_variant(name: impl Into<Arc<str>>, side: Side, variant: Variant) -> Self {
        Self::from_position(name, side, &GamePosition::start(variant))
    }

    /// New Chess960 repertoire from position `number` (0..=959).
    pub fn chess960(name: impl Into<Arc<str>>, side: Side, number: u16) -> Self {
        // 518 is the standard back rank with X-FEN castling letters.
        let fen = Variant::start_fen_960(number);
        let pos = GamePosition::from_fen_variant(&fen, Variant::Chess960)
            .expect("every Chess960 start position is legal");
        Self::from_position(name, side, &pos)
    }

    /// Builds an empty repertoire rooted at `pos`.
    pub fn from_position(name: impl Into<Arc<str>>, side: Side, pos: &GamePosition) -> Self {
        let root_key = PositionKey::from_position(pos);
        let root_ply = position_ply(pos);
        let root = RepNode {
            parent: None,
            children: Vec::new(),
            san: Arc::from(""),
            uci: Arc::from(""),
            ply: root_ply,
            position: root_key.clone(),
            user_turn: side.is_user_turn(pos.turn()),
            note: Arc::from(""),
            row: None,
        };
        let mut positions = HashSet::new();
        positions.insert(root_key);
        Self {
            name: name.into(),
            side,
            variant: pos.variant(),
            root_fen: Arc::from(pos.to_fen()),
            root_ply,
            nodes: vec![root],
            cards: BTreeMap::new(),
            history: Vec::new(),
            session: None,
            index: HashMap::new(),
            positions,
        }
    }

    /// Builds an empty standard repertoire rooted at `fen`.
    pub fn from_fen(name: impl Into<Arc<str>>, side: Side, fen: &str) -> Result<Self, TrainerError> {
        let pos = GamePosition::from_fen(fen)?;
        Ok(Self::from_position(name, side, &pos))
    }

    /// Builds an empty repertoire rooted at `fen` with an explicit variant.
    pub fn from_fen_variant(
        name: impl Into<Arc<str>>,
        side: Side,
        fen: &str,
        variant: Variant,
    ) -> Result<Self, TrainerError> {
        let pos = GamePosition::from_fen_variant(fen, variant)?;
        Ok(Self::from_position(name, side, &pos))
    }

    /// Builds a repertoire from every variation of `tree`.
    pub fn from_tree(
        name: impl Into<Arc<str>>,
        side: Side,
        tree: &GameTree,
    ) -> Result<Self, TrainerError> {
        let root_pos = tree.node(GameTree::ROOT).pos.clone();
        let mut repertoire = Self::from_position(name, side, &root_pos);
        repertoire.merge_tree(tree)?;
        Ok(repertoire)
    }

    /// Imports all games of a PGN document, merging their trees. All games
    /// must share the same root position and variant.
    pub fn from_pgn(
        name: impl Into<Arc<str>>,
        side: Side,
        pgn: &str,
    ) -> Result<Self, TrainerError> {
        let games = chess_core::parse_pgn(pgn)?;
        let mut iter = games.into_iter();
        let first = iter.next().ok_or(TrainerError::NoGames)?;
        let mut repertoire = Self::from_tree(name, side, &first)?;
        for game in iter {
            repertoire.merge_tree(&game)?;
        }
        Ok(repertoire)
    }

    /// Root position parsed from the stored FEN.
    pub fn root_position(&self) -> Result<GamePosition, CoreError> {
        GamePosition::from_fen_variant(&self.root_fen, self.variant)
    }

    pub fn root(&self) -> &RepNode {
        &self.nodes[0]
    }

    pub fn node(&self, id: RepNodeId) -> &RepNode {
        &self.nodes[id as usize]
    }

    pub fn nodes(&self) -> &[RepNode] {
        &self.nodes
    }

    pub fn cards(&self) -> &BTreeMap<String, Card> {
        &self.cards
    }

    /// Number of prepared moves (excluding the root).
    pub fn positions(&self) -> usize {
        self.nodes.len().saturating_sub(1)
    }

    fn rebuild_index(&mut self) {
        self.index.clear();
        self.positions.clear();
        for (node_id, node) in self.nodes.iter().enumerate() {
            self.positions.insert(node.position.clone());
            for &child in &node.children {
                if (child as usize) < self.nodes.len() && child != node_id as RepNodeId {
                    self.index
                        .entry(node.position.clone())
                        .or_default()
                        .push(child);
                }
            }
        }
    }

    fn ensure_card(&mut self, position: &PositionKey, san: &str) {
        let key = card_key(position, san);
        self.cards.entry(key).or_insert_with(Card::default);
    }

    fn replay_san(&self, sans: &[&str]) -> Result<Vec<ReplayStep>, TrainerError> {
        let mut pos = self.root_position()?;
        let mut steps = Vec::with_capacity(sans.len());
        for san in sans {
            let mv = pos.parse_san(san)?;
            let uci = pos.uci(mv);
            let mut after = pos.clone();
            let played = after.play_and_san(mv);
            let position = PositionKey::from_position(&after);
            let user_turn = self.side.is_user_turn(after.turn());
            steps.push(ReplayStep {
                san: Arc::from(played),
                uci: Arc::from(uci),
                position,
                user_turn,
            });
            pos = after;
        }
        Ok(steps)
    }

    fn replay_uci(&self, ucis: &[&str]) -> Result<Vec<ReplayStep>, TrainerError> {
        let mut pos = self.root_position()?;
        let mut steps = Vec::with_capacity(ucis.len());
        for text in ucis {
            let mv = pos.parse_uci(text)?;
            let uci = pos.uci(mv);
            let mut after = pos.clone();
            let played = after.play_and_san(mv);
            let position = PositionKey::from_position(&after);
            let user_turn = self.side.is_user_turn(after.turn());
            steps.push(ReplayStep {
                san: Arc::from(played),
                uci: Arc::from(uci),
                position,
                user_turn,
            });
            pos = after;
        }
        Ok(steps)
    }

    fn insert_steps(&mut self, steps: Vec<ReplayStep>) {
        let mut current = 0u32;
        for step in steps {
            let parent = current;
            let existing = self.nodes[parent as usize]
                .children
                .iter()
                .copied()
                .find(|&child| self.nodes[child as usize].uci == step.uci);
            let child = if let Some(existing) = existing {
                existing
            } else {
                let id = self.nodes.len() as RepNodeId;
                let ply = self.nodes[parent as usize].ply + 1;
                let parent_position = self.nodes[parent as usize].position.clone();
                self.nodes.push(RepNode {
                    parent: Some(parent),
                    children: Vec::new(),
                    san: step.san.clone(),
                    uci: step.uci.clone(),
                    ply,
                    position: step.position.clone(),
                    user_turn: step.user_turn,
                    note: Arc::from(""),
                    row: None,
                });
                self.nodes[parent as usize].children.push(id);
                self.index
                    .entry(parent_position.clone())
                    .or_default()
                    .push(id);
                self.positions.insert(step.position.clone());
                if self.nodes[parent as usize].user_turn {
                    self.ensure_card(&parent_position, step.san.as_ref());
                }
                id
            };
            if self.nodes[parent as usize].user_turn {
                let parent_position = self.nodes[parent as usize].position.clone();
                let san = self.nodes[child as usize].san.clone();
                self.ensure_card(&parent_position, san.as_ref());
            }
            current = child;
        }
    }

    /// Inserts a SAN line, reusing existing moves. The whole line is validated
    /// before anything is inserted.
    pub fn add_line(&mut self, sans: &[&str]) -> Result<(), TrainerError> {
        let steps = self.replay_san(sans)?;
        self.insert_steps(steps);
        Ok(())
    }

    /// Inserts a UCI line (including Crazyhouse drops), validating first.
    pub fn add_uci_line(&mut self, ucis: &[&str]) -> Result<(), TrainerError> {
        let steps = self.replay_uci(ucis)?;
        self.insert_steps(steps);
        Ok(())
    }

    /// Merges all branches of a variant-aware game tree. The tree must have
    /// the same root position and variant as this repertoire.
    pub fn merge_tree(&mut self, tree: &GameTree) -> Result<(), TrainerError> {
        let tree_root_key = PositionKey::from_position(&tree.node(GameTree::ROOT).pos);
        if tree.variant != self.variant || tree_root_key != self.nodes[0].position {
            return Err(TrainerError::IncompatiblePosition);
        }
        let mut stack = vec![(GameTree::ROOT, GameTree::ROOT)];
        while let Some((game_parent, rep_parent)) = stack.pop() {
            let game_children = tree.node(game_parent).children.clone();
            let mut to_push = Vec::with_capacity(game_children.len());
            for game_child in game_children {
                let game_node = tree.node(game_child);
                let Some(mv) = game_node.mv else {
                    continue;
                };
                let uci = tree.node(game_parent).pos.uci(mv);
                let existing = self.nodes[rep_parent as usize]
                    .children
                    .iter()
                    .copied()
                    .find(|&child| self.nodes[child as usize].uci.as_ref() == uci.as_str());
                let rep_child = if let Some(existing) = existing {
                    existing
                } else {
                    let id = self.nodes.len() as RepNodeId;
                    let parent_ply = self.nodes[rep_parent as usize].ply;
                    let parent_position = self.nodes[rep_parent as usize].position.clone();
                    let parent_user_turn = self.nodes[rep_parent as usize].user_turn;
                    let position = PositionKey::from_position(&game_node.pos);
                    let user_turn = self.side.is_user_turn(game_node.pos.turn());
                    self.nodes.push(RepNode {
                        parent: Some(rep_parent),
                        children: Vec::new(),
                        san: Arc::clone(&game_node.san),
                        uci: Arc::from(uci.as_str()),
                        ply: parent_ply + 1,
                        position: position.clone(),
                        user_turn,
                        note: Arc::clone(&game_node.comment),
                        row: None,
                    });
                    self.nodes[rep_parent as usize].children.push(id);
                    self.index
                        .entry(parent_position.clone())
                        .or_default()
                        .push(id);
                    self.positions.insert(position);
                    if parent_user_turn {
                        self.ensure_card(&parent_position, game_node.san.as_ref());
                    }
                    id
                };
                if self.nodes[rep_parent as usize].user_turn {
                    let parent_position = self.nodes[rep_parent as usize].position.clone();
                    let san = self.nodes[rep_child as usize].san.clone();
                    self.ensure_card(&parent_position, san.as_ref());
                }
                to_push.push((game_child, rep_child));
            }
            // Reverse so the first variation is visited first.
            for item in to_push.into_iter().rev() {
                stack.push(item);
            }
        }
        Ok(())
    }

    /// Replays a SAN path to its transposition-aware key.
    pub fn position_key(&self, path: &[impl AsRef<str>]) -> Option<PositionKey> {
        let mut pos = self.root_position().ok()?;
        for san in path {
            let mv = pos.parse_san((*san).as_ref()).ok()?;
            pos.play(mv).ok()?;
        }
        Some(PositionKey::from_position(&pos))
    }

    /// Prepared moves at an exact position key. Returns `None` when the
    /// position is not part of the repertoire (even as a leaf).
    pub fn moves_at_key<'a>(&'a self, key: &PositionKey) -> Option<Vec<&'a RepNode>> {
        if let Some(ids) = self.index.get(key) {
            let mut seen = HashSet::new();
            let mut out = Vec::with_capacity(ids.len());
            for &id in ids {
                let node = &self.nodes[id as usize];
                if seen.insert(clean_san(&node.san)) {
                    out.push(node);
                }
            }
            return Some(out);
        }
        if self.positions.contains(key) {
            Some(Vec::new())
        } else {
            None
        }
    }

    /// Prepared moves after a SAN path, including transposed move orders.
    pub fn moves_after<'a>(
        &'a self,
        path: &[impl AsRef<str>],
    ) -> Option<Vec<&'a RepNode>> {
        let key = self.position_key(path)?;
        self.moves_at_key(&key)
    }

    /// Literal tree lookup by SAN path (matching existing moves only).
    pub fn node_by_path<'a>(&'a self, path: &[impl AsRef<str>]) -> Option<&'a RepNode> {
        let (first, rest) = path.split_first()?;
        let wanted = clean_san((*first).as_ref());
        let mut node = self.nodes[0]
            .children
            .iter()
            .copied()
            .map(|id| &self.nodes[id as usize])
            .find(|node| clean_san(&node.san) == wanted)?;
        for san in rest {
            let wanted = clean_san((*san).as_ref());
            node = node
                .children
                .iter()
                .copied()
                .map(|id| &self.nodes[id as usize])
                .find(|child| clean_san(&child.san) == wanted)?;
        }
        Some(node)
    }

    /// Path from the root to `id`, excluding the root.
    pub fn path_to(&self, id: RepNodeId) -> Vec<Arc<str>> {
        let mut path = Vec::new();
        let mut current = id;
        while let Some(parent) = self.nodes[current as usize].parent {
            path.push(Arc::clone(&self.nodes[current as usize].san));
            current = parent;
        }
        path.reverse();
        path
    }

    pub fn card_for(&self, path: &[impl AsRef<str>]) -> Option<Card> {
        let (answer, before) = path.split_last()?;
        let position = self.position_key(before)?;
        self.cards
            .get(&card_key(&position, (*answer).as_ref()))
            .cloned()
    }

    pub fn card_for_key(&self, position: &PositionKey, san: &str) -> Option<&Card> {
        self.cards.get(&card_key(position, san))
    }

    pub fn set_card(&mut self, path: &[impl AsRef<str>], card: Card) {
        let Some((answer, before)) = path.split_last() else {
            return;
        };
        let Some(position) = self.position_key(before) else {
            return;
        };
        self.cards
            .insert(card_key(&position, (*answer).as_ref()), card);
    }

    /// Grades a prepared move with the default scheduler.
    pub fn grade(&mut self, path: &[impl AsRef<str>], grade: Grade, now_ms: i64) {
        let Some(card) = self.card_for(path) else {
            return;
        };
        let next = Scheduler::default().review(&card, grade, now_ms).card;
        self.set_card(path, next);
    }

    /// Submits one review exactly once (bounded history), applying attempt
    /// evidence to the requested grade.
    pub fn submit_review(
        &mut self,
        id: u64,
        path: &[impl AsRef<str>],
        requested: Grade,
        attempt: Attempt,
        now_ms: i64,
    ) -> bool {
        if self.history.iter().any(|event| event.id == id) {
            return false;
        }
        let Some((answer, before_path)) = path.split_last() else {
            return false;
        };
        let Some(position) = self.position_key(before_path) else {
            return false;
        };
        let Some(before) = self.card_for(path) else {
            return false;
        };
        let applied = attempt.scheduling_grade(requested);
        let after = Scheduler::default().review(&before, applied, now_ms).card;
        self.set_card(path, after.clone());
        self.history.push(ReviewEvent {
            id,
            at: Timestamp(now_ms),
            position,
            answer: Arc::from((*answer).as_ref()),
            attempt,
            requested,
            applied,
            before,
            after,
        });
        if self.history.len() > MAX_REVIEW_HISTORY {
            let excess = self.history.len() - MAX_REVIEW_HISTORY;
            self.history.drain(..excess);
        }
        true
    }

    /// Status of a card for coverage/listing.
    pub fn card_status(card: Option<&Card>, now_ms: i64) -> RepStatus {
        match card {
            None => RepStatus::Known,
            Some(card) if card.is_due(now_ms) => RepStatus::Due,
            Some(card) => match card.state {
                State::New => RepStatus::New,
                State::Learning | State::Relearning => RepStatus::Learning,
                State::Review if card.scheduled_days < 7 => RepStatus::Learning,
                State::Review => RepStatus::Known,
            },
        }
    }

    /// Card attached to the move leading to `id` (only user moves get cards).
    fn node_card(&self, id: RepNodeId) -> Option<&Card> {
        let node = self.nodes.get(id as usize)?;
        let parent = node.parent?;
        let parent_node = self.nodes.get(parent as usize)?;
        if !parent_node.user_turn {
            return None;
        }
        self.cards
            .get(&card_key(&parent_node.position, node.san.as_ref()))
    }

    /// Status of a subtree's own line: the most urgent of its unbranched moves.
    pub fn line_status(&self, node_id: RepNodeId, now_ms: i64) -> RepStatus {
        fn worst(a: RepStatus, b: RepStatus) -> RepStatus {
            let rank = |status: RepStatus| match status {
                RepStatus::Known => 0,
                RepStatus::Learning => 1,
                RepStatus::New => 2,
                RepStatus::Due => 3,
            };
            if rank(b) > rank(a) { b } else { a }
        }
        let mut status = Self::card_status(self.node_card(node_id), now_ms);
        let mut current = node_id;
        while let Some(node) = self.nodes.get(current as usize) {
            if node.children.len() != 1 {
                break;
            }
            current = node.children[0];
            let next = Self::card_status(self.node_card(current), now_ms);
            status = worst(status, next);
        }
        status
    }

    /// The tree as displayed rows: unbranched chains collapse into one row,
    /// branches indent, and curated rows replace the automatic listing.
    pub fn tree_rows(&self, now_ms: i64) -> Vec<TreeRow> {
        const MAX_ROW_PLIES: usize = 6;
        fn has_curated(repertoire: &Repertoire, ids: &[RepNodeId]) -> bool {
            ids.iter().any(|&id| {
                let node = &repertoire.nodes[id as usize];
                node.row.is_some() || has_curated(repertoire, &node.children)
            })
        }
        fn own_status(repertoire: &Repertoire, id: RepNodeId, now_ms: i64) -> RepStatus {
            let node = &repertoire.nodes[id as usize];
            let card = repertoire.node_card(id).or_else(|| {
                node.children
                    .first()
                    .and_then(|&child| repertoire.node_card(child))
            });
            match card {
                Some(card) => Repertoire::card_status(Some(card), now_ms),
                None => RepStatus::Known,
            }
        }
        fn curated(
            repertoire: &Repertoire,
            ids: &[RepNodeId],
            path: &mut Vec<Arc<str>>,
            now_ms: i64,
            rows: &mut Vec<TreeRow>,
        ) {
            for &id in ids {
                let node = &repertoire.nodes[id as usize];
                if let Some(row) = &node.row {
                    let mut row_path = path.clone();
                    row_path.push(Arc::clone(&node.san));
                    rows.push(TreeRow {
                        depth: row.depth,
                        label: row.label.clone(),
                        status: own_status(repertoire, id, now_ms),
                        path: row_path,
                    });
                }
                path.push(Arc::clone(&node.san));
                curated(repertoire, &node.children, path, now_ms, rows);
                path.pop();
            }
        }
        fn automatic(
            repertoire: &Repertoire,
            ids: &[RepNodeId],
            depth: usize,
            path: &mut Vec<Arc<str>>,
            now_ms: i64,
            rows: &mut Vec<TreeRow>,
        ) {
            for &id in ids {
                let start_len = path.len();
                let node = &repertoire.nodes[id as usize];
                let mut row_path = path.clone();
                row_path.push(Arc::clone(&node.san));
                let mut chain = vec![id];
                let mut last = id;
                while repertoire.nodes[last as usize].children.len() == 1 {
                    last = repertoire.nodes[last as usize].children[0];
                    chain.push(last);
                }
                let shown: Vec<String> = chain
                    .iter()
                    .take(MAX_ROW_PLIES)
                    .map(|&node_id| repertoire.nodes[node_id as usize].san.to_string())
                    .collect();
                let mut label = chess_core::format_pv(start_len as u32, &shown);
                if chain.len() > MAX_ROW_PLIES {
                    label.push_str(" …");
                }
                rows.push(TreeRow {
                    depth,
                    label,
                    status: repertoire.line_status(id, now_ms),
                    path: row_path,
                });
                path.extend(
                    chain
                        .iter()
                        .map(|&node_id| Arc::clone(&repertoire.nodes[node_id as usize].san)),
                );
                automatic(
                    repertoire,
                    &repertoire.nodes[last as usize].children,
                    depth + 1,
                    path,
                    now_ms,
                    rows,
                );
                path.truncate(start_len);
            }
        }
        let roots = self.nodes[0].children.clone();
        let mut rows = Vec::new();
        if has_curated(self, &roots) {
            curated(self, &roots, &mut Vec::new(), now_ms, &mut rows);
        } else {
            automatic(self, &roots, 0, &mut Vec::new(), now_ms, &mut rows);
        }
        rows
    }

    fn user_move_nodes(&self) -> impl Iterator<Item = (RepNodeId, RepNodeId)> + '_ {
        self.nodes.iter().enumerate().filter_map(|(index, node)| {
            let id = index as RepNodeId;
            let parent = node.parent?;
            self.nodes[parent as usize]
                .user_turn
                .then_some((parent, id))
        })
    }

    /// Unique-coverage counts, shared across transpositions.
    pub fn coverage(&self, now_ms: i64) -> Coverage {
        let mut coverage = Coverage::default();
        let mut seen = HashSet::new();
        for (parent, id) in self.user_move_nodes() {
            let parent_node = &self.nodes[parent as usize];
            let node = &self.nodes[id as usize];
            let key = card_key(&parent_node.position, &node.san);
            if !seen.insert(key.clone()) {
                continue;
            }
            let card = self.cards.get(&key).cloned().unwrap_or_default();
            match Self::card_status(Some(&card), now_ms) {
                RepStatus::Known => coverage.known += 1,
                RepStatus::Learning | RepStatus::Due => coverage.learning += 1,
                RepStatus::New => coverage.new += 1,
            }
        }
        coverage
    }

    fn drill_for(&self, parent: RepNodeId, node_id: RepNodeId) -> Drill {
        let parent_node = &self.nodes[parent as usize];
        let node = &self.nodes[node_id as usize];
        Drill {
            path: self.path_to(parent),
            answer: Arc::clone(&node.san),
            answer_uci: Arc::clone(&node.uci),
            position: parent_node.position.clone(),
            note: Arc::clone(&node.note),
        }
    }

    /// Every user move in arena/tree order.
    pub fn all_drills(&self) -> Vec<Drill> {
        let mut drills = Vec::new();
        let mut seen = HashSet::new();
        for (parent, id) in self.user_move_nodes() {
            let drill = self.drill_for(parent, id);
            if seen.insert(drill.key()) {
                drills.push(drill);
            }
        }
        drills
    }

    /// Practice queue: due cards oldest due first, then new cards in tree
    /// order, deduplicated across transpositions.
    pub fn drills(&self, now_ms: i64) -> Vec<Drill> {
        let mut due: Vec<(i64, Drill)> = Vec::new();
        let mut new = Vec::new();
        for (parent, id) in self.user_move_nodes() {
            let parent_node = &self.nodes[parent as usize];
            let node = &self.nodes[id as usize];
            let key = card_key(&parent_node.position, &node.san);
            let card = self.cards.get(&key).cloned().unwrap_or_default();
            let drill = self.drill_for(parent, id);
            if card.is_due(now_ms) {
                due.push((card.due.ms(), drill));
            } else if card.state == State::New {
                new.push(drill);
            }
        }
        due.sort_by_key(|(due, _)| *due);
        let mut seen = HashSet::new();
        due.into_iter()
            .map(|(_, drill)| drill)
            .chain(new)
            .filter(|drill| seen.insert(drill.key()))
            .collect()
    }

    /// Leaf user-turn positions with no prepared move.
    pub fn gaps(&self) -> Vec<Vec<Arc<str>>> {
        let mut gaps = Vec::new();
        let mut seen = HashSet::new();
        for (id, node) in self.nodes.iter().enumerate() {
            if !node.children.is_empty() || !node.user_turn {
                continue;
            }
            if let Some(moves) = self.moves_at_key(&node.position)
                && !moves.is_empty()
            {
                continue;
            }
            if seen.insert(node.position.clone()) {
                gaps.push(self.path_to(id as RepNodeId));
            }
        }
        gaps
    }

    /// Starts a resumable practice session using the due/new queue (Anki) or
    /// every prepared user move (Full).
    pub fn start_practice(
        &mut self,
        now_ms: i64,
        mode: PracticeMode,
        every_reply: bool,
        limit: Option<usize>,
    ) -> &mut PracticeSession {
        let mut queue = match mode {
            PracticeMode::Anki => self.drills(now_ms),
            PracticeMode::Full => self.all_drills(),
        };
        if let Some(limit) = limit {
            queue.truncate(limit);
        }
        self.session = Some(PracticeSession::new(queue, mode, every_reply, now_ms));
        self.session.as_mut().expect("session was just set")
    }
}

fn position_ply(pos: &GamePosition) -> u32 {
    let base = (pos.fullmoves().get() - 1) * 2;
    if pos.turn().is_black() {
        base + 1
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::Grade;

    fn sample() -> Repertoire {
        let mut rep = Repertoire::new("White vs Sicilian", Side::White);
        rep.add_line(&["e4", "c5", "Nf3", "d6", "d4"]).unwrap();
        rep.add_line(&["e4", "c5", "Nf3", "Nc6", "Bb5"]).unwrap();
        rep.add_line(&["e4", "e5"]).unwrap();
        rep
    }

    #[test]
    fn lines_merge_and_only_user_moves_get_cards() {
        let rep = sample();
        assert_eq!(rep.root().children.len(), 1);
        assert_eq!(rep.positions(), 8);
        assert!(rep.card_for(&["e4"]).is_some());
        assert!(rep.card_for(&["e4", "c5"]).is_none());
        assert_eq!(rep.moves_after(&["e4", "c5", "Nf3"]).unwrap().len(), 2);
        assert!(rep.moves_after(&["d4"]).is_none());
    }

    #[test]
    fn illegal_lines_are_rejected_without_partial_insert() {
        let mut rep = Repertoire::new("x", Side::White);
        assert!(rep.add_line(&["e4", "e4"]).is_err());
        assert_eq!(rep.positions(), 0);
        assert!(rep.cards().is_empty());
    }

    #[test]
    fn drills_put_due_before_new_and_sort_by_due_time() {
        let mut rep = sample();
        let allowed = crate::scheduler::FsrsParams {
            enable_fuzz: false,
            ..Default::default()
        };
        let scheduler = Scheduler::new(allowed);
        let mut later = Card::default();
        later = scheduler.review(&later, Grade::Good, 0).card;
        later = scheduler.review(&later, Grade::Good, later.due.ms()).card;
        later.due = Timestamp(9 * 86_400_000);
        let mut earlier = Card::default();
        earlier = scheduler.review(&earlier, Grade::Good, 0).card;
        earlier = scheduler.review(&earlier, Grade::Good, earlier.due.ms()).card;
        earlier.due = Timestamp(5 * 86_400_000);
        rep.set_card(&["e4", "c5", "Nf3", "d6", "d4"], later);
        rep.set_card(&["e4", "c5", "Nf3", "Nc6", "Bb5"], earlier);
        let now = 10 * 86_400_000;
        let drills = rep.drills(now);
        assert_eq!(drills[0].answer.as_ref(), "Bb5");
        assert_eq!(drills[1].answer.as_ref(), "d4");
        assert_eq!(drills[2].answer.as_ref(), "e4");
        assert!(drills[2].path.is_empty());
        assert_eq!(drills[3].answer.as_ref(), "Nf3");
    }

    #[test]
    fn grading_updates_status_and_coverage() {
        let mut rep = sample();
        assert_eq!(
            rep.coverage(0),
            Coverage {
                known: 0,
                learning: 0,
                new: 4
            }
        );
        rep.grade(&["e4"], Grade::Easy, 0);
        let e4 = rep.card_for(&["e4"]).unwrap();
        assert_eq!(e4.state, State::Review);
        assert!(rep.coverage(0).known == 1);
        rep.grade(&["e4", "c5", "Nf3"], Grade::Hard, 0);
        let coverage = rep.coverage(0);
        assert_eq!(coverage.total(), 4);
        assert_eq!(coverage.new, 2);
        assert!(rep.drills(11 * 86_400_000).iter().any(|d| d.answer.as_ref() == "e4"));
        let card = rep.card_for(&["e4"]).unwrap();
        assert_eq!(
            Repertoire::card_status(Some(&card), 11 * 86_400_000),
            RepStatus::Due
        );
        let fresh = Card::default();
        assert_eq!(Repertoire::card_status(Some(&fresh), 0), RepStatus::New);
    }

    #[test]
    fn gaps_list_unanswered_user_turns() {
        let rep = sample();
        assert_eq!(rep.gaps(), vec![vec![Arc::<str>::from("e4"), Arc::<str>::from("e5")]]);
    }

    #[test]
    fn transpositions_share_replies_cards_coverage_and_drills() {
        let mut rep = Repertoire::new("transpositions", Side::White);
        rep.add_line(&["Nf3", "Nf6", "g3", "g6", "Bg2"]).unwrap();
        rep.add_line(&["g3", "g6", "Nf3", "Nf6", "Bg2"]).unwrap();
        let a = ["Nf3", "Nf6", "g3", "g6", "Bg2"];
        let b = ["g3", "g6", "Nf3", "Nf6", "Bg2"];
        rep.grade(&a, Grade::Easy, 10);
        assert_eq!(rep.card_for(&a), rep.card_for(&b));
        assert_eq!(rep.coverage(10).total(), 5);
        // `Bg2` was just graded Easy at t=10, so it is not due again at t=11.
        assert_eq!(
            rep.drills(11).iter().filter(|d| d.answer.as_ref() == "Bg2").count(),
            0
        );
        assert_eq!(rep.moves_after(&b[..4]).unwrap()[0].san.as_ref(), "Bg2");
        // A move order absent from the visible tree can still reach prepared knowledge.
        let mut other = Repertoire::new("other", Side::White);
        other.add_line(&a).unwrap();
        assert_eq!(other.moves_after(&b[..4]).unwrap()[0].san.as_ref(), "Bg2");
    }

    #[test]
    fn review_submission_is_once_and_keeps_attempt_evidence() {
        let mut rep = sample();
        let path = vec!["e4".to_owned()];
        let attempt = Attempt {
            failures: 1,
            hints: 2,
            reveals: 1,
            elapsed_ms: 3000,
        };
        assert!(rep.submit_review(1, &path, Grade::Easy, attempt.clone(), 10));
        assert!(!rep.submit_review(1, &path, Grade::Good, attempt, 10));
        assert_eq!(rep.history.len(), 1);
        assert_eq!(rep.history[0].applied, Grade::Again);
        assert_eq!(rep.history[0].requested, Grade::Easy);
        assert_eq!(rep.history[0].attempt.failures, 1);
        assert_eq!(rep.history[0].after.state, State::Learning);
        // FSRS only increments lapses on a Review-card Again, not a new card.
        assert_eq!(rep.history[0].after.lapses, 0);
    }

    #[test]
    fn interrupted_session_round_trips_with_queue_and_evidence() {
        let mut rep = sample();
        let queue = rep.drills(0);
        rep.start_practice(0, PracticeMode::Anki, false, None);
        let session = rep.session.as_mut().unwrap();
        assert_eq!(session.queue, queue);
        session.record_attempt(
            Attempt {
                failures: 1,
                ..Default::default()
            },
            false,
        );
        session.advance();
        session.advance();
        assert_eq!(session.finished, 2);
        assert_eq!(session.stats.incorrect, 1);
        let restored: Repertoire =
            serde_json::from_slice(&serde_json::to_vec(&rep).unwrap()).unwrap();
        let session = restored.session.unwrap();
        assert_eq!(session.queue, queue);
        assert_eq!(session.finished, 2);
        assert_eq!(session.total, queue.len());
        let key = session.queue[0].key();
        assert_eq!(session.attempts[&key].failures, 1);
    }

    #[test]
    fn serde_round_trip() {
        let rep = sample();
        let text = serde_json::to_string(&rep).unwrap();
        let back: Repertoire = serde_json::from_str(&text).unwrap();
        assert_eq!(back.positions(), rep.positions());
        assert_eq!(back.gaps(), rep.gaps());
        assert_eq!(back.drills(0).len(), rep.drills(0).len());
        assert_eq!(back.root().position, rep.root().position);
    }

    #[test]
    fn chess960_castling_repertoire_tracks_king_takes_rook_moves() {
        let fen = "bqnbrkrn/pppppppp/8/8/8/8/PPPPPPPP/BQNBRKRN w GEge - 0 1";
        let mut rep = Repertoire::from_fen_variant("960", Side::White, fen, Variant::Chess960)
            .unwrap();
        assert_eq!(rep.variant, Variant::Chess960);
        rep.add_line(&["Ng3", "Ng6", "O-O"]).unwrap();
        let castle = rep.node_by_path(&["Ng3", "Ng6", "O-O"]).unwrap();
        assert_eq!(castle.san.as_ref(), "O-O");
        assert_eq!(castle.uci.as_ref(), "f1g1");
        assert_eq!(rep.moves_after(&["Ng3", "Ng6"]).unwrap()[0].uci.as_ref(), "f1g1");
        assert!(rep.card_for(&["Ng3"]).is_some());
        assert!(rep.card_for(&["Ng3", "Ng6", "O-O"]).is_some());
        assert_eq!(rep.coverage(0).total(), 2);
        let back: Repertoire = serde_json::from_str(&serde_json::to_string(&rep).unwrap()).unwrap();
        assert_eq!(back.variant, Variant::Chess960);
        assert_eq!(back.node_by_path(&["Ng3", "Ng6", "O-O"]).unwrap().uci.as_ref(), "f1g1");
    }

    #[test]
    fn crazyhouse_repertoire_includes_pockets_and_drops() {
        let fen = "4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1";
        let mut rep =
            Repertoire::from_fen_variant("zh", Side::White, fen, Variant::Crazyhouse).unwrap();
        rep.add_line(&["Q@a1", "Kd7"]).unwrap();
        let drop_node = rep.node_by_path(&["Q@a1"]).unwrap();
        assert_eq!(drop_node.uci.as_ref(), "Q@a1");
        assert!(rep.card_for(&["Q@a1"]).is_some());
        assert!(rep.card_for(&["Q@a1", "Kd7"]).is_none());
        assert!(rep.root().position.epd.contains("[Q]"));
        // Different pocket contents never share a transposition key.
        let mut other =
            Repertoire::from_fen_variant("zh2", Side::White, "4k3/8/8/8/8/8/8/4K3[R] w - - 0 1", Variant::Crazyhouse)
                .unwrap();
        other.add_line(&["R@a1"]).unwrap();
        assert_ne!(rep.root().position, other.root().position);
    }

    #[test]
    fn three_check_repertoire_keeps_check_counters_in_keys() {
        let fen = "4k3/8/8/8/8/8/8/4K2R w - - 3+3 0 1";
        let mut rep =
            Repertoire::from_fen_variant("3check", Side::White, fen, Variant::ThreeCheck).unwrap();
        rep.add_line(&["Rh8+"]).unwrap();
        let node = rep.node_by_path(&["Rh8+"]).unwrap();
        assert!(node.position.epd.contains("2+3"), "{}", node.position.epd);
        assert_ne!(node.position, rep.root().position);
        assert!(rep.card_for(&["Rh8+"]).is_some());
        // Same board but a different remaining-check counter is a different key.
        let mut fresh = Repertoire::from_fen_variant(
            "3check2",
            Side::White,
            "4k3/8/8/8/8/8/8/4K2R w - - 2+3 0 1",
            Variant::ThreeCheck,
        )
        .unwrap();
        fresh.add_line(&["Rh8+"]).unwrap();
        assert_ne!(
            rep.node_by_path(&["Rh8+"]).unwrap().position,
            fresh.node_by_path(&["Rh8+"]).unwrap().position
        );
    }

    #[test]
    fn from_tree_and_pgn_import_variations() {
        let pgn = r#"[Event "Test"]
[White "A"]
[Black "B"]
[Result "*"]

1. e4 (1. d4 d5) e5 2. Nf3 *
"#;
        let mut rep = Repertoire::from_pgn("pgn", Side::White, pgn).unwrap();
        assert_eq!(rep.root().children.len(), 2);
        assert!(rep.moves_after(&["d4"]).is_some());
        assert!(rep.card_for(&["d4"]).is_some());
        assert!(rep.card_for(&["e4"]).is_some());
        assert!(rep.add_line(&["e4", "c5"]).is_ok());
        assert_eq!(rep.moves_after(&["e4"]).unwrap().len(), 2);

        let mut games = chess_core::parse_pgn("1. d4 d5 2. c4 *").unwrap();
        let tree = games.remove(0);
        let from_tree = Repertoire::from_tree("tree", Side::White, &tree).unwrap();
        assert!(from_tree.card_for(&["d4"]).is_some());
        assert!(from_tree.moves_after(&["d4", "d5"]).is_some());
    }

    #[test]
    fn incompatible_root_is_rejected_when_merging() {
        let mut rep = Repertoire::new("std", Side::White);
        let variant_tree = GameTree::from_variant(Variant::Crazyhouse);
        assert!(matches!(
            rep.merge_tree(&variant_tree),
            Err(TrainerError::IncompatiblePosition)
        ));
    }
    #[test]
    fn automatic_tree_rows_collapse_chains_and_curated_rows_replace() {
        let rep = sample();
        let rows = rep.tree_rows(0);
        let labels: Vec<(&str, usize)> = rows
            .iter()
            .map(|row| (row.label.as_str(), row.depth))
            .collect();
        assert_eq!(
            labels,
            vec![
                ("1.e4", 0),
                ("1…c5 2.Nf3", 1),
                ("2…d6 3.d4", 2),
                ("2…Nc6 3.Bb5", 2),
                ("1…e5", 1),
            ]
        );
        assert_eq!(rows[0].status, RepStatus::New);
        let mut curated = sample();
        let root_child = curated.nodes[0].children[0];
        curated.nodes[root_child as usize].row = Some(CuratedRow {
            depth: 0,
            label: "King's pawn".to_owned(),
        });
        let rows = curated.tree_rows(0);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "King's pawn");
        assert_eq!(rows[0].status, RepStatus::New);
    }

}
