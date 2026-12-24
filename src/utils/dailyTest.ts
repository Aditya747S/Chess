/**
 * Pure logic for the training cards on the Puzzles page: date-seeded position
 * picking, centipawn-loss scoring, day history and the strength estimate.
 * The native training collections stay in their original formats and are only
 * parsed in memory. The UI lives in components/puzzles/Puzzles.
 */
import { Chess, parseUci } from "chessops";
import { makeFen } from "chessops/fen";
import { positionFromFen } from "@/utils/chessops";
import { solutionToUci } from "@/utils/pathTo2000";
import { parseFns } from "@/utils/trainingFormats";
import { type GameRecord, parseGamesMfn } from "@/utils/visionTraining";

// ------------------------------------------------------------------ constants

export const DAILY_TEST_COUNT = 5;
export const CHALLENGE_101_COUNT = 10;
export const STRENGTH_SAMPLE_SIZE = 8;
export const HISTORY_CAP = 30;

export const DAILY_TEST_STORAGE_KEY = "daily-test-history-v1";
export const CHALLENGE_101_STORAGE_KEY = "challenge-101-history-v1";
export const STRENGTH_STORAGE_KEY = "strength-attempts-v1";

/** Centipawn loss that still earns a full score; each point costs 10 cp. */
export const CP_LOSS_PER_POINT = 10;

export const TACTICS_FILES = [
  "Different themes_0.fns",
  "Different themes_1.fns",
  "Different themes_2.fns",
  "Different themes_3.fns",
  "Different themes_4.fns",
  "Pin_0.fns",
  "Pin_1.fns",
  "Decoy_0.fns",
  "Deflection_0.fns",
  "Removal_0.fns",
].map((name) => `/training/library/Tactics/Tactics by Uwe Auerswald/${name}`);

export const GAMES_FILE = "/training/games/positions-games.mfn";

// ---------------------------------------------------------------------- types

/** The parts of an engine score this module needs. */
export type ScoreKind = { type: string; value: number };

export type PoolPosition = {
  id: string;
  fen: string;
  solution: string[];
  label: string;
  /** 1 (easiest) to 5 (hardest). */
  difficulty: number;
};

export type DayResult = {
  date: string;
  /** 0-100. */
  score: number;
  avgTimeMs: number;
  positions: number;
};

export type HistoryMap = Record<string, DayResult>;

export type StrengthAttempt = {
  date: string;
  elo: number;
  avgCpLoss: number;
  /** Fraction of positions solved within the cp-loss threshold, 0-1. */
  solveRate: number;
  positions: number;
};

// ----------------------------------------------------------------------- date

/** Local calendar day, so "today" follows the user's clock and not UTC. */
export function dateKey(date: Date = new Date()): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

// ------------------------------------------------------------------------ rng

/** FNV-1a: a stable seed for a text label such as a date. */
export function hashString(text: string): number {
  let hash = 2166136261;
  for (let i = 0; i < text.length; i++) {
    hash ^= text.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return hash >>> 0;
}

/** Mulberry32: small deterministic generator, same output for the same seed. */
export function seededRng(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function seededShuffle<T>(items: readonly T[], rng: () => number): T[] {
  const out = [...items];
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(rng() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

function pickSeeded<T>(items: readonly T[], count: number, key: string): T[] {
  return seededShuffle(items, seededRng(hashString(key))).slice(0, Math.max(0, count));
}

// ------------------------------------------------------------------ selection

export function pickDailyPositions(
  pool: readonly PoolPosition[],
  key: string = dateKey(),
  count = DAILY_TEST_COUNT,
): PoolPosition[] {
  return pickSeeded(pool, count, `daily:${key}`);
}

export function pickChallengePositions(
  pool: readonly PoolPosition[],
  key: string = dateKey(),
  count = CHALLENGE_101_COUNT,
): PoolPosition[] {
  return pickSeeded(pool, count, `challenge:${key}`);
}

/** FEN after `ply` moves of a game, or null when the line is not legal. */
export function positionAtPly(moves: readonly string[], ply: number): string | null {
  const pos = Chess.default();
  for (let i = 0; i < ply && i < moves.length; i++) {
    const move = parseUci(moves[i]);
    if (!move || !pos.isLegal(move)) return null;
    pos.play(move);
  }
  return makeFen(pos.toSetup());
}

/**
 * Random middlegame positions from the game collection, one per game.
 * Games shorter than the sampled ply are skipped.
 */
export function pickStrengthPositions(
  games: readonly Pick<GameRecord, "moves">[],
  key: string,
  count = STRENGTH_SAMPLE_SIZE,
): { id: string; fen: string }[] {
  const rng = seededRng(hashString(`strength:${key}`));
  const out: { id: string; fen: string }[] = [];
  const seen = new Set<string>();
  for (const game of seededShuffle(games, rng)) {
    if (out.length >= count) break;
    const last = Math.min(game.moves.length - 1, 100);
    if (last < 10) continue;
    const ply = 10 + Math.floor(rng() * (last - 10 + 1));
    const fen = positionAtPly(game.moves, ply);
    if (!fen || seen.has(fen)) continue;
    seen.add(fen);
    out.push({ id: `strength-${out.length}`, fen });
  }
  return out;
}

/** A short game for the miniature card, or null when the collection has none. */
export function pickMiniature(
  games: readonly GameRecord[],
  key: string = dateKey(),
): GameRecord | null {
  const short = games.filter((game) => game.moves.length >= 10 && game.moves.length <= 50);
  if (short.length === 0) return null;
  return short[hashString(`miniature:${key}`) % short.length];
}

// ----------------------------------------------------------------- difficulty

/** Star rating in the label, plus mate depth and line length as proxies. */
export function difficultyFromLabel(label: string, solutionLength = 0): number {
  const stars = label.match(/Difficulty\s*(\*+)/i);
  const mate = label.match(/mate in\s*(\d+)/i);
  const starValue = stars ? stars[1].length : 1;
  const mateValue = mate ? Math.min(3, Number(mate[1]) - 1) : 0;
  const lengthValue = Math.min(2, Math.floor(solutionLength / 4));
  return Math.max(1, Math.min(5, starValue + mateValue + lengthValue));
}

/** Points a solved position is worth; harder positions pay more. */
export function challengePoints(difficulty: number): number {
  return Math.max(1, Math.min(5, Math.round(difficulty))) * 10;
}

/** Day total as a percentage of the points that were on offer. */
export function challengeDayScore(earned: number, possible: number): number {
  if (possible <= 0) return 0;
  return Math.max(0, Math.min(100, Math.round((earned / possible) * 100)));
}

// -------------------------------------------------------------------- scoring

export const CP_CEILING = 1000;

const clamp = (value: number, min: number, max: number) => Math.min(Math.max(value, min), max);

/**
 * Engine score in centipawns from `color`'s point of view.
 * Mate scores become the ceiling with the matching sign.
 */
export function scoreToCentipawns(score: ScoreKind, color: "white" | "black"): number {
  let cp = score.value;
  if (color === "black") cp = -cp;
  if (score.type === "mate") cp = CP_CEILING * Math.sign(cp || 1);
  return clamp(cp, -CP_CEILING, CP_CEILING);
}

/** Both arguments are centipawns for the player who moved. */
export function centipawnLoss(bestCp: number, playedCp: number): number {
  return Math.max(0, Math.round(bestCp - playedCp));
}

/** Per-position deduction: 100 for the best move, falling 1 point per 10 cp. */
export function positionScore(cpLoss: number): number {
  return clamp(Math.round(100 - Math.max(0, cpLoss) / CP_LOSS_PER_POINT), 0, 100);
}

export function averageScore(scores: readonly number[]): number {
  if (scores.length === 0) return 0;
  return Math.round(scores.reduce((sum, value) => sum + value, 0) / scores.length);
}

export function averageTime(timesMs: readonly number[]): number {
  if (timesMs.length === 0) return 0;
  return Math.round(timesMs.reduce((sum, value) => sum + value, 0) / timesMs.length);
}

// ----------------------------------------------------------------- strength

/** A move within this loss counts as solved for the strength estimate. */
export const SOLVE_CP_LOSS = 100;

/**
 * Maps average centipawn loss and solve rate to an Elo estimate.
 *
 *   elo = 1000 + 1000 * solveRate - 1.2 * avgCpLoss
 *
 * clamped to 400..2800. It rises with the solve rate and falls with the loss,
 * so better play can only give a higher estimate.
 */
export function estimateElo(avgCpLoss: number, solveRate: number): number {
  const loss = Math.max(0, avgCpLoss);
  const rate = clamp(solveRate, 0, 1);
  return clamp(Math.round(1000 + 1000 * rate - 1.2 * loss), 400, 2800);
}

export function solveRate(losses: readonly number[]): number {
  if (losses.length === 0) return 0;
  return losses.filter((loss) => loss <= SOLVE_CP_LOSS).length / losses.length;
}

// ------------------------------------------------------------------- history

/** Adds a day result and keeps only the `cap` most recent days. */
export function recordHistory(
  history: HistoryMap,
  result: DayResult,
  cap = HISTORY_CAP,
): HistoryMap {
  const merged = { ...history, [result.date]: result };
  const kept = Object.keys(merged).sort().reverse().slice(0, Math.max(1, cap));
  const out: HistoryMap = {};
  for (const key of kept) out[key] = merged[key];
  return out;
}

/** Newest first. */
export function historyEntries(history: HistoryMap): DayResult[] {
  return Object.values(history).sort((a, b) => b.date.localeCompare(a.date));
}

export function recordStrengthAttempt(
  attempts: readonly StrengthAttempt[],
  attempt: StrengthAttempt,
  cap = HISTORY_CAP,
): StrengthAttempt[] {
  return [attempt, ...attempts].slice(0, Math.max(1, cap));
}

// -------------------------------------------------------------------- loading

const textCache = new Map<string, Promise<string>>();

function fetchText(url: string): Promise<string> {
  const cached = textCache.get(url);
  if (cached) return cached;
  const request = fetch(encodeURI(url)).then((response) => {
    if (!response.ok) throw new Error(`${response.status} ${url}`);
    return response.text();
  });
  textCache.set(url, request);
  request.catch(() => textCache.delete(url));
  return request;
}

/** `.fns` text -> playable positions with their UCI solutions. */
export function poolFromFnsText(text: string, source: string): PoolPosition[] {
  const pool: PoolPosition[] = [];
  parseFns(text).forEach((entry, index) => {
    if (!positionFromFen(entry.fen)[0]) return;
    const solution = solutionToUci(entry.fen, entry.solution);
    if (solution.length === 0) return;
    pool.push({
      id: `${source}#${index}`,
      fen: entry.fen,
      solution,
      label: entry.label,
      difficulty: difficultyFromLabel(entry.label, solution.length),
    });
  });
  return pool;
}

let tacticsCache: Promise<PoolPosition[]> | null = null;

/** Loads the bundled tactics once per session. */
export function loadTacticsPool(): Promise<PoolPosition[]> {
  if (tacticsCache) return tacticsCache;
  const request = Promise.all(TACTICS_FILES.map(fetchText)).then((texts) =>
    texts.flatMap((text, index) => poolFromFnsText(text, TACTICS_FILES[index])),
  );
  tacticsCache = request;
  request.catch(() => {
    tacticsCache = null;
  });
  return request;
}

let gamesCache: Promise<GameRecord[]> | null = null;

/** Loads the bundled game collection once per session. */
export function loadGames(): Promise<GameRecord[]> {
  if (gamesCache) return gamesCache;
  const request = fetchText(GAMES_FILE).then(parseGamesMfn);
  gamesCache = request;
  request.catch(() => {
    gamesCache = null;
  });
  return request;
}
