// Vitest runs in Node, but the project does not install @types/node.
// @ts-ignore
import { existsSync, readFileSync } from "node:fs";
// @ts-ignore
import { join } from "node:path";
import { describe, expect, test } from "vitest";
import {
  ENGINE_CATALOG,
  ENGINE_OSES,
  LADDER_RANGE,
  catalogEntryForEngine,
  enginesForVariant,
  hasEngineForVariant,
  hasUsableEngine,
  ladderEngines,
  ladderRungs,
  platformEngines,
  strengthLimitedEngines,
} from "@/utils/engineCatalog";

// @ts-ignore - process exists at test time
const REPO_ROOT = process.cwd();

const manifest = JSON.parse(
  readFileSync(join(REPO_ROOT, "src-tauri/data/engine-catalog.json"), "utf8"),
) as {
  engines: {
    id: string;
    name: string;
    rating: number;
    variants: string[];
    platforms: Record<string, { dir: string; binary: string }>;
  }[];
};

describe("engine catalog", () => {
  test("has one entry per engine id", () => {
    const ids = ENGINE_CATALOG.map((entry) => entry.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  test("filters by platform", () => {
    expect(platformEngines("linux").length).toBeGreaterThan(0);
    expect(platformEngines("windows").length).toBeGreaterThan(0);
    const darwin = new Set(platformEngines("darwin").map((e) => e.id));
    expect(darwin.has("stockfish")).toBe(true);
    expect(darwin.has("lc0-cpu")).toBe(true);

    for (const os of ENGINE_OSES) {
      for (const entry of platformEngines(os)) {
        const binary = entry.platforms[os];
        expect(binary?.dir).toBeTruthy();
        expect(binary?.binary).toBeTruthy();
      }
    }
  });

  test("only engines with a shipped binary appear on a platform", () => {
    const linux = new Set(platformEngines("linux").map((entry) => entry.id));
    expect(linux.has("stockfish")).toBe(true);
    expect(linux.has("umko")).toBe(false);
    const windows = new Set(platformEngines("windows").map((entry) => entry.id));
    expect(windows.has("umko")).toBe(true);
  });

  test("the lc0 linux binaries are executables, not shared libraries", () => {
    for (const id of ["lc0-cpu", "lc0-gpu"]) {
      const lc0 = ENGINE_CATALOG.find((entry) => entry.id === id);
      const mirrored = manifest.engines.find((entry) => entry.id === id);
      expect(lc0?.platforms.linux?.binary).not.toMatch(/\.so(\.\d+)*$/);
      expect(lc0?.platforms.linux?.binary).toBe(mirrored?.platforms.linux?.binary);
    }
  });

  test("reports variant support from the engine's own options", () => {
    const chess960 = enginesForVariant("chess960");
    expect(chess960.length).toBeGreaterThan(0);
    expect(chess960.every((entry) => entry.variants.includes("chess960"))).toBe(true);
    expect(enginesForVariant("standard")).toHaveLength(ENGINE_CATALOG.length);
    for (const variant of ["chess960", "antichess", "atomic", "crazyhouse", "horde", "kingOfTheHill", "racingKings", "threeCheck"] as const) {
      expect(enginesForVariant(variant).map((entry) => entry.id)).toContain("fairy-stockfish");
    }
  });

  test("the ladder is monotonic across 0-3600", () => {
    const ladder = ladderEngines("linux");
    const ratings = ladder.map((entry) => entry.rating);
    expect(ratings).toEqual([...ratings].sort((a, b) => a - b));

    const rungs = ladderRungs(100, "linux");
    expect(rungs[0].target).toBe(LADDER_RANGE.min);
    expect(rungs[rungs.length - 1].target).toBe(LADDER_RANGE.max);
    for (let i = 1; i < rungs.length; i++) {
      expect(rungs[i].engine.rating).toBeGreaterThanOrEqual(rungs[i - 1].engine.rating);
    }
  });

  test("matches an installed engine back to its catalog entry", () => {
    expect(
      catalogEntryForEngine({ id: "bundled-stockfish", name: "anything", path: "/e/x" })?.id,
    ).toBe("stockfish");
    expect(catalogEntryForEngine({ id: "x", name: "Stockfish 19", path: "/engines/sf" })?.id).toBe(
      "stockfish",
    );
    expect(
      catalogEntryForEngine({ id: "x", name: "Fairy-Stockfish", path: "/engines/fairy" })?.id,
    ).toBe("fairy-stockfish");
  });

  test("detects usable engines for gating", () => {
    const local = (id: string, name: string, settings?: { name: string; value: string }[]) =>
      ({ type: "local", id, name, version: "", path: `/engines/${id}`, settings }) as const;
    const stockfish = local("stockfish", "Stockfish 19");
    const fairy = local("fairy", "Fairy-Stockfish", [{ name: "UCI_Variant", value: "chess" }]);

    expect(hasUsableEngine([])).toBe(false);
    expect(hasUsableEngine([stockfish])).toBe(true);
    expect(hasEngineForVariant([stockfish], "chess960")).toBe(true);
    expect(hasEngineForVariant([stockfish], "crazyhouse")).toBe(false);
    expect(hasEngineForVariant([fairy], "crazyhouse")).toBe(true);
    expect(strengthLimitedEngines([stockfish]).map((engine) => engine.id)).toEqual(["stockfish"]);
    expect(strengthLimitedEngines([fairy]).map((engine) => engine.id)).toEqual(["fairy"]);
  });

  test("the Rust manifest mirrors the catalog", () => {
    expect(manifest.engines.map((entry) => entry.id)).toEqual(ENGINE_CATALOG.map((e) => e.id));
    for (const entry of ENGINE_CATALOG) {
      const mirrored = manifest.engines.find((item) => item.id === entry.id);
      expect(mirrored).toMatchObject({
        name: entry.name,
        rating: entry.rating,
        variants: entry.variants,
      });
      for (const os of ENGINE_OSES) {
        const binary = entry.platforms[os];
        expect(mirrored?.platforms[os]).toEqual(binary);
      }
    }
  });

  test("shipped engine folders exist when the resources are present", () => {
    for (const os of ["linux", "windows"] as const) {
      const root = join(REPO_ROOT, "src-tauri/resources/engines", os);
      if (!existsSync(root)) continue;
      for (const entry of platformEngines(os)) {
        const binary = entry.platforms[os];
        expect(existsSync(join(root, binary?.dir ?? "", binary?.binary ?? ""))).toBe(true);
      }
    }
  });
});
