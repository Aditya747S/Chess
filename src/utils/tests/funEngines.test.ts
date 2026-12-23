import { describe, expect, test } from "vitest";
import type { Engine, LocalEngine } from "@/utils/engines";
import {
  createFunEngines,
  findStandardEngine,
  findVariantEngine,
  funEnginePresets,
  missingFunEnginePresets,
  planFunEngines,
  standardFunEnginePresets,
} from "@/utils/funEngines";

const localEngine = (overrides: Partial<LocalEngine> = {}): LocalEngine => ({
  type: "local",
  id: "stockfish-1",
  name: "Stockfish 19",
  version: "19",
  path: "/engines/stockfish",
  loaded: true,
  settings: [{ name: "Threads", value: 1 }],
  ...overrides,
});

const fairy = (overrides: Partial<LocalEngine> = {}): LocalEngine =>
  localEngine({
    id: "fairy-1",
    name: "Fairy-Stockfish",
    path: "/engines/fairy-stockfish",
    settings: [
      { name: "Threads", value: 1 },
      { name: "UCI_Variant", value: "chess" },
      { name: "UCI_Elo", value: 2850 },
    ],
    ...overrides,
  });

describe("fun engines", () => {
  test("classifies variant and standard engines", () => {
    expect(findVariantEngine([localEngine(), fairy()])?.id).toBe("fairy-1");
    expect(findStandardEngine([fairy(), localEngine()])?.id).toBe("stockfish-1");
    // Capability comes from UCI_Variant, not the name.
    expect(
      findVariantEngine([localEngine({ settings: [{ name: "UCI_Variant", value: "chess" }] })]),
    ).not.toBeNull();
    expect(findStandardEngine([fairy()])).toBeNull();
    expect(findVariantEngine([localEngine()])).toBeNull();
  });

  test("prefers a standard engine that exposes UCI_Elo over the first one", () => {
    const weak = localEngine({ id: "weak-1", name: "Weakling", path: "/engines/weakling" });
    const strong = localEngine({
      id: "strong-1",
      name: "Strongling",
      path: "/engines/strongling",
      settings: [{ name: "UCI_Elo", value: 2000 }],
    });
    expect(findStandardEngine([weak, strong])?.id).toBe("strong-1");
    // Falls back to the first standard engine when none exposes UCI_Elo.
    expect(findStandardEngine([weak])?.id).toBe("weak-1");
  });

  test("skips presets that already exist, including suffixed duplicates", () => {
    const existing: Engine[] = [fairy({ name: "Queen Bee" }), fairy({ name: "Knight Owl 2" })];
    const missing = missingFunEnginePresets(existing);
    expect(missing).toHaveLength(funEnginePresets.length - 2);
    expect(missing.map((preset) => preset.name)).not.toContain("Queen Bee");
    expect(missing.map((preset) => preset.name)).not.toContain("Knight Owl");
  });

  test("creates one uniquely named engine per tier with a strength limit", () => {
    const existing: Engine[] = [fairy({ name: "Queen Bee" })];
    const created = createFunEngines(fairy(), existing, funEnginePresets);

    const names = created.map((engine) => engine.name);
    expect(new Set(names).size).toBe(names.length);
    expect(names).toContain("Queen Bee 2");

    const first = created[0];
    expect(first.path).toBe("/engines/fairy-stockfish");
    expect(first.id).not.toBe("fairy-1");
    expect(first.settings).toEqual(
      expect.arrayContaining([
        { name: "UCI_LimitStrength", value: true },
        { name: "UCI_Elo", value: funEnginePresets[0].elo },
        { name: "Threads", value: 1 },
        { name: "UCI_Variant", value: "chess" },
      ]),
    );
    // The inherited UCI_Elo is replaced, not duplicated.
    expect(first.settings?.filter((s) => s.name === "UCI_Elo")).toHaveLength(1);
  });

  test("the ladders stay within what each engine can honestly reach", () => {
    const standard = createFunEngines(localEngine(), [], standardFunEnginePresets);
    const labeled = standard
      .map((engine) => ({ name: engine.name, elo: engine.elo ?? 0 }))
      .sort((a, b) => a.elo - b.elo);

    // Stockfish's UCI_Elo floor is 1320; nothing lower is claimed.
    expect(labeled[0].elo).toBeGreaterThanOrEqual(1300);
    expect(labeled[labeled.length - 1]).toMatchObject({ name: "GM Final Boss", elo: 3200 });
    // Standard fun engines must not claim variant support.
    expect(standard.some((engine) => engine.settings?.some((s) => s.name === "UCI_Variant"))).toBe(
      false,
    );

    // Fairy-Stockfish can go down to 500.
    expect(Math.min(...funEnginePresets.map((preset) => preset.elo))).toBe(500);
  });

  test("plans the fun engines per available engine and remembers the seeds", () => {
    const both = planFunEngines([localEngine(), fairy()], { variant: false, standard: false });
    expect(both.created).toHaveLength(funEnginePresets.length + standardFunEnginePresets.length);
    expect(both.seeds).toEqual({ variant: true, standard: true });

    const standardOnly = planFunEngines([localEngine()], { variant: false, standard: false });
    expect(standardOnly.created).toHaveLength(standardFunEnginePresets.length);
    expect(standardOnly.seeds).toEqual({ variant: false, standard: true });

    const alreadySeeded = planFunEngines([localEngine(), fairy()], {
      variant: true,
      standard: true,
    });
    expect(alreadySeeded.created).toHaveLength(0);

    const noEngines = planFunEngines([], { variant: false, standard: false });
    expect(noEngines.created).toHaveLength(0);
    expect(noEngines.seeds).toEqual({ variant: false, standard: false });
  });
});
