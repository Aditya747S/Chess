/**
 * Rating flavours for rated games.
 *
 * Each flavour (Lichess, FIDE, FICS) keeps its own Elo profile, so a
 * casual online rating never mixes with an over-the-board estimate. The maths is
 * plain Elo: a K-factor that shrinks with experience and the standard expected
 * score against the opponent's target Elo.
 */

import { engineSupportsVariant, type Engine, type LocalEngine } from "./engines";

export const ELO_FLAVOURS_KEY = "elo-flavours";
export const ELO_RANGES_KEY = "elo-flavour-ranges";
export const ELO_FLAVOURS_VERSION = 1;

/** Older entries are dropped; the profile summary keeps the full rating. */
export const HISTORY_LIMIT = 100;
export const DEFAULT_START_RATING = 1200;
/** Lucas Chess floors a rating at 0 after every game. */
export const MIN_RATING = 0;
export const MAX_RATING = 4000;

/** The platforms Lucas Chess keeps separate Elo ratings for. */
export const FLAVOURS = [
  { id: "lichess", label: "Lichess" },
  { id: "fide", label: "FIDE" },
  { id: "fics", label: "FICS" },
] as const;

export type EloFlavour = (typeof FLAVOURS)[number]["id"];
export type EloResult = "win" | "draw" | "loss";

export function isEloFlavour(value: unknown): value is EloFlavour {
  return FLAVOURS.some((flavour) => flavour.id === value);
}

export interface EloHistoryEntry {
  /** ISO timestamp of the finished game. */
  date: string;
  /** Rating after the game. */
  rating: number;
  /** Rating change of this game. */
  delta: number;
  opponentElo: number;
  result: EloResult;
}

export interface EloProfile {
  rating: number;
  games: number;
  peak: number;
  history: EloHistoryEntry[];
}

export interface EloFlavoursState {
  version: typeof ELO_FLAVOURS_VERSION;
  profiles: Record<EloFlavour, EloProfile>;
}

export interface RatingBand {
  min: number;
  max: number;
  label: string;
}

export interface FlavourPool {
  min: number;
  max: number;
  step: number;
  /** Starting rating for a fresh profile. */
  seed: number;
  bands: readonly RatingBand[];
}

const POOLS: Record<EloFlavour, FlavourPool> = {
  lichess: {
    // Same level bounds as Lucas Chess: lichesselo levels 8-26.
    min: 800,
    max: 2699,
    step: 1,
    seed: 1600,
    bands: [
      { min: 800, max: 1199, label: "Beginner" },
      { min: 1200, max: 1599, label: "Intermediate" },
      { min: 1600, max: 1999, label: "Advanced" },
      { min: 2000, max: 2299, label: "Expert" },
      { min: 2300, max: 2699, label: "Master" },
    ],
  },
  fide: {
    // Same level bounds as Lucas Chess: fideelo levels 10-28.
    min: 1000,
    max: 2899,
    step: 1,
    seed: 1600,
    bands: [
      { min: 1000, max: 1199, label: "Beginner" },
      { min: 1200, max: 1599, label: "Club" },
      { min: 1600, max: 1999, label: "Advanced" },
      { min: 2000, max: 2199, label: "Candidate Master" },
      { min: 2200, max: 2399, label: "Master" },
      { min: 2400, max: 2499, label: "International Master" },
      { min: 2500, max: 2899, label: "Grandmaster" },
    ],
  },
  fics: {
    // Same level bounds as Lucas Chess: ficselo levels 9-27.
    min: 900,
    max: 2799,
    step: 1,
    seed: 1200,
    bands: [
      { min: 900, max: 1199, label: "Beginner" },
      { min: 1200, max: 1599, label: "Intermediate" },
      { min: 1600, max: 1999, label: "Advanced" },
      { min: 2000, max: 2199, label: "Expert" },
      { min: 2200, max: 2399, label: "Master" },
      { min: 2400, max: 2499, label: "International Master" },
      { min: 2500, max: 2799, label: "Grandmaster" },
    ],
  },
};

export function flavourPool(flavour: EloFlavour): FlavourPool {
  return POOLS[flavour];
}

export function flavourLabel(flavour: EloFlavour): string {
  return FLAVOURS.find((entry) => entry.id === flavour)?.label ?? flavour;
}

export function flavourBand(flavour: EloFlavour, elo: number): RatingBand {
  const pool = flavourPool(flavour);
  const value = clampToPool(elo, flavour);
  return pool.bands.find((band) => value >= band.min && value <= band.max) ?? pool.bands[0];
}

/** Keep a target Elo inside the flavour's pool. */
export function clampToPool(elo: number, flavour: EloFlavour): number {
  const pool = flavourPool(flavour);
  const value = Number.isFinite(elo) ? elo : pool.seed;
  return Math.min(pool.max, Math.max(pool.min, Math.round(value)));
}

export interface EloRange {
  min: number;
  max: number;
}

export type EloRanges = Record<EloFlavour, EloRange>;

/** A range is usable only when both bounds are finite and ordered. */
export function isValidRange(range: EloRange): boolean {
  return Number.isFinite(range.min) && Number.isFinite(range.max) && range.min <= range.max;
}

function snapToStep(value: number, step: number): number {
  return Math.round(value / step) * step;
}

/**
 * Clamps a selected range into the flavour's pool and onto its step grid.
 * An inverted range is a caller bug, so it is rejected rather than reordered.
 */
export function clampRange(range: EloRange, flavour: EloFlavour): EloRange {
  if (!isValidRange(range)) throw new RangeError("Elo range min must not exceed max");
  const pool = flavourPool(flavour);
  const snap = (value: number) =>
    Math.min(pool.max, Math.max(pool.min, snapToStep(Math.round(value), pool.step)));
  const min = snap(range.min);
  const max = snap(range.max);
  return { min: Math.min(min, max), max: Math.max(min, max) };
}

/** Default range around the pool seed, used until the user picks one. */
export function defaultRange(flavour: EloFlavour): EloRange {
  const pool = flavourPool(flavour);
  return clampRange({ min: pool.seed - 200, max: pool.seed + 200 }, flavour);
}

/**
 * 100-point opponent bands inside a flavour's pool, as Lucas Chess lists them
 * (1500-1599, 1600-1699, ...). Only complete bands are returned.
 */
export function hundredBands(flavour: EloFlavour): EloRange[] {
  const pool = flavourPool(flavour);
  const bands: EloRange[] = [];
  for (let start = Math.ceil(pool.min / 100) * 100; start + 99 <= pool.max; start += 100) {
    bands.push({ min: start, max: start + 99 });
  }
  return bands;
}

/**
 * Bands Lucas offers for a platform: only those within 400 points of your
 * current Elo, clamped to the platform's level bounds (haz_submenu_ffl).
 */
export function opponentBands(flavour: EloFlavour, rating: number): EloRange[] {
  const pool = flavourPool(flavour);
  const levelMin = Math.ceil(pool.min / 100) * 100;
  const levelMax = Math.floor(pool.max / 100) * 100;
  const elo = Math.round(rating);
  let minElo: number;
  let maxElo: number;
  if (elo < levelMin) {
    minElo = levelMin;
    maxElo = Math.max(elo + 400, levelMin + 99);
  } else if (elo > levelMax) {
    maxElo = levelMax + 99;
    minElo = Math.min(elo - 400, levelMax);
  } else {
    minElo = Math.max(elo - 400, levelMin);
    maxElo = Math.min(elo + 400, levelMax);
  }
  if (minElo > maxElo) [minElo, maxElo] = [maxElo, minElo];
  return hundredBands(flavour).filter((band) => band.min >= minElo && band.max <= maxElo);
}

export function defaultRanges(): EloRanges {
  const ranges = {} as EloRanges;
  for (const flavour of FLAVOURS) ranges[flavour.id] = defaultRange(flavour.id);
  return ranges;
}

/** A target inside the range. Pass a seeded rng for a reproducible opponent. */
export function pickTarget(range: EloRange, rng: () => number = Math.random): number {
  if (!isValidRange(range)) throw new RangeError("Elo range min must not exceed max");
  const t = Math.min(1, Math.max(0, rng()));
  const value = Math.round(range.min + t * (range.max - range.min));
  return Math.min(range.max, Math.max(range.min, value));
}

/** The player-matched opponent, kept inside the selected range. */
export function recommendedOpponentInRange(
  profile: EloProfile,
  flavour: EloFlavour,
  range: EloRange,
): number {
  const { min, max } = clampRange(range, flavour);
  return Math.min(max, Math.max(min, recommendedOpponent(profile, flavour)));
}

/** "1500-1800 (Lichess)" for badges and the ribbon. */
export function formatRangeLabel(range: EloRange, flavour: EloFlavour): string {
  return `${Math.round(range.min)}-${Math.round(range.max)} (${flavourLabel(flavour)})`;
}

/** Validates persisted ranges; bad or inverted entries fall back per flavour. */
export function parseEloRanges(raw: unknown): EloRanges {
  const ranges = defaultRanges();
  if (!raw || typeof raw !== "object") return ranges;
  const value = raw as Record<string, unknown>;
  for (const flavour of FLAVOURS) {
    const entry = value[flavour.id];
    if (!entry || typeof entry !== "object") continue;
    const range = entry as Partial<EloRange>;
    if (typeof range.min !== "number" || typeof range.max !== "number") continue;
    if (!isValidRange({ min: range.min, max: range.max })) continue;
    ranges[flavour.id] = clampRange({ min: range.min, max: range.max }, flavour.id);
  }
  return ranges;
}

export function emptyEloProfile(seed: number = DEFAULT_START_RATING): EloProfile {
  const rating = Math.min(MAX_RATING, Math.max(MIN_RATING, Math.round(seed)));
  return { rating, games: 0, peak: rating, history: [] };
}

export function emptyEloFlavours(): EloFlavoursState {
  const profiles = {} as Record<EloFlavour, EloProfile>;
  for (const flavour of FLAVOURS) {
    profiles[flavour.id] = emptyEloProfile(flavourPool(flavour.id).seed);
  }
  return { version: ELO_FLAVOURS_VERSION, profiles };
}

/**
 * Lucas Chess' FIDE K-factor: it depends on your rating, and on the opponent
 * only once you are past 2100.
 */
export function kFactor(rating: number, opponentElo: number): number {
  if (rating <= 1200) return 40;
  if (rating <= 2100) return 32;
  if (opponentElo < 2400) return 24;
  return 16;
}

/** Standard Elo expectation of the player against an opponent. */
export function expectedScore(rating: number, opponentElo: number): number {
  return 1 / (1 + 10 ** ((opponentElo - rating) / 400));
}

export function resultFromScore(score: number): EloResult {
  if (score >= 1) return "win";
  if (score <= 0) return "loss";
  return "draw";
}

/** Rating change for a result (win 1, draw 0.5, loss 0) without mutating the profile. */
export function ratingDelta(profile: EloProfile, opponentElo: number, score: number): number {
  const clamped = Math.min(1, Math.max(0, score));
  // Lucas truncates the change toward zero, so a loss and a win are symmetric.
  return Math.trunc(
    kFactor(profile.rating, opponentElo) *
      (clamped - expectedScore(profile.rating, opponentElo)),
  );
}

/** Applies one finished game and appends it to the capped history. */
export function updateRating(
  profile: EloProfile,
  opponentElo: number,
  score: number,
  date: string = new Date().toISOString(),
): EloProfile {
  const clamped = Math.min(1, Math.max(0, score));
  const delta = ratingDelta(profile, opponentElo, clamped);
  const rating = Math.min(MAX_RATING, Math.max(MIN_RATING, profile.rating + delta));
  const entry: EloHistoryEntry = {
    date,
    rating,
    delta: rating - profile.rating,
    opponentElo: Math.round(opponentElo),
    result: resultFromScore(clamped),
  };
  return {
    rating,
    games: profile.games + 1,
    peak: Math.max(profile.peak, rating),
    history: [...profile.history, entry].slice(-HISTORY_LIMIT),
  };
}

/** An opponent near the player's own rating, inside the flavour's pool. */
export function recommendedOpponent(profile: EloProfile, flavour: EloFlavour): number {
  const pool = flavourPool(flavour);
  const rounded = Math.round(profile.rating / pool.step) * pool.step;
  return clampToPool(rounded, flavour);
}

export function formatRating(rating: number): string {
  return String(Math.round(rating));
}

export function formatDelta(delta: number): string {
  const value = Math.round(delta);
  return value > 0 ? `+${value}` : String(value);
}

/** Expected score as a whole percentage, for the pre-game preview. */
export function formatExpectedScore(score: number): string {
  const clamped = Math.min(1, Math.max(0, score));
  return `${Math.round(clamped * 100)}%`;
}

function parseHistoryEntry(raw: unknown): EloHistoryEntry | null {
  if (!raw || typeof raw !== "object") return null;
  const entry = raw as Partial<EloHistoryEntry>;
  if (typeof entry.rating !== "number" || !Number.isFinite(entry.rating)) return null;
  if (typeof entry.delta !== "number" || !Number.isFinite(entry.delta)) return null;
  if (typeof entry.opponentElo !== "number" || !Number.isFinite(entry.opponentElo)) return null;
  const result: EloResult =
    entry.result === "win" || entry.result === "loss" ? entry.result : "draw";
  return {
    date: typeof entry.date === "string" ? entry.date : "",
    rating: Math.round(entry.rating),
    delta: Math.round(entry.delta),
    opponentElo: Math.round(entry.opponentElo),
    result,
  };
}

function finiteNumber(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function parseProfile(raw: unknown, flavour: EloFlavour): EloProfile {
  const pool = flavourPool(flavour);
  if (!raw || typeof raw !== "object") return emptyEloProfile(pool.seed);
  const value = raw as Partial<EloProfile>;
  const rating = Math.min(
    MAX_RATING,
    Math.max(MIN_RATING, Math.round(finiteNumber(value.rating, pool.seed))),
  );
  const games = Math.max(0, Math.floor(finiteNumber(value.games, 0)));
  const peak = Math.max(rating, Math.round(finiteNumber(value.peak, rating)));
  const history = Array.isArray(value.history)
    ? value.history
        .map(parseHistoryEntry)
        .filter((entry): entry is EloHistoryEntry => entry !== null)
        .slice(-HISTORY_LIMIT)
    : [];
  return { rating, games, peak, history };
}

/** Validates persisted data; unknown versions or malformed profiles fall back to defaults. */
export function parseEloFlavours(raw: unknown): EloFlavoursState {
  if (!raw || typeof raw !== "object") return emptyEloFlavours();
  const value = raw as { version?: unknown; profiles?: unknown };
  if (value.version !== ELO_FLAVOURS_VERSION) return emptyEloFlavours();

  const base = emptyEloFlavours();
  if (!value.profiles || typeof value.profiles !== "object") return base;

  const rawProfiles = value.profiles as Record<string, unknown>;
  const profiles = {} as Record<EloFlavour, EloProfile>;
  // Only known flavours are read, and each one falls back on its own.
  for (const flavour of FLAVOURS) {
    profiles[flavour.id] = parseProfile(rawProfiles[flavour.id], flavour.id);
  }
  return { version: ELO_FLAVOURS_VERSION, profiles };
}

export interface EloFlavoursStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export function loadEloFlavours(storage: EloFlavoursStorage): EloFlavoursState {
  try {
    const raw = storage.getItem(ELO_FLAVOURS_KEY);
    return raw ? parseEloFlavours(JSON.parse(raw)) : emptyEloFlavours();
  } catch {
    return emptyEloFlavours();
  }
}

export function saveEloFlavours(storage: EloFlavoursStorage, state: EloFlavoursState): void {
  storage.setItem(ELO_FLAVOURS_KEY, JSON.stringify(state));
}

/** Clears persisted profiles (when a storage is given) and returns the defaults. */
export function resetEloFlavours(storage?: EloFlavoursStorage): EloFlavoursState {
  storage?.removeItem(ELO_FLAVOURS_KEY);
  return emptyEloFlavours();
}

/**
 * Local engines that can play `variant`, loaded ones first. Remote engines and
 * engines without variant support never appear, so Elo play is only offered
 * when a compatible local engine actually exists.
 */
export function eloOpponentEngines(
  engines: readonly Engine[],
  variant?: string | null,
): LocalEngine[] {
  return engines
    .filter(
      (engine): engine is LocalEngine =>
        engine.type === "local" && engineSupportsVariant(engine, variant),
    )
    .sort((a, b) => Number(Boolean(b.loaded)) - Number(Boolean(a.loaded)));
}
