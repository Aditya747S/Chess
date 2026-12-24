import { parseSan } from "chessops/san";
import { makeFen } from "chessops/fen";
import { createStore } from "jotai";
import { describe, expect, test } from "vitest";
import { activeTabAtom, tabsAtom } from "@/state/atoms";
import {
  autoAnalysisActiveFamily,
  autoAnalysisEnabledAtom,
  autoAnalysisNeededAtom,
  autoAnalysisSourceFamily,
} from "@/state/autoAnalysis";
import {
  annotateNotation,
  collectNotationMoves,
  computeMoveAnnotations,
  estimateMoveElo,
  formatAnnotationScore,
  scoreToCp,
} from "../autoAnalysis";
import { positionFromFen } from "../chessops";
import { defaultTree, type TreeNode } from "../treeReducer";

const cp = (value: number) => ({ type: "cp" as const, value });
const mate = (value: number) => ({ type: "mate" as const, value });

describe("scoreToCp", () => {
  test("keeps the side to move sign", () => {
    expect(scoreToCp(cp(120))).toBe(120);
    expect(scoreToCp(cp(-120))).toBe(-120);
  });

  test("ranks a mate above any normal score and keeps the sign", () => {
    expect(scoreToCp(mate(1))).toBeGreaterThan(9000);
    expect(scoreToCp(mate(3))).toBeLessThan(scoreToCp(mate(1)));
    expect(scoreToCp(mate(-2))).toBeLessThan(-9000);
    // Already mated: no sign in the score, but it is a loss for the side to move.
    expect(scoreToCp(mate(0))).toBe(-10000);
  });
});

describe("estimateMoveElo", () => {
  test("drops with the size of the eval gap", () => {
    expect(estimateMoveElo(100, 100)).toBe(3300);
    const small = estimateMoveElo(100, 80);
    const big = estimateMoveElo(100, -200);
    expect(small).toBeLessThan(3300);
    expect(big).toBeLessThan(small);
    expect(estimateMoveElo(100, -500)).toBe(200);
  });
});

describe("computeMoveAnnotations", () => {
  test("reads scores from the side to move, not always white", () => {
    const [annotation] = computeMoveAnnotations([
      {
        ply: 10,
        playedSan: "e5",
        playedUci: "e7e5",
        lines: [
          { score: cp(120), uciMoves: ["d7d5"], sanMoves: ["d5"] },
          { score: cp(20), uciMoves: ["e7e5"], sanMoves: ["e5"] },
        ],
      },
    ]);
    expect(annotation).toMatchObject({
      ply: 10,
      playedSan: "e5",
      bestSan: "d5",
      bestScore: 120,
      playedScore: 20,
      deltaCp: 100,
      kind: "mistake",
    });
  });

  test("flips the reply score when the played move has no line of its own", () => {
    const [annotation] = computeMoveAnnotations([
      {
        ply: 11,
        playedSan: "a3",
        playedUci: "a2a3",
        lines: [{ score: cp(80), uciMoves: ["d7d5"] }],
        // White to move after the black move and doing fine: black's move was bad.
        replyLines: [{ score: cp(60) }],
      },
    ]);
    expect(annotation).toMatchObject({ bestScore: 80, playedScore: -60, deltaCp: 140 });
  });

  test("treats a missed mate as a blunder", () => {
    const [annotation] = computeMoveAnnotations([
      {
        ply: 20,
        playedSan: "a3",
        playedUci: "a2a3",
        lines: [
          { score: mate(3), uciMoves: ["d8h4"], sanMoves: ["Qh4#"] },
          { score: cp(50), uciMoves: ["a2a3"], sanMoves: ["a3"] },
        ],
      },
    ]);
    expect(annotation.kind).toBe("blunder");
    expect(annotation.bestSan).toBe("Qh4#");
    expect(annotation.deltaCp).toBeGreaterThan(9000);
  });

  test("annotates at the threshold and skips just below it", () => {
    const entry = (best: number, played: number) => ({
      ply: 1,
      playedSan: "e4",
      playedUci: "e2e4",
      lines: [
        { score: cp(best), uciMoves: ["d2d4"] },
        { score: cp(played), uciMoves: ["e2e4"] },
      ],
    });
    expect(computeMoveAnnotations([entry(100, 50)])[0]?.kind).toBe("better");
    expect(computeMoveAnnotations([entry(100, 51)])).toEqual([]);
    expect(computeMoveAnnotations([entry(100, 51)], { improvementThreshold: 30 })[0]?.kind).toBe(
      "better",
    );
  });

  test("classifies mistakes and blunders", () => {
    const kinds = [60, 150, 400].map((delta) => {
      const [annotation] = computeMoveAnnotations([
        {
          ply: 1,
          playedSan: "e4",
          playedUci: "e2e4",
          lines: [{ score: cp(delta) }, { score: cp(0), uciMoves: ["e2e4"] }],
        },
      ]);
      return annotation.kind;
    });
    expect(kinds).toEqual(["better", "mistake", "blunder"]);
  });

  test("returns annotations in ply order", () => {
    const entry = (ply: number) => ({
      ply,
      playedSan: "e4",
      playedUci: "e2e4",
      lines: [{ score: cp(200) }, { score: cp(0), uciMoves: ["e2e4"] }],
    });
    expect(computeMoveAnnotations([entry(3), entry(1), entry(2)]).map((a) => a.ply)).toEqual([
      1, 2, 3,
    ]);
  });

  test("annotates each ply once, keeping the bigger loss", () => {
    const entry = (delta: number) => ({
      ply: 2,
      playedSan: "e4",
      playedUci: "e2e4",
      lines: [{ score: cp(delta) }, { score: cp(0), uciMoves: ["e2e4"] }],
    });
    const annotations = computeMoveAnnotations([entry(60), entry(150), entry(80)]);
    expect(annotations).toHaveLength(1);
    expect(annotations[0].deltaCp).toBe(150);
    expect(annotations[0].kind).toBe("mistake");
  });

  test("skips moves without an eval", () => {
    const base = { ply: 1, playedSan: "e4", playedUci: "e2e4" };
    expect(computeMoveAnnotations([base])).toEqual([]);
    expect(computeMoveAnnotations([{ ...base, lines: [] }])).toEqual([]);
    // Best line known, but nothing about the played move or the reply.
    expect(computeMoveAnnotations([{ ...base, lines: [{ score: cp(100) }] }])).toEqual([]);
  });
});

describe("collectNotationMoves", () => {
  test("walks the tree with the UCI line that reaches each move", () => {
    const root = defaultTree().root;
    const [pos] = positionFromFen(root.fen);
    const move = parseSan(pos!, "e4")!;
    pos!.play(move);
    const child: TreeNode = {
      fen: makeFen(pos!.toSetup()),
      move,
      san: "e4",
      children: [],
      score: null,
      depth: null,
      halfMoves: 1,
      shapes: [],
      annotations: [],
      comment: "",
    };
    const tree: TreeNode = { ...root, children: [child] };

    expect(collectNotationMoves(tree)).toMatchObject([
      {
        id: "0",
        path: [0],
        ply: 1,
        playedSan: "e4",
        playedUci: "e2e4",
        movesBefore: [],
        movesAfter: ["e2e4"],
      },
    ]);
  });
});

describe("annotateNotation", () => {
  test("looks lines up by root fen and node id", () => {
    const entries = [
      {
        id: "0",
        ply: 1,
        playedSan: "e4",
        playedUci: "e2e4",
        path: [0],
        movesBefore: [],
        movesAfter: ["e2e4"],
      },
    ];
    const lines = new Map([
      [
        "start:",
        [
          { score: cp(100), uciMoves: ["d2d4"] },
          { score: cp(0), uciMoves: ["e2e4"] },
        ],
      ],
    ]);
    const annotations = annotateNotation(entries, "start", (key) => lines.get(key));
    expect(annotations.get("0")).toMatchObject({ ply: 1, deltaCp: 100, kind: "mistake" });
  });
});

test("formatAnnotationScore keeps mate readable", () => {
  expect(formatAnnotationScore(35)).toBe("+0.35");
  expect(formatAnnotationScore(scoreToCp(mate(2)))).toBe("+M");
  expect(formatAnnotationScore(scoreToCp(mate(-2)))).toBe("-M");
});

describe("autoAnalysisNeededAtom", () => {
  test("asks for the kibitzer only on an enabled, active analysis tab", () => {
    const store = createStore();
    store.set(tabsAtom, [
      { value: "t1", name: "Tab", type: "analysis", gameOrigin: { kind: "none" } },
    ]);
    store.set(activeTabAtom, "t1");
    store.set(autoAnalysisSourceFamily("t1"), {
      engineId: "sf",
      rootFen: defaultTree().root.fen,
      variant: null,
      root: defaultTree().root,
    });

    expect(store.get(autoAnalysisNeededAtom)).toBe(false);
    expect(store.get(autoAnalysisEnabledAtom)).toBe(false);
    store.set(autoAnalysisEnabledAtom, true);
    store.set(autoAnalysisActiveFamily("t1"), true);
    expect(store.get(autoAnalysisNeededAtom)).toBe(true);
    store.set(autoAnalysisEnabledAtom, false);
    expect(store.get(autoAnalysisNeededAtom)).toBe(false);
  });
});
