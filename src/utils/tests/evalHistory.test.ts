import { parseSquare } from "chessops";
import { parsePgn } from "chessops/pgn";
import { expect, test } from "vitest";
import type { BestMoves, Token } from "@/bindings";
import { evalPoint, mainlinePositions } from "@/components/workbench/EvalHistoryChart";
import { getVariationLine, innerParsePGN } from "../chess";

function importMainline(pgn: string) {
  const game = parsePgn(pgn)[0];
  const tokens: Token[] = [];
  for (const comment of game.comments ?? [])
    tokens.push({ type: "Comment", value: comment });
  for (const move of game.moves.mainline()) {
    tokens.push({ type: "San", value: move.san });
    for (const comment of move.comments ?? [])
      tokens.push({ type: "Comment", value: comment });
  }
  return innerParsePGN(tokens, game.headers.get("FEN"));
}

// The engine keys its results with getVariationLine's normalized UCI, so the
// chart's keys must match it exactly.
test("eval history keys match the engine keys, including castling", () => {
  const { root } = importMainline(
    "1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. O-O (4. d3) Nf6 5. d3 O-O",
  );

  // The board reports castling as the king moving to g1, while chessops uses
  // the rook square. The chart has to normalize both the same way the engine
  // search does.
  for (let node = root; node.children.length > 0; node = node.children[0]) {
    const next = node.children[0];
    if (next.san === "O-O") {
      next.move = { from: parseSquare("e1")!, to: parseSquare("g1")! };
      break;
    }
  }

  const points = mainlinePositions(root);
  expect(points.map((point) => point.move)).toEqual([
    "e4", "e5", "Nf3", "Nc6", "Bc4", "Bc5", "O-O", "Nf6", "d3", "O-O",
  ]);
  const path: number[] = [];
  for (const point of points) {
    path.push(0);
    expect(point.moves).toEqual(getVariationLine(root, path));
  }
  expect(points[6].moves.at(-1)).toBe("e1h1");
});

test("scores stay White-POV when Black is to move", () => {
  const point = {
    ply: 1,
    move: "e4",
    fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1",
    moves: ["e2e4"],
  };
  const cp = (value: number): BestMoves =>
    ({ score: { value: { type: "cp", value }, wdl: null } }) as BestMoves;
  const mate = (value: number): BestMoves =>
    ({ score: { value: { type: "mate", value }, wdl: null } }) as BestMoves;

  // Black is to move, but +1.20 means White is better and must stay positive.
  expect(evalPoint(point, cp(120))?.score).toBeCloseTo(1.2);
  expect(evalPoint(point, mate(-3))?.score).toBe(-10);
  expect(evalPoint(point, mate(-3))?.scoreText).toBe("-M3");
  expect(evalPoint(point, undefined)).toBeUndefined();
});
