import { describe, expect, test } from "vitest";
import { normalizeFen, parseEndingsIni, parseFns } from "@/utils/trainingFormats";

describe("normalizeFen", () => {
  test("fills missing FEN fields", () => {
    expect(normalizeFen("8/8/8/8/8/8/8/K6k")).toBe("8/8/8/8/8/8/8/K6k w - - 0 1");
    expect(normalizeFen("8/8/8/8/8/8/8/K6k b")).toBe("8/8/8/8/8/8/8/K6k b - - 0 1");
    expect(normalizeFen("8/8/8/8/8/8/8/K6k b - - 3 12")).toBe(
      "8/8/8/8/8/8/8/K6k b - - 3 12",
    );
  });
});

describe("parseFns", () => {
  test("reads entries, skips comments and keeps pipes in the solution", () => {
    const text = [
      "# a comment",
      "",
      "8/8/8/8/8/8/8/K6k w|mate in one|Qa1|Qa8",
      "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 4 4",
    ].join("\n");
    const entries = parseFns(text);
    expect(entries).toHaveLength(2);
    expect(entries[0]).toEqual({
      fen: "8/8/8/8/8/8/8/K6k w - - 0 1",
      label: "mate in one",
      solution: "Qa1|Qa8",
    });
    expect(entries[1].fen).toBe(
      "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 4 4",
    );
  });
});

describe("parseEndingsIni", () => {
  test("groups entries by section and parses solution moves", () => {
    const text = [
      "[BP]",
      "4B3/8/8/K7/P1k5/8/8/8 w",
      "[M3]",
      "2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38|Blackpool; 1988|g4h3 f1e1 h3h1",
    ].join("\n");
    const entries = parseEndingsIni(text);
    expect(entries).toHaveLength(2);
    expect(entries[0]).toMatchObject({ section: "BP", moves: [] });
    expect(entries[0].fen).toBe("4B3/8/8/K7/P1k5/8/8/8 w - - 0 1");
    expect(entries[1]).toMatchObject({
      section: "M3",
      label: "Blackpool; 1988",
      moves: ["g4h3", "f1e1", "h3h1"],
    });
  });
});
