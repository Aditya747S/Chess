import { describe, expect, test } from "vitest";
import { buildFromTree, isAnswerCorrect, syncDeck } from "./opening";
import type { TreeNode } from "@/utils/treeReducer";

function makeNode(
  fen: string,
  halfMoves: number,
  san: string | null,
  children: TreeNode[] = [],
): TreeNode {
  return {
    fen,
    halfMoves,
    san,
    move: null,
    children,
    score: null,
    depth: null,
    shapes: [],
    annotations: [],
    comment: "",
  };
}

describe("opening repertoire deck builder", () => {
  const sampleTree = makeNode("start-fen", 0, null, [
    makeNode("after-e4", 1, "e4", [
      makeNode("after-e5", 2, "e5", [
        makeNode("after-nf3", 3, "Nf3"),
        makeNode("after-bc4", 3, "Bc4"),
      ]),
      makeNode("after-c5", 2, "c5"),
    ]),
  ]);

  test("builds cards for white, black, and both colors", () => {
    const white = buildFromTree(sampleTree, "white", []);
    const black = buildFromTree(sampleTree, "black", []);
    const both = buildFromTree(sampleTree, "both", []);

    expect(white.map((c) => c.fen)).toContain("after-e5");
    expect(black.map((c) => c.fen)).toContain("after-e4");
    expect(both.length).toBeGreaterThanOrEqual(white.length + black.length);
  });

  test("collects all branching replies and validates any branch answer", () => {
    const cards = buildFromTree(sampleTree, "white", []);
    const e5Card = cards.find((c) => c.fen === "after-e5");
    expect(e5Card).toBeDefined();
    expect(e5Card?.answers).toEqual(["Nf3", "Bc4"]);
    expect(isAnswerCorrect(e5Card!, "Nf3")).toBe(true);
    expect(isAnswerCorrect(e5Card!, "Bc4")).toBe(true);
    expect(isAnswerCorrect(e5Card!, "Qh5")).toBe(false);
  });

  test("syncDeck preserves existing cards and merges updated branches", () => {
    const initial = buildFromTree(sampleTree, "both", []);
    const synced = syncDeck(initial, sampleTree, "both", []);
    expect(synced.added).toBe(0);
    expect(synced.removed).toBe(0);
    expect(synced.positions.length).toBe(initial.length);
  });

  test("drills only positions at or below the Start path", () => {
    const tree = makeNode("start-fen", 0, null, [
      makeNode("after-e4", 1, "e4", [
        makeNode("after-e5", 2, "e5", [makeNode("after-nf3", 3, "Nf3")]),
      ]),
      makeNode("after-d4", 1, "d4", [
        makeNode("after-d5", 2, "d5", [makeNode("after-nc3", 3, "Nc3")]),
      ]),
    ]);

    const cards = buildFromTree(tree, "both", [1]);
    expect(cards.map((c) => c.fen)).toEqual(["after-d5"]);
  });
});
