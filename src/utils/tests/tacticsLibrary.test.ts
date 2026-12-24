// Vitest runs in Node, but the project does not install @types/node.
// @ts-ignore
import { existsSync, readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import { positionFromFen } from "@/utils/chessops";
import { playUci } from "@/utils/pathTo2000";
import {
  collectionById,
  libraryCollectionsFromManifest,
  sampleFnsText,
  TACTIC0_COLLECTION,
  TACTICS_COLLECTIONS,
  tactic0PuzzlesFromText,
  tacticPuzzlesFromText,
} from "@/utils/tacticsLibrary";

describe("tactics library", () => {
  test("every collection file is bundled", () => {
    for (const collection of TACTICS_COLLECTIONS) {
      for (const file of collection.files) {
        const root = collection.root ?? "/training/library";
        expect(existsSync(`public${root}/${file}`), `${collection.id}: ${file}`).toBe(true);
      }
    }
  });

  test("parses FEN, label and the PGN solution into UCI moves", () => {
    const text = [
      "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1|Back rank<br>mate|1. Rd8#",
      "not-a-fen|broken|1. e4",
      "8/8/8/8/8/8/8/K6k w - - 0 1|no solution|",
    ].join("\n");
    const collection = collectionById("mate-1")!;
    const puzzles = tacticPuzzlesFromText(text, collection);

    expect(puzzles).toHaveLength(1);
    expect(puzzles[0].solution).toEqual(["d1d8"]);
    expect(puzzles[0].label).toBe("Back rank · mate");
    expect(puzzles[0].mateIn).toBe(1);
    expect(puzzles[0].collectionId).toBe("mate-1");
  });

  test("ids stay unique across the files of one collection", () => {    const text = "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1|Back rank|1. Rd8#";
    const collection = collectionById("mate-1")!;
    const ids = ["0:", "1:", "2:"].flatMap((source) =>
      tacticPuzzlesFromText(text, collection, source).map((puzzle) => puzzle.id),
    );
    expect(new Set(ids).size).toBe(ids.length);
  });

  test("mate collections cover mate in 1 through 9", () => {
    for (let mateIn = 1; mateIn <= 9; mateIn++) {
      const collection = collectionById(`mate-${mateIn}`);
      expect(collection?.mateIn, `mate-${mateIn}`).toBe(mateIn);
      expect(collection?.files).toEqual([`Mate in ${mateIn}.fns`]);
    }
  });

  test("huge collections are sampled before parsing", () => {
    const text = Array.from({ length: 100 }, (_, i) => `line ${i}`).join("\n");
    const sampled = sampleFnsText(text, 10).split("\n");
    expect(sampled).toHaveLength(10);
    expect(sampled[0]).toBe("line 0");
    expect(sampleFnsText("a\nb", 10)).toBe("a\nb");
  });

  test("library manifest entries become lazy collections", () => {
    const collections = libraryCollectionsFromManifest({
      files: [
        { path: "Trainings/Pin/Mate in 2.fns", label: "Pin · Mate in 2" },
        { path: "Trainings/not-a-collection.txt" },
        { nope: true },
      ],
    });
    expect(collections).toHaveLength(1);
    expect(collections[0].id).toBe("library:Trainings/Pin/Mate in 2.fns");
    expect(collections[0].label).toBe("Pin · Mate in 2");
    expect(collections[0].root).toBe("/training/library");
    expect(collections[0].sample).toBeGreaterThan(0);
    expect(libraryCollectionsFromManifest(null)).toEqual([]);
  });

  test("real mate files parse into legal, mating lines", () => {
    for (const mateIn of [1, 2, 7, 8, 9]) {
      const collection = collectionById(`mate-${mateIn}`)!;
      const root = collection.root ?? "/training/library";
      const text = readFileSync(`public${root}/Mate in ${mateIn}.fns`, "utf8");
      const puzzles = tacticPuzzlesFromText(text, collection);
      expect(puzzles.length, `mate-${mateIn}`).toBeGreaterThan(20);

      for (const puzzle of puzzles.slice(0, 100)) {
        let fen = puzzle.fen;
        for (const uci of puzzle.solution) {
          const next = playUci(fen, uci);
          expect(next, `${puzzle.id} ${uci}`).not.toBeNull();
          fen = next!;
        }
        expect(positionFromFen(fen)[0]?.isCheckmate(), puzzle.id).toBe(true);
      }
    }
  });

  test("tactic0 base parses into playable puzzles", () => {
    const path = "public/training/library/IntFiles/tactic0.bm";
    if (!existsSync(path)) return;
    const text = readFileSync(path, "utf8");
    const puzzles = tactic0PuzzlesFromText(sampleFnsText(text, 50), TACTIC0_COLLECTION);
    expect(puzzles.length).toBeGreaterThan(0);
    for (const puzzle of puzzles.slice(0, 20)) {
      let fen = puzzle.fen;
      for (const uci of puzzle.solution) {
        const next = playUci(fen, uci);
        expect(next, `${puzzle.id} ${uci}`).not.toBeNull();
        fen = next!;
      }
    }
  });

  test("a real library collection parses through the sampler", () => {
    const manifestPath = "public/training/library-tactics.json";
    if (!existsSync(manifestPath)) return;
    const collections = libraryCollectionsFromManifest(
      JSON.parse(readFileSync(manifestPath, "utf8")),
    );
    expect(collections.length).toBeGreaterThan(100);
    const collection = collections.find((item) =>
      item.files[0].includes("Checkmates in GM games/Mate in 2.fns"),
    )!;
    const text = readFileSync(`public/training/library/${collection.files[0]}`, "utf8");
    const puzzles = tacticPuzzlesFromText(sampleFnsText(text, 50), collection);
    expect(puzzles.length).toBeGreaterThan(0);
    expect(puzzles.length).toBeLessThanOrEqual(50);
    expect(puzzles[0].solution.length).toBeGreaterThan(0);
  });
});
