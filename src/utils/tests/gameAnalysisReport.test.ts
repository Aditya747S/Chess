import { makeFen } from "chessops/fen";
import { parseSan } from "chessops/san";
import { describe, expect, test } from "vitest";
import type { AnnotatedLine } from "@/utils/annotatedPgn";
import { positionFromFen } from "@/utils/chessops";
import { buildGameAnalysisReport, summarizeMoves } from "@/utils/gameAnalysisReport";
import { createNode, defaultTree } from "@/utils/treeReducer";

function line(cp: number, uci: string, san: string): AnnotatedLine {
  return { score: { type: "cp", value: cp }, uciMoves: [uci], sanMoves: [san] };
}

function gameTree() {
  const tree = defaultTree();
  const [pos] = positionFromFen(tree.root.fen);
  const e4 = parseSan(pos!, "e4")!;
  pos!.play(e4);
  const e4Node = createNode({
    fen: makeFen(pos!.toSetup()),
    move: e4,
    san: "e4",
    halfMoves: 1,
  });
  const e5 = parseSan(pos!, "e5")!;
  pos!.play(e5);
  const e5Node = createNode({
    fen: makeFen(pos!.toSetup()),
    move: e5,
    san: "e5",
    halfMoves: 2,
  });
  e4Node.children.push(e5Node);
  tree.root.children.push(e4Node);
  return tree;
}

describe("Lucas game analysis report", () => {
  test("builds moves, summary, indexes, Elo and graph data", () => {
    const tree = gameTree();
    const reportLines: AnnotatedLine[][] = [
      [line(30, "e2e4", "e4"), line(10, "d2d4", "d4")],
      [line(20, "e7e5", "e5"), line(0, "c7c5", "c5")],
      [line(15, "g1f3", "Nf3")],
    ];
    const report = buildGameAnalysisReport(tree.root, undefined, reportLines);
    expect(report.moves).toHaveLength(2);
    expect(report.moves[0]).toMatchObject({
      san: "e4",
      color: "white",
      phase: "opening",
      bestSan: "e4",
      group: "best",
      accuracy: 100,
      elo: 3300,
    });
    expect(report.moves[1]).toMatchObject({
      san: "e5",
      color: "black",
      group: "best",
      accuracy: 100,
      elo: 3300,
    });
    expect(report.analyzedWhite).toBe(1);
    expect(report.analyzedBlack).toBe(1);
    expect(report.graph).toHaveLength(2);
    expect(report.indexes.find((row) => row.key === "accuracy")?.total).toBe(100);
    expect(report.eloRows[0]).toMatchObject({ label: "Elo performance", white: 3300, black: 3300 });
    expect(report.summary.find((row) => row.key === "total")).toMatchObject({
      white: 1,
      black: 1,
      total: 2,
    });
  });

  test("classifies a mistake and reports its loss", () => {
    const tree = gameTree();
    const reportLines: AnnotatedLine[][] = [
      [line(100, "d2d4", "d4"), line(-400, "e2e4", "e4")],
      [line(-400, "e7e5", "e5")],
    ];
    const report = buildGameAnalysisReport(tree.root, undefined, reportLines);
    const move = report.moves[0];
    expect(move.classification).toBe("blunder");
    expect(move.group).toBe("blunder");
    expect(move.accuracy).toBeLessThan(50);
    expect(move.elo).toBeLessThan(2000);
    expect(move.diffText).toBe("5.00");
    expect(summarizeMoves(report.moves).find((row) => row.key === "blunder")).toMatchObject({
      white: 1,
      total: 1,
    });
  });
});
