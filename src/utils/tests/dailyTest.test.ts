import { describe, expect, test } from "vitest";
import {
  averageScore,
  averageTime,
  centipawnLoss,
  challengeDayScore,
  challengePoints,
  dateKey,
  difficultyFromLabel,
  estimateElo,
  type HistoryMap,
  hashString,
  historyEntries,
  pickChallengePositions,
  pickDailyPositions,
  pickMiniature,
  pickStrengthPositions,
  poolFromFnsText,
  positionAtPly,
  positionScore,
  recordHistory,
  recordStrengthAttempt,
  scoreToCentipawns,
  seededRng,
  solveRate,
} from "@/utils/dailyTest";
import type { GameRecord } from "@/utils/visionTraining";

const START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

function pool(size: number) {
  return Array.from({ length: size }, (_, i) => ({
    id: `p${i}`,
    fen: START,
    solution: ["e2e4"],
    label: `position ${i}`,
    difficulty: 1 + (i % 5),
  }));
}

describe("date seed", () => {
  test("dateKey is the local calendar day", () => {
    expect(dateKey(new Date(2026, 0, 5))).toBe("2026-01-05");
    expect(dateKey(new Date(2026, 11, 23))).toBe("2026-12-23");
  });

  test("same date picks the same positions, another date picks differently", () => {
    const positions = pool(40);
    expect(pickDailyPositions(positions, "2026-12-23")).toEqual(
      pickDailyPositions(positions, "2026-12-23"),
    );
    expect(pickDailyPositions(positions, "2026-12-23").map((p) => p.id)).not.toEqual(
      pickDailyPositions(positions, "2026-12-24").map((p) => p.id),
    );
  });

  test("seeded rng is stable and selections do not repeat", () => {
    expect(seededRng(hashString("x"))()).toBe(seededRng(hashString("x"))());
    const ids = pickChallengePositions(pool(30), "2026-12-23").map((p) => p.id);
    expect(ids).toHaveLength(10);
    expect(new Set(ids).size).toBe(10);
  });
});

describe("scoring", () => {
  test("scoreToCentipawns flips for black and caps mates", () => {
    expect(scoreToCentipawns({ type: "cp", value: 120 }, "white")).toBe(120);
    expect(scoreToCentipawns({ type: "cp", value: 120 }, "black")).toBe(-120);
    expect(scoreToCentipawns({ type: "mate", value: 3 }, "white")).toBe(1000);
    expect(scoreToCentipawns({ type: "mate", value: -3 }, "white")).toBe(-1000);
    expect(scoreToCentipawns({ type: "mate", value: 3 }, "black")).toBe(-1000);
  });

  test("centipawn loss never goes negative", () => {
    expect(centipawnLoss(100, 60)).toBe(40);
    expect(centipawnLoss(50, 80)).toBe(0);
  });

  test("position score falls with the loss and bottoms out at zero", () => {
    expect(positionScore(0)).toBe(100);
    expect(positionScore(250)).toBe(75);
    expect(positionScore(5000)).toBe(0);
    expect(positionScore(0)).toBeGreaterThan(positionScore(100));
  });

  test("averages round and handle empty input", () => {
    expect(averageScore([100, 80, 60])).toBe(80);
    expect(averageScore([])).toBe(0);
    expect(averageTime([1000, 3000])).toBe(2000);
    expect(averageTime([])).toBe(0);
  });

  test("challenge points follow difficulty and the day total is a percentage", () => {
    expect(challengePoints(1)).toBe(10);
    expect(challengePoints(5)).toBe(50);
    expect(challengeDayScore(30, 50)).toBe(60);
    expect(challengeDayScore(0, 0)).toBe(0);
  });

  test("difficulty uses stars, mate depth and line length", () => {
    expect(difficultyFromLabel("Pin: something<br>Difficulty *")).toBe(1);
    expect(difficultyFromLabel("Difficulty ***")).toBe(3);
    expect(difficultyFromLabel("Mate in 3")).toBeGreaterThan(difficultyFromLabel("Mate in 1"));
    expect(difficultyFromLabel("plain", 10)).toBeGreaterThan(difficultyFromLabel("plain", 0));
    expect(difficultyFromLabel("Difficulty *****", 10)).toBe(5);
  });
});

describe("strength estimate", () => {
  test("is monotonic in both inputs", () => {
    expect(estimateElo(100, 0.5)).toBeGreaterThan(estimateElo(200, 0.5));
    expect(estimateElo(100, 0.8)).toBeGreaterThan(estimateElo(100, 0.4));
    expect(estimateElo(0, 0)).toBe(1000);
    expect(estimateElo(0, 1)).toBe(2000);
    expect(estimateElo(100000, 0)).toBe(400);
  });

  test("solve rate counts positions within the threshold", () => {
    expect(solveRate([])).toBe(0);
    expect(solveRate([0, 50, 400])).toBeCloseTo(2 / 3);
  });
});

describe("history", () => {
  const day = (date: string, score: number) => ({
    date,
    score,
    avgTimeMs: 1000,
    positions: 5,
  });

  test("keeps the newest entries up to the cap", () => {
    let history: HistoryMap = {};
    for (let i = 1; i <= 5; i++) history = recordHistory(history, day(`2026-01-0${i}`, i * 10), 3);
    expect(Object.keys(history).sort()).toEqual(["2026-01-03", "2026-01-04", "2026-01-05"]);
    expect(historyEntries(history).map((entry) => entry.date)).toEqual([
      "2026-01-05",
      "2026-01-04",
      "2026-01-03",
    ]);
  });

  test("re-recording a day replaces it", () => {
    let history: HistoryMap = {};
    history = recordHistory(history, day("2026-01-01", 10));
    history = recordHistory(history, day("2026-01-01", 90));
    expect(history["2026-01-01"].score).toBe(90);
  });

  test("strength attempts stay newest first and capped", () => {
    const attempt = (elo: number) => ({
      date: "2026-01-01",
      elo,
      avgCpLoss: 10,
      solveRate: 0.5,
      positions: 8,
    });
    const attempts = recordStrengthAttempt(recordStrengthAttempt([], attempt(1200)), attempt(1400));
    expect(attempts.map((entry) => entry.elo)).toEqual([1400, 1200]);
    expect(recordStrengthAttempt(attempts, attempt(1600), 2)).toHaveLength(2);
  });
});

describe("native collections", () => {
  test("poolFromFnsText keeps entries with a playable solution", () => {
    const text = [
      "6k1/5ppp/8/8/8/8/8/R6K w - - 0 1|back rank<br>Difficulty **|1. Ra8#|mate",
      "8/8/8/8/8/8/8/K6k w - - 0 1|nothing playable|",
    ].join("\n");
    const entries = poolFromFnsText(text, "sample.fns");
    expect(entries).toHaveLength(1);
    expect(entries[0]).toMatchObject({
      fen: "6k1/5ppp/8/8/8/8/8/R6K w - - 0 1",
      solution: ["a1a8"],
    });
    expect(entries[0].difficulty).toBe(2);
  });

  test("positionAtPly replays legal moves and rejects bad ones", () => {
    expect(positionAtPly([], 0)).toBe(START);
    expect(positionAtPly(["e2e4"], 1)).toContain("4P3");
    expect(positionAtPly(["e2e5"], 1)).toBeNull();
  });

  test("strength positions come from real games", () => {
    const game: GameRecord = {
      headers: {},
      moves: [
        "e2e4",
        "e7e5",
        "g1f3",
        "b8c6",
        "f1c4",
        "g8f6",
        "d2d3",
        "f8c5",
        "c2c3",
        "d7d6",
        "e1g1",
      ],
    };
    const positions = pickStrengthPositions([game], "seed", 3);
    expect(positions).toHaveLength(1);
    expect(positions[0].fen.split(" ")).toHaveLength(6);
    expect(pickStrengthPositions([game], "seed", 3)).toEqual(positions);
  });

  test("miniature picks a short game deterministically", () => {
    const short: GameRecord = { headers: { White: "A" }, moves: Array(20).fill("e2e4") };
    const long: GameRecord = { headers: { White: "B" }, moves: Array(120).fill("e2e4") };
    expect(pickMiniature([long, short], "day")?.headers.White).toBe("A");
    expect(pickMiniature([long], "day")).toBeNull();
  });
});
