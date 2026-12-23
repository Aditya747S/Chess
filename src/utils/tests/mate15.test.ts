// Vitest runs in Node, but the project does not install @types/node.
// @ts-ignore
import { existsSync, readFileSync } from "node:fs";
// @ts-ignore
import { resolve } from "node:path";
import { makeUci, parseUci } from "chessops";
import { describe, expect, test } from "vitest";
import { positionFromFen } from "../chessops";
import {
  createMate15Session,
  expireMate15,
  MATE15_TIME_BUDGET_MS,
  mate15HintSan,
  nextMate15Position,
  parseMate15,
  parseMate15Dict,
  pickDefense,
  playMate15Move,
  responseFor,
  type Mate15Record,
} from "../mate15";

const FIRST_LINE =
  "8/4K1P1/4B3/4k3/4r3/4R3/8/6Q1 w - - 0 1|Shahmat besteciliyi,2006,ABDULLAYEV Elmar|g1e1|{'e5f4': 'e1g3', 'e4e3': 'e1e3', 'e5d4': 'e1c3'}";
const FIRST_FEN = "8/4K1P1/4B3/4k3/4r3/4R3/8/6Q1 w - - 0 1";
// @ts-ignore - process exists at test time
const REPO_ROOT = process.cwd();

function isLegalRecord(record: Mate15Record): boolean {
  const [pos] = positionFromFen(record.fen);
  if (!pos) return false;
  const key = parseUci(record.keyMove);
  if (!key || !pos.isLegal(key)) return false;
  pos.play(key);
  for (const [reply, answer] of Object.entries(record.replies)) {
    const replyMove = parseUci(reply);
    if (!replyMove || !pos.isLegal(replyMove)) return false;
    const afterReply = pos.clone();
    afterReply.play(replyMove);
    const answerMove = parseUci(answer);
    if (!answerMove || !afterReply.isLegal(answerMove)) return false;
    afterReply.play(answerMove);
    if (!afterReply.isCheckmate()) return false;
  }
  return true;
}

describe("parseMate15Dict", () => {
  test("reads the shipped Python literal without evaluating it", () => {
    expect(parseMate15Dict("{'e5f4': 'e1g3', 'e4e3': 'e1e3', 'e5d4': 'e1c3'}")).toEqual({
      e5f4: "e1g3",
      e4e3: "e1e3",
      e5d4: "e1c3",
    });
  });

  test("tolerates spaces around the pairs", () => {
    expect(parseMate15Dict("{ 'g1f1' : 'a1f1' , 'g1d1':'a1d1' }")).toEqual({
      g1f1: "a1f1",
      g1d1: "a1d1",
    });
  });

  test.each([
    "not a dict",
    "{'e5f4': 'e1g3'",
    "{'e5f4' 'e1g3'}",
    "{'e5f4': 12}",
    "{'e5f4': 'e1g3', junk}",
    "{}",
  ])("rejects malformed input %s", (raw) => {
    const parsed = parseMate15Dict(raw);
    if (raw === "{}") {
      expect(parsed).toEqual({});
    } else {
      expect(parsed).toBeNull();
    }
  });
});

describe("parseMate15", () => {
  test("keeps the first shipped line and its mapping", () => {
    const records = parseMate15(FIRST_LINE);
    expect(records).toHaveLength(1);
    const [record] = records;
    expect(record.fen).toBe(FIRST_FEN);
    expect(record.info).toBe("Shahmat besteciliyi,2006,ABDULLAYEV Elmar");
    expect(record.keyMove).toBe("g1e1");
    expect(record.replies).toEqual({
      e5f4: "e1g3",
      e4e3: "e1e3",
      e5d4: "e1c3",
    });
    expect(isLegalRecord(record)).toBe(true);
  });

  test("skips comments and every kind of bad line", () => {
    const text = [
      "# a comment",
      FIRST_LINE,
      "not a fen|info|e2e4|{'e7e5': 'd2d4'}",
      `${FIRST_FEN}|bad key|g1e9|{'e5f4': 'e1g3'}`,
      `${FIRST_FEN}|illegal key|a1a8|{'e5f4': 'e1g3'}`,
      `${FIRST_FEN}|illegal reply|g1e1|{'a1a2': 'e1g3'}`,
      `${FIRST_FEN}|illegal answer|g1e1|{'e5f4': 'a1a2'}`,
      `${FIRST_FEN}|bad dict|g1e1|{'e5f4' 'e1g3'}`,
      `${FIRST_FEN}|extra field|g1e1|{'e5f4': 'e1g3'}|junk`,
    ].join("\n");
    const records = parseMate15(text);
    expect(records).toHaveLength(1);
    expect(records[0].fen).toBe(FIRST_FEN);
  });

  test("maps an opponent reply to its mating answer", () => {
    const [record] = parseMate15(FIRST_LINE);
    expect(responseFor(record, "e5f4")).toBe("e1g3");
    expect(responseFor(record, "e4e3")).toBe("e1e3");
    expect(responseFor(record, "a1a1")).toBeNull();
  });
});

describe("defense picker", () => {
  test("is deterministic for a seed and always returns a mapped reply", () => {
    const [record] = parseMate15(FIRST_LINE);
    const first = pickDefense(record, 7);
    const second = pickDefense(record, 7);
    expect(first).toBe(second);
    expect(first).not.toBeNull();
    expect(record.replies[first!]).toBeDefined();
  });
});

describe("session", () => {
  test("plays the key move, the seeded defense and the mapped answer", () => {
    const [record] = parseMate15(FIRST_LINE);
    const started = createMate15Session([record], { now: 0, seed: 5 });
    expect(started).not.toBeNull();
    expect(started!.phase).toBe("key");
    expect(mate15HintSan(started!)).toBe("Qe1");

    const afterKey = playMate15Move(started!, record.keyMove, 1000);
    expect(afterKey.phase).toBe("answer");
    expect(afterKey.defense).not.toBeNull();
    expect(afterKey.answer).toBe(record.replies[afterKey.defense!]);
    expect(mate15HintSan(afterKey)).toBeTruthy();

    const [pos] = positionFromFen(afterKey.fen);
    const legal = [...pos!.allDests()].flatMap(([from, dests]) =>
      [...dests].map((to) => makeUci({ from, to })),
    );
    const wrongMove = legal.find((uci) => uci !== afterKey.answer)!;
    const wrong = playMate15Move(afterKey, wrongMove, 1500);
    expect(wrong.phase).toBe("answer");
    expect(wrong.tries).toBe(1);

    const solved = playMate15Move(wrong, afterKey.answer!, 3000);
    expect(solved.phase).toBe("solved");
    expect(solved.withinBudget).toBe(true);
    expect(solved.elapsedMs).toBe(3000);
    expect(solved.stats).toEqual({ solved: 1, played: 1, totalMs: 3000 });
  });

  test("accepts an immediate checkmate instead of the key move", () => {
    const record: Mate15Record = {
      fen: "7k/5Q2/6K1/8/8/8/8/8 w - - 0 1",
      info: "",
      keyMove: "f7f1",
      replies: { h8g8: "f1f8" },
    };
    const session = createMate15Session([record], { now: 0 })!;
    const solved = playMate15Move(session, "f7f8", 1000);
    expect(solved.phase).toBe("solved");
    expect(solved.withinBudget).toBe(true);
  });

  test("expires after the 15 second budget", () => {
    const [record] = parseMate15(FIRST_LINE);
    const session = createMate15Session([record], { now: 0 })!;
    expect(expireMate15(session, MATE15_TIME_BUDGET_MS - 1).phase).toBe("key");
    const expired = expireMate15(session, MATE15_TIME_BUDGET_MS);
    expect(expired.phase).toBe("failed");
    expect(expired.stats).toEqual({ solved: 0, played: 1, totalMs: 0 });
  });

  test("advances to the next position keeping the stats", () => {
    const records = parseMate15(
      [
        FIRST_LINE,
        "8/8/8/8/8/4R2K/4P3/R5rk w - - 0 1|Olimpiya dunyasi,2012,ABDULLAYEV Elmar|e3a3|{'g1f1': 'a1f1', 'g1d1': 'a1d1', 'g1e1': 'a1e1', 'g1a1': 'a3a1', 'g1c1': 'a1c1', 'g1b1': 'a1b1'}",
      ].join("\n"),
    );
    const session = createMate15Session(records, { now: 0 })!;
    const advanced = nextMate15Position(session, 500)!;
    expect(advanced.index).toBe(1);
    expect(advanced.fen).toBe(records[1].fen);
    expect(nextMate15Position(advanced, 600)).toBeNull();
  });
});

describe("shipped mate.15", () => {
  const shipped = resolve(REPO_ROOT, "public/training/library/IntFiles/mate.15");
  test.skipIf(!existsSync(shipped))("parses into legal positions", () => {
    const records = parseMate15(readFileSync(shipped, "utf8"));
    expect(records.length).toBeGreaterThan(1000);
    expect(records.filter((record) => !isLegalRecord(record))).toEqual([]);
  });
});
