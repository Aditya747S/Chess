// Vitest runs in Node, but the project does not install @types/node.
// @ts-ignore
import { existsSync, readFileSync } from "node:fs";
import { Chess } from "chessops";
import { describe, expect, it } from "vitest";
import { polyglotKey, readPolyglotBook, type PolyglotEntry } from "@/utils/polyglot";
import {
  bookMovesForPosition,
  BUNDLED_BOOKS,
  bundledBookById,
  DEFAULT_BUNDLED_BOOK_ID,
  loadBundledBook,
  POLYGLOT_BOOK_ROOT,
} from "@/utils/polyglotBook";

const START_KEY = polyglotKey(Chess.default());
const E4 = (12 << 6) | 28;
const D4 = (11 << 6) | 27;

function entry(key: string, move: number, weight: number): PolyglotEntry {
  return { key, move, weight, learn: 0 };
}

describe("bundled book registry", () => {
  it("has unique ids and book paths under the openings folder", () => {
    const ids = BUNDLED_BOOKS.map((book) => book.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const book of BUNDLED_BOOKS) {
      expect(book.path.startsWith(`${POLYGLOT_BOOK_ROOT}/`)).toBe(true);
      expect(/\.(bin|lkop)$/.test(book.path), book.path).toBe(true);
    }
  });

  it("includes the default book", () => {
    expect(bundledBookById(DEFAULT_BUNDLED_BOOK_ID)).toBeDefined();
  });

  it("points every registered book at a shipped file", () => {
    for (const book of BUNDLED_BOOKS) {
      expect(existsSync(`public${book.path}`), book.path).toBe(true);
    }
  });

  it("rejects an unknown book id", async () => {
    await expect(loadBundledBook("nope")).rejects.toThrow(/Unknown bundled book/);
  });
});

describe("bookMovesForPosition", () => {
  it("keeps the position's moves, merges duplicates and adds percentages", () => {
    const moves = bookMovesForPosition(Chess.default(), [
      entry(START_KEY, E4, 3),
      entry(START_KEY, D4, 1),
      entry(START_KEY, E4, 1),
    ]);
    expect(moves.map((move) => [move.san, move.weight, move.percent])).toEqual([
      ["e4", 4, 80],
      ["d4", 1, 20],
    ]);
  });

  it("ignores entries for other positions and illegal moves", () => {
    const moves = bookMovesForPosition(Chess.default(), [
      entry("0000000000000001", E4, 10),
      entry(START_KEY, (0 << 6) | 63, 10),
      entry(START_KEY, D4, 2),
    ]);
    expect(moves.map((move) => move.san)).toEqual(["d4"]);
  });

  it("returns nothing for an empty book", () => {
    expect(bookMovesForPosition(Chess.default(), [])).toEqual([]);
  });

  it("reports zero percent when every weight is zero", () => {
    expect(bookMovesForPosition(Chess.default(), [entry(START_KEY, E4, 0)])[0].percent).toBe(0);
  });
});

describe("GMopenings.bin", () => {
  const path = "public/training/library/Openings/GMopenings.bin";

  it.skipIf(!existsSync(path))("has moves for the starting position", () => {
    const entries = readPolyglotBook(new Uint8Array(readFileSync(path)));
    const key = polyglotKey(Chess.default());
    expect(entries.some((e) => e.key === key)).toBe(true);
    const moves = bookMovesForPosition(Chess.default(), entries);
    expect(moves.length).toBeGreaterThan(0);
    expect(moves[0].weight).toBeGreaterThanOrEqual(moves[moves.length - 1].weight);
    expect(moves.map((move) => move.san)).toContain("e4");
  });
});
