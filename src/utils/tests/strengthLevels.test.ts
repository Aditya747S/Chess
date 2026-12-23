import { describe, expect, test } from "vitest";
import {
  clampStrengthElo,
  MAX_STRENGTH_ELO,
  MIN_ELO_DEPTH,
  MIN_STRENGTH_ELO,
  strengthLevel,
  strengthLevelFor,
  strengthSetupFor,
} from "@/utils/strengthLevels";

const targets = Array.from(
  { length: (MAX_STRENGTH_ELO - MIN_STRENGTH_ELO) / 50 + 1 },
  (_, i) => MIN_STRENGTH_ELO + i * 50,
);

describe("strength levels", () => {
  test("the table is monotonic in strength", () => {
    const levels = targets.map((elo) => strengthLevel(elo));
    for (let i = 1; i < levels.length; i++) {
      const prev = levels[i - 1];
      const next = levels[i];
      expect(next.depth ?? 0).toBeGreaterThanOrEqual(prev.depth ?? 0);
      expect(next.nodes ?? 0).toBeGreaterThanOrEqual(prev.nodes ?? 0);
      expect(next.uciElo ?? 0).toBeGreaterThanOrEqual(prev.uciElo ?? 0);
      expect(next.randomWindowCp ?? 0).toBeLessThanOrEqual(prev.randomWindowCp ?? 0);
      expect(next.randomChance ?? 0).toBeLessThanOrEqual(prev.randomChance ?? 0);
    }
  });

  test("targets outside the table are clamped to its ends", () => {
    expect(strengthLevel(100)).toEqual(strengthLevel(MIN_STRENGTH_ELO));
    expect(strengthLevel(9999)).toEqual(strengthLevel(MAX_STRENGTH_ELO));
  });

  test("UCI_Elo is clamped to the engine's real range", () => {
    expect(strengthLevelFor(2600, { maxElo: 2000 }).uciElo).toBe(2000);
    expect(strengthLevelFor(800, { minElo: 1320 }).uciElo).toBe(1320);
    expect(strengthLevelFor(1800, { minElo: 1320, maxElo: 2850 }).uciElo).toBe(1800);
    expect(clampStrengthElo(500, 1320, 2850)).toBe(1320);
    expect(clampStrengthElo(4000, 1320, 2850)).toBe(2850);
  });

  test("the exact requested Elo is used, not the table's rounded-down level", () => {
    // The table maps 1500 to the 1400 package, but an Elo-capable engine gets 1500.
    expect(strengthLevel(1500).uciElo).toBe(1400);
    expect(strengthLevelFor(1500).uciElo).toBe(1500);
    expect(strengthLevelFor(1500, { minElo: 1000, maxElo: 2000 }).uciElo).toBe(1500);
    // Depth/nodes still come from the table.
    expect(strengthLevelFor(1500).depth).toBe(strengthLevel(1500).depth);
  });

  test("the requested Elo clamps to the engine's advertised bounds", () => {
    expect(strengthLevelFor(1500, { minElo: 1600 }).uciElo).toBe(1600);
    expect(strengthLevelFor(1500, { maxElo: 1400 }).uciElo).toBe(1400);
    expect(strengthLevelFor(1500, { minElo: 1600, maxElo: 2800 }).uciElo).toBe(1600);
  });

  test("without advertised bounds the table range is the fallback", () => {
    expect(strengthLevelFor(100).uciElo).toBe(MIN_STRENGTH_ELO);
    expect(strengthLevelFor(9999).uciElo).toBe(MAX_STRENGTH_ELO);
    expect(strengthLevelFor(1500, {}).uciElo).toBe(1500);
  });

  test("an Elo-capable engine gets no low depth cap (no double-weakening)", () => {
    const level = strengthLevelFor(800, { supportsElo: true, minElo: 1320, maxElo: 2850 });
    expect(level.uciElo).toBe(1320);
    const { options, go } = strengthSetupFor(level, [
      { name: "Threads", value: 1 },
      { name: "UCI_Variant", value: "chess" },
      { name: "UCI_Elo", value: 900 },
    ]);
    expect(go).toEqual({ t: "Depth", c: MIN_ELO_DEPTH });
    expect(go.t === "Depth" && go.c).toBeGreaterThanOrEqual(16);
    expect(options).toEqual(
      expect.arrayContaining([
        { name: "UCI_LimitStrength", value: "true" },
        { name: "UCI_Elo", value: "1320" },
        { name: "UCI_Variant", value: "chess" },
        { name: "Threads", value: "1" },
      ]),
    );
    // The inherited strength option is replaced, not duplicated.
    expect(options.filter((o) => o.name === "UCI_Elo")).toHaveLength(1);
  });

  test("engines without UCI_Elo fall back to depth only", () => {
    const level = strengthLevelFor(1200, { supportsElo: false });
    expect(level.uciElo).toBeUndefined();
    const { options, go } = strengthSetupFor(level, [
      { name: "Threads", value: 1 },
      { name: "UCI_LimitStrength", value: true },
      { name: "UCI_Elo", value: 1800 },
    ]);
    expect(options.map((o) => o.name)).not.toContain("UCI_Elo");
    expect(options.map((o) => o.name)).not.toContain("UCI_LimitStrength");
    expect(options).toContainEqual({ name: "Threads", value: "1" });
    expect(go).toEqual({ t: "Depth", c: level.depth });
  });

  test("unknown Elo support keeps UCI_Elo", () => {
    expect(strengthLevelFor(1400).uciElo).toBe(1400);
    expect(strengthLevelFor(1400, {}).uciElo).toBe(1400);
  });
});
