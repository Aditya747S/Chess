// Vitest runs in Node, but the project does not install @types/node.
// @ts-ignore
import { existsSync, readFileSync } from "node:fs";
import { parseUci } from "chessops";
import { describe, expect, test } from "vitest";
import { positionFromFen } from "@/utils/chessops";
import {
  createStsSession,
  currentStsAnswer,
  currentStsPosition,
  isStsSessionComplete,
  loadStsBestScores,
  nextStsPosition,
  normalizeStsBestScores,
  parseStsIni,
  recordStsAnswer,
  recordStsBestScore,
  saveStsBestScores,
  scoreForMove,
  stsBlockProgress,
  STS_BEST_SCORES_STORAGE_KEY,
} from "@/utils/sts";

const START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const AFTER_E4 = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";

const FIXTURE = [
  "[1. Test Theme]",
  `${START}|e2e4=99,d2d4=5,e2e5=7`,
  `${START}|e2e4=10,e2e4=1`,
  "not-a-fen|e2e4=10",
  `${START}|e2e4=ten,d2d4=abc`,
  `${START}|e2e4=-3`,
  "[Broken header]",
  `${START}|e2e4=10`,
  "[2. Second Theme]",
  `${AFTER_E4}|e7e5=10,g8f6=4`,
].join("\n");

describe("parseStsIni", () => {
  test("keeps valid themes and positions, skips malformed lines", () => {
    const themes = parseStsIni(FIXTURE);
    expect(themes.map((theme) => [theme.id, theme.name])).toEqual([
      ["1", "Test Theme"],
      ["2", "Second Theme"],
    ]);
    // The illegal move, bad points and duplicate entries are dropped.
    expect(themes[0].positions).toHaveLength(3);
    expect(themes[0].positions[0].moves).toEqual({ e2e4: 10, d2d4: 5 });
    expect(themes[0].positions[0].bestMove).toBe("e2e4");
    expect(themes[0].positions[1].moves).toEqual({ e2e4: 10 });
    // Negative points clamp to zero rather than dropping the move.
    expect(themes[0].positions[2].moves).toEqual({ e2e4: 0 });
    expect(themes[0].positions[2].bestPoints).toBe(0);
    // Lines under a malformed header are ignored.
    expect(themes[1].positions).toHaveLength(1);
  });

  test("empty and garbage input yields no themes", () => {
    expect(parseStsIni("")).toEqual([]);
    expect(parseStsIni("just some text\nno headers here")).toEqual([]);
  });
});

describe("scoreForMove", () => {
  test("returns the listed points or zero", () => {
    const [theme] = parseStsIni(FIXTURE);
    const position = theme.positions[0];
    expect(scoreForMove(position, "e2e4")).toBe(10);
    expect(scoreForMove(position, "d2d4")).toBe(5);
    expect(scoreForMove(position, "g1f3")).toBe(0);
  });
});

describe("STS session", () => {
  test("records answers, advances and tracks total and max", () => {
    const [theme] = parseStsIni(FIXTURE);
    let session = createStsSession(theme, 1);
    expect(currentStsPosition(session)?.fen).toBe(START);
    expect(stsBlockProgress(session)).toEqual({ block: 1, blocks: 3, position: 1, size: 1 });

    const first = recordStsAnswer(session, "d2d4");
    session = first.session;
    expect(first).toMatchObject({ earned: 5, best: 10, correct: false });
    expect(session.total).toBe(5);
    expect(session.max).toBe(10);
    expect(currentStsAnswer(session)?.uci).toBe("d2d4");

    // Answering the same position again changes nothing.
    expect(recordStsAnswer(session, "e2e4").session).toBe(session);
    expect(session.total).toBe(5);

    session = nextStsPosition(session);
    expect(session.index).toBe(1);
    expect(stsBlockProgress(session)).toEqual({ block: 2, blocks: 3, position: 1, size: 1 });

    const second = recordStsAnswer(session, "e2e4");
    session = second.session;
    expect(second).toMatchObject({ earned: 10, best: 10, correct: true });
    expect(session.total).toBe(15);
    expect(session.max).toBe(20);

    session = nextStsPosition(session);
    session = nextStsPosition(recordStsAnswer(session, "e2e4").session);
    expect(isStsSessionComplete(session)).toBe(true);
    // The last position does not advance further.
    expect(nextStsPosition(session).index).toBe(2);
  });

  test("an unanswered position does not advance", () => {
    const [theme] = parseStsIni(FIXTURE);
    const session = createStsSession(theme);
    expect(nextStsPosition(session).index).toBe(0);
  });
});

describe("STS best scores", () => {
  test("normalizes untrusted progress data", () => {
    expect(
      normalizeStsBestScores({
        "1": 120,
        "2": "x",
        "3": -4,
        "4": 3.7,
        "5": Number.POSITIVE_INFINITY,
        "": 9,
        ["__proto__"]: 5,
      }),
    ).toEqual({ "1": 120, "4": 3 });
    expect(normalizeStsBestScores(null)).toEqual({});
    expect(normalizeStsBestScores([1, 2])).toEqual({});
    expect(normalizeStsBestScores("nope")).toEqual({});
  });

  test("loads, saves and only upgrades a best score", () => {
    const store = new Map<string, string>();
    const storage = {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => void store.set(key, value),
    };

    expect(loadStsBestScores(storage)).toEqual({});
    store.set(STS_BEST_SCORES_STORAGE_KEY, "{broken");
    expect(loadStsBestScores(storage)).toEqual({});

    saveStsBestScores(storage, { "1": 120 });
    expect(loadStsBestScores(storage)).toEqual({ "1": 120 });

    const scores = { "1": 120 };
    expect(recordStsBestScore(scores, "1", 100)).toBe(scores);
    expect(recordStsBestScore(scores, "1", 130)).toEqual({ "1": 130 });
    expect(recordStsBestScore(scores, "2", 10)).toEqual({ "1": 120, "2": 10 });
  });
});

describe("shipped STS.ini", () => {
  const path = "public/training/library/IntFiles/STS.ini";

  test.skipIf(!existsSync(path))("parses 15 themes and 1500 legal positions", () => {
    const themes = parseStsIni(readFileSync(path, "utf8"));
    expect(themes).toHaveLength(15);
    expect(themes.reduce((sum, theme) => sum + theme.positions.length, 0)).toBe(1500);
    for (const theme of themes) {
      expect(theme.positions.length, theme.name).toBe(100);
      for (const position of theme.positions) {
        const [pos, error] = positionFromFen(position.fen);
        expect(error, position.fen).toBeNull();
        expect(pos, position.fen).not.toBeNull();
        expect(Object.keys(position.moves).length).toBeGreaterThan(0);
        for (const [uci, points] of Object.entries(position.moves)) {
          const move = parseUci(uci);
          expect(move, `${position.fen} ${uci}`).not.toBeNull();
          expect(pos?.isLegal(move!), `${position.fen} ${uci}`).toBe(true);
          expect(points).toBeGreaterThanOrEqual(0);
          expect(points).toBeLessThanOrEqual(10);
        }
      }
    }
  });
});
