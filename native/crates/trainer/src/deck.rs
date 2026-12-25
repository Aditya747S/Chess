//! Practice decks (`deck-${file}-${game}`) built from game trees with
//! ts-fsrs scheduling, plus repertoire DB coverage/gap helpers and tree stats.

use std::collections::{BTreeMap, HashMap};

use chess_core::GameTree;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::scheduler::{Card, Grade, ReviewLog, Scheduler, Timestamp};

pub const DECK_STORAGE_PREFIX: &str = "deck-";
pub const PRACTICE_AUTO_DIFFICULTY_KEY: &str = "practice-auto-difficulty";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeckColor {
    White,
    Black,
    Both,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub fen: String,
    pub answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<Vec<String>>,
    pub card: Card,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PracticeLog {
    pub fen: String,
    #[serde(flatten)]
    pub log: ReviewLog,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PracticeData {
    pub positions: Vec<Position>,
    pub logs: Vec<PracticeLog>,
}

pub fn deck_storage_key(file: &str, game: i64) -> String {
    format!("{DECK_STORAGE_PREFIX}{file}-{game}")
}

pub fn is_answer_correct(position: &Position, san: &str) -> bool {
    if let Some(answers) = &position.answers
        && !answers.is_empty()
    {
        return answers.iter().any(|answer| answer == san);
    }
    position.answer == san
}

fn node_plies(tree: &GameTree, id: u32) -> u32 {
    tree.node(id).ply
}

/// Builds one practice position per position with branches below `start`,
/// filtering by the side the user trains. Transpositions (same FEN) merge
/// their answers.
pub fn build_from_tree_at(
    tree: &GameTree,
    color: DeckColor,
    start: &[usize],
    now_ms: i64,
) -> Vec<Position> {
    let mut cards: Vec<Position> = Vec::new();
    let mut by_fen: HashMap<String, usize> = HashMap::new();
    let mut stack: Vec<(u32, usize, bool)> = vec![(GameTree::ROOT, 0, true)];
    while let Some((node_id, depth, prefix_matched)) = stack.pop() {
        let node = tree.node(node_id);
        let below_start =
            start.is_empty() || (prefix_matched && depth > start.len());
        if below_start && !node.children.is_empty() {
            let side_matches = match color {
                DeckColor::Both => true,
                DeckColor::White => node_plies(tree, node_id) % 2 == 0,
                DeckColor::Black => node_plies(tree, node_id) % 2 == 1,
            };
            if side_matches {
                let child_sans: Vec<String> = node
                    .children
                    .iter()
                    .filter_map(|&child| {
                        let san = tree.node(child).san.to_string();
                        (!san.is_empty()).then_some(san)
                    })
                    .collect();
                if !child_sans.is_empty() {
                    let fen = node.pos.to_fen();
                    if let Some(index) = by_fen.get(&fen).copied() {
                        let existing = &mut cards[index];
                        let mut merged = existing.answers.clone().unwrap_or_else(|| {
                            vec![existing.answer.clone()]
                        });
                        for san in child_sans {
                            if !merged.contains(&san) {
                                merged.push(san);
                            }
                        }
                        existing.answers = Some(merged);
                    } else {
                        let position = Position {
                            fen: fen.clone(),
                            answer: child_sans[0].clone(),
                            answers: Some(child_sans),
                            card: Card::new(now_ms),
                        };
                        by_fen.insert(fen, cards.len());
                        cards.push(position);
                    }
                }
            }
        }
        // Push children in reverse so the first variation is visited first.
        for (index, &child) in node.children.iter().enumerate().rev() {
            let next_depth = depth + 1;
            let next_matched = prefix_matched
                && if depth < start.len() {
                    start[depth] == index
                } else {
                    true
                };
            stack.push((child, next_depth, next_matched));
        }
    }
    cards
}

pub fn build_from_tree(tree: &GameTree, color: DeckColor, start: &[usize]) -> Vec<Position> {
    build_from_tree_at(tree, color, start, 0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SyncDeckResult {
    pub positions: Vec<Position>,
    pub added: usize,
    pub removed: usize,
}

/// Syncs an existing deck with tree edits, preserving cards/logs by full FEN.
pub fn sync_deck_at(
    existing: &[Position],
    tree: &GameTree,
    color: DeckColor,
    start: &[usize],
    now_ms: i64,
) -> SyncDeckResult {
    let fresh = build_from_tree_at(tree, color, start, now_ms);
    let existing_by_fen: HashMap<&str, &Position> = existing
        .iter()
        .map(|position| (position.fen.as_str(), position))
        .collect();
    let mut added = 0usize;
    let mut merged = Vec::with_capacity(fresh.len());
    for position in &fresh {
        if let Some(previous) = existing_by_fen.get(position.fen.as_str()) {
            let mut next = (*previous).clone();
            next.answer = position.answer.clone();
            next.answers = position.answers.clone();
            merged.push(next);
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

pub fn sync_deck(
    existing: &[Position],
    tree: &GameTree,
    color: DeckColor,
    start: &[usize],
) -> SyncDeckResult {
    sync_deck_at(existing, tree, color, start, 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PositionStatus {
    Unseen,
    Due,
    Practiced,
}

pub fn get_position_status(card: &Card, now_ms: i64) -> PositionStatus {
    if card.reps == 0 {
        return PositionStatus::Unseen;
    }
    if card.due.ms() <= now_ms {
        PositionStatus::Due
    } else {
        PositionStatus::Practiced
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeckStats {
    pub unseen: u32,
    pub due: u32,
    pub practiced: u32,
    pub next_due: Option<Timestamp>,
    pub total: u32,
}

pub fn get_deck_stats(positions: &[Position], now_ms: i64) -> DeckStats {
    let mut stats = DeckStats {
        total: positions.len() as u32,
        ..DeckStats::default()
    };
    for position in positions {
        match get_position_status(&position.card, now_ms) {
            PositionStatus::Unseen => stats.unseen += 1,
            PositionStatus::Due => stats.due += 1,
            PositionStatus::Practiced => {
                stats.practiced += 1;
                match stats.next_due {
                    Some(current) if current <= position.card.due => {}
                    _ => stats.next_due = Some(position.card.due),
                }
            }
        }
    }
    stats
}

pub fn get_card_for_review<'a>(
    positions: &'a [Position],
    random: bool,
    now_ms: i64,
    rng: &mut impl FnMut() -> f64,
) -> Option<&'a Position> {
    if positions.is_empty() {
        return None;
    }
    if random {
        let roll = rng();
        let roll = if roll.is_finite() { roll.clamp(0.0, 1.0) } else { 0.0 };
        let index = ((roll * positions.len() as f64).floor() as usize)
            .min(positions.len() - 1);
        return positions.get(index);
    }
    positions
        .iter()
        .find(|position| position.card.due.ms() <= now_ms)
}

pub fn grade_from_u8(grade: u8) -> Option<Grade> {
    Grade::from_u8(grade)
}

/// Schedules one graded card, mutating the position and appending a log entry
/// with the position FEN, exactly like `updateCardPerformance`.
pub fn update_card_performance(
    positions: &mut [Position],
    logs: &mut Vec<PracticeLog>,
    index: usize,
    grade: u8,
    now_ms: i64,
) -> bool {
    let Some(grade) = Grade::from_u8(grade) else {
        return false;
    };
    let Some(position) = positions.get_mut(index) else {
        return false;
    };
    let scheduler = Scheduler::default();
    let item = scheduler.review(&position.card, grade, now_ms);
    let fen = position.fen.clone();
    position.card = item.card;
    logs.push(PracticeLog { fen, log: item.log });
    true
}

pub fn get_next_review_times(
    card: &Card,
    now_ms: i64,
    enable_fuzz: bool,
) -> [Timestamp; 4] {
    let params = crate::scheduler::FsrsParams {
        enable_fuzz,
        ..Default::default()
    };
    Scheduler::new(params).next_review_times(card, now_ms)
}

fn js_round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

/// Formats a due date relative to `now_ms` (`< 1m`, `12m`, `3h`, `5d`, `2mo`).
pub fn format_review_interval(due_ms: i64, now_ms: i64) -> String {
    let diff_ms = (due_ms - now_ms) as f64;
    let diff_min = js_round(diff_ms / 60_000.0);
    let diff_hrs = js_round(diff_ms / 3_600_000.0);
    let diff_days = js_round(diff_ms / 86_400_000.0);
    if diff_min < 1 {
        return "< 1m".to_owned();
    }
    if diff_min < 60 {
        return format!("{diff_min}m");
    }
    if diff_hrs < 24 {
        return format!("{diff_hrs}h");
    }
    if diff_days < 30 {
        return format!("{diff_days}d");
    }
    format!("{}mo", js_round(diff_days as f64 / 30.0))
}

/// Normalizes persisted `deck-*` data (Zod passthrough behavior for logs).
pub fn normalize_practice_data(raw: &Value) -> PracticeData {
    let mut data = PracticeData::default();
    let Some(object) = raw.as_object() else {
        return data;
    };
    if let Some(positions) = object.get("positions").and_then(Value::as_array) {
        for raw_position in positions {
            let Some(obj) = raw_position.as_object() else {
                continue;
            };
            let Some(fen) = obj.get("fen").and_then(Value::as_str) else {
                continue;
            };
            let Some(answer) = obj.get("answer").and_then(Value::as_str) else {
                continue;
            };
            let Some(card_raw) = obj.get("card") else {
                continue;
            };
            let Ok(card) = serde_json::from_value::<Card>(card_raw.clone()) else {
                continue;
            };
            let answers = obj.get("answers").and_then(Value::as_array).map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            });
            data.positions.push(Position {
                fen: fen.to_owned(),
                answer: answer.to_owned(),
                answers,
                card,
            });
        }
    }
    if let Some(logs) = object.get("logs").and_then(Value::as_array) {
        for raw_log in logs {
            if raw_log.get("fen").and_then(Value::as_str).is_none() {
                continue;
            }
            if let Ok(log) = serde_json::from_value::<PracticeLog>(raw_log.clone()) {
                data.logs.push(log);
            }
        }
    }
    data
}

pub fn load_practice_data(json: &str) -> PracticeData {
    serde_json::from_str::<Value>(json)
        .map(|value| normalize_practice_data(&value))
        .unwrap_or_default()
}

pub fn save_practice_data(data: &PracticeData) -> String {
    serde_json::to_string(data).unwrap_or_else(|_| "{\"positions\":[],\"logs\":[]}".to_owned())
}

// ------------------------------------------------------------------ repertoire.ts

pub fn get_node_at_path(tree: &GameTree, path: &[usize]) -> u32 {
    let mut current = GameTree::ROOT;
    for &index in path {
        let node = tree.node(current);
        let Some(&child) = node.children.get(index) else {
            return current;
        };
        current = child;
    }
    current
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeStats {
    pub total: usize,
    pub leafs: usize,
    pub depth: usize,
}

pub fn get_tree_stats(tree: &GameTree) -> TreeStats {
    let mut total_nodes = 0usize;
    let mut leafs = 0usize;
    let mut depth = 0usize;
    let mut stack: Vec<(u32, usize)> = vec![(GameTree::ROOT, 0)];
    while let Some((node_id, node_depth)) = stack.pop() {
        total_nodes += 1;
        depth = depth.max(node_depth);
        let node = tree.node(node_id);
        if node.children.is_empty() {
            leafs += 1;
        }
        for &child in node.children.iter().rev() {
            stack.push((child, node_depth + 1));
        }
    }
    TreeStats {
        total: total_nodes.saturating_sub(1),
        leafs,
        depth,
    }
}

pub fn path_key(path: &[usize]) -> String {
    path.iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

pub fn user_parity(user_color: &str) -> u32 {
    if user_color == "black" { 1 } else { 0 }
}

/// Finds the next gap following the main branch; mirrors `findNextGap`.
pub fn find_next_gap(
    tree: &GameTree,
    start_path: &[usize],
    user_color: &str,
    coverage_map: &BTreeMap<String, f64>,
    games_map: &BTreeMap<String, f64>,
    min_games: u32,
) -> Option<Vec<usize>> {
    let parity = user_parity(user_color);
    fn visit(
        tree: &GameTree,
        node_id: u32,
        path: &mut Vec<usize>,
        start_len: usize,
        parity: u32,
        coverage_map: &BTreeMap<String, f64>,
        games_map: &BTreeMap<String, f64>,
        min_games: u32,
    ) -> Option<Vec<usize>> {
        let key = path_key(path);
        let coverage = coverage_map.get(&key).copied().unwrap_or(0.0);
        let games = games_map.get(&key).copied().unwrap_or(0.0);
        if coverage >= 1.0 || games < f64::from(min_games) {
            return None;
        }
        let node = tree.node(node_id);
        let is_user_turn = node.ply % 2 == parity;
        for (index, &child) in node.children.iter().enumerate() {
            path.push(index);
            if let Some(result) = visit(
                tree,
                child,
                path,
                start_len,
                parity,
                coverage_map,
                games_map,
                min_games,
            ) {
                return Some(result);
            }
            path.pop();
        }
        if path.len() > start_len {
            if (is_user_turn && node.children.is_empty()) || !is_user_turn {
                return Some(path.clone());
            }
        }
        None
    }
    let start_node = get_node_at_path(tree, start_path);
    let mut path = start_path.to_vec();
    visit(
        tree,
        start_node,
        &mut path,
        start_path.len(),
        parity,
        coverage_map,
        games_map,
        min_games,
    )
}

/// Finds the biggest gap by missing-game count; ties prefer the shallowest.
pub fn find_biggest_gap(
    tree: &GameTree,
    user_color: &str,
    coverage_map: &BTreeMap<String, f64>,
    games_map: &BTreeMap<String, f64>,
    missing_games_map: &BTreeMap<String, f64>,
    min_games: u32,
    start_path: &[usize],
) -> Option<Vec<usize>> {
    fn traverse(
        tree: &GameTree,
        node_id: u32,
        path: &mut Vec<usize>,
        start_len: usize,
        parity: u32,
        coverage_map: &BTreeMap<String, f64>,
        games_map: &BTreeMap<String, f64>,
        missing_games_map: &BTreeMap<String, f64>,
        min_games: u32,
        max_missing: &mut f64,
        best_path: &mut Option<Vec<usize>>,
    ) -> bool {
        let key = path_key(path);
        let coverage = coverage_map.get(&key).copied().unwrap_or(0.0);
        let games = games_map.get(&key).copied().unwrap_or(0.0);
        let missing = missing_games_map.get(&key).copied().unwrap_or(0.0);
        if coverage >= 1.0 || games < f64::from(min_games) {
            return false;
        }
        let node = tree.node(node_id);
        let is_user_turn = node.ply % 2 == parity;
        let mut child_has_gap = false;
        for (index, &child) in node.children.iter().enumerate() {
            path.push(index);
            let has_gap = traverse(
                tree,
                child,
                path,
                start_len,
                parity,
                coverage_map,
                games_map,
                missing_games_map,
                min_games,
                max_missing,
                best_path,
            );
            path.pop();
            if has_gap {
                child_has_gap = true;
            }
        }
        if path.len() > start_len {
            let is_gap = (is_user_turn && node.children.is_empty())
                || (!is_user_turn && !child_has_gap);
            if is_gap {
                if missing > *max_missing {
                    *max_missing = missing;
                    *best_path = Some(path.clone());
                } else if missing == *max_missing
                    && best_path.as_ref().is_some_and(|best| path.len() < best.len())
                {
                    *best_path = Some(path.clone());
                }
            }
        }
        true
    }
    let start_node = get_node_at_path(tree, start_path);
    let parity = user_parity(user_color);
    let mut path = start_path.to_vec();
    let mut max_missing = -1.0;
    let mut best_path = None;
    traverse(
        tree,
        start_node,
        &mut path,
        start_path.len(),
        parity,
        coverage_map,
        games_map,
        missing_games_map,
        min_games,
        &mut max_missing,
        &mut best_path,
    );
    best_path
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PositionMoveStat {
    pub san: String,
    pub games: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PositionMoves {
    pub moves: Vec<PositionMoveStat>,
    pub total: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverageResult {
    pub coverage_map: BTreeMap<String, f64>,
    pub games_map: BTreeMap<String, f64>,
    pub missing_games_map: BTreeMap<String, f64>,
}

/// Synchronous coverage calculation with the TS algorithm's principled
/// weighting; the caller supplies DB position lookups (external I/O stays in
/// the DB/app layer).
pub fn compute_tree_coverage(
    tree: &GameTree,
    user_color: &str,
    min_games: u32,
    start_path: &[usize],
    mut lookup: impl FnMut(&str) -> PositionMoves,
) -> CoverageResult {
    struct State<'a, F: FnMut(&str) -> PositionMoves> {
        tree: &'a GameTree,
        min_games: f64,
        lookup: F,
        result: CoverageResult,
        fen_coverage_cache: HashMap<String, f64>,
        fen_missing_cache: HashMap<String, f64>,
    }
    impl<'a, F: FnMut(&str) -> PositionMoves> State<'a, F> {
        fn get_db_moves(&mut self, fen: &str) -> PositionMoves {
            (self.lookup)(fen)
        }
        fn compute(&mut self, node_id: u32, path: &[usize], parity: u32) -> f64 {
            let (fen, has_children) = {
                let node = self.tree.node(node_id);
                (node.pos.to_fen(), !node.children.is_empty())
            };
            let key = path_key(path);
            if !has_children && self.fen_coverage_cache.contains_key(&fen) {
                let transposition = self.fen_coverage_cache[&fen];
                self.result.coverage_map.insert(key.clone(), transposition);
                let db = self.get_db_moves(&fen);
                self.result.games_map.insert(key.clone(), db.total as f64);
                self.result.missing_games_map.insert(
                    key,
                    self.fen_missing_cache.get(&fen).copied().unwrap_or(0.0),
                );
                return transposition;
            }
            if has_children && !self.fen_coverage_cache.contains_key(&fen) {
                let value = self.compute_node(node_id, path, parity);
                self.fen_coverage_cache.insert(fen, value);
                return value;
            }
            self.compute_node(node_id, path, parity)
        }
        fn compute_node(&mut self, node_id: u32, path: &[usize], parity: u32) -> f64 {
            let (fen, ply, child_ids, child_sans) = {
                let node = self.tree.node(node_id);
                let sans: Vec<String> = node
                    .children
                    .iter()
                    .map(|&child| self.tree.node(child).san.to_string())
                    .collect();
                (node.pos.to_fen(), node.ply, node.children.clone(), sans)
            };
            let key = path_key(path);
            let db = self.get_db_moves(&fen);
            let total_games = db.total as f64;
            self.result.games_map.insert(key.clone(), total_games);
            if total_games < self.min_games {
                self.result.coverage_map.insert(key.clone(), 1.0);
                self.result.missing_games_map.insert(key, 0.0);
                self.fen_missing_cache.insert(fen, 0.0);
                return 1.0;
            }
            let is_opponent_turn = ply % 2 != parity;
            if is_opponent_turn {
                if child_ids.is_empty() {
                    let partial = (self.min_games / total_games).min(1.0);
                    self.result.coverage_map.insert(key.clone(), partial);
                    let max_missing = db
                        .moves
                        .iter()
                        .filter(|mv| mv.games as f64 >= self.min_games)
                        .map(|mv| mv.games as f64)
                        .fold(0.0f64, f64::max);
                    self.result.missing_games_map.insert(key, max_missing);
                    self.fen_missing_cache.insert(fen, max_missing);
                    return partial;
                }
                let significant: Vec<&PositionMoveStat> = db
                    .moves
                    .iter()
                    .filter(|mv| mv.games as f64 >= self.min_games)
                    .collect();
                let significant_total: f64 =
                    significant.iter().map(|mv| mv.games as f64).sum();
                if significant_total == 0.0 {
                    self.result.coverage_map.insert(key.clone(), 1.0);
                    self.result.missing_games_map.insert(key, 0.0);
                    self.fen_missing_cache.insert(fen, 0.0);
                    return 1.0;
                }
                let mut coverage = 0.0;
                let mut max_missing_child = 0.0f64;
                for db_move in significant {
                    let child = child_sans
                        .iter()
                        .position(|san| san == &db_move.san)
                        .and_then(|index| child_ids.get(index).map(|&id| (index, id)));
                    if let Some((child_index, child_id)) = child {
                        let frequency = db_move.games as f64 / significant_total;
                        let mut child_path = path.to_vec();
                        child_path.push(child_index);
                        let child_coverage = self.compute(child_id, &child_path, parity);
                        coverage += frequency * child_coverage;
                    } else {
                        max_missing_child = max_missing_child.max(db_move.games as f64);
                    }
                }
                self.result.coverage_map.insert(key.clone(), coverage);
                self.result.missing_games_map.insert(key, max_missing_child);
                self.fen_missing_cache.insert(fen, max_missing_child);
                return coverage;
            }
            if child_ids.is_empty() {
                self.result.coverage_map.insert(key.clone(), 0.0);
                self.result.missing_games_map.insert(key, total_games);
                self.fen_missing_cache.insert(fen, total_games);
                return 0.0;
            }
            let mut child_path = path.to_vec();
            child_path.push(0);
            let child_coverage = self.compute(child_ids[0], &child_path, parity);
            self.result.coverage_map.insert(key.clone(), child_coverage);
            self.result.missing_games_map.insert(key, 0.0);
            self.fen_missing_cache.insert(fen, 0.0);
            child_coverage
        }
    }
    let parity = user_parity(user_color);
    let mut state = State {
        tree,
        min_games: f64::from(min_games),
        lookup: &mut lookup,
        result: CoverageResult::default(),
        fen_coverage_cache: HashMap::new(),
        fen_missing_cache: HashMap::new(),
    };
    let start_node = get_node_at_path(tree, start_path);
    state.compute(start_node, start_path, parity);
    state.result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::State;

    fn tree() -> GameTree {
        let mut tree = GameTree::new();
        let e4 = tree.add_san(GameTree::ROOT, "e4").unwrap();
        let e5 = tree.add_san(e4, "e5").unwrap();
        tree.add_san(e5, "Nf3").unwrap();
        tree.add_san(e5, "Bc4").unwrap();
        tree.add_san(e4, "c5").unwrap();
        tree
    }

    #[test]
    fn deck_builds_cards_for_sides_and_merges_answers() {
        let tree = tree();
        let white = build_from_tree(&tree, DeckColor::White, &[]);
        let black = build_from_tree(&tree, DeckColor::Black, &[]);
        let both = build_from_tree(&tree, DeckColor::Both, &[]);
        assert!(white.iter().any(|p| p.answer == "Nf3" || p.answer == "Bc4"));
        assert!(black.iter().any(|p| p.answer == "e5" || p.answer == "c5"));
        assert!(both.len() >= white.len() + black.len());
        let e5_card = white
            .iter()
            .find(|p| p.answers.as_ref().is_some_and(|a| a.contains(&"Nf3".to_owned())))
            .unwrap();
        assert_eq!(e5_card.answers.as_ref().unwrap(), &vec!["Nf3".to_owned(), "Bc4".to_owned()]);
        assert!(is_answer_correct(e5_card, "Nf3"));
        assert!(is_answer_correct(e5_card, "Bc4"));
        assert!(!is_answer_correct(e5_card, "Qh5"));
        let synced = sync_deck(&both, &tree, DeckColor::Both, &[]);
        assert_eq!(synced.added, 0);
        assert_eq!(synced.removed, 0);
        assert_eq!(synced.positions.len(), both.len());
    }

    #[test]
    fn deck_drills_below_start_path() {
        let mut tree = GameTree::new();
        let e4 = tree.add_san(GameTree::ROOT, "e4").unwrap();
        let e5 = tree.add_san(e4, "e5").unwrap();
        tree.add_san(e5, "Nf3").unwrap();
        let d4 = tree.add_san(GameTree::ROOT, "d4").unwrap();
        let d5 = tree.add_san(d4, "d5").unwrap();
        tree.add_san(d5, "Nc3").unwrap();
        let cards = build_from_tree(&tree, DeckColor::Both, &[1]);
        let answers: Vec<&str> = cards.iter().map(|c| c.answer.as_str()).collect();
        assert_eq!(answers, vec!["Nc3"]);
    }

    #[test]
    fn status_stats_review_and_interval_formatting() {
        let positions = vec![
            Position { fen: "a".into(), answer: "x".into(), answers: None, card: Card::new(0) },
            Position {
                fen: "b".into(),
                answer: "y".into(),
                answers: None,
                card: Card { reps: 1, due: Timestamp(100), ..Card::new(0) },
            },
        ];
        assert_eq!(get_position_status(&positions[0].card, 0), PositionStatus::Unseen);
        assert_eq!(get_position_status(&positions[1].card, 200), PositionStatus::Due);
        assert_eq!(get_position_status(&positions[1].card, 50), PositionStatus::Practiced);
        let stats = get_deck_stats(&positions, 50);
        assert_eq!(stats.total, 2);
        assert_eq!(stats.unseen, 1);
        assert_eq!(stats.practiced, 1);
        assert_eq!(stats.next_due, Some(Timestamp(100)));
        assert_eq!(get_card_for_review(&positions, false, 50, &mut || 0.0), None);
        assert_eq!(get_card_for_review(&positions, true, 0, &mut || 0.0).unwrap().fen, "a");

        let mut deck = vec![Position { fen: "b".into(), answer: "y".into(), answers: None, card: Card::new(0) }];
        let mut logs = Vec::new();
        assert!(update_card_performance(&mut deck, &mut logs, 0, 3, 1000));
        assert_eq!(deck[0].card.reps, 1);
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].fen, "b");
        assert_eq!(logs[0].log.rating.as_u8(), 3);
        assert!(!update_card_performance(&mut deck, &mut logs, 0, 0, 2000));

        assert_eq!(format_review_interval(0, 0), "< 1m");
        assert_eq!(format_review_interval(120_000, 0), "2m");
        assert_eq!(format_review_interval(2 * 3_600_000, 0), "2h");
        assert_eq!(format_review_interval(2 * 86_400_000, 0), "2d");
        assert_eq!(format_review_interval(60 * 86_400_000, 0), "2mo");

        let data = PracticeData { positions: vec![deck[0].clone()], logs };
        let restored = load_practice_data(&save_practice_data(&data));
        assert_eq!(restored, data);
        assert_eq!(deck_storage_key("file", 2), "deck-file-2");
        assert_eq!(deck[0].card.state, State::Learning);
    }

    #[test]
    fn repertoire_stats_coverage_and_gaps() {
        let tree = tree();
        let stats = get_tree_stats(&tree);
        assert_eq!(stats.total, 5);
        assert_eq!(stats.depth, 3);
        assert!(stats.leafs >= 2);

        let mut coverage = BTreeMap::new();
        let mut games = BTreeMap::new();
        let mut missing = BTreeMap::new();
        // Make child path "0" a gap (opponent turn with no children would be
        // a gap, but children exist; set coverage 0.5 on "0").
        coverage.insert("".to_owned(), 0.5);
        games.insert("".to_owned(), 100.0);
        coverage.insert("0".to_owned(), 0.5);
        games.insert("0".to_owned(), 100.0);
        coverage.insert("0,0".to_owned(), 1.0);
        games.insert("0,0".to_owned(), 100.0);
        assert_eq!(
            find_next_gap(&tree, &[], "white", &coverage, &games, 10),
            Some(vec![0])
        );
        let mut missing_map = BTreeMap::new();
        missing_map.insert("".to_owned(), 50.0);
        missing_map.insert("0".to_owned(), 20.0);
        assert_eq!(
            find_biggest_gap(&tree, "white", &coverage, &games, &missing_map, 10, &[]),
            Some(vec![0])
        );

        let result = compute_tree_coverage(&tree, "white", 10, &[], |fen| {
            if fen.contains("rnbqkbnr") {
                PositionMoves {
                    moves: vec![PositionMoveStat { san: "e4".into(), games: 100 }],
                    total: 100,
                }
            } else {
                PositionMoves::default()
            }
        });
        assert!(!result.coverage_map.is_empty());
    }
}
