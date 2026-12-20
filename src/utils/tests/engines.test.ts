import { describe, expect, test } from "vitest";
import {
  engineSupportsAntichess,
  engineSupportsVariant,
  getFairyStockfishDownload,
  type LocalEngine,
} from "@/utils/engines";

const localEngine = (overrides: Partial<LocalEngine>): LocalEngine => ({
  type: "local",
  id: "engine-1",
  name: "Stockfish",
  version: "17",
  path: "/engines/stockfish",
  ...overrides,
});

describe("variant engine support", () => {
  const release =
    "https://github.com/fairy-stockfish/Fairy-Stockfish/releases/download/fairy_sf_14_0_1_xq";

  test("Fairy-Stockfish download uses published release assets", () => {
    expect(getFairyStockfishDownload("linux", false)).toMatchObject({
      downloadLink: `${release}/fairy-stockfish-largeboard_x86-64`,
      path: "fairy-stockfish-largeboard_x86-64",
    });
    expect(getFairyStockfishDownload("linux", true)?.downloadLink).toBe(
      `${release}/fairy-stockfish-largeboard_x86-64-bmi2`,
    );
    expect(getFairyStockfishDownload("windows", false)?.downloadLink).toBe(
      `${release}/fairy-stockfish-largeboard_x86-64.exe`,
    );
    expect(getFairyStockfishDownload("macos", false)).toBeNull();
  });

  test("engineSupportsAntichess recognizes variant-capable engines", () => {
    expect(
      engineSupportsAntichess(
        localEngine({ settings: [{ name: "UCI_Variant", value: "chess" }] }),
      ),
    ).toBe(true);
    // Capability comes from the engine's UCI options, not its name: a custom
    // engine exposing UCI_Variant is treated as a variant engine.
    expect(
      engineSupportsAntichess(
        localEngine({ name: "My Custom Engine", settings: [{ name: "UCI_Variant", value: "atomic" }] }),
      ),
    ).toBe(true);
    expect(engineSupportsAntichess(localEngine({ name: "Fairy-Stockfish" }))).toBe(false);
    expect(
      engineSupportsAntichess(
        localEngine({ name: "Stockfish", settings: [{ name: "MultiPV", value: 1 }] }),
      ),
    ).toBe(false);
    expect(engineSupportsAntichess(null)).toBe(false);
  });

  test("variant compatibility follows the variant and engine capability", () => {
    const stockfish = localEngine({ name: "Stockfish" });
    const fairy = localEngine({
      name: "Fairy-Stockfish",
      settings: [{ name: "UCI_Variant", value: "chess" }],
    });

    expect(engineSupportsVariant(stockfish, "standard")).toBe(true);
    expect(engineSupportsVariant(stockfish, "chess960")).toBe(true);
    expect(engineSupportsVariant(stockfish, "giveaway")).toBe(false);
    expect(engineSupportsVariant(fairy, "giveaway")).toBe(true);
    expect(engineSupportsVariant(fairy, "crazyhouse")).toBe(true);
  });
});
