import { describe, expect, test } from "vitest";
import {
  analysisIndices,
  classifyGap,
  cpToWdl,
  eloFactor,
  evalInfo,
  evaluateDif,
  indexLevel,
  lucasAccuracy,
  moveElo,
  positionPhase,
} from "@/utils/lucasAnalysis";

const cp = (value: number) => ({ type: "cp" as const, value });
const mate = (value: number) => ({ type: "mate" as const, value });
const START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

describe("Lucas move quality", () => {
  test("classifies the quality gap with Lucas' thresholds", () => {
    expect(classifyGap(1)).toBeNull();
    expect(classifyGap(4)).toBe("inaccuracy");
    expect(classifyGap(8)).toBe("mistake");
    expect(classifyGap(20)).toBe("blunder");
  });

  test("estimates move Elo and its averaging weight", () => {
    expect(moveElo(0)).toBe(3300);
    expect(moveElo(30)).toBe(200);
    expect(moveElo(5)).toBeLessThan(moveElo(0));
    expect(moveElo(5)).toBeGreaterThan(moveElo(20));
    expect(eloFactor("blunder")).toBe(12);
    expect(eloFactor("mistake")).toBe(6);
    expect(eloFactor("inaccuracy")).toBe(2);
    expect(eloFactor(null)).toBe(1);
  });

  test("handles mate scores in the quality gap", () => {
    // Missing a mate and playing a quiet move is a blunder.
    const missedMate = evaluateDif(evalInfo(mate(3)), evalInfo(cp(50)));
    expect(classifyGap(missedMate)).toBe("blunder");
    // Same mate, one move slower, is still a mate.
    expect(evaluateDif(evalInfo(mate(3)), evalInfo(mate(4)))).toBeLessThan(15.5);
  });
});

describe("position-based WDL", () => {
  test("is exact for mates and clamps extreme evals", () => {
    expect(cpToWdl(0, 3, START)).toEqual([1000, 0, 0]);
    expect(cpToWdl(0, -3, START)).toEqual([0, 0, 1000]);
    expect(cpToWdl(2500, 0, START)).toEqual([1000, 0, 0]);
    expect(cpToWdl(-2500, 0, START)).toEqual([0, 0, 1000]);
  });

  test("always sums to 1000", () => {
    for (const evalCp of [-800, -300, 0, 120, 900]) {
      const [win, draw, loss] = cpToWdl(evalCp, 0, START);
      expect(win + draw + loss).toBe(1000);
      expect(win).toBeGreaterThanOrEqual(0);
      expect(loss).toBeGreaterThanOrEqual(0);
    }
  });
});

describe("Lucas report helpers", () => {
  test("detects game phases from material and development", () => {
    expect(positionPhase(START)).toBe("opening");
    expect(positionPhase("8/8/8/4k3/8/8/4P3/4K3 w - - 0 1")).toBe("endgame");
    expect(positionPhase("r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2N2N2/PPPP1PPP/R1BQK2R w KQkq - 4 4")).toBe(
      "middlegame",
    );
  });

  test("computes Lucas accuracy and qualitative index labels", () => {
    expect(lucasAccuracy(evalInfo(cp(100)), evalInfo(cp(100)))).toBe(100);
    expect(lucasAccuracy(evalInfo(cp(100)), evalInfo(cp(-300)))).toBeLessThan(50);
    expect(indexLevel(-1)).toBe("Extremely low");
    expect(indexLevel(0)).toBe("Very low");
    expect(indexLevel(20)).toBe("Moderate");
    expect(indexLevel(90)).toBe("Extreme");
  });
});

describe("summary indices", () => {
  test("are finite and empty without analysis lines", () => {
    expect(analysisIndices(START, true, [])).toEqual({
      complexity: 0,
      efficientMobility: 0,
      narrowness: 0,
      piecesActivity: 0,
      exchangeTendency: 0,
      winProbability: 0,
      positionalPressure: 0,
      materialAsymmetry: 0,
      gameStage: 0,
    });
    const indices = analysisIndices(START, true, [cp(20), cp(10), cp(-30)]);
    for (const value of Object.values(indices)) expect(Number.isFinite(value)).toBe(true);
    expect(indices.complexity).toBeGreaterThan(0);
    expect(indices.gameStage).toBeGreaterThan(0);
  });
});
