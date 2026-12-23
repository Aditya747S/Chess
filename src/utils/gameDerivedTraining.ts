/**
 * Pure logic for the game-derived drills: replaying bundled games, asking for
 * captures and threats, counting legal moves, learning a game's moves and the
 * staged "mate in 1½" line. The UI lives in GameDerivedTrainingModal and the
 * Endgame Training window; nothing here needs an engine.
 */
import { Chess, makeUci, parseUci, type Role } from "chessops";
import { makeFen } from "chessops/fen";
import { makeSan } from "chessops/san";
import { getThreatenedSquares, listAllLegalMoves } from "@/utils/coach";
import { positionFromFen } from "@/utils/chessops";
import { buildMateLine, type MateLineStep } from "@/utils/mateCourse";
import { normalizeFen } from "@/utils/trainingFormats";
import type { GameRecord } from "@/utils/visionTraining";

// ------------------------------------------------------------------- replaying

export interface GameStep {
  /** 0-based index of the move in the game. */
  ply: number;
  /** Position before the move. */
  fen: string;
  uci: string;
  san: string;
  /** Position after the move. */
  fenAfter: string;
}

/** Replays the game from the start, stopping at the first illegal move. */
export function replayGame(
  game: Pick<GameRecord, "moves">,
  limit = Number.POSITIVE_INFINITY,
): GameStep[] {
  const pos = Chess.default();
  const steps: GameStep[] = [];
  const moves = game.moves.slice(0, limit);
  for (const uci of moves) {
    const move = parseUci(uci);
    if (!move || !pos.isLegal(move)) break;
    const fen = makeFen(pos.toSetup());
    const san = makeSan(pos, move);
    pos.play(move);
    steps.push({ ply: steps.length, fen, uci, san, fenAfter: makeFen(pos.toSetup()) });
  }
  return steps;
}

// ------------------------------------------------------- captures and threats

export interface TacticalThreat {
  square: string;
  role: Role;
  status: "hanging" | "attacked" | "defended";
}

export interface TacticalFeatures {
  /** SAN of every legal capture for the side to move. */
  captures: string[];
  /** Side-to-move pieces the opponent attacks. */
  threats: TacticalThreat[];
}

export interface TacticalAnswer {
  captures: string[];
  threats: string[];
}

export interface TacticalAnswerScore {
  correct: boolean;
  missingCaptures: string[];
  extraCaptures: string[];
  missingThreats: string[];
  extraThreats: string[];
}

function cleanCapture(san: string): string {
  return san
    .trim()
    .replace(/[+#!?]+$/g, "")
    .toLowerCase();
}

/** Legal captures (in SAN) and attacked own pieces for a position. */
export function tacticalFeatures(fen: string): TacticalFeatures | null {
  const [pos] = positionFromFen(fen);
  if (!pos) return null;
  const captures: string[] = [];
  for (const move of listAllLegalMoves(pos)) {
    if (!("from" in move)) continue;
    const enPassant =
      pos.board.get(move.from)?.role === "pawn" &&
      move.from % 8 !== move.to % 8 &&
      !pos.board.occupied.has(move.to);
    if (pos.board.occupied.has(move.to) || enPassant) captures.push(makeSan(pos, move));
  }
  const threats = getThreatenedSquares(fen)
    .filter((item) => item.color === pos.turn && item.attackers > 0)
    .map((item) => ({ square: item.square, role: item.role, status: item.status }));
  return { captures, threats };
}

/** Compares a free-text answer with the expected features. */
export function scoreTacticalAnswer(
  expected: TacticalFeatures,
  answer: TacticalAnswer,
): TacticalAnswerScore {
  const expectedCaptures = new Set(expected.captures.map(cleanCapture));
  const answeredCaptures = new Set(answer.captures.map(cleanCapture).filter(Boolean));
  const expectedThreats = new Set(expected.threats.map((threat) => threat.square.toLowerCase()));
  const answeredThreats = new Set(
    answer.threats.map((square) => square.trim().toLowerCase()).filter(Boolean),
  );

  const missingCaptures = [...expectedCaptures].filter((san) => !answeredCaptures.has(san));
  const extraCaptures = [...answeredCaptures].filter((san) => !expectedCaptures.has(san));
  const missingThreats = [...expectedThreats].filter((square) => !answeredThreats.has(square));
  const extraThreats = [...answeredThreats].filter((square) => !expectedThreats.has(square));

  return {
    correct:
      missingCaptures.length === 0 &&
      extraCaptures.length === 0 &&
      missingThreats.length === 0 &&
      extraThreats.length === 0,
    missingCaptures,
    extraCaptures,
    missingThreats,
    extraThreats,
  };
}

/** Splits a comma/space separated answer such as "Nxf6, exd5" into tokens. */
export function splitAnswerList(text: string): string[] {
  return text
    .split(/[,;\s]+/)
    .map((token) => token.trim())
    .filter(Boolean);
}

// -------------------------------------------------------------- counting moves

/** Number of legal moves in the position, or null for a bad FEN. */
export function countLegalMoves(fen: string): number | null {
  const [pos] = positionFromFen(fen);
  if (!pos) return null;
  let total = 0;
  for (const dests of pos.allDests().values()) total += dests.size();
  return total;
}

/** Number of plies of a game that actually replay, capped at `plies`. */
export function countGamePlies(game: Pick<GameRecord, "moves">, plies?: number): number {
  return replayGame(game, plies ?? Number.POSITIVE_INFINITY).length;
}

export function scoreCountAnswer(expected: number, answer: number): boolean {
  return Number.isInteger(answer) && answer === expected;
}

// -------------------------------------------------------------- learning a game

export interface LearnGameStep extends GameStep {
  /** 1-based move number as shown in a score sheet, e.g. "3." or "3…". */
  label: string;
}

/** First `plies` moves of a game, with score-sheet labels. */
export function buildLearnGame(game: Pick<GameRecord, "moves">, plies = 6): LearnGameStep[] {
  return replayGame(game, plies).map((step) => ({
    ...step,
    label:
      step.ply % 2 === 0 ? `${Math.floor(step.ply / 2) + 1}.` : `${Math.floor(step.ply / 2) + 1}…`,
  }));
}

/** One-line SAN score of the line to memorize. */
export function formatLearnGame(steps: LearnGameStep[]): string {
  return steps.map((step) => `${step.label} ${step.san}`).join(" ");
}

/** Whether a played UCI move matches the expected step (promotion included). */
export function isExpectedLearnMove(step: LearnGameStep, uci: string): boolean {
  const played = parseUci(uci);
  const expected = parseUci(step.uci);
  if (!played || !expected || !("from" in played) || !("from" in expected)) return false;
  return (
    played.from === expected.from &&
    played.to === expected.to &&
    (!expected.promotion || ("promotion" in played && played.promotion === expected.promotion))
  );
}

// ------------------------------------------------------------- mate in 1½

export interface HalfMateEntry {
  fen: string;
  moves: string[];
}

/**
 * Reads the native mate collections: `FEN,uci moves` entries separated by `|`.
 * Files may pack several entries on one line.
 */
export function parseMateList(text: string): HalfMateEntry[] {
  const entries: HalfMateEntry[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#") || line.startsWith(";") || line.startsWith("//")) continue;
    for (const chunk of line.split("|")) {
      const comma = chunk.indexOf(",");
      if (comma < 0) continue;
      const fen = normalizeFen(chunk.slice(0, comma));
      const moves = chunk
        .slice(comma + 1)
        .trim()
        .split(/\s+/)
        .filter(Boolean);
      if (fen && moves.length > 0) entries.push({ fen, moves });
    }
  }
  return entries;
}

export type HalfMateStatus = "playing" | "wrong" | "solved";

export interface HalfMateState {
  startFen: string;
  line: MateLineStep[];
  /** Index of the next move in the line. */
  ply: number;
  boardFen: string;
  status: HalfMateStatus;
  tries: number;
  hint: string | null;
}

/** The user plays even plies; the app answers odd plies from the stored line. */
export function isHalfMateUserTurn(state: HalfMateState): boolean {
  return state.status !== "solved" && state.ply % 2 === 0;
}

export function createHalfMate(entry: HalfMateEntry): HalfMateState | null {
  const line = buildMateLine({ section: "", fen: entry.fen, label: "", moves: entry.moves });
  const [pos] = positionFromFen(entry.fen);
  if (!pos || line.length === 0) return null;
  return {
    startFen: entry.fen,
    line,
    ply: 0,
    boardFen: entry.fen,
    status: "playing",
    tries: 0,
    hint: null,
  };
}

export function expectedHalfMateMove(state: HalfMateState): MateLineStep | null {
  return state.line[state.ply] ?? null;
}

/**
 * Plays the user's move. A wrong move is not applied: it costs a try and the
 * user stays on the same position. A right move is followed by the stored
 * reply, and the drill is solved once the line is exhausted.
 */
export function playHalfMateMove(state: HalfMateState, uci: string): HalfMateState {
  if (state.status === "solved") return state;
  const expected = state.line[state.ply];
  const played = parseUci(uci);
  if (!expected || !played || makeUci(played) !== expected.uci) {
    return { ...state, tries: state.tries + 1, status: "wrong", hint: null };
  }

  let pos = positionFromFen(state.boardFen)[0];
  if (!pos) return state;
  pos = pos.clone();
  pos.play(expected.move);
  let ply = state.ply + 1;
  if (ply < state.line.length) {
    pos.play(state.line[ply].move);
    ply += 1;
  }
  return {
    ...state,
    ply,
    boardFen: makeFen(pos.toSetup()),
    status: ply >= state.line.length ? "solved" : "playing",
    hint: null,
  };
}

/** Reveals the next move; a hint costs one try. */
export function halfMateHint(state: HalfMateState): HalfMateState {
  const expected = expectedHalfMateMove(state);
  if (!expected || state.status === "solved") return state;
  return { ...state, hint: expected.san, tries: state.tries + 1 };
}

// ------------------------------------------------------------------- progress

export interface GameDrillRecord {
  attempts: number;
  errors: number;
  bestTimeMs: number | null;
}

export type GameDrillId = "captures" | "countMoves" | "learn";

export type GameDrillStats = Partial<Record<GameDrillId, GameDrillRecord>>;

/** Adds one attempt to a drill's running record, keeping the best time. */
export function recordGameDrill(
  stats: GameDrillStats,
  id: GameDrillId,
  errors: number,
  elapsedMs: number,
): GameDrillStats {
  const current = stats[id] ?? { attempts: 0, errors: 0, bestTimeMs: null };
  const cleanErrors = Math.max(0, Math.floor(errors));
  return {
    ...stats,
    [id]: {
      attempts: current.attempts + 1,
      errors: current.errors + cleanErrors,
      bestTimeMs:
        cleanErrors === 0 && elapsedMs > 0
          ? current.bestTimeMs === null || elapsedMs < current.bestTimeMs
            ? Math.floor(elapsedMs)
            : current.bestTimeMs
          : current.bestTimeMs,
    },
  };
}

export interface HalfMateRecord {
  solved: boolean;
  tries: number;
  bestTimeMs: number | null;
}

export type HalfMateProgress = Record<string, HalfMateRecord>;

export function halfMateKey(entry: HalfMateEntry, index: number): string {
  return `${index}:${entry.fen}`;
}

/** Records a finished (or retried) staged line and keeps the best clean time. */
export function recordHalfMateAttempt(
  progress: HalfMateProgress,
  key: string,
  solved: boolean,
  tries: number,
  elapsedMs: number,
): HalfMateProgress {
  const current = progress[key] ?? { solved: false, tries: 0, bestTimeMs: null };
  const clean = solved && tries === 0 && elapsedMs > 0;
  return {
    ...progress,
    [key]: {
      solved: current.solved || solved,
      tries: Math.max(current.tries, Math.floor(tries)),
      bestTimeMs:
        clean && (current.bestTimeMs === null || elapsedMs < current.bestTimeMs)
          ? Math.floor(elapsedMs)
          : current.bestTimeMs,
    },
  };
}
