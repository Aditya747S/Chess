use std::sync::Arc;

use chess_core::{Color, GameTree, Role, Variant};

use crate::*;

fn cp(value: i32) -> ScoreValue {
    ScoreValue::Cp(value)
}

fn mate(value: i32) -> ScoreValue {
    ScoreValue::Mate(value)
}

fn line(score: i32, uci: &str, san: &str) -> EngineLine {
    EngineLine {
        score: cp(score),
        uci_moves: vec![uci.into()],
        san_moves: vec![san.into()],
        ..EngineLine::default()
    }
}

const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

fn translate(message: &Message) -> String {
    match message.key.as_str() {
        "Coach.Reason.DeliversCheckmate" => "Delivers checkmate".into(),
        "Coach.Reason.Captures" => format!(
            "Captures {}",
            message.params.get("captured").cloned().unwrap_or_default()
        ),
        "Coach.Reason.Moves" => format!(
            "Moves {} to {}",
            message.params.get("piece").cloned().unwrap_or_default(),
            message.params.get("to").cloned().unwrap_or_default()
        ),
        "Coach.Watch.Message" => format!(
            "{}: {} loses {} pawns.{}",
            message.params.get("label").cloned().unwrap_or_default(),
            message.params.get("played").cloned().unwrap_or_default(),
            message.params.get("loss").cloned().unwrap_or_default(),
            message.params.get("suggestion").cloned().unwrap_or_default()
        ),
        "Coach.Watch.BetterWas" => format!(
            "Better was {}.",
            message.params.get("best").cloned().unwrap_or_default()
        ),
        "Annotate.Blunder" => "Blunder".into(),
        "Annotate.Mistake" => "Mistake".into(),
        "Coach.Inaccuracy" => "Inaccuracy".into(),
        "Coach.Spy.ExpectedReply" => format!(
            "Expected opponent reply: {}",
            message.params.get("reply").cloned().unwrap_or_default()
        ),
        "Coach.Spy.OpponentTargets" => format!(
            "Opponent targets: {}",
            message.params.get("targets").cloned().unwrap_or_default()
        ),
        "Coach.Spy.Target" => format!(
            "{} on {}",
            message.params.get("role").cloned().unwrap_or_default(),
            message.params.get("square").cloned().unwrap_or_default()
        ),
        "Coach.AllowsMate" => format!(
            "{} allows immediate checkmate with {}.",
            message.params.get("move").cloned().unwrap_or_default(),
            message.params.get("reply").cloned().unwrap_or_default()
        ),
        "Coach.LeavesPieceHanging" => format!(
            "{} leaves your {} on {} undefended and attacked.",
            message.params.get("move").cloned().unwrap_or_default(),
            message.params.get("piece").cloned().unwrap_or_default(),
            message.params.get("square").cloned().unwrap_or_default()
        ),
        "Coach.Hint.SubtleMove" => format!(
            "Consider moving the piece on {}.",
            message.params.get("from").cloned().unwrap_or_default()
        ),
        "Coach.Hint.SubtleDrop" => format!(
            "Consider dropping a piece on {}.",
            message.params.get("to").cloned().unwrap_or_default()
        ),
        "Coach.Plans.Engine" => format!(
            "Engine plan: {}",
            message.params.get("line").cloned().unwrap_or_default()
        ),
        "Coach.HintLastAction" => format!(
            "Coach Hint: {}",
            message.params.get("reason").cloned().unwrap_or_default()
        ),
        "Coach.SpyLastAction" => format!(
            "Spy: {}",
            message.params.get("message").cloned().unwrap_or_default()
        ),
        "Coach.Reason.FightsForCenter" => "fights for the center".into(),
        _ => format!("{}:{:?}", message.key, message.params),
    }
}

#[test]
fn score_and_lucas_parity_spot_checks() {
    assert_eq!(format_score(cp(50)), "+0.50");
    assert_eq!(format_score(mate(-5)), "-M5");
    assert_eq!(format_score(ScoreValue::Dtz(2)), "DTZ2");
    assert_eq!(score_to_cp(mate(0)), -10_000);
    assert_eq!(normalize_score(mate(3), Color::Black), -1000);
    assert_eq!(
        resolve_mate_score(mate(0), "7k/6Q1/5K2/8/8/8/8/8 b - - 0 1", None),
        mate(1)
    );
    assert_eq!(classify_gap(4.0), Some(MoveClass::Inaccuracy));
    assert_eq!(classify_gap(8.0), Some(MoveClass::Mistake));
    assert_eq!(classify_gap(20.0), Some(MoveClass::Blunder));
    assert_eq!(eval_info(mate(0)).mate, -1);
    assert_eq!(move_elo(0.0), 3300);
    assert_eq!(move_elo(30.0), 200);
    assert_eq!(elo_factor(Some(MoveClass::Blunder)), 12);
    assert_eq!(cp_to_wdl(0.0, 3, START), [1000, 0, 0]);
    let [w, d, l] = cp_to_wdl(120.0, 0, START);
    assert_eq!(w + d + l, 1000);
    assert_eq!(position_phase(START), GamePhase::Opening);
    assert_eq!(
        position_phase("8/8/8/4k3/8/8/4P3/4K3 w - - 0 1"),
        GamePhase::Endgame
    );
    assert_eq!(index_level(20.0), IndexLevel::Moderate);
    assert_eq!(lucas_accuracy(eval_info(cp(100)), eval_info(cp(100))), 100.0);
    assert_eq!(analysis_indices(START, true, &[]), AnalysisIndices::EMPTY);
    assert!(analysis_indices(START, true, &[cp(20), cp(10)]).complexity > 0.0);
}

#[test]
fn report_builder_matches_v033_examples_and_get_stats() {
    let mut tree = GameTree::new();
    let e4 = tree.add_san(GameTree::ROOT, "e4").unwrap();
    let _ = tree.add_san(e4, "e5").unwrap();
    let report_lines = vec![
        vec![line(30, "e2e4", "e4"), line(10, "d2d4", "d4")],
        vec![line(20, "e7e5", "e5"), line(0, "c7c5", "c5")],
        vec![line(15, "g1f3", "Nf3")],
    ];
    let report = build_game_analysis_report(&tree, Some(&report_lines));
    assert_eq!(report.moves.len(), 2);
    assert_eq!(report.moves[0].san, "e4");
    assert_eq!(report.moves[0].group, SummaryGroup::Best);
    assert_eq!(report.moves[0].accuracy, Some(100.0));
    assert_eq!(report.moves[0].elo, Some(3300));
    assert_eq!(report.moves[1].color, Color::Black);
    assert_eq!(report.analyzed_total, 2);
    assert_eq!(report.graph.len(), 2);
    assert_eq!(report.elo_rows[0].white, 3300);
    assert_eq!(
        report
            .summary
            .iter()
            .find(|row| row.key == "total")
            .unwrap()
            .total,
        2
    );
    assert_eq!(
        report
            .indexes
            .iter()
            .find(|row| row.key == "accuracy")
            .unwrap()
            .total,
        100.0
    );

    let blunder_lines = vec![
        vec![line(100, "d2d4", "d4"), line(-400, "e2e4", "e4")],
        vec![line(-400, "e7e5", "e5")],
    ];
    let report = build_game_analysis_report(&tree, Some(&blunder_lines));
    assert_eq!(report.moves[0].classification, Some(MoveClass::Blunder));
    assert_eq!(report.moves[0].group, SummaryGroup::Blunder);
    assert_eq!(report.moves[0].diff_text, "5.00");
    assert!(report.moves[0].accuracy.unwrap() < 50.0);
    assert_eq!(turning_points(&report.moves).len(), 1);
    assert!(report_to_json(&report).unwrap().contains("blunder"));

    // getGameStats / chart_evaluation mate-zero resolution.
    let mut mate_tree =
        GameTree::from_fen("7k/5Q2/6K1/8/8/8/8/8 w - - 0 1").unwrap();
    mate_tree.node_mut(GameTree::ROOT).comment = Arc::from("[%eval #1]");
    let mate_id = mate_tree.add_san(GameTree::ROOT, "Qg7#").unwrap();
    mate_tree.node_mut(mate_id).comment = Arc::from("[%eval #0]");
    let stats = get_game_stats(&mate_tree);
    assert_eq!(stats.total_moves, 1);
    assert_eq!(stats.evaluated_moves, 1);
    assert_eq!(stats.white_accuracy, 100.0);
    assert_eq!(stats.white_cpl, 0.0);
    assert_eq!(
        chart_evaluation(Some(mate(0)), "7k/6Q1/6K1/8/8/8/8/8 b - - 0 1", false, None),
        Some(1.0)
    );
    assert_eq!(
        chart_evaluation(None, "7k/6Q1/6K1/8/8/8/8/8 b - - 0 1", false, None),
        Some(1.0)
    );
    assert_eq!(
        chart_evaluation(Some(cp(0)), "4k3/8/8/8/8/8/8/4K3 w - - 0 1", false, None),
        Some(0.0)
    );
    assert_eq!(
        chart_evaluation(None, START, false, None),
        None
    );
}

#[test]
fn annotated_pgn_classification_and_export() {
    fn losing(loss: i32, san: &str, uci: &str) -> AnnotatedPly {
        AnnotatedPly {
            san: san.into(),
            uci: Some(uci.into()),
            lines: Some(vec![line(100, "g1f3", "Nf3"), line(100 - loss, uci, san)]),
            ..AnnotatedPly::default()
        }
    }
    for (loss, expected, nag) in [
        (49, MoveClassification::Ok, None),
        (50, MoveClassification::Inaccuracy, Some(6)),
        (100, MoveClassification::Mistake, Some(2)),
        (200, MoveClassification::Blunder, Some(4)),
    ] {
        let input = AnnotatedGameInput {
            plies: vec![losing(loss, "e4", "e2e4")],
            ..AnnotatedGameInput::default()
        };
        let game = annotate_game(&input, &|m| m.key.clone());
        assert_eq!(game.moves[0].classification, expected);
        assert_eq!(game.moves[0].nag, nag);
        assert_eq!(game.moves[0].cp_loss, Some(loss));
    }
    let input = AnnotatedGameInput {
        headers: vec![
            ("Event".into(), "Club night".into()),
            ("White".into(), "A \"quoted\" name".into()),
            ("Result".into(), "1-0".into()),
        ],
        plies: vec![
            AnnotatedPly {
                san: "e4".into(),
                uci: Some("e2e4".into()),
                lines: Some(vec![line(200, "e2e4", "e4"), line(0, "d2d4", "d4")]),
                comment: Some("notes {a}\nline [b]".into()),
                ..AnnotatedPly::default()
            },
            losing(150, "e5", "e7e5"),
        ],
        ..AnnotatedGameInput::default()
    };
    let game = annotate_game(&input, &|m| m.key.clone());
    assert_eq!(game.moves[0].classification, MoveClassification::Good);
    assert_eq!(game.counts.good, 1);
    assert_eq!(game.critical_moves().count(), 1);
    assert_eq!(game.annotated_moves().count(), 2);
    assert!(game.pgn.contains("[White \"A \\\"quoted\\\" name\"]"));
    assert!(game.pgn.contains("notes (a) line [b]"));
    assert!(game.pgn.contains("$1"));
    assert!(game.pgn.contains("[%eval"));
    assert_eq!(format_annotation_score(35), "+0.35");
    assert_eq!(format_annotation_score(score_to_cp(mate(-2))), "-M");
    assert_eq!(estimate_move_elo(100, 100), 3300);
}

#[test]
fn auto_analysis_notation_and_controller_helpers() {
    let mut tree = GameTree::new();
    let e4 = tree.add_san(GameTree::ROOT, "e4").unwrap();
    let _ = tree.add_san(e4, "e5").unwrap();
    let entries = collect_notation_moves(&tree);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].id, "0");
    assert_eq!(entries[0].played_uci.as_deref(), Some("e2e4"));
    assert_eq!(entries[1].moves_before, vec!["e2e4"]);
    let annotations = annotate_notation(
        &entries[..1],
        START,
        |key| match key {
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1:" => {
                Some(vec![line(100, "d2d4", "d4"), line(0, "e2e4", "e4")])
            }
            _ => None,
        },
        AnnotationThresholds::default(),
    );
    assert_eq!(annotations.get("0").unwrap().delta_cp, 100);

    let flags = auto_analysis_flags(true, false, false, true, true);
    assert!(flags.should_run && flags.can_annotate);
    assert!(!auto_analysis_flags(true, false, true, true, true).should_run);
    assert!(auto_analysis_needed("analysis", true, true));
    let settings = vec![EngineOption::new("MultiPV", "1")];
    assert!(should_raise_auto_multipv(&settings));
    let raised = with_auto_multipv(&settings);
    assert_eq!(raised.last().unwrap().value, "3");
    assert_eq!(restore_auto_multipv_settings(&raised, &settings), settings);
}

#[test]
fn explain_options_ownership_rows_pinned_and_buffer() {
    let settings = vec![
        EngineOption::new("Threads", "8"),
        EngineOption::new("Hash", "256"),
        EngineOption::new("MultiPV", "4"),
        EngineOption::new("UCI_Variant", "chess"),
        EngineOption::new("Contempt", "5"),
    ];
    assert_eq!(
        explain_options_for(Some(&settings), Some("Crazyhouse"), 20),
        vec![
            EngineOption::new("Contempt", "5"),
            EngineOption::new("UCI_Variant", "crazyhouse"),
            EngineOption::new("Threads", "1"),
            EngineOption::new("Hash", "64"),
            EngineOption::new("MultiPV", "20"),
        ]
    );
    assert_eq!(
        restore_options_for(Some(&settings), Some("Crazyhouse")),
        vec![
            EngineOption::new("Threads", "8"),
            EngineOption::new("Hash", "256"),
            EngineOption::new("Contempt", "5"),
            EngineOption::new("UCI_Variant", "crazyhouse"),
            EngineOption::new("MultiPV", "4"),
        ]
    );
    assert_eq!(parse_explain_limit(Some("0")), 20.0);
    assert_eq!(parse_explain_limit(Some("999")), 64.0);
    assert_eq!(update_explain_limit(0.0), 20);
    assert_eq!(update_explain_limit(3.4), 3);
    assert_eq!(explain_max_pv(Some(12), 20, 64.0), 12);
    assert_eq!(explain_max_pv(Some(64), 5, 64.0), 5);

    let plan = plan_live_explain_search(
        START,
        &[],
        Some(&settings),
        None,
        20,
        Some(64),
        20.0,
    );
    assert_eq!(plan.go, GoMode::Time(2000));
    assert_eq!(plan.options.last().unwrap().value, "20");
    let pinned_plan =
        plan_pinned_explain_search(START, &[], "a2a3", Some(&settings), None);
    assert_eq!(pinned_plan.moves, vec!["a2a3"]);
    assert_eq!(pinned_plan.options.last().unwrap().value, "1");

    let mut ownership = ExplainOwnership::new();
    let entry = ExplainRestoreEntry {
        engine_id: "sf".into(),
        tab: "tab-1".into(),
        fen: START.into(),
        moves: vec![],
        go: GoMode::Infinite,
        restore_options: vec![EngineOption::new("MultiPV", "1")],
        playing: true,
    };
    assert!(ownership.begin_engine("tab-1", "sf", entry.clone()).is_empty());
    assert!(ownership.is_owned("tab-1", "sf"));
    assert!(matches!(
        restore_action(&entry, true),
        RestoreAction::RestartSearch { .. }
    ));
    assert!(matches!(
        restore_action(&entry, false),
        RestoreAction::Kill { .. }
    ));

    let rows = build_explain_rows(
        START,
        &[line(30, "e2e4", "e4"), line(-150, "a2a3", "a3")],
        None,
    );
    assert_eq!(rows[0].san, "e4");
    assert_eq!(rows[0].score_text, "+0.30");
    assert_eq!(rows[1].quality, MoveQuality::Mistake);
    assert_eq!(group_explain_rows(&rows, None).len(), 2);
    let fallback = positional_fallback_rows(START, None);
    assert_eq!(fallback.len(), 20);

    let descriptor = describe_move(
        &parse_position(START, None).unwrap(),
        parse_position(START, None).unwrap().parse_san("e4").unwrap(),
    );
    let pending = pinned_pending_result(Some(&descriptor), "e2e4");
    assert!(pending.pending);
    let reply = line(25, "e7e5", "e5");
    let finished = pinned_result_from_reply(
        Some(&descriptor),
        "e2e4",
        Color::White,
        Some(cp(30)),
        Some(&reply),
    );
    assert!(!finished.pending);
    assert_eq!(finished.score, Some(cp(25)));
    assert_eq!(finished.pv, "e5");

    let mut buffer = ExplainSearchBuffer::new("sf", "tab-1", plan.clone());
    assert!(buffer
        .on_payload("other", "tab-1", START, &[], &[reply.clone()], 100.0)
        .is_none());
    assert!(buffer
        .on_payload("sf", "tab-1", START, &[], &[reply.clone()], 50.0)
        .is_none());
    assert_eq!(
        buffer.on_payload("sf", "tab-1", START, &[], &[], 100.0),
        Some(Some(vec![reply.clone()]))
    );
    assert!(buffer.is_settled());
    assert_eq!(buffer.on_timeout(), None);
}

#[test]
fn explain_all_moves_and_probe_plans() {
    let request = ExplainAllMovesRequest {
        fen: START.into(),
        options: vec![
            EngineOption::new("Threads", "2"),
            EngineOption::new("MultiPV", "5"),
            EngineOption::new("UCI_Variant", "chess"),
        ],
        limit: Some(999),
        movetime_ms: Some(50),
        depth: None,
    };
    let plan = plan_analyze_all_moves(&request).unwrap().unwrap();
    assert_eq!(plan.total_legal_moves, 20);
    assert_eq!(plan.max_pv, 20);
    assert_eq!(plan.movetime_ms, Some(200));
    assert!(plan
        .options
        .iter()
        .any(|option| option.name == "MultiPV" && option.value == "20"));
    let depth = ExplainAllMovesRequest {
        depth: Some(99),
        ..request.clone()
    };
    assert_eq!(plan_analyze_all_moves(&depth).unwrap().unwrap().depth, Some(20));

    let probe = plan_probe_engine_variant(
        START,
        &[EngineOption::new("Threads", "1"), EngineOption::new("MultiPV", "3")],
        Some(1),
    )
    .unwrap()
    .unwrap();
    assert_eq!(probe.movetime_ms, 50);
    assert!(probe
        .options
        .iter()
        .any(|option| option.name == "UCI_Chess960" && option.value == "false"));
    assert!(plan_probe_engine_variant("bad fen", &[], None).is_err());
    let chess960 = plan_probe_engine_variant(
        "r3k2r/8/8/8/8/8/8/R3K2R w HAha - 0 1",
        &[],
        Some(99_999),
    )
    .unwrap()
    .unwrap();
    assert_eq!(chess960.movetime_ms, 2000);
    assert!(chess960
        .options
        .iter()
        .any(|option| option.name == "UCI_Chess960" && option.value == "true"));

    let pos = parse_position(START, None).unwrap();
    let info = engine::AnalysisInfo {
        depth: 12,
        multipv: 1,
        nodes: Some(1000),
        score: Some(engine::Score::Cp(30)),
        pv: vec!["e2e4".into(), "e7e5".into(), "bad".into()],
        ..engine::AnalysisInfo::default()
    };
    let engine_line = engine_line_from_info(&info, &pos).unwrap();
    assert_eq!(engine_line.score, cp(30));
    assert_eq!(engine_line.uci_moves, vec!["e2e4", "e7e5"]);
    assert_eq!(engine_line.san_moves, vec!["e4", "e5"]);
    let black = parse_position(
        "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1",
        None,
    )
    .unwrap();
    let black_info = engine::AnalysisInfo {
        pv: vec!["e7e5".into()],
        ..info.clone()
    };
    let black_line = engine_line_from_info(&black_info, &black).unwrap();
    assert_eq!(black_line.score, cp(-30));

    let parsed = parse_explain_info(
        &engine::AnalysisInfo {
            depth: 12,
            multipv: 2,
            nodes: Some(1000),
            score: Some(engine::Score::Cp(120)),
            pv: vec!["e2e4".into(), "e7e5".into()],
            ..engine::AnalysisInfo::default()
        },
        &pos,
        Variant::Standard,
    )
    .unwrap();
    assert_eq!(parsed.multipv, 2);
    assert_eq!(parsed.san_moves, vec!["e4", "e5"]);
    let mut fold = ExplainAllMovesFold::new();
    assert!(fold.feed(&info, &pos, Variant::Standard));
    let folded = fold.finish(START, 20);
    assert_eq!(folded.analyzed_count, 1);
    assert_eq!(folded.depth, 12);
}

#[test]
fn engines_variant_and_kibitzer_semantics() {
    assert_eq!(rules_from_variant(Some("Chess960")), Variant::Standard);
    assert_eq!(rules_from_variant(Some("Giveaway")), Variant::Antichess);
    assert_eq!(rules_from_variant(Some("3check")), Variant::ThreeCheck);
    assert!(!requires_variant_engine(Some("Chess960")));
    assert!(requires_variant_engine(Some("Atomic")));
    assert_eq!(uci_variant_option_value(Some("Crazyhouse")), Some("crazyhouse"));
    assert_eq!(uci_variant_option_value(Some("Standard")), None);

    let plain = EngineDescriptor::new("sf", "Stockfish");
    let fairy = EngineDescriptor::new("fairy", "Fairy").variant_setting(true);
    assert!(engine_supports_variant(Some(&plain), Some("Standard")));
    assert!(engine_supports_variant(Some(&plain), Some("Chess960")));
    assert!(!engine_supports_variant(Some(&plain), Some("Antichess")));
    assert!(engine_supports_variant(Some(&fairy), Some("Antichess")));
    assert!(!engine_supports_variant(None, Some("Standard")));

    let combo = engine::EngineInfo {
        name: "Custom".into(),
        author: String::new(),
        options: vec![engine::UciOption {
            name: "UCI_Variant".into(),
            kind: engine::OptionKind::Combo {
                default: "chess".into(),
                choices: vec!["chess".into(), "giveaway".into(), "3check".into()],
            },
        }],
    };
    assert!(config_supports_variant(None, "standard"));
    assert!(config_supports_variant(Some(&combo), "antichess"));
    assert!(config_supports_variant(Some(&combo), "threeCheck"));
    assert!(!config_supports_variant(Some(&combo), "crazyhouse"));

    let dry = dry_run_options(
        Some(&[
            EngineOption::new("MultiPV", "3"),
            EngineOption::new("Threads", "2"),
            EngineOption::new("UCI_Variant", "chess"),
        ]),
        Some("Antichess"),
    );
    assert_eq!(
        dry,
        vec![
            EngineOption::new("Threads", "2"),
            EngineOption::new("UCI_Variant", "antichess"),
        ]
    );
    assert_eq!(kibitzer_instance_id("sf"), "sf::kibitzer");
    assert!(is_kibitzer_instance("sf::kibitzer"));
    let engines = vec![
        plain.clone().loaded(true),
        fairy.clone().loaded(true),
    ];
    let choice = find_kibitzer_engine(&engines, &[], Some("Antichess"), None).unwrap();
    assert_eq!(choice.engine_id, "fairy");
    assert!(!choice.second_process);
    let choice = find_kibitzer_engine(
        &[plain.clone().loaded(true)],
        &["sf".into()],
        Some("Standard"),
        None,
    )
    .unwrap();
    assert_eq!(choice.engine_id, "sf::kibitzer");
    assert!(choice.second_process);
}

#[test]
fn coach_describe_threats_hints_spy_plans_and_assisted() {
    let pos = parse_position(START, None).unwrap();
    let e4 = pos.parse_san("e4").unwrap();
    let desc = describe_move(&pos, e4);
    assert_eq!(desc.san, "e4");
    assert!(!desc.is_capture);
    assert_eq!(
        desc.reason.render(&translate),
        "Moves pawn to e4, fights for the center"
    );

    let mate_pos = parse_position(
        "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
        None,
    )
    .unwrap();
    let mate_move = mate_pos.parse_san("Qxf7#").unwrap();
    let mate_desc = describe_move(&mate_pos, mate_move);
    assert!(mate_desc.is_checkmate && mate_desc.is_capture);
    assert!(mate_desc.tags.contains(&"checkmate"));
    assert_eq!(mate_desc.reason.render(&translate), "Delivers checkmate");
    assert_eq!(
        try_describe_move(&pos, mate_move),
        None
    );

    assert_eq!(
        classify_move_quality(cp(95), cp(100), Color::White, None),
        MoveQuality::Best
    );
    assert_eq!(
        classify_move_quality(cp(65), cp(100), Color::White, None),
        MoveQuality::Good
    );
    assert_eq!(
        classify_move_quality(cp(20), cp(100), Color::White, None),
        MoveQuality::Inaccuracy
    );
    assert_eq!(
        classify_move_quality(cp(-60), cp(100), Color::White, None),
        MoveQuality::Mistake
    );
    assert_eq!(
        classify_move_quality(cp(-250), cp(100), Color::White, None),
        MoveQuality::Blunder
    );
    let sacrifice = MoveDescriptor {
        leaves_piece_hanging: true,
        ..describe_move(&pos, e4)
    };
    assert_eq!(
        classify_move_quality(cp(85), cp(100), Color::White, Some(&sacrifice)),
        MoveQuality::Sacrifice
    );

    let threatened = get_threatened_squares("4k3/n7/8/8/R7/8/8/4K3 w - - 0 1", None);
    let a7 = threatened.iter().find(|item| item.square == "a7").unwrap();
    assert_eq!(a7.status, ThreatStatus::Hanging);
    assert_eq!(a7.attackers, 1);
    assert_eq!(a7.defenders, 0);
    let shapes = build_threatened_square_shapes("4k3/n7/8/8/R7/8/8/4K3 w - - 0 1", None);
    assert!(shapes.iter().any(|shape| shape.orig == "a7" && shape.brush == "red"));

    let hint_fen = "4k3/8/8/8/8/8/3R4/4K3 w - - 0 1";
    let subtle = build_coach_hint(hint_fen, None, HintMode::Subtle, None).unwrap();
    assert_eq!(subtle.source, CoachHintSource::Heuristic);
    assert!(subtle.shapes[0].dest.is_none());
    let broad = build_coach_hint(hint_fen, None, HintMode::Broad, None).unwrap();
    assert!(broad.shapes[0].dest.is_some());

    let spy = build_spy_overlay("4k3/3r4/8/8/3N4/8/8/4K3 w - - 0 1", None, None).unwrap();
    let spy_text = spy.message.render(&translate);
    assert!(spy_text.contains("d4"), "{spy_text}");

    let lines = vec![EngineLine {
        score: cp(30),
        uci_moves: vec!["e2e4".into(), "e7e5".into(), "g1f3".into()],
        san_moves: vec!["e4".into(), "e5".into(), "Nf3".into()],
        ..EngineLine::default()
    }];
    let spy = build_spy_overlay(START, Some(&lines), None).unwrap();
    assert_eq!(
        spy.message.render(&translate),
        "Expected opponent reply: e5"
    );
    let plans = build_plans_overlay(START, Some(&lines), None);
    assert_eq!(
        plans.render_message(&translate),
        "Engine plan: e4 e5 Nf3"
    );
    assert_eq!(plans.shapes.len(), 3);

    // Chess960 castling uses king-takes-rook UCI.
    let chess960 = parse_position("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", Some("Chess960"))
        .unwrap();
    let ucis: Vec<String> = list_all_legal_moves(&chess960, Some("Chess960"))
        .into_iter()
        .map(|mv| chess960.uci(mv))
        .collect();
    assert!(ucis.contains(&"e1h1".to_owned()));
    assert!(ucis.contains(&"e1a1".to_owned()));
    let standard = parse_position("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", Some("Standard"))
        .unwrap();
    let ucis: Vec<String> = list_all_legal_moves(&standard, Some("Standard"))
        .into_iter()
        .map(|mv| standard.uci(mv))
        .collect();
    assert!(ucis.contains(&"e1g1".to_owned()));

    let targets = compute_assisted_calculation(
        "4k3/3q4/8/8/8/8/3R4/4K3 w - - 0 1",
        "d2",
        None,
        None,
    );
    assert_eq!(
        targets.iter().find(|t| t.dest == "d7").unwrap().rating,
        AssistedRating::Green
    );
    let giveaway =
        compute_assisted_calculation("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", "e4", None, Some("Antichess"));
    assert_eq!(
        giveaway.iter().map(|t| t.dest.as_str()).collect::<Vec<_>>(),
        vec!["d5"]
    );
    assert_eq!(giveaway[0].rating, AssistedRating::Red);
    assert!(giveaway[0].note.is_some());
}

#[test]
fn coach_watch_actions_overlays_tactical_and_session() {
    let low = evaluate_coach_watch(cp(120), cp(65), Color::White, "h3", Some("Nf3"), 40);
    assert!(low.should_alert);
    assert_eq!(low.severity, Some(CoachWatchSeverity::Inaccuracy));
    let high = evaluate_coach_watch(cp(120), cp(65), Color::White, "h3", Some("Nf3"), 100);
    assert!(!high.should_alert);
    let blunder = evaluate_coach_watch(
        cp(150),
        cp(-200),
        Color::White,
        "Qe4??",
        Some("Qd2"),
        50,
    );
    assert_eq!(blunder.severity, Some(CoachWatchSeverity::Blunder));
    assert_eq!(blunder.cp_loss, 350);
    let rendered = blunder.render_message(&translate);
    assert!(rendered.contains("Better was Qd2."), "{rendered}");
    assert!(rendered.contains("loses 3.50 pawns"), "{rendered}");

    let outcome = run_coach_action(CoachAction::Hint, START, None, None, false);
    assert!(outcome.no_kibitzer_notice);
    assert!(outcome.overlay.message.is_some());
    assert_eq!(outcome.overlay.shapes.len(), 1);
    assert!(outcome.last_action.is_some());
    let clear = run_coach_action(CoachAction::Clear, START, None, None, false);
    assert!(clear.overlay.message.is_none());

    let lines = vec![line(30, "e2e4", "e4")];
    let mut settings = CoachSettings::default();
    settings.show_spy = true;
    settings.show_plans = true;
    let overlay = sync_coach_overlay(&settings, false, START, Some(&lines), None, Some("Italian"));
    assert!(matches!(overlay.message, Some(OverlayMessage::Spy(_))));
    settings.show_spy = false;
    let overlay = sync_coach_overlay(&settings, false, START, Some(&lines), None, Some("Italian"));
    assert!(matches!(overlay.message, Some(OverlayMessage::Plans(_, _))));
    let overlay = sync_coach_overlay(&settings, true, START, Some(&lines), None, Some("Italian"));
    assert!(overlay.message.is_none());

    let mate_alert = tactical_watch_alert(
        "6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1",
        None,
        "Qc7",
        Some("Qa2"),
        Color::Black,
    )
    .unwrap();
    assert_eq!(mate_alert.severity, CoachWatchSeverity::Blunder);
    assert_eq!(mate_alert.cp_loss, 999);
    assert_eq!(mate_alert.message_key(), "Coach.AllowsMate");
    assert!(mate_alert.plays_blunder_sound());

    let hanging = tactical_watch_alert(
        "4k3/3r4/8/8/3N4/8/8/4K3 b - - 0 1",
        None,
        "Nd4",
        None,
        Color::White,
    );
    if let Some(alert) = hanging {
        assert!(matches!(
            alert.message,
            CoachAlertMessage::LeavesPieceHanging { .. }
        ));
    }

    let mut session = CoachSession::new(CoachSettings::default());
    assert!(session.begin_evaluation(START, "e2e4"));
    assert!(!session.begin_evaluation(START, "e2e4"));
    session.set_settings(CoachSettings {
        enabled: true,
        show_popup: true,
        ..CoachSettings::default()
    });
    session.apply_watch_result(&blunder);
    assert!(session.popup_open);
    session.dismiss_popup();
    assert!(!session.popup_open);
    assert_eq!(watch_alert_key("fen", "e4", 1), "fen:e4:1");
}

trait AlertKeyExt {
    fn message_key(&self) -> &'static str;
}
impl AlertKeyExt for CoachAlert {
    fn message_key(&self) -> &'static str {
        match &self.message {
            CoachAlertMessage::AllowsMate { .. } => "Coach.AllowsMate",
            CoachAlertMessage::LeavesPieceHanging { .. } => "Coach.LeavesPieceHanging",
            CoachAlertMessage::Watch(_) => "Coach.Watch.Alert",
        }
    }
}

#[test]
fn calculation_state_machines() {
    let mut session = AssistedCalculationSession::new(START, None);
    let lines = vec![
        line(30, "e2e4", "e4"),
        line(25, "d2d4", "d4"),
        line(20, "g1f3", "Nf3"),
        line(10, "b1c3", "Nc3"),
    ];
    assert_eq!(session.candidates(&lines).len(), 3);
    session.cycle_hint();
    assert_eq!(session.hint_level, HintLevel::Square);
    assert_eq!(session.hint_shapes(&lines).len(), 3);
    session.cycle_hint();
    assert_eq!(session.hint_shapes(&lines).len(), 1);
    assert!(session.commit_move("e2", "e4", None, &lines));
    assert_eq!(session.current().san, "e4");
    assert_eq!(session.copy_line_text(), "1. e4");
    assert!(session.step_back());
    assert!(session.step_forward());

    let mut promo = AssistedCalculationSession::new("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", None);
    assert!(!promo.add_move("a7", "a8", &lines));
    assert!(promo.confirm_promotion(Role::Knight, &lines));
    assert_eq!(promo.current().san, "a8=N");

    let mut crazy = AssistedCalculationSession::new(
        "4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1",
        Some("Crazyhouse"),
    );
    let drop_lines = vec![line(0, "Q@d4", "Q@d4")];
    assert!(!crazy.drop_on_square("d4", &drop_lines));
    crazy.set_drop_role(Some(Role::Queen));
    assert!(crazy.drop_on_square("d4", &drop_lines));
    assert_eq!(crazy.current().uci, "Q@d4");

    let mut training = CalculationTrainingSession::new(START, None);
    assert_eq!(training.status, TrainingStatus::Ready);
    training.play_move(RawMove::normal("e2", "e4"));
    assert_eq!(
        training.status,
        TrainingStatus::PlayedFrozen {
            from: "e2".into(),
            to: "e4".into()
        }
    );
    training.set_peek(true);
    training.play_move(RawMove::normal("e7", "e5"));
    let evaluated = training.evaluate();
    assert!(evaluated.all_legal);
    assert_eq!(training.copy_line_text(), "1. e4 e5");
    assert_eq!(training.copy_line(), "1. e4 e5");

    let mut bad = CalculationTrainingSession::new(START, None);
    bad.push_raw(RawMove::normal("e2", "e5"));
    bad.push_raw(RawMove::normal("e7", "e5"));
    let evaluated = bad.evaluate();
    assert_eq!(evaluated.illegal_count, 2);
    assert_eq!(
        evaluated.entries[1].error.as_ref().unwrap().key,
        "Calculation.Training.EarlierMoveIllegal"
    );
    let (status, notification) = bad.check_legality();
    assert_eq!(status, TrainingStatus::IllegalFound { count: 2 });
    assert!(!notification.unwrap().legal);
    let shapes = bad.auto_shapes();
    assert_eq!(shapes[0].brush, "red");
    bad.step_back();
    bad.remove_last();
    bad.reset();
    assert_eq!(bad.status, TrainingStatus::Cleared);

    let mut tpromo = CalculationTrainingSession::new("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", None);
    tpromo.propose_normal_move("a7", "a8");
    assert!(tpromo.pending_promotion.is_some());
    tpromo.confirm_promotion(Role::Rook);
    assert_eq!(tpromo.evaluate().entries[0].san, "a8=R+");
    assert_eq!(tpromo.evaluate().entries[0].uci, "a7a8r");

    let mut tcrazy = CalculationTrainingSession::new(
        "4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1",
        Some("Crazyhouse"),
    );
    tcrazy.set_drop_role(Some(Role::Queen));
    assert!(tcrazy.drop_on_square("d4"));
    assert_eq!(tcrazy.evaluate().entries[0].san, "Q@d4");

    let release = assisted_release_action(
        true,
        true,
        true,
        false,
        false,
        false,
        "tab-1",
        "sf",
        START,
        &[EngineOption::new("MultiPV", "3")],
    );
    assert!(matches!(release, AssistedEngineRelease::HandBack { .. }));
    assert_eq!(
        assisted_release_action(false, false, false, false, false, false, "t", "e", START, &[]),
        AssistedEngineRelease::Kill {
            tab: "t".into(),
            engine_id: "e".into()
        }
    );
}

#[test]
fn settings_report_layout_and_deep_analysis() {
    let settings = ReportSettings::default();
    assert_eq!(settings.go_mode, GoMode::Time(500));
    assert_eq!(settings.validate(false).len(), 2);
    assert_eq!(report_id("tab-1"), "report_tab-1");
    assert_eq!(
        report_engine_options(
            Some(&[
                EngineOption::new("UCI_Variant", "chess"),
                EngineOption::new("Threads", "2")
            ]),
            Some("Antichess")
        ),
        vec![
            EngineOption::new("Threads", "2"),
            EngineOption::new("UCI_Variant", "antichess")
        ]
    );
    let json = serde_json::to_string(&CoachSettings::default()).unwrap();
    assert!(json.contains("\"thresholdCp\":50"));
    let parsed: CoachSettings = serde_json::from_str("{\"enabled\":true}").unwrap();
    assert!(parsed.enabled);
    let parsed: ReportSettings = serde_json::from_str(
        "{\"engine\":\"e\",\"goMode\":{\"t\":\"Depth\",\"c\":20}}",
    )
    .unwrap();
    assert_eq!(parsed.go_mode, GoMode::Depth(20));

    let options = DeepAnalysisOptions::default();
    assert!(options.is_valid());
    assert_eq!(options.node_budget(), 141);
    assert_eq!(options.dry_run().node_budget(), 2);
    assert_eq!(
        prepare_deep_uci_options(
            Some(&[
                EngineOption::new("threads", "1"),
                EngineOption::new("Hash", "32"),
                EngineOption::new("UCI_Variant", "chess")
            ]),
            Some("Antichess"),
            4,
            256
        ),
        vec![
            EngineOption::new("Threads", "4"),
            EngineOption::new("Hash", "256"),
            EngineOption::new("UCI_Variant", "antichess")
        ]
    );
    let nodes = vec![
        DeepAnalysisNode {
            path: vec![],
            ply: 0,
            best: vec![line(20, "e2e4", "e4")],
            cut_lines: 0,
        },
        DeepAnalysisNode {
            path: vec!["e4".into()],
            ply: 1,
            best: vec![line(-10, "e7e5", "e5")],
            cut_lines: 0,
        },
    ];
    let rows = deep_tree_rows(&nodes);
    assert_eq!(rows[0].key, "");
    assert_eq!(rows[0].line_cp, Some(-10));
    assert_eq!(deep_insert_lines("Stockfish", &nodes).len(), 2);
    assert_eq!(format_deep_cp(Some(35)), "+0.35");
    assert_eq!(deep_cache_key("fen", &["e2e4".into()], None), "standard|fen|e2e4");
    let merged = merge_deep_nodes(
        nodes.clone(),
        vec![DeepAnalysisNode {
            path: vec!["e4".into()],
            ply: 1,
            best: vec![line(15, "e7e5", "e5")],
            cut_lines: 1,
        }],
    );
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[1].cut_lines, 1);
    assert_eq!(deep_mirror_lines(&nodes).len(), 2);
}
