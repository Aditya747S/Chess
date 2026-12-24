// Vitest runs in Node, but the project does not install @types/node.
// @ts-ignore
import { readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import { positionFromFen } from "@/utils/chessops";
import {
  beginMateBlock,
  buildMateLevels,
  buildMateLine,
  completeMateBlock,
  emptyMateCourseProgress,
  firstUnpassedBlock,
  isLevelUnlocked,
  loadMateCourseProgress,
  MATE_COURSE_STORAGE_KEY,
  mateEntriesFromFns,
  normalizeMateCourseProgress,
  recordMateError,
  saveMateCourseProgress,
  type StorageLike,
} from "@/utils/mateCourse";
import type { IniEndingEntry } from "@/utils/trainingFormats";

function entry(section: string, fen: string, moves: string[] = []): IniEndingEntry {
  return { section, fen, label: "", moves };
}

function memoryStorage(initial: Record<string, string> = {}): StorageLike & {
  data: Record<string, string>;
} {
  const data = { ...initial };
  return {
    data,
    getItem: (key) => data[key] ?? null,
    setItem: (key, value) => {
      data[key] = value;
    },
  };
}

describe("buildMateLevels", () => {
  test("groups sections in course order and chunks them into blocks of ten", () => {
    const entries = [
      ...Array.from({ length: 11 }, (_, i) => entry("M4", `8/8/8/8/8/8/8/K6k w - - 0 ${i + 1}`)),
      entry("M3", "8/8/8/8/8/8/8/K6k w - - 0 1"),
      entry("M5", "8/8/8/8/8/8/8/K6k w - - 0 1"),
    ];
    const levels = buildMateLevels(entries);
    expect(levels.map((level) => level.id)).toEqual(["M3", "M4", "M5"]);
    expect(levels[1].positions).toHaveLength(11);
    expect(levels[1].blocks.map((block) => block.length)).toEqual([10, 1]);
  });

  test("the shipped Mate in 8 collection extends the course to M8", () => {
    const text = readFileSync("public/training/library/Trainings/Checkmates in GM games/Mate in 8.fns", "utf8");
    const entries = mateEntriesFromFns(text, "M8");
    expect(entries.length).toBeGreaterThan(20);
    expect(buildMateLevels(entries).map((level) => level.id)).toEqual(["M8"]);

    for (const entry of entries.slice(0, 20)) {
      const steps = buildMateLine(entry);
      expect(steps.length, entry.label).toBeGreaterThan(0);
      const [pos] = positionFromFen(entry.fen);
      for (const step of steps) pos!.play(step.move);
      expect(pos!.isCheckmate(), entry.label).toBe(true);
    }
  });
});

describe("buildMateLine", () => {
  test("replays a solution to mate", () => {
    const steps = buildMateLine(entry("M1", "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", ["d1d8"]));
    expect(steps).toHaveLength(1);
    expect(steps[0].san).toContain("#");

    const [pos] = positionFromFen("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1");
    expect(pos).not.toBeNull();
    pos!.play(steps[0].move);
    expect(pos!.isCheckmate()).toBe(true);
  });

  test("picks the first legal alternative from hyphenated tokens", () => {
    const steps = buildMateLine(
      entry("M3", "5k2/5b2/1p1PPK2/2p4p/p1P5/3B4/8/8 w - - 0 61", [
        "e6f7-d6d7",
        "b6b5",
        "d6d7",
        "b5c4",
        "d7d8q-d7d8r",
      ]),
    );
    expect(steps.map((step) => step.uci)).toContain("d7d8q");
    expect(steps.map((step) => step.uci)).not.toContain("d7d8r");
  });
});

describe("mate course progress", () => {
  const levels = buildMateLevels([
    ...Array.from({ length: 12 }, () => entry("M3", "8/8/8/8/8/8/8/K6k w - - 0 1")),
    entry("M4", "8/8/8/8/8/8/8/K6k w - - 0 1"),
  ]);

  test("a block passes only with zero errors and a non-zero time", () => {
    let progress = emptyMateCourseProgress(levels);

    let result = completeMateBlock(progress, "M3", 0, 0);
    expect(result.passed).toBe(false);
    progress = result.progress;

    progress = recordMateError(progress, "M3", 0);
    result = completeMateBlock(progress, "M3", 0, 1200);
    expect(result.passed).toBe(false);
    expect(result.progress.blocks.M3[0].errors).toBe(1);

    progress = beginMateBlock(result.progress, "M3", 0);
    expect(progress.blocks.M3[0].errors).toBe(0);
    result = completeMateBlock(progress, "M3", 0, 900);
    expect(result.passed).toBe(true);
    expect(result.progress.blocks.M3[0]).toMatchObject({ passed: true, bestTimeMs: 900 });

    // A later slower attempt keeps the best time, and a passed block stays passed.
    result = completeMateBlock(result.progress, "M3", 0, 1500);
    expect(result.progress.blocks.M3[0].bestTimeMs).toBe(900);
  });

  test("the next level unlocks only when every block of the previous level passed", () => {
    let progress = emptyMateCourseProgress(levels);
    expect(isLevelUnlocked(progress, levels, 0)).toBe(true);
    expect(isLevelUnlocked(progress, levels, 1)).toBe(false);
    expect(firstUnpassedBlock(progress, "M3")).toBe(0);

    progress = completeMateBlock(progress, "M3", 0, 500).progress;
    expect(isLevelUnlocked(progress, levels, 1)).toBe(false);

    progress = completeMateBlock(progress, "M3", 1, 700).progress;
    expect(isLevelUnlocked(progress, levels, 1)).toBe(true);
    expect(firstUnpassedBlock(progress, "M3")).toBe(-1);
  });

  test("normalizes saved data and ignores unknown levels or malformed blocks", () => {
    const progress = normalizeMateCourseProgress(levels, {
      blocks: {
        M3: [
          { passed: true, errors: -2, bestTimeMs: 0 },
          { passed: "yes", errors: 2.7, bestTimeMs: 1234.9 },
          { passed: true, errors: 0, bestTimeMs: 10 },
        ],
        ZZ: [{ passed: true }],
      },
    });
    expect(progress.blocks.M3).toEqual([
      { passed: true, errors: 0, bestTimeMs: null },
      { passed: false, errors: 2, bestTimeMs: 1234 },
    ]);
    expect(progress.blocks.ZZ).toBeUndefined();
  });

  test("loads and saves through a storage-like object", () => {
    const storage = memoryStorage();
    const empty = loadMateCourseProgress(storage, levels);
    expect(empty.blocks.M3).toHaveLength(2);

    const passed = completeMateBlock(empty, "M3", 0, 800).progress;
    saveMateCourseProgress(storage, passed);
    expect(storage.data[MATE_COURSE_STORAGE_KEY]).toContain('"bestTimeMs":800');

    const loaded = loadMateCourseProgress(storage, levels);
    expect(loaded.blocks.M3[0]).toMatchObject({ passed: true, bestTimeMs: 800 });
  });

  test("bad stored JSON falls back to empty progress", () => {
    const storage = memoryStorage({ [MATE_COURSE_STORAGE_KEY]: "{not json" });
    expect(loadMateCourseProgress(storage, levels)).toEqual(emptyMateCourseProgress(levels));
  });
});
