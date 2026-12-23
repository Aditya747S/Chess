import { Chess } from "chessops";
import { parseSan } from "chessops/san";
import { describe, expect, it } from "vitest";
import { positionFromFen } from "@/utils/chessops";
import {
  buildBook,
  bookToPgn,
  decodePolyglotMove,
  dedupeEntries,
  encodePolyglotMove,
  mergeBooks,
  polyglotKey,
  readPolyglotBook,
  writePolyglotBook,
  type PolyglotEntry,
} from "@/utils/polyglot";

const START_KEY = "463b96181691fc9c";
const E4 = (12 << 6) | 28;
const D4 = (11 << 6) | 27;

function play(fen: string, sans: string[]): Chess {
  const [pos] = positionFromFen(fen);
  if (!pos) throw new Error(`bad FEN ${fen}`);
  for (const san of sans) {
    const move = parseSan(pos, san);
    if (!move) throw new Error(`bad move ${san}`);
    pos.play(move);
  }
  return pos;
}

function entry(key: string, move: number, weight: number): PolyglotEntry {
  return { key, move, weight, learn: 0 };
}

describe("polyglot hashing", () => {
  it("matches the published key for the starting position", () => {
    expect(polyglotKey(Chess.default())).toBe(START_KEY);
  });

  it("matches the published key after e4", () => {
    const pos = play("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", ["e4"]);
    expect(polyglotKey(pos)).toBe("823c9b50fd114196");
  });

  it("hashes the en passant file only when a capture is available", () => {
    // No white pawn next to d6, so the ep target is not hashed.
    const noCapture = play("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", [
      "e4",
      "d5",
    ]);
    expect(polyglotKey(noCapture)).toBe("0756b94461c50fb0");

    // White pawn on e5 can capture on d6, so the ep file enters the key.
    const capture = play("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", [
      "e4",
      "Nf6",
      "e5",
      "d5",
    ]);
    const [noEp] = positionFromFen("rnbqkb1r/ppp1pppp/5n2/3pP3/8/8/PPPP1PPP/RNBQKBNR w KQkq - 0 3");
    expect(polyglotKey(capture)).not.toBe(polyglotKey(noEp as Chess));
  });
});

describe("polyglot move field", () => {
  it("encodes and decodes a normal move", () => {
    const pos = Chess.default();
    const move = parseSan(pos, "e4");
    expect(move && encodePolyglotMove(pos, move)).toBe(E4);
    expect(decodePolyglotMove(pos, E4)).toEqual({ from: 12, to: 28 });
  });

  it("stores castling as the king moving onto its rook", () => {
    const pos = play("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", [
      "e4",
      "e5",
      "Nf3",
      "Nc6",
      "Bc4",
      "Bc5",
    ]);
    const move = parseSan(pos, "O-O");
    const raw = move ? encodePolyglotMove(pos, move) : -1;
    expect(raw).toBe((4 << 6) | 7);
    expect(decodePolyglotMove(pos, raw)).toEqual({ from: 4, to: 6 });
  });

  it("round-trips promotions", () => {
    const [pos] = positionFromFen("8/P7/8/8/8/8/8/K6k w - - 0 1");
    expect(pos).not.toBeNull();
    const raw = encodePolyglotMove(pos as Chess, {
      from: 48,
      to: 56,
      promotion: "queen",
    });
    expect(raw).toBe((48 << 6) | 56 | (4 << 12));
    expect(decodePolyglotMove(pos as Chess, raw)).toEqual({
      from: 48,
      to: 56,
      promotion: "queen",
    });
  });
});

describe("polyglot book IO", () => {
  const fixtureBytes = new Uint8Array([
    0x46, 0x3b, 0x96, 0x18, 0x16, 0x91, 0xfc, 0x9c, 0x03, 0x1c, 0x00, 0x64, 0x00, 0x00, 0x00, 0x07,
  ]);

  it("reads the documented 16-byte entry layout big-endian", () => {
    expect(readPolyglotBook(fixtureBytes)).toEqual([
      { key: START_KEY, move: E4, weight: 100, learn: 7 },
    ]);
  });

  it("writes the same layout", () => {
    expect(writePolyglotBook([{ key: START_KEY, move: E4, weight: 100, learn: 7 }])).toEqual(
      fixtureBytes,
    );
  });

  it("round-trips entries through the binary format", () => {
    const fixture = [entry(START_KEY, E4, 100), entry(START_KEY, D4, 50)];
    fixture[0].learn = 7;
    const bytes = writePolyglotBook(fixture);
    expect(bytes.length).toBe(32);
    expect(readPolyglotBook(bytes)).toEqual(fixture);
  });

  it("rejects files whose size is not a multiple of 16", () => {
    expect(() => readPolyglotBook(new Uint8Array(15))).toThrow(/multiple of 16/);
  });

  it("sums duplicate entries", () => {
    const merged = dedupeEntries([
      entry(START_KEY, E4, 2),
      entry(START_KEY, E4, 3),
      entry(START_KEY, D4, 1),
    ]);
    expect(merged).toEqual([entry(START_KEY, E4, 5), entry(START_KEY, D4, 1)]);
  });
});

const GAMES = [
  "[Result " + '"1-0"]\n1. e4 e5 2. Nf3 *',
  "[Result " + '"0-1"]\n1. e4 c5 2. Nf3 *',
  "[Result " + '"1/2-1/2"]\n1. d4 d5 *',
];

describe("buildBook", () => {
  it("counts a move once per game", () => {
    const book = buildBook(GAMES);
    const start = book.entries.filter((e) => e.key === START_KEY);
    expect(start.find((e) => e.move === E4)?.weight).toBe(2);
    expect(start.find((e) => e.move === D4)?.weight).toBe(1);
    expect(book.games).toBe(3);
    expect(book.positions.get(START_KEY)).toContain("rnbqkbnr");
  });

  it("filters by minimum games", () => {
    const start = buildBook(GAMES, { minGames: 2 }).entries.filter((e) => e.key === START_KEY);
    expect(start.map((e) => e.move)).toEqual([E4]);
  });

  it("filters by score", () => {
    // e4 scores 1 win and 1 loss = 50%, d4 scores a draw = 50%.
    const start = buildBook(GAMES, { minScore: 60 }).entries.filter((e) => e.key === START_KEY);
    expect(start).toEqual([]);
  });

  it("can keep uniform weights", () => {
    const start = buildBook(GAMES, { uniform: true }).entries.filter((e) => e.key === START_KEY);
    expect(start.map((e) => e.weight)).toEqual([1, 1]);
  });

  it("exports the built book to PGN", () => {
    const book = buildBook(GAMES);
    const { pgn, skipped } = bookToPgn(book.entries, book.positions);
    expect(skipped).toBe(0);
    expect(pgn).toContain(`[FEN "${book.positions.get(START_KEY)}"]`);
    expect(pgn).toContain("1. e4 (1. d4)");
  });
});

describe("mergeBooks", () => {
  const a = [entry(START_KEY, E4, 2), entry(START_KEY, D4, 1)];
  const b = [entry(START_KEY, E4, 3), entry("0000000000000001", E4, 1)];

  it("sums weights from every book", () => {
    const merged = mergeBooks([a, b]);
    expect(merged.find((e) => e.key === START_KEY && e.move === E4)?.weight).toBe(5);
    expect(merged.find((e) => e.key === START_KEY && e.move === D4)?.weight).toBe(1);
    expect(merged.find((e) => e.key === "0000000000000001")?.weight).toBe(1);
  });

  it("can flatten every move to one game", () => {
    expect(mergeBooks([a, b], { uniform: true }).map((e) => e.weight)).toEqual([1, 1, 1]);
  });
});
