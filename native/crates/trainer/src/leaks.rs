//! Leak and book-gap analysis from real games against a repertoire.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chess_core::{Color, GamePosition};

use crate::repertoire::{clean_san, PositionKey, Repertoire, Side};

/// A game reduced to what leak analysis needs. `score` is the user's result
/// (0, 0.5, 1).
#[derive(Clone, Debug, PartialEq)]
pub struct GameLine {
    pub sans: Vec<String>,
    pub user_white: bool,
    pub score: f32,
}

/// A move where the user left the repertoire.
#[derive(Clone, Debug, PartialEq)]
pub struct Leak {
    /// Moves before the deviation.
    pub path: Vec<String>,
    /// What the user played.
    pub played: String,
    /// The prepared move, or `None` if the node has no answer.
    pub prepared: Option<String>,
    pub games: u32,
    /// The user's average score in these games.
    pub score: f32,
    /// The user's average score in other games reaching the prepared move.
    pub prepared_score: Option<f32>,
}

/// A position repeated in the user's games where the repertoire has no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookGap {
    /// Moves up to and including the first move beyond the book.
    pub path: Vec<String>,
    pub games: u32,
}

/// A hook for turning a user's mistake into a personal puzzle. The solution
/// line must be supplied by the caller (from engine analysis or the prepared
/// continuation) to build a [`crate::Puzzle`] with a `MyGame` source.
#[derive(Clone, Debug, PartialEq)]
pub struct MistakeHook {
    /// FEN of the position where the user moved, before the mistake.
    pub fen_before: String,
    pub position_key: PositionKey,
    pub user_side: Side,
    pub played_san: String,
    pub prepared_san: Option<String>,
    pub games: u32,
    pub score: f32,
}

/// Repertoire moves indexed by exact position key, built once per scan.
pub struct RepertoireIndex<'a> {
    repertoire: &'a Repertoire,
    moves: HashMap<PositionKey, Vec<Arc<str>>>,
    present: HashSet<PositionKey>,
}

struct Walk<'i> {
    keys: Vec<Option<PositionKey>>,
    moves: Vec<Option<&'i [Arc<str>]>>,
}

impl<'a> RepertoireIndex<'a> {
    pub fn new(repertoire: &'a Repertoire) -> Self {
        let mut moves: HashMap<PositionKey, Vec<Arc<str>>> = HashMap::new();
        let mut present = HashSet::new();
        for node in repertoire.nodes() {
            present.insert(node.position.clone());
            for &child in &node.children {
                let child = repertoire.node(child);
                let san: Arc<str> = Arc::from(clean_san(&child.san));
                let list = moves.entry(node.position.clone()).or_default();
                if !list.iter().any(|entry| entry.as_ref() == san.as_ref()) {
                    list.push(san);
                }
            }
        }
        Self {
            repertoire,
            moves,
            present,
        }
    }

    fn walk(&self, sans: &[String]) -> Walk<'_> {
        let mut keys = Vec::with_capacity(sans.len() + 1);
        let mut moves = Vec::with_capacity(sans.len() + 1);
        let mut pos = self.repertoire.root_position().ok();
        let empty: &[Arc<str>] = &[];
        for ply in 0..=sans.len() {
            let key = pos.as_ref().map(PositionKey::from_position);
            let prepared = key.as_ref().and_then(|key| match self.moves.get(key) {
                Some(list) => Some(list.as_slice()),
                None if self.present.contains(key) => Some(empty),
                None => None,
            });
            moves.push(prepared);
            keys.push(key);
            let Some(san) = sans.get(ply) else {
                break;
            };
            pos = pos.and_then(|mut position| {
                let mv = position.parse_san(san).ok()?;
                position.play(mv).ok()?;
                Some(position)
            });
        }
        Walk { keys, moves }
    }

    /// First ply where the user left the repertoire on their own move.
    pub fn deviation(&self, sans: &[String], user_white: bool) -> Option<usize> {
        if !matches!(
            (self.repertoire.side, user_white),
            (Side::White, true) | (Side::Black, false)
        ) {
            return None;
        }
        first_deviation(&self.walk(sans), sans, user_white)
    }

    pub fn prepared_moves(&self, key: &PositionKey) -> Option<&[Arc<str>]> {
        self.moves.get(key).map(Vec::as_slice)
    }
}

fn first_deviation(walk: &Walk<'_>, sans: &[String], user_white: bool) -> Option<usize> {
    for (ply, san) in sans.iter().enumerate() {
        let Some(moves) = walk.moves.get(ply).copied().flatten() else {
            continue;
        };
        if moves.is_empty() {
            continue;
        }
        let clean = clean_san(san);
        let user_move = (ply % 2 == 0) == user_white;
        if user_move && !moves.iter().any(|entry| entry.as_ref() == clean) {
            return Some(ply);
        }
    }
    None
}

fn position_fen_at(repertoire: &Repertoire, sans: &[String], plies: usize) -> String {
    let Ok(mut pos) = repertoire.root_position() else {
        return String::new();
    };
    for san in sans.iter().take(plies) {
        let Ok(mv) = pos.parse_san(san) else {
            break;
        };
        if pos.play(mv).is_err() {
            break;
        }
    }
    pos.to_fen()
}

struct LeakRecord {
    leak: Leak,
    key: PositionKey,
}

fn collect_leaks(repertoire: &Repertoire, games: &[GameLine]) -> Vec<LeakRecord> {
    #[derive(Default)]
    struct Tally {
        games: u32,
        score: f32,
    }
    let index = RepertoireIndex::new(repertoire);
    let mut leaks: HashMap<(PositionKey, String), Tally> = HashMap::new();
    let mut followed: HashMap<(PositionKey, String), Tally> = HashMap::new();
    let mut paths: HashMap<PositionKey, Vec<String>> = HashMap::new();
    let user_white = matches!(repertoire.side, Side::White);
    for game in games {
        let walk = index.walk(&game.sans);
        let deviated = if game.user_white == user_white {
            first_deviation(&walk, &game.sans, game.user_white)
        } else {
            None
        };
        if let Some(ply) = deviated
            && let Some(key) = walk.keys.get(ply).cloned().flatten()
        {
            paths
                .entry(key.clone())
                .or_insert_with(|| game.sans[..ply].to_vec());
            let tally = leaks.entry((key, game.sans[ply].clone())).or_default();
            tally.games = tally.games.saturating_add(1);
            tally.score += game.score;
        }
        let end = deviated.unwrap_or(game.sans.len());
        for ply in 0..end {
            let Some(key) = walk.keys.get(ply).cloned().flatten() else {
                continue;
            };
            let tally = followed
                .entry((key, game.sans[ply].clone()))
                .or_default();
            tally.games = tally.games.saturating_add(1);
            tally.score += game.score;
        }
    }
    let mut out: Vec<LeakRecord> = leaks
        .into_iter()
        .map(|((key, played), tally)| {
            let path = paths.get(&key).cloned().unwrap_or_default();
            let prepared = index
                .moves
                .get(&key)
                .and_then(|moves| moves.first())
                .map(|san| san.to_string());
            let prepared_score = prepared.as_ref().and_then(|san| {
                followed
                    .get(&(key.clone(), san.clone()))
                    .map(|tally| tally.score / tally.games.max(1) as f32)
            });
            LeakRecord {
                leak: Leak {
                    score: tally.score / tally.games.max(1) as f32,
                    games: tally.games,
                    path,
                    played,
                    prepared,
                    prepared_score,
                },
                key,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.leak
            .games
            .cmp(&a.leak.games)
            .then(a.leak.path.len().cmp(&b.leak.path.len()))
            .then(a.leak.played.cmp(&b.leak.played))
    });
    out
}

/// Groups user deviations by exact position, most frequent first.
pub fn find_leaks(repertoire: &Repertoire, games: &[GameLine]) -> Vec<Leak> {
    collect_leaks(repertoire, games)
        .into_iter()
        .map(|record| record.leak)
        .collect()
}

/// Mistake hooks with the pre-move FEN, for building personal puzzles.
pub fn mistake_hooks(repertoire: &Repertoire, games: &[GameLine]) -> Vec<MistakeHook> {
    let side = repertoire.side;
    collect_leaks(repertoire, games)
        .into_iter()
        .map(|record| {
            let fen_before =
                position_fen_at(repertoire, &record.leak.path, record.leak.path.len());
            MistakeHook {
                fen_before,
                position_key: record.key,
                user_side: side,
                played_san: record.leak.played,
                prepared_san: record.leak.prepared,
                games: record.leak.games,
                score: record.leak.score,
            }
        })
        .collect()
}

/// Positions the user's games keep reaching where the repertoire has no answer.
pub fn find_book_gaps(repertoire: &Repertoire, games: &[GameLine]) -> Vec<BookGap> {
    let index = RepertoireIndex::new(repertoire);
    let user_white = matches!(repertoire.side, Side::White);
    let mut gaps: HashMap<PositionKey, (Vec<String>, u32)> = HashMap::new();
    for game in games {
        if game.user_white != user_white {
            continue;
        }
        let walk = index.walk(&game.sans);
        for ply in 0..game.sans.len() {
            let Some(moves) = walk.moves.get(ply).copied().flatten() else {
                break;
            };
            let clean = clean_san(&game.sans[ply]);
            if moves.iter().any(|entry| entry.as_ref() == clean) {
                continue;
            }
            let opponent_move = (ply % 2 == 0) != game.user_white;
            if moves.is_empty()
                && opponent_move
                && let Some(Some(key)) = walk.keys.get(ply + 1)
            {
                let path = game.sans[..=ply].to_vec();
                gaps
                    .entry((*key).clone())
                    .or_insert_with(|| (path, 0))
                    .1 += 1;
            }
            break;
        }
    }
    let mut out: Vec<BookGap> = gaps
        .into_values()
        .map(|(path, games)| BookGap { path, games })
        .collect();
    out.sort_by(|a, b| b.games.cmp(&a.games).then(a.path.cmp(&b.path)));
    out
}

/// The side to move in a game line at `ply`, for callers building drills.
pub fn side_to_move_at(repertoire: &Repertoire, sans: &[String], ply: usize) -> Option<Color> {
    let mut pos: GamePosition = repertoire.root_position().ok()?;
    for san in sans.iter().take(ply) {
        let mv = pos.parse_san(san).ok()?;
        pos.play(mv).ok()?;
    }
    Some(pos.turn())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repertoire::Side;

    fn line(moves: &str, user_white: bool, score: f32) -> GameLine {
        GameLine {
            sans: moves.split(' ').map(str::to_owned).collect(),
            user_white,
            score,
        }
    }

    fn rep() -> Repertoire {
        let mut rep = Repertoire::new("r", Side::White);
        rep.add_line(&["e4", "c5", "Nf3", "d6", "d4"]).unwrap();
        rep
    }

    #[test]
    fn deviation_only_counts_the_users_moves() {
        let rep = rep();
        let index = RepertoireIndex::new(&rep);
        let user_left = line("e4 c5 Nc3 d6", true, 1.0);
        assert_eq!(index.deviation(&user_left.sans, true), Some(2));
        let opponent_left = line("e4 e6 d4", true, 1.0);
        assert_eq!(index.deviation(&opponent_left.sans, true), None);
        let in_book = line("e4 c5 Nf3 d6 d4 cxd4", true, 1.0);
        assert_eq!(index.deviation(&in_book.sans, true), None);
        assert_eq!(index.deviation(&user_left.sans, false), None);
    }

    #[test]
    fn index_matches_moves_after_for_every_prefix() {
        let mut rep = rep();
        rep.add_line(&["Nf3", "Nf6", "g3", "g6", "Bg2"]).unwrap();
        rep.add_line(&["g3", "g6", "Nf3", "Nf6", "Bg2"]).unwrap();
        rep.add_line(&["e4", "e6", "d4"]).unwrap();
        let index = RepertoireIndex::new(&rep);
        for moves in [
            "e4 c5 Nf3 d6 d4 cxd4",
            "e4 c5 Nc3 d6 Nf3",
            "g3 g6 Nf3 Nf6 Bg2 a6 d3",
            "Nf3 Nf6 g3 g6 Bg2+ a6",
            "e4 e6 d4 d5 e5",
            "e4 e6 Ke2 d5 Qx9 e5",
            "d4 d5",
        ] {
            let game = line(moves, true, 1.0);
            let walk = index.walk(&game.sans);
            for ply in 0..=game.sans.len() {
                let path = &game.sans[..ply];
                let expected: Option<Vec<&str>> = rep
                    .moves_after(path)
                    .map(|moves| moves.iter().map(|node| clean_san(&node.san)).collect());
                let actual = walk.moves[ply].map(|moves| {
                    moves.iter().map(|san| &**san).collect::<Vec<_>>()
                });
                assert_eq!(actual, expected, "{path:?}");
                assert_eq!(walk.keys[ply], rep.position_key(path), "{path:?}");
            }
        }
    }

    #[test]
    fn book_gaps_count_opponent_moves_past_the_end_of_book() {
        let mut rep = rep();
        rep.add_line(&["e4", "e6", "d4"]).unwrap();
        let games = [
            line("e4 e6 d4 a6 Nf3", true, 1.0),
            line("e4 e6 d4 a6 c4", true, 0.0),
            line("e4 e6 Nf3 d5", true, 0.0),
        ];
        let gaps = find_book_gaps(&rep, &games);
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].games, 2);
        assert_eq!(gaps[0].path.join(" "), "e4 e6 d4 a6");
    }

    #[test]
    fn transposed_games_share_leak_and_gap_tallies() {
        let mut rep = Repertoire::new("r", Side::White);
        rep.add_line(&["Nf3", "Nf6", "g3", "g6", "Bg2"]).unwrap();
        rep.add_line(&["g3", "g6", "Nf3", "Nf6", "Bg2"]).unwrap();
        let games = [
            line("Nf3 Nf6 g3 g6 d3", true, 0.0),
            line("g3 g6 Nf3 Nf6 d3", true, 1.0),
        ];
        let leaks = find_leaks(&rep, &games);
        assert_eq!(leaks.len(), 1);
        assert_eq!(leaks[0].games, 2);
        let games = [
            line("Nf3 Nf6 g3 g6 Bg2 a6", true, 0.0),
            line("g3 g6 Nf3 Nf6 Bg2 a6", true, 1.0),
        ];
        let gaps = find_book_gaps(&rep, &games);
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].games, 2);
    }

    #[test]
    fn leaks_group_by_position_with_scores() {
        let rep = rep();
        let games = [
            line("e4 c5 Nc3 d6", true, 0.0),
            line("e4 c5 Nc3 Nc6", true, 1.0),
            line("e4 c5 c3 d5", true, 0.0),
            line("e4 c5 Nf3 d6 d4", true, 1.0),
            line("e4 c5 Nf3 e6", true, 0.5),
        ];
        let leaks = find_leaks(&rep, &games);
        assert_eq!(leaks.len(), 2);
        assert_eq!(leaks[0].played, "Nc3");
        assert_eq!(leaks[0].games, 2);
        assert!((leaks[0].score - 0.5).abs() < f32::EPSILON);
        assert_eq!(leaks[0].prepared.as_deref(), Some("Nf3"));
        assert!((leaks[0].prepared_score.unwrap() - 0.75).abs() < f32::EPSILON);
    }

    #[test]
    fn mistake_hooks_expose_pre_move_fen() {
        let rep = rep();
        let games = [line("e4 c5 Nc3 d6", true, 0.0)];
        let hooks = mistake_hooks(&rep, &games);
        assert_eq!(hooks.len(), 1);
        assert_eq!(hooks[0].position_key, rep.position_key(&["e4", "c5"]).unwrap());
        assert_eq!(hooks[0].prepared_san.as_deref(), Some("Nf3"));
        assert!(hooks[0].fen_before.starts_with("rnbqkbnr"));
        let pos = GamePosition::from_fen(&hooks[0].fen_before).unwrap();
        assert!(pos.parse_san("Nc3").is_ok());
    }

    #[test]
    fn variant_leaks_work_on_crazyhouse_positions() {
        let mut rep = Repertoire::from_fen_variant(
            "zh",
            Side::White,
            "4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1",
            chess_core::Variant::Crazyhouse,
        )
        .unwrap();
        rep.add_line(&["Q@a1"]).unwrap();
        let games = [line("Q@a1 Kd7 Q@b2", true, 1.0)];
        let gaps = find_book_gaps(&rep, &games);
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].path, vec!["Q@a1".to_owned(), "Kd7".to_owned()]);
    }
}
