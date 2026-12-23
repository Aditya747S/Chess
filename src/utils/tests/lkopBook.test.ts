// Vitest runs in Node, but the project does not install @types/node.
// @ts-ignore
import { existsSync, readFileSync } from "node:fs";
import { Chess, parseUci } from "chessops";
import { describe, expect, it } from "vitest";
import { parseLkop } from "@/utils/lkopBook";
import { encodePolyglotMove, polyglotKey } from "@/utils/polyglot";

// Only the second field (coordinate moves) is read, but real lines have 9.
const line = (moves: string) => `Test opening|${moves}|pgn|C20|N|fen|children|parent|line fens`;

const startKey = polyglotKey(Chess.default());
const e4 = encodePolyglotMove(Chess.default(), parseUci("e2e4")!);
const d4 = encodePolyglotMove(Chess.default(), parseUci("d2d4")!);

describe("parseLkop", () => {
  it("merges repeated moves into one weighted entry", () => {
    const entries = parseLkop([line("e2e4 e7e5"), line("e2e4 c7c5"), line("d2d4")].join("\n"));

    const atStart = entries.filter((entry) => entry.key === startKey);
    expect(atStart.find((entry) => entry.move === e4)?.weight).toBe(2);
    expect(atStart.find((entry) => entry.move === d4)?.weight).toBe(1);
  });

  it("keys the position after the played moves", () => {
    const entries = parseLkop(line("e2e4 e7e5 g1f3"));

    const pos = Chess.default();
    pos.play(parseUci("e2e4")!);
    pos.play(parseUci("e7e5")!);
    const nf3 = encodePolyglotMove(pos, parseUci("g1f3")!);
    expect(entries.some((entry) => entry.key === polyglotKey(pos) && entry.move === nf3)).toBe(
      true,
    );
  });

  it("skips malformed and illegal lines", () => {
    expect(parseLkop("")).toEqual([]);
    expect(parseLkop("no separators")).toEqual([]);
    expect(parseLkop(line("e2e4 e7e5 e7e5"))).toHaveLength(2);
  });

  it("parses the shipped book", () => {
    const path = "public/training/library/Openings/openings.lkop";
    if (!existsSync(path)) return;
    expect(parseLkop(readFileSync(path, "utf8")).length).toBeGreaterThan(1000);
  });
});
