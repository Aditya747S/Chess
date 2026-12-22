import { describe, expect, test } from "vitest";
import type { Engine, LocalEngine } from "@/utils/engines";
import {
  createFunEngines,
  findVariantEngine,
  funEnginePresets,
  missingFunEnginePresets,
} from "@/utils/funEngines";

const fairy = (overrides: Partial<LocalEngine> = {}): LocalEngine => ({
  type: "local",
  id: "fairy-1",
  name: "Fairy-Stockfish",
  version: "14.0.1",
  path: "/engines/fairy-stockfish",
  loaded: true,
  settings: [
    { name: "Threads", value: 1 },
    { name: "Hash", value: 16 },
    { name: "MultiPV", value: 1 },
    { name: "UCI_Variant", value: "chess" },
    { name: "UCI_Elo", value: 2850 },
  ],
  ...overrides,
});

describe("fun engines", () => {
  test("finds the variant-capable engine by name or UCI_Variant", () => {
    expect(findVariantEngine([fairy()])?.id).toBe("fairy-1");
    expect(findVariantEngine([fairy({ name: "My Variant Engine" })])?.name).toBe(
      "My Variant Engine",
    );
    expect(findVariantEngine([fairy({ name: "Stockfish", settings: [] })])).toBeNull();
    expect(findVariantEngine([])).toBeNull();
  });

  test("creates one uniquely named engine per strength tier", () => {
    const existing: Engine[] = [fairy({ name: "Fairy-Stockfish" }), fairy({ name: "Queen Bee" })];
    const created = createFunEngines(existing[0] as LocalEngine, existing);

    expect(created).toHaveLength(funEnginePresets.length);
    const names = created.map((engine) => engine.name);
    expect(new Set(names).size).toBe(names.length);
    expect(names).toContain("Queen Bee 2");
    for (const engine of created) {
      expect(existing.map((e) => e.name)).not.toContain(engine.name);
    }
  });

  test("skips presets that already exist, including suffixed duplicates", () => {
    const existing: Engine[] = [fairy({ name: "Queen Bee" }), fairy({ name: "Knight Owl 2" })];
    const missing = missingFunEnginePresets(existing);
    expect(missing).toHaveLength(funEnginePresets.length - 2);
    expect(missing.map((preset) => preset.name)).not.toContain("Queen Bee");
    expect(missing.map((preset) => preset.name)).not.toContain("Knight Owl");
  });

  test("sets a strength limit and keeps the shared binary and variant settings", () => {
    const [engine] = createFunEngines(fairy(), []);
    expect(engine.path).toBe("/engines/fairy-stockfish");
    expect(engine.id).not.toBe("fairy-1");
    expect(engine.elo).toBe(funEnginePresets[0].elo);
    expect(engine.settings).toEqual(
      expect.arrayContaining([
        { name: "UCI_LimitStrength", value: true },
        { name: "UCI_Elo", value: funEnginePresets[0].elo },
        { name: "Threads", value: 1 },
        { name: "UCI_Variant", value: "chess" },
      ]),
    );
    // The inherited UCI_Elo is replaced, not duplicated.
    expect(engine.settings?.filter((s) => s.name === "UCI_Elo")).toHaveLength(1);
  });
});
