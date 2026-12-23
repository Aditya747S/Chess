/**
 * Strategic Test Suite (STS) data and session model.
 *
 * The shipped `STS.ini` holds 15 themed groups of 100 positions each. Every
 * position line is `FEN|uci=points,uci=points,...` where the first move is the
 * canonical best move worth 10 points. Everything malformed is dropped, so a
 * bad line can never poison a theme.
 */

import { parseUci } from "chessops";
import { positionFromFen } from "./chessops";

export const STS_MAX_POINTS = 10;
export const STS_BLOCK_SIZE = 30;
export const STS_BEST_SCORES_STORAGE_KEY = "sts-best-scores-v1";

export interface StsPosition {
  fen: string;
  /** UCI move -> points, in file order (the canonical move first). */
  moves: Record<string, number>;
  /** Highest scoring move; ties keep file order. */
  bestMove: string;
  /** Points of the best move. */
  bestPoints: number;
}

export interface StsTheme {
  /** Numeric id from the header, e.g. "1". */
  id: string;
  /** Header text without the number, e.g. "Undermining". */
  name: string;
  positions: StsPosition[];
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

const THEME_HEADER = /^\[(\d+)\.\s*(.+?)\]$/;

function pointsOf(raw: string): number | null {
  if (!/^-?\d+$/.test(raw.trim())) return null;
  const value = Number.parseInt(raw, 10);
  if (!Number.isFinite(value)) return null;
  return Math.max(0, Math.min(STS_MAX_POINTS, value));
}

function bestMoveOf(moves: Record<string, number>): string {
  let best = "";
  let bestPoints = -1;
  for (const [uci, points] of Object.entries(moves)) {
    if (points > bestPoints) {
      best = uci;
      bestPoints = points;
    }
  }
  return best;
}

/** Parses the Lucas STS.ini format, skipping malformed headers, FENs and moves. */
export function parseStsIni(text: string): StsTheme[] {
  const themes: StsTheme[] = [];
  let current: StsTheme | null = null;

  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith(";") || line.startsWith("#")) continue;

    if (line.startsWith("[")) {
      const header = THEME_HEADER.exec(line);
      current = header ? { id: header[1], name: header[2].trim(), positions: [] } : null;
      if (current) themes.push(current);
      continue;
    }

    if (!current) continue;

    const separator = line.indexOf("|");
    if (separator < 0) continue;
    const fen = line.slice(0, separator).trim();
    const [pos] = positionFromFen(fen);
    if (!pos) continue;

    const moves: Record<string, number> = {};
    for (const entry of line.slice(separator + 1).split(",")) {
      const [uci, rawPoints] = entry.split("=");
      if (!uci || rawPoints === undefined) continue;
      const move = parseUci(uci.trim());
      if (!move || !pos.isLegal(move)) continue;
      const points = pointsOf(rawPoints);
      if (points === null) continue;
      if (!(uci.trim() in moves)) moves[uci.trim()] = points;
    }

    if (Object.keys(moves).length === 0) continue;
    current.positions.push({
      fen,
      moves,
      bestMove: bestMoveOf(moves),
      bestPoints: Math.max(...Object.values(moves)),
    });
  }

  return themes;
}

/** Points the suite awards for a move; unlisted moves earn nothing. */
export function scoreForMove(position: StsPosition, uci: string): number {
  return position.moves[uci] ?? 0;
}

// ---------------------------------------------------------------- session

export interface StsAnswer {
  uci: string;
  earned: number;
  best: number;
  correct: boolean;
}

export interface StsSession {
  themeId: string;
  themeName: string;
  positions: StsPosition[];
  blockSize: number;
  /** Index of the position currently on the board. */
  index: number;
  /** Answers in position order; `answers[index]` is the current one once played. */
  answers: StsAnswer[];
  total: number;
  /** Sum of the per-position maximum (10) for answered positions. */
  max: number;
}

export interface StsAnswerResult {
  earned: number;
  best: number;
  correct: boolean;
  session: StsSession;
}

export function createStsSession(theme: StsTheme, blockSize = STS_BLOCK_SIZE): StsSession {
  return {
    themeId: theme.id,
    themeName: theme.name,
    positions: theme.positions.slice(),
    blockSize: Math.max(1, Math.floor(blockSize)),
    index: 0,
    answers: [],
    total: 0,
    max: 0,
  };
}

export function currentStsPosition(session: StsSession): StsPosition | null {
  return session.positions[session.index] ?? null;
}

export function currentStsAnswer(session: StsSession): StsAnswer | null {
  return session.answers[session.index] ?? null;
}

/** Records the move for the current position; answering twice is a no-op. */
export function recordStsAnswer(session: StsSession, uci: string): StsAnswerResult {
  const position = currentStsPosition(session);
  const existing = currentStsAnswer(session);
  if (!position) {
    return { earned: 0, best: 0, correct: false, session };
  }
  if (existing) {
    return {
      earned: existing.earned,
      best: existing.best,
      correct: existing.correct,
      session,
    };
  }

  const earned = scoreForMove(position, uci);
  const answer: StsAnswer = {
    uci,
    earned,
    best: position.bestPoints,
    correct: uci === position.bestMove,
  };
  const next: StsSession = {
    ...session,
    answers: [...session.answers, answer],
    total: session.total + earned,
    max: session.max + STS_MAX_POINTS,
  };
  return { earned, best: answer.best, correct: answer.correct, session: next };
}

/** Moves to the next position once the current one has been answered. */
export function nextStsPosition(session: StsSession): StsSession {
  if (!currentStsAnswer(session)) return session;
  if (session.index >= session.positions.length - 1) return session;
  return { ...session, index: session.index + 1 };
}

export function isStsSessionComplete(session: StsSession): boolean {
  return (
    session.positions.length > 0 &&
    session.index === session.positions.length - 1 &&
    currentStsAnswer(session) !== null
  );
}

/** 1-based block and position inside it, for the block progress label. */
export function stsBlockProgress(session: StsSession): {
  block: number;
  blocks: number;
  position: number;
  size: number;
} {
  const blocks = Math.max(1, Math.ceil(session.positions.length / session.blockSize));
  const block = Math.min(blocks, Math.floor(session.index / session.blockSize) + 1);
  const start = (block - 1) * session.blockSize;
  const size = Math.min(session.blockSize, session.positions.length - start);
  return { block, blocks, position: session.index - start + 1, size };
}

// ---------------------------------------------------------------- best scores

export type StsBestScores = Record<string, number>;

/** Keeps only positive integer scores under safe, non-empty theme ids. */
export function normalizeStsBestScores(raw: unknown): StsBestScores {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return {};
  const scores: StsBestScores = {};
  for (const [themeId, value] of Object.entries(raw)) {
    if (!themeId || themeId === "__proto__" || themeId === "constructor" || themeId === "prototype") {
      continue;
    }
    if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) continue;
    scores[themeId] = Math.floor(value);
  }
  return scores;
}

export function loadStsBestScores(storage: StorageLike): StsBestScores {
  try {
    const raw = storage.getItem(STS_BEST_SCORES_STORAGE_KEY);
    return normalizeStsBestScores(raw ? JSON.parse(raw) : null);
  } catch {
    return {};
  }
}

export function saveStsBestScores(storage: StorageLike, scores: StsBestScores): void {
  try {
    storage.setItem(STS_BEST_SCORES_STORAGE_KEY, JSON.stringify(scores));
  } catch {
    // Storage can be full or unavailable; the session still works in memory.
  }
}

/** Returns the same object when the score did not improve, so callers can skip a save. */
export function recordStsBestScore(
  scores: StsBestScores,
  themeId: string,
  score: number,
): StsBestScores {
  const value = Math.floor(score);
  if (!themeId || !Number.isFinite(value) || value <= (scores[themeId] ?? 0)) return scores;
  return { ...scores, [themeId]: value };
}
