import { describe, expect, test, vi } from "vitest";
import type { Token } from "@/bindings";
import { annotateGame, type AnnotatedLine, type AnnotatedPly } from "../annotatedPgn";
import { parsePGN } from "../chess";

const { lexPgn } = vi.hoisted(() => ({
  lexPgn: vi.fn<(pgn: string) => Promise<{ status: "ok"; data: Token[] }>>(),
}));

vi.mock("@/bindings", () => ({ commands: { lexPgn } }));

function line(cp: number, uci = "g1f3", san = "Nf3"): AnnotatedLine {
  return { score: { type: "cp", value: cp }, uciMoves: [uci], sanMoves: [san] };
}

/** A ply where the played move is the second line, so it loses `loss` centipawns. */
function losingPly(loss: number, san = "e4", uci = "e2e4"): AnnotatedPly {
  return {
    san,
    uci,
    lines: [line(100), line(100 - loss, uci, san)],
  };
}

/** Minimal PGN tokenizer so the app's own parser can round-trip our output. */
function tokenize(pgn: string): Token[] {
  const tokens: Token[] = [];
  let movetext = "";
  for (const text of pgn.split("\n")) {
    const header = /^\[(\w+)\s+"((?:[^"\\]|\\.)*)"\]\s*$/.exec(text);
    if (header) {
      tokens.push({
        type: "Header",
        value: {
          tag: header[1],
          value: header[2].replace(/\\"/g, '"').replace(/\\\\/g, "\\"),
        },
      });
    } else {
      movetext += `${text} `;
    }
  }
  let i = 0;
  while (i < movetext.length) {
    const ch = movetext[i];
    if (/\s/.test(ch)) {
      i++;
      continue;
    }
    if (ch === "{") {
      const end = movetext.indexOf("}", i);
      tokens.push({ type: "Comment", value: movetext.slice(i + 1, end) });
      i = end + 1;
      continue;
    }
    if (ch === "(") {
      tokens.push({ type: "ParenOpen" });
      i++;
      continue;
    }
    if (ch === ")") {
      tokens.push({ type: "ParenClose" });
      i++;
      continue;
    }
    let j = i;
    while (j < movetext.length && !/[\s{()]/.test(movetext[j])) j++;
    const word = movetext.slice(i, j);
    i = j;
    if (/^\d+\.(\.\.)?$/.test(word)) continue;
    if (word.startsWith("$")) {
      tokens.push({ type: "Nag", value: word });
    } else if (["1-0", "0-1", "1/2-1/2", "*"].includes(word)) {
      tokens.push({ type: "Outcome", value: word });
    } else {
      tokens.push({ type: "San", value: word });
    }
  }
  return tokens;
}

function mainlineSans(tree: Awaited<ReturnType<typeof parsePGN>>): string[] {
  const sans: string[] = [];
  let node = tree.root.children[0];
  while (node) {
    sans.push(node.san ?? "");
    node = node.children[0];
  }
  return sans;
}

describe("move classification", () => {
  test.each([
    [49, "ok", null],
    [50, "inaccuracy", 6],
    [99, "inaccuracy", 6],
    [100, "mistake", 2],
    [199, "mistake", 2],
    [200, "blunder", 4],
  ])("%i cp loss is %s", (loss, expected, nag) => {
    const game = annotateGame({ plies: [losingPly(loss)] });
    expect(game.moves[0].classification).toBe(expected);
    expect(game.moves[0].nag).toBe(nag);
    expect(game.moves[0].cpLoss).toBe(loss);
  });

  test("good move needs a best move in a sharp position", () => {
    const sharp = annotateGame({
      plies: [{ san: "e4", uci: "e2e4", lines: [line(200, "e2e4", "e4"), line(0)] }],
    });
    expect(sharp.moves[0].classification).toBe("good");
    expect(sharp.moves[0].nag).toBe(1);
    expect(sharp.pgn).toContain("$1");

    const quiet = annotateGame({
      plies: [{ san: "e4", uci: "e2e4", lines: [line(30, "e2e4", "e4"), line(0)] }],
    });
    expect(quiet.moves[0].classification).toBe("best");
    expect(quiet.moves[0].nag).toBeNull();
  });

  test("a hanging piece offered by the best move is brilliant", () => {
    // White queen can go to d1, attacked by the pawn on e2 and defended by nobody.
    const game = annotateGame({
      startFen: "4k3/8/8/8/8/8/4p3/K6Q w - - 0 1",
      plies: [
        {
          san: "Qd1",
          uci: "h1d1",
          lines: [line(120, "h1d1", "Qd1"), line(40)],
        },
      ],
    });
    expect(game.moves[0].classification).toBe("brilliant");
    expect(game.moves[0].nag).toBe(3);
    expect(game.pgn).toContain("$3");
  });

  test("critical positions are moves with a large eval swing", () => {
    const game = annotateGame({ plies: [losingPly(149), losingPly(150)] });
    expect(game.moves.map((m) => m.critical)).toEqual([false, true]);
    expect(game.criticalMoves).toHaveLength(1);
  });
});

describe("mate and colour handling", () => {
  test("a mate score keeps its sign and is classified as a blunder", () => {
    const game = annotateGame({
      plies: [
        {
          san: "e4",
          lines: [
            { score: { type: "mate", value: 3 }, uciMoves: ["g1f3"], sanMoves: ["Nf3"] },
            line(-50, "e2e4", "e4"),
          ],
        },
      ],
    });
    const move = game.moves[0];
    expect(move.evalBefore).toEqual({ type: "mate", value: 3 });
    expect(move.classification).toBe("blunder");
    expect(game.pgn).toContain("Eval +M3");
  });

  test("black scores are flipped into White's perspective", () => {
    const game = annotateGame({
      startFen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1",
      plies: [{ san: "e5", uci: "e7e5", lines: [line(50, "e7e5", "e5")] }],
    });
    const move = game.moves[0];
    expect(move.color).toBe("black");
    expect(move.moveNumber).toBe(1);
    expect(move.evalBefore).toEqual({ type: "cp", value: -50 });
  });

  test("move numbers alternate from the start position", () => {
    const game = annotateGame({
      plies: [
        { san: "e4", lines: [line(20, "e2e4", "e4")] },
        { san: "e5", lines: [line(20, "e7e5", "e5")] },
        { san: "Nf3", lines: [line(20, "g1f3", "Nf3")] },
        { san: "Nc6", lines: [line(20, "b8c6", "Nc6")] },
      ],
    });
    expect(game.moves.map((m) => m.moveNumber)).toEqual([1, 1, 2, 2]);
    expect(game.pgn).toMatch(/1\. e4 .* e5 .*2\. Nf3 .* Nc6/);
  });
});

describe("PGN output", () => {
  test("comments are escaped and existing ones preserved", () => {
    const game = annotateGame({
      plies: [{ san: "e4", comment: "notes {a}\nline [b]" }],
    });
    expect(game.pgn).not.toContain("{a}");
    expect(game.pgn).toContain("notes (a) line [b]");
  });

  test("headers and result are preserved", () => {
    const game = annotateGame({
      headers: { Event: "Club night", White: 'A "quoted" name', Result: "1-0" },
      plies: [{ san: "e4" }],
    });
    expect(game.pgn).toContain('[Event "Club night"]');
    expect(game.pgn).toContain('[White "A \\"quoted\\" name"]');
    expect(game.pgn).toContain('[Result "1-0"]');
    expect(game.pgn.trim().endsWith("1-0")).toBe(true);
  });

  test("round-trips through the app's PGN parser", async () => {
    const game = annotateGame({
      headers: { Event: "Round trip", Result: "*" },
      plies: [
        { san: "e4", uci: "e2e4", lines: [line(30, "e2e4", "e4"), line(0)] },
        { san: "e5", uci: "e7e5", lines: [line(25, "c7c5", "c5"), line(-300, "e7e5", "e5")] },
        { san: "Nf3", uci: "g1f3", lines: [line(20, "g1f3", "Nf3")] },
        { san: "Nc6", uci: "b8c6", lines: [line(20, "b8c6", "Nc6")] },
      ],
    });
    lexPgn.mockResolvedValue({ status: "ok", data: tokenize(game.pgn) });

    const tree = await parsePGN(game.pgn);
    expect(mainlineSans(tree)).toEqual(["e4", "e5", "Nf3", "Nc6"]);
    expect(tree.root.children[0].score?.value).toEqual({ type: "cp", value: 30 });
    expect(tree.root.children[0].children[0].annotations).toContain("??");
    expect(tree.root.children[0].children[0].comment).toContain("Blunder");
  });
});
