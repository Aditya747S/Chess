import { describe, expect, test } from "vitest";
import {
  buildLearnGame,
  countGamePlies,
  countLegalMoves,
  createHalfMate,
  expectedHalfMateMove,
  formatLearnGame,
  halfMateHint,
  halfMateKey,
  isExpectedLearnMove,
  isHalfMateUserTurn,
  parseMateList,
  playHalfMateMove,
  recordGameDrill,
  recordHalfMateAttempt,
  replayGame,
  scoreCountAnswer,
  scoreTacticalAnswer,
  splitAnswerList,
  tacticalFeatures,
} from "@/utils/gameDerivedTraining";

const START_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const PAWN_FEN = "4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1";
const MATE_IN_1 = { fen: "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", moves: ["d1d8"] };
const MATE_IN_3 = {
  fen: "2r3k1/1Q3p1p/p5P1/8/Pp4q1/3P1pP1/1PP1nP2/2R2K2 b - - 1 38",
  moves: ["g4h3", "f1e1", "h3h1", "e1d2", "h1c1"],
};

describe("replayGame", () => {
  test("returns positions, SAN and UCI for each legal move", () => {
    const steps = replayGame({ moves: ["e2e4", "e7e5", "g1f3"] });
    expect(steps.map((step) => step.san)).toEqual(["e4", "e5", "Nf3"]);
    expect(steps[0].fen).toBe(START_FEN);
    expect(steps[2].uci).toBe("g1f3");
  });

  test("stops at the first illegal move and honours the limit", () => {
    expect(replayGame({ moves: ["e2e4", "e7e5", "e2e4"] })).toHaveLength(2);
    expect(replayGame({ moves: ["e2e4", "e7e5"] }, 1)).toHaveLength(1);
  });
});

describe("tacticalFeatures", () => {
  test("lists legal captures in SAN and attacked own pieces", () => {
    const features = tacticalFeatures(PAWN_FEN);
    expect(features?.captures).toEqual(["exd5"]);
    expect(features?.threats).toEqual([expect.objectContaining({ square: "e4", role: "pawn" })]);
  });

  test("returns null for a bad FEN", () => {
    expect(tacticalFeatures("not a fen")).toBeNull();
  });

  test("scores complete and partial answers", () => {
    const expected = tacticalFeatures(PAWN_FEN)!;
    expect(scoreTacticalAnswer(expected, { captures: ["exd5"], threats: ["e4"] }).correct).toBe(
      true,
    );

    const partial = scoreTacticalAnswer(expected, { captures: ["Nxf6"], threats: [] });
    expect(partial.correct).toBe(false);
    expect(partial.missingCaptures).toEqual(["exd5"]);
    expect(partial.extraCaptures).toEqual(["nxf6"]);
    expect(partial.missingThreats).toEqual(["e4"]);
  });

  test("splits comma, semicolon and space separated answers", () => {
    expect(splitAnswerList(" Nxf6, exd5; e4 ")).toEqual(["Nxf6", "exd5", "e4"]);
  });
});

describe("counting moves", () => {
  test("counts legal moves from the start position", () => {
    expect(countLegalMoves(START_FEN)).toBe(20);
    expect(countLegalMoves("bad")).toBeNull();
  });

  test("counts only plies that replay", () => {
    expect(countGamePlies({ moves: ["e2e4", "e7e5"] })).toBe(2);
    expect(countGamePlies({ moves: ["e2e4", "e7e5"] }, 1)).toBe(1);
    expect(countGamePlies({ moves: ["e2e4", "e2e4"] })).toBe(1);
  });

  test("accepts only the exact integer", () => {
    expect(scoreCountAnswer(20, 20)).toBe(true);
    expect(scoreCountAnswer(20, 19)).toBe(false);
    expect(scoreCountAnswer(20, Number.NaN)).toBe(false);
  });
});

describe("learn a game", () => {
  test("labels moves and formats the line to memorize", () => {
    const steps = buildLearnGame({ moves: ["e2e4", "e7e5", "g1f3"] }, 3);
    expect(steps.map((step) => step.label)).toEqual(["1.", "1…", "2."]);
    expect(formatLearnGame(steps)).toBe("1. e4 1… e5 2. Nf3");
  });

  test("matches played moves including promotion", () => {
    const steps = buildLearnGame({ moves: ["a2a4", "h7h5", "a4a5", "h5h4", "a5a6", "h4h3"] }, 6);
    expect(isExpectedLearnMove(steps[0], "a2a4")).toBe(true);
    expect(isExpectedLearnMove(steps[0], "a2a3")).toBe(false);
    expect(isExpectedLearnMove(steps[0], "nonsense")).toBe(false);
  });
});

describe("parseMateList", () => {
  test("reads packed entries and keeps FEN spaces", () => {
    const entries = parseMateList(
      `${MATE_IN_1.fen},d1d8|${MATE_IN_3.fen},g4h3 f1e1 h3h1\n# comment\n${MATE_IN_1.fen},d1d8`,
    );
    expect(entries).toHaveLength(3);
    expect(entries[0]).toEqual(MATE_IN_1);
    expect(entries[1].moves).toEqual(["g4h3", "f1e1", "h3h1"]);
    expect(entries[2].fen).toBe(MATE_IN_1.fen);
  });

  test("skips lines without a comma or moves", () => {
    expect(parseMateList("8/8/8/8/8/8/8/K6k w - - 0 1\n8/8/8/8/8/8/8/K6k w - - 0 1,")).toEqual([]);
  });
});

describe("mate in 1½", () => {
  test("a one-ply entry is played by the user and solves on the right move", () => {
    let state = createHalfMate(MATE_IN_1)!;
    expect(isHalfMateUserTurn(state)).toBe(true);
    expect(expectedHalfMateMove(state)?.uci).toBe("d1d8");

    state = playHalfMateMove(state, "d1d7");
    expect(state.status).toBe("wrong");
    expect(state.tries).toBe(1);
    expect(state.boardFen).toBe(MATE_IN_1.fen);

    state = playHalfMateMove(state, "d1d8");
    expect(state.status).toBe("solved");
  });

  test("the app answers odd plies from the stored line", () => {
    let state = createHalfMate(MATE_IN_3)!;
    expect(isHalfMateUserTurn(state)).toBe(true);

    state = playHalfMateMove(state, "g4h3");
    expect(state.ply).toBe(2);
    expect(state.boardFen).not.toBe(MATE_IN_3.fen);
    expect(isHalfMateUserTurn(state)).toBe(true);

    state = playHalfMateMove(state, "h3h1");
    state = playHalfMateMove(state, "h1c1");
    expect(state.status).toBe("solved");
  });

  test("a hint reveals the move and costs a try", () => {
    const state = halfMateHint(createHalfMate(MATE_IN_1)!);
    expect(state.hint).toBe("Rd8#");
    expect(state.tries).toBe(1);
  });

  test("progress keeps the best clean time and the highest try count", () => {
    const key = halfMateKey(MATE_IN_1, 0);
    let progress = recordHalfMateAttempt({}, key, true, 2, 5000);
    expect(progress[key]).toEqual({ solved: true, tries: 2, bestTimeMs: null });

    progress = recordHalfMateAttempt(progress, key, true, 0, 4000);
    expect(progress[key]).toMatchObject({ solved: true, bestTimeMs: 4000 });

    progress = recordHalfMateAttempt(progress, key, true, 0, 6000);
    expect(progress[key].bestTimeMs).toBe(4000);
  });
});

describe("drill records", () => {
  test("accumulates attempts and errors and keeps the best clean time", () => {
    let stats = recordGameDrill({}, "captures", 2, 9000);
    expect(stats.captures).toEqual({ attempts: 1, errors: 2, bestTimeMs: null });

    stats = recordGameDrill(stats, "captures", 0, 7000);
    expect(stats.captures).toEqual({ attempts: 2, errors: 2, bestTimeMs: 7000 });

    stats = recordGameDrill(stats, "captures", 0, 8000);
    expect(stats.captures?.bestTimeMs).toBe(7000);
  });
});
