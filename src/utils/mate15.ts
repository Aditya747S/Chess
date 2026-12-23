/**
 * Mate 15 drill, read from Lucas' shipped `IntFiles/mate.15`.
 *
 * Every line is `FEN|event,year,player|key move|{defense: mating answer}`.
 * The dict is a Python literal, so it is parsed as pairs here and never
 * evaluated. All moves are checked with chessops before a line is kept.
 */

import { parseUci } from "chessops";
import { makeFen } from "chessops/fen";
import { makeSan } from "chessops/san";
import { positionFromFen } from "./chessops";

/** A position counts as solved only inside this budget. */
export const MATE15_TIME_BUDGET_MS = 15_000;

export type Mate15Record = {
  fen: string;
  /** `event,year,player` as shipped. */
  info: string;
  /** The expected first move, in UCI. */
  keyMove: string;
  /** Opponent reply in UCI -> the mating answer in UCI. */
  replies: Record<string, string>;
};

const UCI_PATTERN = "[a-h][1-8][a-h][1-8][qrbn]?";
const PAIR_PATTERN = new RegExp(`'(${UCI_PATTERN})'\\s*:\\s*'(${UCI_PATTERN})'`, "g");

/**
 * Reads `{'e5f4': 'e1g3', ...}` without evaluating it.
 *
 * Returns null when the text is not a braced dict or holds anything besides
 * comma-separated quoted pairs (the shipped file is always single-quoted).
 */
export function parseMate15Dict(raw: string): Record<string, string> | null {
  const text = raw.trim();
  if (!text.startsWith("{") || !text.endsWith("}")) return null;
  const body = text.slice(1, -1);
  const replies: Record<string, string> = {};
  let cursor = 0;
  let rest = "";
  for (const match of body.matchAll(PAIR_PATTERN)) {
    const start = match.index ?? 0;
    rest += body.slice(cursor, start);
    cursor = start + match[0].length;
    replies[match[1]] = match[2];
  }
  rest += body.slice(cursor);
  if (rest.replace(/[\s,]/g, "") !== "") return null;
  return replies;
}

function isComment(line: string): boolean {
  return line.startsWith("#") || line.startsWith(";") || line.startsWith("//");
}

/**
 * Parses the shipped file, keeping only lines whose FEN, key move, every
 * defense and every mating answer are legal. A bad line is skipped as a whole.
 */
export function parseMate15(text: string): Mate15Record[] {
  const records: Mate15Record[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || isComment(line)) continue;
    const parts = line.split("|");
    if (parts.length !== 4) continue;
    const [fen, info, keyMove, dictText] = parts;
    const [pos] = positionFromFen(fen);
    if (!pos) continue;
    const key = parseUci(keyMove);
    if (!key || !pos.isLegal(key)) continue;
    const replies = parseMate15Dict(dictText);
    if (!replies) continue;

    const afterKey = pos.clone();
    afterKey.play(key);
    const entries = Object.entries(replies);
    if (entries.length === 0 && !afterKey.isCheckmate()) continue;

    let valid = true;
    for (const [reply, answer] of entries) {
      const replyMove = parseUci(reply);
      if (!replyMove || !afterKey.isLegal(replyMove)) {
        valid = false;
        break;
      }
      const afterReply = afterKey.clone();
      afterReply.play(replyMove);
      const answerMove = parseUci(answer);
      if (!answerMove || !afterReply.isLegal(answerMove)) {
        valid = false;
        break;
      }
      afterReply.play(answerMove);
      if (!afterReply.isCheckmate()) {
        valid = false;
        break;
      }
    }
    if (!valid) continue;
    records.push({ fen, info: info.trim(), keyMove, replies });
  }
  return records;
}

/** Small deterministic PRNG so a position can replay the same defense. */
export function seededRandom(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4_294_967_296;
  };
}

/** Picks one of the record's defenses; same seed, same reply. */
export function pickDefense(record: Mate15Record, seed: number): string | null {
  const replies = Object.keys(record.replies);
  if (replies.length === 0) return null;
  const random = seededRandom(seed);
  return replies[Math.floor(random() * replies.length)] ?? null;
}

/** Mating answer for an opponent reply, or null when it is not mapped. */
export function responseFor(record: Mate15Record, replyUci: string): string | null {
  return record.replies[replyUci] ?? null;
}

export type Mate15Phase = "key" | "answer" | "solved" | "failed";

export type Mate15Stats = {
  /** Positions solved inside the time budget. */
  solved: number;
  /** Positions finished, solved or not. */
  played: number;
  /** Time spent on the scored solves, for the average. */
  totalMs: number;
};

export type Mate15Session = {
  records: Mate15Record[];
  index: number;
  seed: number;
  fen: string;
  phase: Mate15Phase;
  keyMove: string;
  defense: string | null;
  answer: string | null;
  lastMove: string | null;
  tries: number;
  startedAt: number;
  elapsedMs: number;
  withinBudget: boolean | null;
  stats: Mate15Stats;
};

export function createMate15Session(
  records: Mate15Record[],
  options: { index?: number; seed?: number; now?: number; stats?: Mate15Stats } = {},
): Mate15Session | null {
  const index = options.index ?? 0;
  const record = records[index];
  if (!record) return null;
  return {
    records,
    index,
    seed: options.seed ?? 1,
    fen: record.fen,
    phase: "key",
    keyMove: record.keyMove,
    defense: null,
    answer: null,
    lastMove: null,
    tries: 0,
    startedAt: options.now ?? Date.now(),
    elapsedMs: 0,
    withinBudget: null,
    stats: options.stats ?? { solved: 0, played: 0, totalMs: 0 },
  };
}

export function nextMate15Position(session: Mate15Session, now = Date.now()): Mate15Session | null {
  return createMate15Session(session.records, {
    index: session.index + 1,
    seed: session.seed,
    now,
    stats: session.stats,
  });
}

export function mate15Elapsed(session: Mate15Session, now = Date.now()): number {
  if (session.phase === "solved" || session.phase === "failed") return session.elapsedMs;
  return Math.max(0, now - session.startedAt);
}

export function mate15Remaining(session: Mate15Session, now = Date.now()): number {
  return Math.max(0, MATE15_TIME_BUDGET_MS - mate15Elapsed(session, now));
}

export function mate15AverageMs(stats: Mate15Stats): number {
  return stats.solved > 0 ? stats.totalMs / stats.solved : 0;
}

/** Expected move in the current phase. */
export function mate15Hint(session: Mate15Session): string | null {
  if (session.phase === "key") return session.keyMove;
  if (session.phase === "answer") return session.answer;
  return null;
}

/** The hint as SAN for the position on the board. */
export function mate15HintSan(session: Mate15Session): string | null {
  const hint = mate15Hint(session);
  if (!hint) return null;
  const [pos] = positionFromFen(session.fen);
  const move = parseUci(hint);
  if (!pos || !move || !pos.isLegal(move)) return null;
  return makeSan(pos, move);
}

function finishMate15(
  session: Mate15Session,
  fen: string,
  lastMove: string,
  now: number,
): Mate15Session {
  const elapsedMs = Math.max(0, now - session.startedAt);
  const withinBudget = elapsedMs <= MATE15_TIME_BUDGET_MS;
  return {
    ...session,
    fen,
    phase: "solved",
    lastMove,
    elapsedMs,
    withinBudget,
    stats: {
      solved: session.stats.solved + (withinBudget ? 1 : 0),
      played: session.stats.played + 1,
      totalMs: session.stats.totalMs + (withinBudget ? elapsedMs : 0),
    },
  };
}

function failMate15(session: Mate15Session, now: number): Mate15Session {
  const elapsedMs = Math.min(MATE15_TIME_BUDGET_MS, Math.max(0, now - session.startedAt));
  return {
    ...session,
    phase: "failed",
    elapsedMs,
    withinBudget: false,
    stats: { ...session.stats, played: session.stats.played + 1 },
  };
}

/** Marks an active position failed once its 15 seconds are gone. */
export function expireMate15(session: Mate15Session, now = Date.now()): Mate15Session {
  if (session.phase !== "key" && session.phase !== "answer") return session;
  if (now - session.startedAt < MATE15_TIME_BUDGET_MS) return session;
  return failMate15(session, now);
}

/**
 * Applies one user move.
 *
 * First move: the key move is expected, but any immediate checkmate counts.
 * After the key move the seeded defense is played and the mapped answer is
 * required. Wrong but legal moves only raise `tries` and keep the position.
 */
export function playMate15Move(
  session: Mate15Session,
  uci: string,
  now = Date.now(),
): Mate15Session {
  if (session.phase !== "key" && session.phase !== "answer") return session;
  const [pos] = positionFromFen(session.fen);
  const move = parseUci(uci);
  if (!pos || !move || !pos.isLegal(move)) return session;
  const record = session.records[session.index];
  if (!record) return session;

  if (session.phase === "key") {
    if (uci === record.keyMove) {
      pos.play(move);
      const afterKey = makeFen(pos.toSetup());
      if (pos.isCheckmate()) return finishMate15(session, afterKey, uci, now);
      const defense = pickDefense(record, session.seed + session.index);
      const defenseMove = defense ? parseUci(defense) : null;
      if (!defense || !defenseMove || !pos.isLegal(defenseMove)) {
        return failMate15(session, now);
      }
      pos.play(defenseMove);
      return {
        ...session,
        fen: makeFen(pos.toSetup()),
        phase: "answer",
        defense,
        answer: responseFor(record, defense),
        lastMove: defense,
      };
    }
    const mateCheck = pos.clone();
    mateCheck.play(move);
    if (mateCheck.isCheckmate()) {
      return finishMate15(session, makeFen(mateCheck.toSetup()), uci, now);
    }
    return { ...session, tries: session.tries + 1 };
  }

  if (uci === session.answer) {
    pos.play(move);
    return finishMate15(session, makeFen(pos.toSetup()), uci, now);
  }
  return { ...session, tries: session.tries + 1 };
}
