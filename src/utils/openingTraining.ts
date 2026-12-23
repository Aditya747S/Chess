import { atom } from "jotai";
import openingTrainingData from "@/data/openingTraining.json";

/** How the training opponent picks its reply. `line` keeps the old main-line behavior. */
export type OpponentMode = "line" | "uniform" | "proportional" | "top";

/** A continuation from the book and how many bundled lines play it. */
export type BookCandidate = { san: string; weight: number };

export type OpeningTrainingOptions = {
  /** null = the whole bundled book; otherwise a family name to draw lines from. */
  bookId: string | null;
  opponentMode: OpponentMode;
  strictTopMove: boolean;
  mandatoryPlies: number;
};

export const DEFAULT_OPENING_TRAINING_OPTIONS: OpeningTrainingOptions = {
  bookId: null,
  opponentMode: "line",
  strictTopMove: false,
  mandatoryPlies: 0,
};

/**
 * Options chosen in the start dialog. The session atom owns them once a session
 * starts; this atom is only what the controller copies in for a fresh session.
 */
export const openingTrainingOptionsAtom = atom<OpeningTrainingOptions>(
  DEFAULT_OPENING_TRAINING_OPTIONS,
);

export type OpeningBookEntry = { pgn: string; family?: string };

export function tokenizePgn(pgn: string): string[] {
  return pgn.split(/\s+/).filter((token) => token && !/^\d+\.+$/.test(token));
}

/** Weighted continuations after `playedSans`, most popular first. */
export function bookCandidates(
  entries: readonly OpeningBookEntry[],
  playedSans: readonly string[],
  bookId: string | null = null,
): BookCandidate[] {
  const counts = new Map<string, number>();
  for (const entry of entries) {
    if (bookId && entry.family !== bookId) continue;
    const tokens = tokenizePgn(entry.pgn);
    if (tokens.length <= playedSans.length) continue;
    let matches = true;
    for (let i = 0; i < playedSans.length; i++) {
      if (tokens[i] !== playedSans[i]) {
        matches = false;
        break;
      }
    }
    if (!matches) continue;
    const san = tokens[playedSans.length];
    counts.set(san, (counts.get(san) ?? 0) + 1);
  }
  return [...counts.entries()]
    .map(([san, weight]) => ({ san, weight }))
    .sort((a, b) => b.weight - a.weight || a.san.localeCompare(b.san));
}

/** The most popular continuation; ties break on SAN so it is deterministic. */
export function topBookMove(candidates: readonly BookCandidate[]): string | null {
  let best: BookCandidate | null = null;
  for (const candidate of candidates) {
    if (
      !best ||
      candidate.weight > best.weight ||
      (candidate.weight === best.weight && candidate.san.localeCompare(best.san) < 0)
    ) {
      best = candidate;
    }
  }
  return best?.san ?? null;
}

function clampRoll(value: number): number {
  if (!Number.isFinite(value) || value <= 0) return 0;
  return value >= 1 ? 0.999999999 : value;
}

/**
 * Pick the opponent's next move. `rng` must return a number in [0, 1) and is
 * injected so the choice can be tested.
 */
export function chooseBookMove(
  candidates: readonly BookCandidate[],
  mode: "uniform" | "proportional" | "top",
  rng: () => number,
): string | null {
  if (candidates.length === 0) return null;
  if (mode === "top") return topBookMove(candidates);

  if (mode === "uniform") {
    const index = Math.floor(clampRoll(rng()) * candidates.length);
    return candidates[Math.min(index, candidates.length - 1)].san;
  }

  const weighted = candidates.filter((candidate) => candidate.weight > 0);
  const pool = weighted.length > 0 ? weighted : candidates;
  const total = pool.reduce((sum, candidate) => sum + candidate.weight, 0);
  if (total <= 0) {
    const index = Math.floor(clampRoll(rng()) * pool.length);
    return pool[Math.min(index, pool.length - 1)].san;
  }

  let roll = clampRoll(rng()) * total;
  for (const candidate of pool) {
    roll -= candidate.weight;
    if (roll < 0) return candidate.san;
  }
  return pool[pool.length - 1].san;
}

/** Strict mode: the played move must be the most popular book continuation. */
export function isStrictMoveAcceptable(
  playedSan: string,
  candidates: readonly BookCandidate[],
  fallbackSan: string | null = null,
): boolean {
  const top = topBookMove(candidates) ?? fallbackSan;
  return top === null || playedSan === top;
}

export const OPENING_TRAINING_BOOK = openingTrainingData as OpeningBookEntry[];
