import { describe, expect, it } from "vitest";
import {
  createResistanceState,
  DEFAULT_RESISTANCE_CONFIG,
  evaluateResistance,
  formatResistanceScore,
  formatResistanceSummary,
  MATE_CP,
  normalizeScoreToUser,
  scoreToCp,
  type ResistanceConfig,
} from "../resistance";

const fastConfig: ResistanceConfig = { thresholdCp: -100, strikeLimit: 3, targetPlies: 5 };

describe("normalizeScoreToUser", () => {
  it("keeps the score when the user is the mover", () => {
    expect(normalizeScoreToUser({ type: "cp", value: 120 }, "white", "white")).toEqual({
      type: "cp",
      value: 120,
    });
  });

  it("flips the score when the opponent is the mover", () => {
    expect(normalizeScoreToUser({ type: "cp", value: 120 }, "white", "black")).toEqual({
      type: "cp",
      value: -120,
    });
  });

  it("flips mate scores too", () => {
    expect(normalizeScoreToUser({ type: "mate", value: 3 }, "white", "black")).toEqual({
      type: "mate",
      value: -3,
    });
    expect(normalizeScoreToUser({ type: "mate", value: -2 }, "white", "black")).toEqual({
      type: "mate",
      value: 2,
    });
  });
});

describe("scoreToCp", () => {
  it("passes centipawns through", () => {
    expect(scoreToCp({ type: "cp", value: -45 })).toBe(-45);
  });

  it("folds mate scores onto the sentinel", () => {
    expect(scoreToCp({ type: "mate", value: 2 })).toBe(MATE_CP);
    expect(scoreToCp({ type: "mate", value: -2 })).toBe(-MATE_CP);
    expect(scoreToCp({ type: "mate", value: 0 })).toBe(0);
  });
});

describe("evaluateResistance", () => {
  it("counts a strike below the threshold and resets it when the eval recovers", () => {
    let state = createResistanceState();
    state = evaluateResistance(state, -150, 0);
    expect(state.strikes).toBe(1);
    state = evaluateResistance(state, -200, 1);
    expect(state.strikes).toBe(2);
    state = evaluateResistance(state, 20, 2);
    expect(state.strikes).toBe(0);
    state = evaluateResistance(state, -120, 3);
    expect(state.strikes).toBe(1);
    expect(state.failed).toBe(false);
  });

  it("fails at the strike limit", () => {
    let state = createResistanceState();
    for (let ply = 0; ply < 3; ply++) {
      state = evaluateResistance(state, -150, ply);
    }
    expect(state.failed).toBe(true);
    expect(state.won).toBe(false);
    expect(state.strikes).toBe(3);
    // A terminal run ignores later evaluations.
    expect(evaluateResistance(state, 500, 4)).toBe(state);
  });

  it("wins at the survival target", () => {
    let state = createResistanceState();
    for (let ply = 0; ply < 4; ply++) {
      state = evaluateResistance(state, 30, ply, fastConfig);
      expect(state.won).toBe(false);
    }
    state = evaluateResistance(state, 30, 4, fastConfig);
    expect(state.won).toBe(true);
    expect(state.failed).toBe(false);
    expect(state.plies).toBe(5);
  });

  it("does not double-count repeated updates for the same ply", () => {
    let state = createResistanceState();
    state = evaluateResistance(state, -150, 0);
    state = evaluateResistance(state, -160, 0);
    expect(state.plies).toBe(1);
    expect(state.strikes).toBe(1);
    expect(state.currentCp).toBe(-160);
  });

  it("ignores missing evaluations", () => {
    const state = createResistanceState();
    expect(evaluateResistance(state, null, 0)).toBe(state);
    expect(evaluateResistance(state, Number.NaN, 0)).toBe(state);
  });

  it("keeps the best survival monotonic", () => {
    const longConfig: ResistanceConfig = { thresholdCp: -100, strikeLimit: 3, targetPlies: 100 };
    let state = createResistanceState(10);
    state = evaluateResistance(state, 0, 0, longConfig);
    expect(state.longestPlies).toBe(10);
    for (let ply = 1; ply < 5; ply++) {
      state = evaluateResistance(state, 0, ply, longConfig);
    }
    expect(state.longestPlies).toBe(10);
    // A failure later cannot lower the recorded best.
    state = evaluateResistance(state, -500, 5, longConfig);
    state = evaluateResistance(state, -500, 6, longConfig);
    state = evaluateResistance(state, -500, 7, longConfig);
    expect(state.failed).toBe(true);
    expect(state.longestPlies).toBe(10);
    expect(state.plies).toBe(8);
  });

  it("tracks the lowest evaluation", () => {
    let state = createResistanceState();
    state = evaluateResistance(state, 40, 0);
    state = evaluateResistance(state, -80, 1);
    state = evaluateResistance(state, 10, 2);
    expect(state.minCp).toBe(-80);
    expect(state.currentCp).toBe(10);
  });
});

describe("formatting", () => {
  it("formats centipawns and mate sentinels", () => {
    expect(formatResistanceScore(null)).toBe("-");
    expect(formatResistanceScore(35)).toBe("+0.35");
    expect(formatResistanceScore(-120)).toBe("-1.20");
    expect(formatResistanceScore(MATE_CP)).toBe("M+");
    expect(formatResistanceScore(-MATE_CP)).toBe("M-");
  });

  it("summarizes the run", () => {
    let state = createResistanceState();
    state = evaluateResistance(state, -150, 0, DEFAULT_RESISTANCE_CONFIG);
    expect(formatResistanceSummary(state)).toContain("1/3 strikes");
    expect(formatResistanceSummary(state)).toContain("1/60 plies");
  });
});
