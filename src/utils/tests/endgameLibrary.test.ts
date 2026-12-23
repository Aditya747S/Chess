// Vitest runs in Node, but the project does not install @types/node.
// @ts-ignore
import { existsSync, readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import { positionFromFen } from "@/utils/chessops";
import {
  endgameLibraryFromTexts,
  groupEndgameSections,
  isPlayableFen,
  searchEndgameEntries,
} from "@/utils/endgameLibrary";
import { parseEndingsIni } from "@/utils/trainingFormats";

const FIXTURE = [
  "[BP]",
  "4B3/8/8/K7/P1k5/8/8/8 w",
  "not-a-fen",
  "[M3]",
  "2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38|Blackpool; 1988|g4h3 f1e1 h3h1",
  "[BP]",
  "8/8/8/8/8/8/8/K6k w",
].join("\n");

describe("endgame library", () => {
  test("groups entries by section, merges repeats and drops bad FENs", () => {
    const sources = endgameLibraryFromTexts({ endings0: FIXTURE });
    expect(sources).toHaveLength(1);
    expect(sources[0].id).toBe("endings0");
    expect(sources[0].sections.map((section) => section.name)).toEqual(["BP", "M3"]);

    const [bp, m3] = sources[0].sections;
    expect(bp.entries).toHaveLength(2);
    expect(m3.entries).toHaveLength(1);
    expect(m3.entries[0]).toMatchObject({
      label: "Blackpool; 1988",
      moves: ["g4h3", "f1e1", "h3h1"],
    });
  });

  test("groupEndgameSections keeps only playable positions", () => {
    const sections = groupEndgameSections(parseEndingsIni(FIXTURE));
    const entries = sections.flatMap((section) => section.entries);
    expect(entries).toHaveLength(3);
    for (const entry of entries) {
      expect(positionFromFen(entry.fen)[0], entry.fen).not.toBeNull();
    }
    expect(isPlayableFen("not-a-fen")).toBe(false);
    expect(isPlayableFen("8/8/8/8/8/8/8/K6k w - - 0 1")).toBe(true);
  });

  test("search matches label, FEN and section, case-insensitively", () => {
    const sections = groupEndgameSections(parseEndingsIni(FIXTURE));
    expect(searchEndgameEntries(sections, "")).toHaveLength(3);
    expect(searchEndgameEntries(sections, "blackpool")).toHaveLength(1);
    expect(searchEndgameEntries(sections, "m3")).toHaveLength(1);
    expect(searchEndgameEntries(sections, "4b3")).toHaveLength(1);
    expect(searchEndgameEntries(sections, "nothing here")).toHaveLength(0);
  });

  test("the shipped endings0 catalog is large and every kept FEN is valid", () => {
    const path = "public/training/endings0.ini";
    if (!existsSync(path)) return;
    const sources = endgameLibraryFromTexts({ endings0: readFileSync(path, "utf8") });
    expect(sources).toHaveLength(1);
    const sections = sources[0].sections;
    expect(sections.length).toBeGreaterThan(1);
    const entries = sections.flatMap((section) => section.entries);
    expect(entries.length).toBeGreaterThan(100);
    for (const entry of entries) {
      expect(positionFromFen(entry.fen)[0], entry.fen).not.toBeNull();
    }
  });
});
