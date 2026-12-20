import { describe, expect, test } from "vitest";
import { Chess } from "chessops";
import { parseSan } from "chessops/san";
import openingTrainingData from "@/data/openingTraining.json";
import openingBookPgn from "../../../src-tauri/resources/openings/opening-training-book.pgn?raw";

describe("Opening Training dataset integrity", () => {
  test("contains all 39 main openings and 111 detailed variations (150 total)", () => {
    const mains = openingTrainingData.filter((e) => !e.isDetailed);
    const detailed = openingTrainingData.filter((e) => e.isDetailed);
    expect(openingTrainingData).toHaveLength(150);
    expect(mains).toHaveLength(39);
    expect(detailed).toHaveLength(111);
  });

  test("every single variation has a distinct PGN from its parent family line", () => {
    const mainByFamily = new Map<string, string>();
    for (const e of openingTrainingData) {
      if (!e.isDetailed) mainByFamily.set(e.family, e.pgn);
    }
    const fallbacks = openingTrainingData.filter(
      (e) => e.isDetailed && e.pgn === mainByFamily.get(e.family),
    );
    expect(fallbacks).toHaveLength(0);
  });

  test("generated PGN opening book matches the training data", () => {
    expect(openingBookPgn.match(/^\[Event /gm)).toHaveLength(openingTrainingData.length);
    for (const entry of openingTrainingData) {
      expect(openingBookPgn).toContain(`${entry.pgn} *`);
    }
  });

  test("all 150 opening lines contain 100% legal chess moves", () => {
    for (const entry of openingTrainingData) {
      const pos = Chess.default();
      const tokens = entry.pgn.split(/\s+/).filter((t) => t && !/^\d+\.+$/.test(t));
      expect(tokens.length).toBeGreaterThan(0);
      for (const tok of tokens) {
        const mv = parseSan(pos, tok);
        expect(mv, `Illegal move "${tok}" in "${entry.displayName}" (${entry.pgn})`).toBeDefined();
        pos.play(mv!);
      }
    }
  });
});
