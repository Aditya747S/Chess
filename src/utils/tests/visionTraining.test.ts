import { describe, expect, test } from "vitest";
import {
  ALL_SQUARES,
  applyMoveInput,
  BETWEEN_START_FEN,
  buildGlanceQuestions,
  buildMoveRecallLine,
  checkPlacement,
  countPieces,
  fenFromPieces,
  formatClock,
  glanceAnswerIsCorrect,
  glanceDisplaySeconds,
  knightDistance,
  knightHint,
  knightMoves,
  knightPath,
  knightRoundMinimum,
  listMoveTargets,
  makeKnightRound,
  makeMoveSequence,
  memoryDisplaySeconds,
  parseBoardAtAGlanceVis,
  parseFindAllMovesDkv,
  parseGamesMfn,
  pickGameWindow,
  piecesFromFen,
  remainingTargets,
  samePosition,
  sideToMove,
  squareColor,
  updateBestScore,
  updateBestTime,
} from "@/utils/visionTraining";

/** Deterministic LCG so random drills are reproducible in tests. */
function seeded(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state * 1664525 + 1013904223) >>> 0;
    return state / 4294967296;
  };
}

describe("board helpers", () => {
  test("squareColor matches the chess board", () => {
    expect(squareColor("a1")).toBe("dark");
    expect(squareColor("h1")).toBe("light");
    expect(squareColor("h8")).toBe("dark");
    expect(squareColor("e4")).toBe("light");
    expect(ALL_SQUARES).toHaveLength(64);
  });

  test("fenFromPieces lays pieces out on the right ranks", () => {
    expect(fenFromPieces({ e4: "N", g1: "K" })).toBe("8/8/8/8/4N3/8/8/6K1 w - - 0 1");
    expect(fenFromPieces({})).toBe("8/8/8/8/8/8/8/8 w - - 0 1");
  });

  test("sideToMove reads the active colour", () => {
    expect(sideToMove(BETWEEN_START_FEN)).toBe("white");
    expect(sideToMove("8/8/8/8/8/8/8/K6k b - - 0 1")).toBe("black");
  });

  test("formatClock pads seconds", () => {
    expect(formatClock(30)).toBe("0:30");
    expect(formatClock(65)).toBe("1:05");
    expect(formatClock(5, true)).toBe("+0:05");
    expect(formatClock(-2)).toBe("0:00");
  });
});

describe("knight tamer", () => {
  test("knightMoves respects the board edges", () => {
    expect(knightMoves("d4")).toHaveLength(8);
    expect(knightMoves("a1")).toEqual(expect.arrayContaining(["b3", "c2"]));
    expect(knightMoves("a1")).toHaveLength(2);
  });

  test("knightPath is a shortest legal route", () => {
    expect(knightDistance("a1", "h8")).toBe(6);
    const path = knightPath("a1", "h8");
    expect(path).toHaveLength(7);
    expect(path[0]).toBe("a1");
    expect(path.at(-1)).toBe("h8");
    for (let i = 1; i < path.length; i++) {
      expect(knightMoves(path[i - 1])).toContain(path[i]);
    }
    expect(knightHint("a1", "h8")).toBe(path[1]);
    expect(knightHint("a1", "a1")).toBeNull();
  });

  test("makeKnightRound keeps every leg non-trivial and sums the minimum", () => {
    const round = makeKnightRound(seeded(7), 3);
    expect(round.targets).toHaveLength(3);
    let square = round.start;
    for (const target of round.targets) {
      expect(knightDistance(square, target)).toBeGreaterThanOrEqual(2);
      square = target;
    }
    expect(knightRoundMinimum(round)).toBeGreaterThanOrEqual(6);
  });
});

describe("find all moves", () => {
  test("lists the twenty opening moves with SAN and unique keys", () => {
    const targets = listMoveTargets("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
    expect(targets).toHaveLength(20);
    expect(new Set(targets.map((t) => t.key)).size).toBe(20);
    expect(targets.map((t) => t.san)).toEqual(expect.arrayContaining(["e4", "Nf3"]));
    expect(targets.find((t) => t.san === "e4")).toMatchObject({ from: "e2", to: "e4" });
  });

  test("remainingTargets drops the moves already found", () => {
    const targets = listMoveTargets("4k3/8/8/8/8/8/8/4K3 w - - 0 1");
    const found = [targets[0].key, targets[1].key];
    expect(remainingTargets(targets, found)).toHaveLength(targets.length - 2);
  });

  test("an invalid FEN yields no targets", () => {
    expect(listMoveTargets("not a fen")).toEqual([]);
  });
});

describe("board at a glance", () => {
  const fen = "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4";

  test("display time grows with pieces and stays clamped", () => {
    expect(glanceDisplaySeconds(2)).toBe(2);
    expect(glanceDisplaySeconds(20)).toBeGreaterThan(glanceDisplaySeconds(8));
    expect(glanceDisplaySeconds(80)).toBe(8);
  });

  test("questions carry truthful answers", () => {
    const questions = buildGlanceQuestions(fen, seeded(3), 6);
    expect(questions).toHaveLength(6);
    for (const question of questions) {
      if (question.kind === "color") {
        expect(glanceAnswerIsCorrect(question, squareColor(question.square))).toBe(true);
      } else {
        expect(glanceAnswerIsCorrect(question, question.answer)).toBe(true);
        expect(glanceAnswerIsCorrect(question, !question.answer)).toBe(false);
      }
    }
    expect(countPieces(fen)).toBeGreaterThan(20);
  });

  test("bad FEN yields no questions", () => {
    expect(buildGlanceQuestions("nope", seeded(1))).toEqual([]);
  });
});

describe("moves between positions", () => {
  test("typed SAN and UCI both produce the same position", () => {
    const start = BETWEEN_START_FEN;
    const san = applyMoveInput(start, "d3");
    const uci = applyMoveInput(start, "d2d3");
    const spaced = applyMoveInput(start, "d2 d3");
    expect(san).not.toBeNull();
    expect(uci?.fen).toBe(san?.fen);
    expect(spaced?.fen).toBe(san?.fen);
    expect(san?.san).toBe("d3");
  });

  test("rejects illegal and unparseable input", () => {
    expect(applyMoveInput(BETWEEN_START_FEN, "e5")).toBeNull();
    expect(applyMoveInput(BETWEEN_START_FEN, "zzz")).toBeNull();
    expect(applyMoveInput("bad fen", "e4")).toBeNull();
  });

  test("a generated puzzle is solvable with its own solution", () => {
    const puzzle = makeMoveSequence(BETWEEN_START_FEN, seeded(11), 3);
    expect(puzzle).not.toBeNull();
    expect(puzzle!.solution).toHaveLength(3);
    expect(samePosition(puzzle!.startFen, puzzle!.targetFen)).toBe(false);

    let fen = puzzle!.startFen;
    for (const move of puzzle!.solution) {
      const applied = applyMoveInput(fen, move);
      expect(applied).not.toBeNull();
      fen = applied!.fen;
    }
    expect(samePosition(fen, puzzle!.targetFen)).toBe(true);
  });

  test("samePosition ignores counters", () => {
    expect(samePosition("4k3/8/8/8/8/8/8/4K3 w - - 0 1", "4k3/8/8/8/8/8/8/4K3 w - - 9 42")).toBe(
      true,
    );
    expect(samePosition("4k3/8/8/8/8/8/8/4K3 w - - 0 1", "4k3/8/8/8/8/8/8/4K3 b - - 0 1")).toBe(
      false,
    );
  });
});

describe("collection parsers", () => {
  test("parseFindAllMovesDkv reads nested quoted FEN lists and rejects junk", () => {
    const text = `[
      ['8/8/8/8/8/8/8/K6k w - -', "4k3/8/8/8/8/8/8/4K3 b - - 0 1"],
      ['not a fen', '7k/8/8/8/8/8/8/K7 w', ''],
    ]`;
    const levels = parseFindAllMovesDkv(text);
    expect(levels).toEqual([
      ["8/8/8/8/8/8/8/K6k w - - 0 1", "4k3/8/8/8/8/8/8/4K3 b - - 0 1"],
      ["7k/8/8/8/8/8/8/K7 w - - 0 1"],
    ]);
    expect(parseFindAllMovesDkv("not a list")).toEqual([]);
    expect(parseFindAllMovesDkv("[[ ]]")).toEqual([]);
  });

  test("parseBoardAtAGlanceVis splits labels from FENs and skips empty lines", () => {
    const text = [
      "Level one|8/8/8/8/8/8/8/K6k w - - 0 1|4k3/8/8/8/8/8/8/4K3 w - - 0 1",
      "# a comment",
      "Empty||",
      "Label only",
      "Second|7k/8/8/8/8/8/8/K7 b - - 2 3",
    ].join("\n");
    const entries = parseBoardAtAGlanceVis(text);
    expect(entries).toHaveLength(2);
    expect(entries[0].label).toBe("Level one");
    expect(entries[0].fens).toHaveLength(2);
    expect(entries[1]).toEqual({
      label: "Second",
      fens: ["7k/8/8/8/8/8/8/K7 b - - 2 3"],
    });
  });

  test("parseGamesMfn keeps header maps and moves, skipping malformed lines", () => {
    const text = [
      "Event Test|White Alpha|Black Beta||e2e4 e7e5 g1f3||3",
      "Broken record",
      "Event Bad||e2e4 z9z9||1",
      "Event Two|Site Mars|NoValue||d2d4 d7d5||2",
    ].join("\n");
    const games = parseGamesMfn(text);
    expect(games).toHaveLength(2);
    expect(games[0].headers).toEqual({ Event: "Test", White: "Alpha", Black: "Beta" });
    expect(games[0].moves).toEqual(["e2e4", "e7e5", "g1f3"]);
    expect(games[1].headers.Event).toBe("Two");
    expect(games[1].headers.Site).toBe("Mars");
    expect(games[1].headers).not.toHaveProperty("NoValue");
  });

  test("pickGameWindow replays a ten-ply window with chessops", () => {
    const game = {
      moves: [
        "e2e4",
        "e7e5",
        "g1f3",
        "b8c6",
        "f1b5",
        "a7a6",
        "b5a4",
        "g8f6",
        "e1g1",
        "f8e7",
        "d2d3",
        "d7d6",
      ],
    };
    const first = pickGameWindow(game, () => 0, 10);
    expect(first).not.toBeNull();
    expect(first!.startFen).toBe("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
    expect(first!.moves).toEqual(game.moves.slice(0, 10));

    let fen = first!.startFen;
    for (const move of first!.moves) {
      const applied = applyMoveInput(fen, move);
      expect(applied).not.toBeNull();
      fen = applied!.fen;
    }
    expect(samePosition(fen, first!.targetFen)).toBe(true);

    const late = pickGameWindow(game, () => 0.999, 10);
    expect(late!.moves).toEqual(game.moves.slice(2));
    expect(pickGameWindow({ moves: ["e2e4"] }, () => 0, 10)).toBeNull();
    expect(pickGameWindow({ moves: ["e2e4", "bad"] }, () => 0, 2)).toBeNull();
  });
});

describe("memory board", () => {
  const fen = "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4";

  test("piecesFromFen reads the placement", () => {
    const pieces = piecesFromFen(fen);
    expect(pieces.a8).toBe("r");
    expect(pieces.e1).toBe("K");
    expect(pieces.c4).toBe("B");
    expect(Object.keys(pieces)).toHaveLength(countPieces(fen));
    expect(piecesFromFen("not a fen")).toEqual({});
  });

  test("checkPlacement marks exact, missing, extra and wrong squares", () => {
    const target = "8/8/8/8/8/8/8/R3K2R w KQ - 0 1";
    const exact = checkPlacement(target, { a1: "R", e1: "K", h1: "R" });
    expect(exact.correct).toEqual(expect.arrayContaining(["a1", "e1", "h1"]));
    expect(exact.wrong).toEqual([]);

    const rebuilt = checkPlacement(target, { a1: "R", e1: "Q", h1: "R", d4: "P" });
    expect(rebuilt.correct).toEqual(expect.arrayContaining(["a1", "h1"]));
    expect(rebuilt.wrong).toEqual(expect.arrayContaining(["e1", "d4"]));
  });

  test("display time grows with pieces and stays clamped", () => {
    expect(memoryDisplaySeconds(1)).toBe(3);
    expect(memoryDisplaySeconds(20)).toBeGreaterThan(memoryDisplaySeconds(5));
    expect(memoryDisplaySeconds(80)).toBe(10);
  });
});

describe("write down moves", () => {
  const moves = ["e2e4", "e7e5", "g1f3", "b8c6", "f1b5"];

  test("buildMoveRecallLine pairs every position with its SAN", () => {
    const steps = buildMoveRecallLine({ moves }, 4);
    expect(steps.map((step) => step.san)).toEqual(["e4", "e5", "Nf3", "Nc6"]);
    expect(steps[0].fen).toBe("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
    for (const step of steps) {
      expect(samePosition(step.fenAfter, applyMoveInput(step.fen, step.san)!.fen)).toBe(true);
    }
    expect(steps[1].fen).toBe(steps[0].fenAfter);
  });

  test("stops at the first illegal move", () => {
    const steps = buildMoveRecallLine({ moves: ["e2e4", "e7e5", "e7e5"] }, 5);
    expect(steps).toHaveLength(2);
    expect(buildMoveRecallLine({ moves: [] })).toEqual([]);
  });

  test("castling is written as O-O and replays to the same position", () => {
    const steps = buildMoveRecallLine(
      { moves: ["e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6", "b5a4", "g8f6", "e1g1"] },
      9,
    );
    const castle = steps.at(-1)!;
    expect(castle.san).toBe("O-O");
    const applied = applyMoveInput(castle.fen, "O-O");
    expect(applied).not.toBeNull();
    expect(samePosition(applied!.fen, castle.fenAfter)).toBe(true);
  });
});

describe("best scores", () => {
  test("score records only improve, time records only get faster", () => {
    let best = updateBestScore({}, "coordinates", 12);
    expect(best.coordinates).toBe(12);
    best = updateBestScore(best, "coordinates", 8);
    expect(best.coordinates).toBe(12);
    best = updateBestScore(best, "coordinates", 15);
    expect(best.coordinates).toBe(15);

    let times = updateBestTime({}, "between", 40);
    expect(times.between).toBe(40);
    times = updateBestTime(times, "between", 55);
    expect(times.between).toBe(40);
    times = updateBestTime(times, "between", 22);
    expect(times.between).toBe(22);
  });
});
