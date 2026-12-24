import { describe, expect, test } from "vitest";
import { GAME_SPEEDS } from "@/utils/datasetAnalysis";
import { defaultEngineMatrixFor, defaultPinnedEngineIds } from "@/utils/defaultEngineSetup";
import type { Engine, LocalEngine } from "@/utils/engines";
import { VARIANTS } from "@/utils/variants";

const local = (id: string, name: string, variant = false): LocalEngine => ({
  type: "local",
  id,
  name,
  version: "",
  path: `/engines/${id}`,
  settings: variant ? [{ name: "UCI_Variant", value: "chess" }] : [],
});

const stockfish = local("sf", "Stockfish 19");
const fairy = local("fairy", "Fairy-Stockfish", true);

describe("default engine setup", () => {
  test("prefers Stockfish for standard and 960, Fairy for other variants, all speeds", () => {
    const engines: Engine[] = [stockfish, fairy];
    const matrix = defaultEngineMatrixFor(engines);
    for (const speed of GAME_SPEEDS) {
      expect(matrix.standard[speed.value]).toBe("sf");
      expect(matrix.chess960[speed.value]).toBe("sf");
      expect(matrix.crazyhouse[speed.value]).toBe("fairy");
      expect(matrix.antichess[speed.value]).toBe("fairy");
    }
    expect(Object.keys(matrix).sort()).toEqual(VARIANTS.map((variant) => variant.key).sort());
  });

  test("only sets defaults for installed engines", () => {
    const standardOnly = defaultEngineMatrixFor([stockfish]);
    expect(standardOnly.standard.blitz).toBe("sf");
    expect(standardOnly.crazyhouse).toBeUndefined();

    const variantOnly = defaultEngineMatrixFor([fairy]);
    expect(variantOnly.crazyhouse.blitz).toBe("fairy");
    expect(variantOnly.standard.blitz).toBe("fairy");
  });

  test("ignores engines that are not the ones included with the app", () => {
    const komodo = local("komodo", "Komodo 14");
    expect(defaultEngineMatrixFor([komodo])).toEqual({});
    expect(defaultPinnedEngineIds([komodo])).toEqual([]);
  });

  test("no engines means no defaults", () => {
    expect(defaultEngineMatrixFor([])).toEqual({});
    expect(defaultPinnedEngineIds([])).toEqual([]);
  });

  test("pins the standard and variant engines once each", () => {
    expect(defaultPinnedEngineIds([stockfish, fairy])).toEqual(["sf", "fairy"]);
    expect(defaultPinnedEngineIds([fairy])).toEqual(["fairy"]);
  });
});
