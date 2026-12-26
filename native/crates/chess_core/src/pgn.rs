//! PGN parsing and writing with variations, comments, NAGs and variant tags.
//! Adapted from Disservin/fast (GPL-3.0-or-later).

use std::{fmt::Write as _, ops::ControlFlow, sync::Arc};

use pgn_reader::{Nag, Outcome, RawComment, RawTag, Reader, SanPlus, Skip, Visitor};
use thiserror::Error;

use crate::{GameTree, NodeId, Variant};

#[derive(Debug, Error)]
pub enum PgnError {
    #[error("illegal or unreadable move {san} in game {game}: {reason}")]
    Move {
        game: usize,
        san: String,
        reason: String,
    },
    #[error("invalid FEN header in game {game}: {reason}")]
    Fen { game: usize, reason: String },
    #[error("could not read PGN: {0}")]
    Io(#[from] std::io::Error),
}

struct TreeVisitor {
    game: usize,
}

struct Movetext {
    tree: GameTree,
    current: NodeId,
    stack: Vec<NodeId>,
}

impl Visitor for TreeVisitor {
    type Tags = Vec<(String, String)>;
    type Movetext = Movetext;
    type Output = Result<GameTree, PgnError>;

    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        self.game += 1;
        ControlFlow::Continue(Vec::new())
    }

    fn tag(
        &mut self,
        tags: &mut Self::Tags,
        name: &[u8],
        value: RawTag<'_>,
    ) -> ControlFlow<Self::Output> {
        tags.push((
            String::from_utf8_lossy(name).into_owned(),
            value.decode_utf8_lossy().into_owned(),
        ));
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, tags: Self::Tags) -> ControlFlow<Self::Output, Self::Movetext> {
        let tags: Vec<(String, String)> = tags
            .into_iter()
            .map(|(key, value)| {
                let canonical = if key.eq_ignore_ascii_case("variant") {
                    Some("Variant")
                } else if key.eq_ignore_ascii_case("fen") {
                    Some("FEN")
                } else if key.eq_ignore_ascii_case("setup") {
                    Some("SetUp")
                } else if key.eq_ignore_ascii_case("result") {
                    Some("Result")
                } else {
                    None
                };
                (canonical.map_or(key, |name| name.to_owned()), value)
            })
            .collect();
        let fen = tags
            .iter()
            .find(|(key, _)| key == "FEN")
            .map(|(_, value)| value.trim().to_owned());
        let raw_variant = tags
            .iter()
            .find(|(key, _)| key == "Variant")
            .map(|(_, value)| value.clone());
        let known_variant = raw_variant.as_deref().and_then(Variant::from_name);
        let mut tree = match &fen {
            Some(fen) => {
                let detected = Variant::from_fen(fen);
                let mut variant = known_variant.or(detected).unwrap_or_default();
                // Unambiguous FEN markers (pockets, 3-check counters, Horde/Racing
                // Kings boards, Chess960 castling) override a generic Standard tag.
                if variant == Variant::Standard {
                    if let Some(detected) = detected {
                        if detected != Variant::Standard {
                            variant = detected;
                        }
                    }
                }
                match GameTree::from_fen_variant(fen, variant) {
                    Ok(tree) => tree,
                    Err(reason) => {
                        return ControlFlow::Break(Err(PgnError::Fen {
                            game: self.game,
                            reason: reason.to_string(),
                        }));
                    }
                }
            }
            None => match known_variant {
                Some(Variant::Chess960) => GameTree::chess960(518),
                Some(variant) => GameTree::from_variant(variant),
                None => GameTree::new(),
            },
        };
        let root_fen = tree.fen(GameTree::ROOT);
        let effective_variant = tree.variant;
        tree.headers = tags;
        // Normalize known Variant names to their canonical PGN header; preserve
        // unknown tags verbatim.
        if let Some(variant) = known_variant {
            tree.set_header("Variant", variant.pgn_header());
        } else if let Some(raw) = &raw_variant {
            tree.set_header("Variant", raw);
        } else if effective_variant != Variant::Standard {
            tree.set_header("Variant", effective_variant.pgn_header());
        }
        if effective_variant == Variant::Chess960 {
            tree.set_header("SetUp", "1");
            if tree.header("FEN").is_none() {
                tree.set_header("FEN", &root_fen);
            }
        } else if tree.node(GameTree::ROOT).pos.to_fen() != effective_variant.start_fen() {
            if tree.header("SetUp").is_none() {
                tree.set_header("SetUp", "1");
            }
            if tree.header("FEN").is_none() {
                tree.set_header("FEN", &root_fen);
            }
        }
        ControlFlow::Continue(Movetext {
            tree,
            current: GameTree::ROOT,
            stack: Vec::new(),
        })
    }

    fn san(
        &mut self,
        movetext: &mut Self::Movetext,
        san_plus: SanPlus,
    ) -> ControlFlow<Self::Output> {
        let parsed = {
            let pos = movetext.tree.node(movetext.current).pos.as_position();
            san_plus.san.to_move(pos)
        };
        match parsed {
            Ok(mv) => {
                movetext.current = movetext.tree.add_move(movetext.current, mv);
                ControlFlow::Continue(())
            }
            Err(err) => ControlFlow::Break(Err(PgnError::Move {
                game: self.game,
                san: san_plus.to_string(),
                reason: err.to_string(),
            })),
        }
    }

    fn nag(&mut self, movetext: &mut Self::Movetext, nag: Nag) -> ControlFlow<Self::Output> {
        movetext
            .tree
            .node_mut(movetext.current)
            .nags
            .push(nag.0);
        ControlFlow::Continue(())
    }

    fn comment(
        &mut self,
        movetext: &mut Self::Movetext,
        comment: RawComment<'_>,
    ) -> ControlFlow<Self::Output> {
        let text = String::from_utf8_lossy(comment.as_bytes());
        let text = text.trim();
        if !text.is_empty() {
            let node = movetext.tree.node_mut(movetext.current);
            let mut combined = String::with_capacity(node.comment.len() + text.len() + 1);
            if !node.comment.is_empty() {
                combined.push_str(&node.comment);
                combined.push(' ');
            }
            combined.push_str(text);
            node.comment = Arc::from(combined);
        }
        ControlFlow::Continue(())
    }

    fn begin_variation(
        &mut self,
        movetext: &mut Self::Movetext,
    ) -> ControlFlow<Self::Output, Skip> {
        // A variation replaces the last move played, so it starts at that move's parent.
        let Some(parent) = movetext.tree.node(movetext.current).parent else {
            return ControlFlow::Continue(Skip(true));
        };
        movetext.stack.push(movetext.current);
        movetext.current = parent;
        ControlFlow::Continue(Skip(false))
    }

    fn end_variation(&mut self, movetext: &mut Self::Movetext) -> ControlFlow<Self::Output> {
        if let Some(previous) = movetext.stack.pop() {
            movetext.current = previous;
        }
        ControlFlow::Continue(())
    }

    fn outcome(
        &mut self,
        movetext: &mut Self::Movetext,
        outcome: Outcome,
    ) -> ControlFlow<Self::Output> {
        if movetext.tree.header("Result").is_none() {
            movetext.tree.set_header("Result", &outcome.to_string());
        }
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, movetext: Self::Movetext) -> Self::Output {
        Ok(movetext.tree)
    }
}

/// Parses every game of a PGN document into trees (including variations).
pub fn parse_pgn(text: &str) -> Result<Vec<GameTree>, PgnError> {
    let mut reader = Reader::new(std::io::Cursor::new(text));
    let mut visitor = TreeVisitor { game: 0 };
    let mut games = Vec::new();
    while let Some(game) = reader.read_game(&mut visitor)? {
        games.push(game?);
    }
    Ok(games)
}

fn write_moves(tree: &GameTree, start: NodeId, out: &mut Vec<String>, mut force_number: bool) {
    let mut current = start;
    loop {
        let children = &tree.node(current).children;
        let Some(&main) = children.first() else {
            return;
        };
        write_move(tree, main, out, force_number);
        force_number = false;
        let has_comment = !tree.node(main).comment.is_empty();
        for &variation in &children[1..] {
            let mut inner = Vec::new();
            write_move(tree, variation, &mut inner, true);
            let continuation_number = !tree.node(variation).comment.is_empty();
            write_moves(tree, variation, &mut inner, continuation_number);
            // perf: build variation token directly instead of join+format temporaries.
            let mut token = String::with_capacity(inner.iter().map(String::len).sum::<usize>() + inner.len() + 1);
            token.push('(');
            for (i, part) in inner.iter().enumerate() {
                if i > 0 {
                    token.push(' ');
                }
                token.push_str(part);
            }
            token.push(')');
            out.push(token);
            force_number = true;
        }
        if has_comment {
            force_number = true;
        }
        current = main;
    }
}

fn write_move(tree: &GameTree, id: NodeId, out: &mut Vec<String>, force_number: bool) {
    let node = tree.node(id);
    let white = node.ply % 2 == 1;
    let san: &str = &node.san;
    // perf: write directly into token buffers.
    let mut text = String::new();
    if white {
        let _ = write!(text, "{}. {}", node.ply.div_ceil(2), san);
    } else if force_number {
        let _ = write!(text, "{}... {}", node.ply / 2, san);
    } else {
        text.push_str(san);
    }
    out.push(text);
    for nag in &node.nags {
        let mut token = String::new();
        let _ = write!(token, "${nag}");
        out.push(token);
    }
    if !node.comment.is_empty() {
        let comment: &str = &node.comment;
        let mut token = String::with_capacity(comment.len() + 4);
        token.push_str("{ ");
        // perf: fast path when comment has no '}' to escape.
        if comment.as_bytes().contains(&b'}') {
            token.push_str(&comment.replace('}', ")"));
        } else {
            token.push_str(comment);
        }
        token.push_str(" }");
        out.push(token);
    }
}

/// Writes the whole game, seven-tag roster first.
pub fn write_pgn(tree: &GameTree) -> String {
    const ROSTER: [&str; 7] = ["Event", "Site", "Date", "Round", "White", "Black", "Result"];
    let mut out = String::new();
    for name in ROSTER {
        let default = match name {
            "Date" => "????.??.??",
            "Result" => "*",
            _ => "?",
        };
        let value = tree.header(name).unwrap_or(default);
        // perf: write tags directly into output buffer with fast-path escaping.
        out.push('[');
        out.push_str(name);
        out.push_str(" \"");
        push_escaped(&mut out, value);
        out.push_str("\"]\n");
    }
    let mut wrote_variant = false;
    for (key, value) in &tree.headers {
        if ROSTER.contains(&key.as_str()) {
            continue;
        }
        if key == "Variant" {
            wrote_variant = true;
        }
        out.push('[');
        out.push_str(key);
        out.push_str(" \"");
        push_escaped(&mut out, value);
        out.push_str("\"]\n");
    }
    if !wrote_variant && tree.variant != Variant::Standard {
        out.push_str("[Variant \"");
        push_escaped(&mut out, tree.variant.pgn_header());
        out.push_str("\"]\n");
    }
    if tree.variant == Variant::Chess960 {
        if tree.header("SetUp").is_none() {
            out.push_str("[SetUp \"1\"]\n");
        }
        if tree.header("FEN").is_none() {
            out.push_str("[FEN \"");
            let fen = tree.fen(GameTree::ROOT);
            push_escaped(&mut out, &fen);
            out.push_str("\"]\n");
        }
    }
    out.push('\n');
    let mut tokens = Vec::new();
    let root = tree.node(GameTree::ROOT);
    if !root.comment.is_empty() {
        let mut token = String::with_capacity(root.comment.len() + 4);
        token.push_str("{ ");
        if root.comment.as_bytes().contains(&b'}') {
            token.push_str(&root.comment.replace('}', ")"));
        } else {
            token.push_str(&root.comment);
        }
        token.push_str(" }");
        tokens.push(token);
    }
    write_moves(
        tree,
        GameTree::ROOT,
        &mut tokens,
        !root.pos.turn().is_white(),
    );
    tokens.push(tree.header("Result").unwrap_or("*").to_owned());
    out.push_str(&wrap(&tokens));
    out.push('\n');
    out
}

/// Movetext from `id` onward including variations, for "copy PGN from here".
pub fn write_pgn_from(tree: &GameTree, id: NodeId) -> String {
    let mut tokens = Vec::new();
    write_move(tree, id, &mut tokens, true);
    write_moves(tree, id, &mut tokens, false);
    wrap(&tokens)
}

fn push_escaped(out: &mut String, value: &str) {
    // perf: single-pass escape into existing buffer.
    if !value.as_bytes().iter().any(|&b| b == b'\\' || b == b'"') {
        out.push_str(value);
        return;
    }
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(ch),
        }
    }
}

fn wrap(tokens: &[String]) -> String {
    let mut out = String::new();
    let mut width = 0;
    for token in tokens {
        if width > 0 && width + token.len() + 1 > 80 {
            out.push('\n');
            width = 0;
        } else if width > 0 {
            out.push(' ');
            width += 1;
        }
        out.push_str(token);
        width += token.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GamePosition, GameEnd, GameOutcome, WinReason};

    const ANNOTATED: &str = r#"[Event "Club league"]
[White "A"]
[Black "B"]
[Result "1-0"]

{ Opening note } 1. e4 c5 $1 2. Nf3 (2. c3 { Alapin } 2... d5 (2... Nf6 3. e5) 3. exd5) 2... d6 $5
{ Main } 3. d4 1-0
"#;

    #[test]
    fn parses_variations_comments_and_nags() {
        let games = parse_pgn(ANNOTATED).unwrap();
        assert_eq!(games.len(), 1);
        let game = &games[0];
        assert_eq!(game.header("White"), Some("A"));
        assert_eq!(&*game.node(GameTree::ROOT).comment, "Opening note");
        let main = game.mainline();
        assert_eq!(main.len(), 5);
        assert_eq!(game.node(main[1]).nags, vec![1]);
        assert_eq!(&*game.node(main[3]).comment, "Main");
        let black_reply = main[1];
        assert_eq!(game.node(black_reply).children.len(), 2);
        let alapin = game.node(black_reply).children[1];
        assert_eq!(&*game.node(alapin).san, "c3");
        assert_eq!(&*game.node(alapin).comment, "Alapin");
        let d5 = game.node(alapin).children[0];
        assert_eq!(&*game.node(d5).san, "d5");
        assert_eq!(game.node(alapin).children.len(), 2);
    }

    #[test]
    fn round_trip_preserves_structure() {
        let first = parse_pgn(ANNOTATED).unwrap().remove(0);
        let written = write_pgn(&first);
        let second = parse_pgn(&written).unwrap().remove(0);
        assert_eq!(write_pgn(&second), written);
        assert_eq!(first.mainline().len(), second.mainline().len());
        assert!(written.contains("(2. c3 { Alapin } 2... d5 (2... Nf6 3. e5) 3. exd5)"));
    }

    #[test]
    fn round_trip_of_multiple_games_and_custom_start() {
        let text = "[FEN \"4k3/8/8/8/8/8/4P3/4K3 w - - 0 1\"]\n\n1. e4 Kd7 *\n\n1. d4 d5 *\n";
        let games = parse_pgn(text).unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(&*games[0].node(games[0].mainline()[1]).san, "Kd7");
        let again = parse_pgn(&write_pgn(&games[0])).unwrap().remove(0);
        assert_eq!(again.header("FEN"), Some("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"));
    }

    #[test]
    fn black_to_move_start_writes_ellipsis() {
        let mut game = GameTree::from_fen("4k3/8/8/8/8/8/4P3/4K3 b - - 0 1").unwrap();
        game.add_san(GameTree::ROOT, "Kd7").unwrap();
        assert!(write_pgn(&game).contains("1... Kd7"));
    }

    #[test]
    fn illegal_move_reports_game_number() {
        let err = parse_pgn("1. e4 *\n\n1. e5 *\n").unwrap_err();
        assert!(matches!(err, PgnError::Move { game: 2, .. }), "{err}");
    }

    #[test]
    fn write_from_includes_following_variations() {
        let game = parse_pgn("1. e4 e5 (1... c5 2. Nf3) 2. Nf3 *")
            .unwrap()
            .remove(0);
        let e4 = game.mainline()[0];
        assert_eq!(
            write_pgn_from(&game, e4),
            "1. e4 e5 (1... c5 2. Nf3) 2. Nf3"
        );
    }

    #[test]
    fn chess960_round_trips_with_its_variant_tag() {
        let text = "[Variant \"Fischerandom\"]\n[FEN \"bqnbrkrn/pppppppp/8/8/8/8/PPPPPPPP/BQNBRKRN w KQkq - 0 1\"]\n\n1. Ng3 Ng6 2. O-O O-O *\n";
        let game = parse_pgn(text).unwrap().remove(0);
        assert_eq!(game.variant, Variant::Chess960);
        let written = write_pgn(&game);
        assert!(written.contains("[Variant \"Chess960\"]"), "{written}");
        assert!(written.contains("[SetUp \"1\"]"));
        let again = parse_pgn(&written).unwrap().remove(0);
        assert_eq!(again.variant, Variant::Chess960);
        assert_eq!(again.mainline().len(), 4);
        assert_eq!(write_pgn(&again), written);
        // A new Chess960 game carries its tags from the start.
        let fresh = GameTree::chess960(734);
        assert!(write_pgn(&fresh).contains("[Variant \"Chess960\"]"));
    }

    #[test]
    fn every_variant_tag_parses_and_normalizes() {
        for variant in Variant::ALL {
            let text = format!("[Variant \"{}\"]\n\n*\n", variant.label());
            let game = parse_pgn(&text).unwrap().remove(0);
            assert_eq!(game.variant, variant, "{}", variant.label());
            assert_eq!(game.header("Variant"), Some(variant.pgn_header()));
            let written = write_pgn(&game);
            assert!(written.contains(&format!("[Variant \"{}\"]", variant.pgn_header())));
            let again = parse_pgn(&written).unwrap().remove(0);
            assert_eq!(again.variant, variant);
            assert_eq!(write_pgn(&again), written);
        }
        let giveaway = parse_pgn("[Variant \"Giveaway\"]\n\n*\n").unwrap().remove(0);
        assert_eq!(giveaway.variant, Variant::Antichess);
        assert_eq!(giveaway.header("Variant"), Some("Antichess"));
        let three = parse_pgn("[Variant \"3check\"]\n\n*\n").unwrap().remove(0);
        assert_eq!(three.variant, Variant::ThreeCheck);
        assert_eq!(three.header("Variant"), Some("Three-check"));
        let unknown = parse_pgn("[Variant \"Custom Thing\"]\n\n*\n").unwrap().remove(0);
        assert_eq!(unknown.variant, Variant::Standard);
        assert_eq!(unknown.header("Variant"), Some("Custom Thing"));
    }

    #[test]
    fn giveaway_round_trips_with_two_kings() {
        let text = "[Variant \"Giveaway\"]\n[FEN \"4k3/8/8/8/8/8/8/K6K w - - 0 1\"]\n\n1. Kb1 *\n";
        let game = parse_pgn(text).unwrap().remove(0);
        assert_eq!(game.variant, Variant::Antichess);
        assert_eq!(game.header("Variant"), Some("Antichess"));
        let written = write_pgn(&game);
        assert!(written.contains("[Variant \"Antichess\"]"), "{written}");
        let again = parse_pgn(&written).unwrap().remove(0);
        assert_eq!(again.variant, Variant::Antichess);
        assert_eq!(&*again.node(again.mainline()[0]).san, "Kb1");
    }

    #[test]
    fn crazyhouse_drop_round_trips() {
        let text = "[Variant \"Crazyhouse\"]\n[FEN \"4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1\"]\n\n1. Q@a1 *\n";
        let game = parse_pgn(text).unwrap().remove(0);
        assert_eq!(game.variant, Variant::Crazyhouse);
        let first = game.mainline()[0];
        assert_eq!(&*game.node(first).san, "Q@a1");
        let written = write_pgn(&game);
        assert!(written.contains("1. Q@a1"), "{written}");
        let again = parse_pgn(&written).unwrap().remove(0);
        assert_eq!(again.variant, Variant::Crazyhouse);
        assert_eq!(&*again.node(again.mainline()[0]).san, "Q@a1");
        assert_eq!(
            again.node(again.mainline()[0]).pos.piece_at(shakmaty::Square::A1).map(|p| p.role),
            Some(shakmaty::Role::Queen)
        );
    }

    #[test]
    fn atomic_and_three_check_round_trip() {
        let text = "[Variant \"Atomic\"]\n[FEN \"4k3/4p3/8/8/8/8/8/4R1K1 w - - 0 1\"]\n\n1. Rxe7# *\n";
        let game = parse_pgn(text).unwrap().remove(0);
        assert_eq!(game.variant, Variant::Atomic);
        let id = game.mainline()[0];
        assert_eq!(
            game.game_end(id),
            Some(GameEnd::VariantWin {
                winner: crate::Color::White,
                reason: WinReason::AtomicExplosion
            })
        );
        let written = write_pgn(&game);
        let again = parse_pgn(&written).unwrap().remove(0);
        assert_eq!(again.variant, Variant::Atomic);
        assert_eq!(write_pgn(&again), written);

        let text = "[Variant \"3check\"]\n[FEN \"4k3/8/8/8/8/8/8/4K2R w - - 1+3 0 1\"]\n\n1. Rh8+ *\n";
        let game = parse_pgn(text).unwrap().remove(0);
        assert_eq!(game.variant, Variant::ThreeCheck);
        let id = game.mainline()[0];
        assert_eq!(
            game.node(id).pos.outcome(),
            GameOutcome::Win {
                winner: crate::Color::White,
                reason: WinReason::ThreeCheck
            }
        );
        assert_eq!(&*game.node(id).san, "Rh8#");
        let written = write_pgn(&game);
        assert!(written.contains("[Variant \"Three-check\"]"), "{written}");
        let again = parse_pgn(&written).unwrap().remove(0);
        assert_eq!(again.variant, Variant::ThreeCheck);
        assert_eq!(write_pgn(&again), written);
    }

    #[test]
    fn horde_round_trips_from_its_start() {
        let text = "[Variant \"Horde\"]\n\n1. b6 *\n";
        let game = parse_pgn(text).unwrap().remove(0);
        assert_eq!(game.variant, Variant::Horde);
        assert!(game.node(GameTree::ROOT).pos.board().king_of(shakmaty::Color::White).is_none());
        let written = write_pgn(&game);
        assert!(written.contains("[Variant \"Horde\"]"), "{written}");
        let again = parse_pgn(&written).unwrap().remove(0);
        assert_eq!(again.variant, Variant::Horde);
        assert_eq!(again.mainline().len(), 1);
    }

    #[test]
    fn sample_game_is_legal() {
        let game = crate::sample::najdorf();
        assert_eq!(game.mainline().len(), 26);
        assert_eq!(
            game.move_label(*game.mainline().last().unwrap()),
            "13…Ne8"
        );
    }

    #[test]
    fn parsed_positions_match_replayed_positions() {
        let text = "[Variant \"Crazyhouse\"]\n\n1. e4 d5 2. exd5 Qxd5 3. Nc3 Qd8 4. P@d4 *\n";
        let game = parse_pgn(text).unwrap().remove(0);
        let id = game.mainline().last().copied().unwrap();
        let mut pos = GamePosition::start(Variant::Crazyhouse);
        for uci in ["e2e4", "d7d5", "e4d5", "d8d5", "b1c3", "d5d8", "P@d4"] {
            pos.play_uci(uci).unwrap();
        }
        assert_eq!(game.node(id).pos, pos);
    }
}
