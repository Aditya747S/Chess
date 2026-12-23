import { describe, expect, it } from "vitest";
import {
  bookCandidates,
  chooseBookMove,
  isStrictMoveAcceptable,
  topBookMove,
} from "@/utils/openingTraining";

const entries = [
  { pgn: "1. e4 e5 2. Nf3", family: "Open Game" },
  { pgn: "1. e4 c5 2. Nf3", family: "Sicilian" },
  { pgn: "1. e4 c5 2. Nc3", family: "Sicilian" },
  { pgn: "1. d4 d5 2. c4", family: "Closed Game" },
];

const sequence = (...values: number[]) => {
  let i = 0;
  return () => values[i++] ?? 0;
};

describe("bookCandidates", () => {
  it("counts continuations after a prefix, most popular first", () => {
    expect(bookCandidates(entries, ["e4"])).toEqual([
      { san: "c5", weight: 2 },
      { san: "e5", weight: 1 },
    ]);
  });

  it("filters by book id and ignores finished lines", () => {
    expect(bookCandidates(entries, ["e4"], "Sicilian")).toEqual([{ san: "c5", weight: 2 }]);
    expect(bookCandidates(entries, ["e4", "e5", "Nf3"])).toEqual([]);
  });

  it("returns nothing when no line matches", () => {
    expect(bookCandidates(entries, ["a3"])).toEqual([]);
  });
});

describe("topBookMove", () => {
  it("returns the heaviest candidate", () => {
    expect(topBookMove(bookCandidates(entries, ["e4"]))).toBe("c5");
  });

  it("is null with no candidates", () => {
    expect(topBookMove([])).toBeNull();
  });

  it("breaks ties deterministically", () => {
    expect(
      topBookMove([
        { san: "Nf3", weight: 1 },
        { san: "Nc3", weight: 1 },
      ]),
    ).toBe("Nc3");
  });
});

describe("chooseBookMove", () => {
  const candidates = [
    { san: "c5", weight: 3 },
    { san: "e5", weight: 1 },
  ];

  it("returns null with no candidates", () => {
    expect(chooseBookMove([], "proportional", () => 0)).toBeNull();
  });

  it("always picks the top move in top mode", () => {
    expect(chooseBookMove(candidates, "top", () => 0.99)).toBe("c5");
  });

  it("ignores weights in uniform mode", () => {
    expect(chooseBookMove(candidates, "uniform", () => 0)).toBe("c5");
    expect(chooseBookMove(candidates, "uniform", () => 0.5)).toBe("e5");
  });

  it("follows the weights in proportional mode", () => {
    expect(chooseBookMove(candidates, "proportional", () => 0)).toBe("c5");
    expect(chooseBookMove(candidates, "proportional", () => 0.74)).toBe("c5");
    expect(chooseBookMove(candidates, "proportional", () => 0.76)).toBe("e5");
  });

  it("falls back to uniform when every weight is zero", () => {
    const zero = [
      { san: "a3", weight: 0 },
      { san: "h3", weight: 0 },
    ];
    expect(chooseBookMove(zero, "proportional", () => 0)).toBe("a3");
    expect(chooseBookMove(zero, "proportional", () => 0.9)).toBe("h3");
  });

  it("clamps an out-of-range rng", () => {
    expect(chooseBookMove(candidates, "uniform", () => 1)).toBe("e5");
    expect(chooseBookMove(candidates, "uniform", () => -1)).toBe("c5");
  });

  it("is deterministic for a fixed rng sequence", () => {
    const rng = sequence(0.1, 0.9);
    expect(chooseBookMove(candidates, "proportional", rng)).toBe("c5");
    expect(chooseBookMove(candidates, "proportional", rng)).toBe("e5");
  });
});

describe("isStrictMoveAcceptable", () => {
  const candidates = bookCandidates(entries, ["e4"]);

  it("accepts only the top move", () => {
    expect(isStrictMoveAcceptable("c5", candidates)).toBe(true);
    expect(isStrictMoveAcceptable("e5", candidates)).toBe(false);
  });

  it("accepts anything when the book has no continuation", () => {
    expect(isStrictMoveAcceptable("a3", [])).toBe(true);
  });

  it("uses the line move as the fallback when the book is empty", () => {
    expect(isStrictMoveAcceptable("Nf3", [], "Nf3")).toBe(true);
    expect(isStrictMoveAcceptable("Nc3", [], "Nf3")).toBe(false);
  });
});
