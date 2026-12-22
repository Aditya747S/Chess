import { describe, expect, it } from "vitest";
import type { NormalizedGame } from "@/bindings";
import {
  buildInsightChart,
  classifyTermination,
  computeGameAccuracy,
  computePerformanceRating,
  computePlayerInsights,
  detectAccountPlayer,
  formatInsightsDate,
  listPlayersFromGames,
  parseInsightsDate,
  parseMainlineAnnotations,
} from "../databaseInsights";

function makeGame(overrides: Partial<NormalizedGame> = {}): NormalizedGame {
  return {
    id: 1,
    fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    event: "Rated Blitz",
    site: "lichess.org",
    date: "2026.01.01",
    time: null,
    round: null,
    white: "Alice",
    white_elo: 1800,
    black: "Bob",
    black_elo: 1750,
    result: "1-0",
    ply_count: 6,
    moves: "",
    time_control: "180+0",
    other: {},
    ...overrides,
  };
}

describe("insights date helpers", () => {
  it("parses and formats database dates in UTC", () => {
    expect(parseInsightsDate("2026.01.01")).toBe(Date.UTC(2026, 0, 1));
    expect(formatInsightsDate(Date.UTC(2026, 0, 1))).toBe("2026.01.01");
  });

  it("rejects missing and invalid dates", () => {
    expect(parseInsightsDate(null)).toBeNull();
    expect(parseInsightsDate(undefined)).toBeNull();
    expect(parseInsightsDate("2026-01-01")).toBeNull();
    expect(parseInsightsDate("2026.02.30")).toBeNull();
  });
});

describe("parseMainlineAnnotations", () => {
  it("skips nested variations and parses eval tags and NAGs", () => {
    const pgn =
      "1. e4 {[%eval 0.28]} e5 {[%eval 0.30]} (1... c5 {[%eval 0.10] $3}) 2. Nf3! {[%eval 0.35,18]} Nc6 $6 {[%eval 1.10]} 3. Bb5?? {[%eval -4.50]} 1-0";
    const plies = parseMainlineAnnotations(pgn);
    expect(plies).toHaveLength(5);
    expect(plies[0]).toMatchObject({
      ply: 1,
      color: "white",
      evalAfter: { type: "cp", value: 28 },
      quality: null,
    });
    expect(plies[1]).toMatchObject({
      ply: 2,
      color: "black",
      evalAfter: { type: "cp", value: 30 },
      quality: null,
    });
    expect(plies[2]).toMatchObject({
      ply: 3,
      color: "white",
      evalAfter: { type: "cp", value: 35 },
      quality: "good",
    });
    expect(plies[3]).toMatchObject({
      ply: 4,
      color: "black",
      evalAfter: { type: "cp", value: 110 },
      quality: "inaccuracy",
    });
    expect(plies[4]).toMatchObject({
      ply: 5,
      color: "white",
      evalAfter: { type: "cp", value: -450 },
      quality: "blunder",
    });
  });

  it("handles mate evals including #0", () => {
    const pgn =
      "1. f3 {[%eval -1.20]} e5 {[%eval -1.30]} 2. g4 {[%eval #-1]} Qh4# {[%eval #0]} 0-1";
    const plies = parseMainlineAnnotations(pgn);
    expect(plies[2].evalAfter).toEqual({ type: "mate", value: -1 });
    expect(plies[3].evalAfter).toEqual({ type: "mate", value: 0 });
  });

  it("parses clock comments for time management", () => {
    const pgn = "1. e4 {[%clk 0:04:58]} e5 {[%clk 0:04:55]} 2. Nf3 {[%clk 0:04:40]}";
    const plies = parseMainlineAnnotations(pgn);
    expect(plies.map((p) => p.clockSec)).toEqual([298, 295, 280]);
  });
});

describe("computeGameAccuracy", () => {
  it("returns null accuracy for unanalyzed games", () => {
    const summary = computeGameAccuracy("1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 1-0");
    expect(summary.whiteAccuracy).toBeNull();
    expect(summary.blackAccuracy).toBeNull();
    expect(summary.evalCount).toBe(0);
  });

  it("computes bounded accuracy and classifies blunders honestly", () => {
    const pgn =
      "1. e4 {[%eval 0.25]} e5 {[%eval 0.25]} 2. Nf3 {[%eval 0.25]} f6 {[%eval 2.80]} 3. Nxe5 {[%eval 2.85]} $3 fxe5 {[%eval 5.50]} 1-0";
    const summary = computeGameAccuracy(pgn);
    expect(summary.evalCount).toBe(6);
    expect(summary.whiteAccuracy).toBeGreaterThan(95);
    expect(summary.whiteAccuracy).toBeLessThanOrEqual(100);
    expect(summary.blackAccuracy).toBeLessThan(summary.whiteAccuracy!);
    expect(summary.whiteCounts.brilliant).toBe(1);
    expect(summary.blackCounts.blunder + summary.blackCounts.mistake).toBeGreaterThanOrEqual(1);
  });

  it("labels a thrown-away winning position as a miss", () => {
    const pgn = "1. e4 {[%eval 3.00]} e5 {[%eval 3.10]} 2. Qh5 {[%eval -0.50]} 1-0";
    const summary = computeGameAccuracy(pgn);
    expect(summary.whiteCounts.miss).toBe(1);
  });

  it("measures average win chance only when enough moves were evaluated", () => {
    const short =
      "1. e4 {[%eval 0.20]} e5 {[%eval 0.20]} 2. Nf3 {[%eval 0.20]} Nc6 {[%eval 0.20]} 3. Bb5 {[%eval 0.20]} a6 {[%eval 0.20]}";
    expect(computeGameAccuracy(short).whiteAvgWinChance).toBeNull();

    const long =
      "1. e4 {[%eval 0.20]} e5 {[%eval 0.30]} 2. Nf3 {[%eval 0.40]} Nc6 {[%eval 0.50]} 3. Bb5 {[%eval 0.60]} a6 {[%eval 0.70]} 4. Ba4 {[%eval 0.80]} Nf6 {[%eval 0.90]} 5. O-O {[%eval 1.00]} Be7 {[%eval 1.10]}";
    const summary = computeGameAccuracy(long);
    expect(summary.whiteAvgWinChance).not.toBeNull();
    expect(summary.blackAvgWinChance).not.toBeNull();
    // The same evals are positive for White and negative for Black.
    expect(summary.whiteAvgWinChance!).toBeGreaterThan(summary.blackAvgWinChance!);
  });
});

describe("termination and performance helpers", () => {
  it("classifies platform termination strings", () => {
    expect(
      classifyTermination(makeGame({ other: { Termination: "Alice won by resignation" } })),
    ).toBe("Resignation");
    expect(classifyTermination(makeGame({ other: { Termination: "Time forfeit" } }))).toBe(
      "Time forfeit",
    );
    expect(classifyTermination(makeGame({ other: { Termination: "Normal" } }))).toBe(
      "Normal finish",
    );
    expect(classifyTermination(makeGame({ result: "1/2-1/2", other: {} }))).toBe("Draw");
  });

  it("computes FIDE-style performance ratings with edge clamping", () => {
    expect(computePerformanceRating(1800, 50)).toBe(1800);
    expect(computePerformanceRating(1800, 75)).toBeGreaterThan(1800);
    expect(computePerformanceRating(1800, 25)).toBeLessThan(1800);
    expect(computePerformanceRating(1800, 0)).toBe(1000);
    expect(computePerformanceRating(1800, 100)).toBe(2600);
  });
});

describe("detectAccountPlayer", () => {
  it("detects Lichess account DB owner from title and games", () => {
    const games = [
      makeGame({ white: "MagnusCarlsen", black: "Opp1" }),
      makeGame({ white: "Opp2", black: "MagnusCarlsen" }),
      makeGame({ white: "MagnusCarlsen", black: "Opp3" }),
    ];
    const detected = detectAccountPlayer(
      "MagnusCarlsen_lichess",
      "magnuscarlsen_lichess.db3",
      games,
    );
    expect(detected).toEqual({ player: "MagnusCarlsen", platform: "lichess" });
  });

  it("returns null for general databases", () => {
    const games = [makeGame({ white: "Alice", black: "Bob" })];
    expect(detectAccountPlayer("Master Games 2026", "masters.db3", games)).toBeNull();
  });
});

describe("computePlayerInsights", () => {
  it("aggregates record, openings, move quality counts, and diagnostics", () => {
    const games = [
      makeGame({
        id: 1,
        white: "Alice",
        black: "Bob",
        result: "1-0",
        other: { ECO: "B20", Opening: "Sicilian Defense" },
        moves:
          "1. e4 {[%eval 0.20]} c5 {[%eval 0.25]} 2. Nc3 {[%eval 0.25]} Nc6 {[%eval 1.50]} 3. Nf3 $3 {[%eval 1.60]} 1-0",
      }),
      makeGame({
        id: 2,
        white: "Alice",
        black: "Carol",
        result: "1-0",
        other: { ECO: "B20", Opening: "Sicilian Defense" },
        moves: "1. e4 {[%eval 0.20]} c5 {[%eval 0.30]} 2. Nf3 {[%eval 0.25]} 1-0",
      }),
      makeGame({
        id: 3,
        white: "Dave",
        black: "Alice",
        result: "1-0",
        other: { ECO: "D06", Opening: "Queen's Gambit" },
        moves: "1. d4 {[%eval 0.25]} d5 {[%eval 0.25]} 2. c4 {[%eval 0.30]} e5 {[%eval 3.20]} 0-1",
      }),
    ];

    const players = listPlayersFromGames(games);
    expect(players[0]).toEqual({ name: "Alice", count: 3 });

    const insights = computePlayerInsights(games, "Alice");
    expect(insights.games).toBe(3);
    expect(insights.wins).toBe(2);
    expect(insights.losses).toBe(1);
    expect(insights.draws).toBe(0);
    expect(insights.analyzedGames).toBe(3);
    expect(insights.moveCounts.brilliant).toBe(1);
    expect(insights.whiteRecord).toEqual({ wins: 2, draws: 0, losses: 0 });
    expect(insights.blackRecord).toEqual({ wins: 0, draws: 0, losses: 1 });
    expect(insights.longestWinStreak).toBe(2);
    expect(insights.longestLossStreak).toBe(1);
    expect(insights.performanceRating).not.toBeNull();
    expect(insights.timeManagement).toBeNull();
    expect(insights.speedRecords[0]).toMatchObject({ speed: "blitz" });
    expect(insights.speedRecords[0].record).toEqual({ wins: 2, draws: 0, losses: 1 });
    expect(insights.firstMoves[0]).toMatchObject({ move: "e4", games: 2 });
    expect(insights.gameLength?.avgPlies).toBe(6);
    expect(insights.bestOpenings[0].key).toBe("B20: Sicilian Defense");
    // Observations are data-driven and capped; tiny samples yield none.
    expect(insights.strengths.length).toBeLessThanOrEqual(3);
    expect(insights.weaknesses.length).toBeLessThanOrEqual(3);
    // Rating curve is fitted from the results, piece errors from the moves.
    expect(insights.ratingCurve).toHaveLength(3);
    expect(insights.estimatedRating).not.toBeNull();
    expect(insights.ratingCurve[2].rollingScore).toBeCloseTo(2 / 3, 2);
    expect(insights.pieceErrors.length).toBeGreaterThan(0);
    expect(insights.timePressure).toEqual([]);
    expect(insights.trends.length).toBeGreaterThan(0);
    expect(insights.trends.every((trend) => trend.samples >= 3)).toBe(true);
  });

  it("computes deep breakdowns: pieces by phase, rating bands, endgames and radar", () => {
    const games = [
      makeGame({
        id: 1,
        white: "Alice",
        black: "Bob",
        white_elo: 1800,
        black_elo: 1700,
        result: "1-0",
        moves:
          "1. e4 {[%eval 0.20] [%clk 0:03:00]} e5 {[%eval 0.25] [%clk 0:03:00]} 2. Nf3 {[%eval 0.25] [%clk 0:02:55]} Nc6 {[%eval 1.50] [%clk 0:02:50]} 3. Bb5 {[%eval 1.60] [%clk 0:02:45]} a6 {[%eval 0.40] [%clk 0:02:40]} 4. Ba4 {[%eval 0.35] [%clk 0:02:30]} Nf6 {[%eval 0.10] [%clk 0:02:25]} 5. O-O {[%eval 0.20] [%clk 0:02:20]} Be7 {[%eval 0.25] [%clk 0:02:15]} 1-0",
      }),
      makeGame({
        id: 2,
        white: "Carol",
        black: "Alice",
        white_elo: 1600,
        black_elo: 1750,
        result: "0-1",
        moves:
          "1. d4 {[%eval 0.20]} d5 {[%eval 0.22]} 2. c4 {[%eval 0.25]} e6 {[%eval 0.18]} 3. Nc3 {[%eval 0.20]} Nf6 {[%eval 0.15]} 0-1",
      }),
    ];

    const insights = computePlayerInsights(games, "Alice");
    expect(insights.piecePhases.length).toBeGreaterThan(0);
    expect(insights.piecePhases.every((entry) => entry.moves > 0)).toBe(true);
    expect(insights.evalStates.map((entry) => entry.state)).toEqual(["winning", "equal", "losing"]);
    expect(insights.evalStates.some((entry) => entry.moves > 0)).toBe(true);
    expect(insights.ratingBands.reduce((sum, band) => sum + band.games, 0)).toBeGreaterThan(0);
    expect(insights.byResult.map((entry) => entry.result)).toEqual(["win", "draw", "loss"]);
    expect(insights.headToHead.map((entry) => entry.opponent).sort()).toEqual(["Bob", "Carol"]);
    expect(insights.endgameTypes.length).toBeGreaterThan(0);
    expect(insights.phaseTimes.length).toBeGreaterThan(0);
    expect(insights.radar.length).toBeGreaterThan(0);
    expect(insights.activity).toEqual([{ month: "2026.01", games: 2 }]);
    expect(insights.errorClustering).toHaveProperty("afterError");
    expect(insights.errorClustering).toHaveProperty("afterGood");
  });

  it("damps rolling performance with analyzed win expectancy", () => {
    const analyzedMoves =
      "1. e4 {[%eval 0.50]} e5 {[%eval 0.50]} 2. Nf3 {[%eval 0.50]} Nc6 {[%eval 0.50]} 3. Bb5 {[%eval 0.50]} a6 {[%eval 0.50]} 4. Ba4 {[%eval 0.50]} Nf6 {[%eval 0.50]} 5. O-O {[%eval 0.50]} Be7 {[%eval 0.50]}";
    const common = {
      white: "Alice",
      black: "Bob",
      white_elo: 1800,
      black_elo: 1800,
      result: "1-0" as const,
    };
    const insights = computePlayerInsights(
      [
        makeGame({ ...common, id: 1, moves: analyzedMoves }),
        makeGame({ ...common, id: 2, moves: "" }),
      ],
      "Alice",
    );
    expect(insights.ratingCurve[0].evalScore).not.toBeNull();
    expect(insights.ratingCurve[0].accuracy).not.toBeNull();
    expect(insights.ratingCurve[1].evalScore).toBeNull();
    expect(insights.ratingCurve[1].accuracy).toBeNull();
    // A win played at ~55% average win expectancy is not worth the full +800.
    expect(insights.ratingCurve[0].performance).toBeLessThan(insights.ratingCurve[1].performance);
  });

  it("orders the rating curve by date instead of input order", () => {
    const games = [
      makeGame({ id: 1, white: "Alice", black: "Bob", result: "1-0", date: "2026.03.01" }),
      makeGame({ id: 2, white: "Alice", black: "Bob", result: "0-1", date: "2026.01.01" }),
      makeGame({ id: 3, white: "Alice", black: "Bob", result: "1/2-1/2", date: "2026.02.01" }),
    ];
    const insights = computePlayerInsights(games, "Alice");
    expect(insights.ratingCurve.map((point) => point.date)).toEqual([
      "2026.01.01",
      "2026.02.01",
      "2026.03.01",
    ]);
    expect(insights.ratingCurve[0].score).toBe(0);
    expect(insights.ratingCurve[2].score).toBe(1);
  });

  it("shrinks the window Elo toward the player's rating and reports its interval", () => {
    const games = [
      makeGame({
        id: 1,
        white: "Alice",
        black: "Bob",
        white_elo: 1800,
        black_elo: 1800,
        result: "1-0",
      }),
      makeGame({
        id: 2,
        white: "Alice",
        black: "Bob",
        white_elo: 1800,
        black_elo: 1800,
        result: "1-0",
      }),
    ];
    const insights = computePlayerInsights(games, "Alice");
    const point = insights.ratingCurve[1];
    // Two wins would fit at the +1000 boundary (2800); the prior pulls it down.
    expect(point.rollingPerformance).toBeGreaterThan(1800);
    expect(point.rollingPerformance).toBeLessThan(2800);
    expect(point.rollingPerfError).toBeGreaterThan(0);
  });

  it("ranks strengths and weaknesses from measured contrasts, not fixed cutoffs", () => {
    const strongMoves = [
      "1. e4 {[%eval 0.20]} e5 {[%eval 0.20]} 2. Nf3 {[%eval 0.25]} Nc6 {[%eval 0.30]} 1-0",
      "1. e4 {[%eval 0.20]} e5 {[%eval 0.22]} 2. Nf3 {[%eval 0.28]} Nc6 {[%eval 0.34]} 1-0",
      "1. e4 {[%eval 0.20]} e5 {[%eval 0.24]} 2. Nf3 {[%eval 0.30]} Nc6 {[%eval 0.38]} 1-0",
      "1. e4 {[%eval 0.20]} e5 {[%eval 0.26]} 2. Nf3 {[%eval 0.32]} Nc6 {[%eval 0.42]} 1-0",
    ];
    const weakMoves = [
      "1. e4 {[%eval 0.20]} e5 {[%eval 0.20]} 2. Nf3 {[%eval 0.25]} Nc6?? {[%eval -5.00]} 1-0",
      "1. e4 {[%eval 0.20]} e5 {[%eval 0.22]} 2. Nf3 {[%eval 0.28]} Nc6?? {[%eval -6.00]} 1-0",
      "1. e4 {[%eval 0.20]} e5 {[%eval 0.24]} 2. Nf3 {[%eval 0.30]} Nc6?? {[%eval -7.00]} 1-0",
      "1. e4 {[%eval 0.20]} e5 {[%eval 0.26]} 2. Nf3 {[%eval 0.32]} Nc6?? {[%eval -8.00]} 1-0",
    ];
    const games = [
      ...strongMoves.map((moves, index) =>
        makeGame({ id: index + 1, white: "Alice", black: `Opp${index}`, result: "1-0", moves }),
      ),
      ...weakMoves.map((moves, index) =>
        makeGame({ id: index + 10, white: `Opp${index}`, black: "Alice", result: "1-0", moves }),
      ),
    ];

    const insights = computePlayerInsights(games, "Alice");
    expect(insights.strengths.length).toBeGreaterThan(0);
    expect(insights.weaknesses.length).toBeGreaterThan(0);
    expect(insights.strengths.length).toBeLessThanOrEqual(3);
    expect(insights.weaknesses.length).toBeLessThanOrEqual(3);
    for (const item of [...insights.strengths, ...insights.weaknesses]) {
      expect(item).toContain(" vs ");
      expect(item).toContain("in your other games");
      expect(item).toContain("95% CI");
    }
    expect(insights.squareErrors.length).toBeGreaterThan(0);
    expect(insights.moveTimeline.length).toBeGreaterThan(0);
  });

  it("builds dynamic charts for any metric and dimension", () => {
    const games = [
      makeGame({
        id: 1,
        white: "Alice",
        black: "Bob",
        result: "1-0",
        other: { ECO: "B20", Opening: "Sicilian Defense" },
        moves: "1. e4 {[%eval 0.20]} c5 {[%eval 0.25]} 1-0",
      }),
      makeGame({
        id: 2,
        white: "Carol",
        black: "Alice",
        result: "1-0",
        other: { ECO: "D06", Opening: "Queen's Gambit" },
        moves: "1. d4 {[%eval 0.20]} d5 {[%eval 0.30]} 1-0",
      }),
      makeGame({
        id: 3,
        white: "Alice",
        black: "Dave",
        result: "1/2-1/2",
        other: { ECO: "B20", Opening: "Sicilian Defense" },
        moves: "1. e4 {[%eval 0.10]} c5 {[%eval 0.10]} 1/2-1/2",
      }),
    ];
    const insights = computePlayerInsights(games, "Alice");

    const byOpening = buildInsightChart(insights.samples, "accuracy", "opening");
    expect(byOpening.map((point) => point.label)).toContain("B20: Sicilian Defense");
    expect(byOpening.reduce((sum, point) => sum + point.games, 0)).toBe(3);

    const byPhase = buildInsightChart(insights.samples, "accuracy", "phase");
    expect(byPhase[0]?.label).toBe("Opening");
    expect(
      byPhase.every((point) => ["Opening", "Middlegame", "Endgame"].includes(point.label)),
    ).toBe(true);

    const byRating = buildInsightChart(insights.samples, "score", "opponentRating");
    expect(byRating.length).toBeGreaterThan(0);
    expect(byRating.every((point) => point.value >= 0 && point.value <= 1)).toBe(true);

    expect(buildInsightChart(insights.samples, "blunders", "phase")).toEqual([]);

    const counts = buildInsightChart(insights.samples, "accuracy", "opening", "games");
    expect(counts.reduce((sum, point) => sum + point.value, 0)).toBe(3);
    expect(buildInsightChart(insights.samples, "accuracy", "phase", "games")).toEqual([]);

    const median = buildInsightChart(insights.samples, "accuracy", "opening", "median");
    expect(median.find((point) => point.label === "B20: Sicilian Defense")?.games).toBe(2);

    expect(buildInsightChart(insights.samples, "score", "result").length).toBeGreaterThan(0);
    expect(buildInsightChart(insights.samples, "score", "month").length).toBeGreaterThan(0);
  });

  it("clusters transpositions reached by differently labelled openings", () => {
    const moves = "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6";
    const games = [
      makeGame({
        id: 1,
        white: "Alice",
        black: "Bob",
        result: "1-0",
        other: { ECO: "C60", Opening: "Ruy Lopez" },
        moves,
      }),
      makeGame({
        id: 2,
        white: "Alice",
        black: "Carol",
        result: "1/2-1/2",
        other: { ECO: "C20", Opening: "King's Pawn Game" },
        moves,
      }),
    ];
    const insights = computePlayerInsights(games, "Alice");
    expect(insights.transpositions).toHaveLength(1);
    expect(insights.transpositions[0].games).toBe(2);
    expect(insights.transpositions[0].openings).toEqual(
      expect.arrayContaining(["C60: Ruy Lopez", "C20: King's Pawn Game"]),
    );
    expect(insights.transpositions[0].scorePct).toBe(75);
  });

  it("counts captures, mates and first moves from the SAN mainline", () => {
    const games = [
      makeGame({
        white: "Alice",
        black: "Bob",
        result: "1-0",
        moves: "1. e4 e5 2. Qh5 Nc6 3. Bc4 Nf6 4. Qxf7# 1-0",
      }),
    ];
    const insights = computePlayerInsights(games, "Alice");
    expect(insights.movePatterns.captures).toBe(1);
    expect(insights.movePatterns.mates).toBe(1);
    expect(insights.firstMoves[0].move).toBe("e4");
  });

  it("buckets time pressure by the player's own clock quartiles", () => {
    const moves =
      "1. e4 {[%eval 0.20] [%clk 0:04:50]} e5 {[%eval 0.20] [%clk 0:04:55]} " +
      "2. Nf3 {[%eval 0.25] [%clk 0:04:30]} Nc6 {[%eval 0.25] [%clk 0:04:40]} " +
      "3. Bb5 {[%eval 0.30] [%clk 0:04:00]} a6 {[%eval 0.30] [%clk 0:04:20]} " +
      "4. Ba4 {[%eval 0.35] [%clk 0:03:20]} Nf6 {[%eval 0.35] [%clk 0:04:00]} " +
      "5. O-O {[%eval 0.40] [%clk 0:02:30]} Be7 {[%eval 0.40] [%clk 0:03:30]} " +
      "6. Re1 {[%eval 0.45] [%clk 0:01:40]} b5 {[%eval 0.45] [%clk 0:03:00]} " +
      "7. Bb3 {[%eval 0.50] [%clk 0:00:50]} d6 {[%eval 0.50] [%clk 0:02:30]} " +
      "8. c3 {[%eval 0.55] [%clk 0:00:15]} O-O {[%eval 0.55] [%clk 0:02:00]} 1-0";
    const insights = computePlayerInsights(
      [makeGame({ white: "Alice", black: "Bob", result: "1-0", moves })],
      "Alice",
    );
    expect(insights.timePressure.length).toBeGreaterThan(0);
    expect(insights.timePressure[0].bucket).toBe("Lowest clock quartile");
    expect(insights.timePressure[0].moves).toBeGreaterThan(0);
    expect(insights.pieceErrors.some((piece) => piece.role === "pawn")).toBe(true);
  });

  it("aggregates clock usage when PGNs carry [%clk] comments", () => {
    const games = [
      makeGame({
        white: "Alice",
        black: "Bob",
        result: "1-0",
        moves:
          "1. e4 {[%eval 0.20] [%clk 0:04:50]} e5 {[%eval 0.25] [%clk 0:04:40]} 2. Nf3 {[%eval 0.30] [%clk 0:04:20]} 1-0",
      }),
    ];
    const insights = computePlayerInsights(games, "Alice");
    expect(insights.timeManagement).not.toBeNull();
    expect(insights.timeManagement!.moves).toBe(1);
    expect(insights.timeManagement!.avgMoveSeconds).toBe(30);
    expect(insights.timeManagement!.finalWhiteSec).toBe(260);
  });
});
