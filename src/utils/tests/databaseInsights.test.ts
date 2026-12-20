import { describe, expect, it } from "vitest";
import type { NormalizedGame } from "@/bindings";
import {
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
    expect(plies[0]).toMatchObject({ ply: 1, color: "white", evalAfter: { type: "cp", value: 28 }, quality: null });
    expect(plies[1]).toMatchObject({ ply: 2, color: "black", evalAfter: { type: "cp", value: 30 }, quality: null });
    expect(plies[2]).toMatchObject({ ply: 3, color: "white", evalAfter: { type: "cp", value: 35 }, quality: "good" });
    expect(plies[3]).toMatchObject({ ply: 4, color: "black", evalAfter: { type: "cp", value: 110 }, quality: "inaccuracy" });
    expect(plies[4]).toMatchObject({ ply: 5, color: "white", evalAfter: { type: "cp", value: -450 }, quality: "blunder" });
  });

  it("handles mate evals including #0", () => {
    const pgn = "1. f3 {[%eval -1.20]} e5 {[%eval -1.30]} 2. g4 {[%eval #-1]} Qh4# {[%eval #0]} 0-1";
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
});

describe("termination and performance helpers", () => {
  it("classifies platform termination strings", () => {
    expect(classifyTermination(makeGame({ other: { Termination: "Alice won by resignation" } }))).toBe(
      "Resignation",
    );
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
    const detected = detectAccountPlayer("MagnusCarlsen_lichess", "magnuscarlsen_lichess.db3", games);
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
        moves: "1. e4 {[%eval 0.20]} c5 {[%eval 0.25]} 2. Nc3 {[%eval 0.25]} Nc6 {[%eval 1.50]} 3. Nf3 $3 {[%eval 1.60]} 1-0",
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
    expect(insights.strengths.some((s) => s.includes("brilliant"))).toBe(true);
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
