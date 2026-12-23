/**
 * Mate course progress and line helpers.
 *
 * The course is built from the `[M3]`..`[M7]` sections of the shipped
 * `endingsM.ini` catalog plus the shipped `Mate in 8`/`Mate in 9` tactic
 * collections. Each level is played in blocks of ten positions; a block passes
 * only with zero errors and a non-zero elapsed time, and a level unlocks only
 * when every block of the previous level has passed.
 */

import { makeUci, parseUci, type Move } from "chessops";
import { makeSan } from "chessops/san";
import { positionFromFen } from "./chessops";
import { solutionToUci } from "./pathTo2000";
import { parseFns, type IniEndingEntry } from "./trainingFormats";

export const MATE_SECTION_IDS = ["M3", "M4", "M5", "M6", "M7", "M8", "M9"] as const;
export const MATE_BLOCK_SIZE = 10;
export const MATE_COURSE_STORAGE_KEY = "mate-course-progress-v1";

export interface MateLevel {
  id: string;
  positions: IniEndingEntry[];
  blocks: IniEndingEntry[][];
}

export interface MateBlockProgress {
  passed: boolean;
  errors: number;
  bestTimeMs: number | null;
}

export interface MateCourseProgress {
  version: 1;
  blocks: Record<string, MateBlockProgress[]>;
}

export interface MateLineStep {
  move: Move;
  uci: string;
  san: string;
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** Groups catalog entries into mate levels and their ten-position blocks. */
export function buildMateLevels(entries: IniEndingEntry[]): MateLevel[] {
  const levels: MateLevel[] = [];
  for (const id of MATE_SECTION_IDS) {
    const positions = entries.filter((entry) => entry.section === id);
    if (positions.length === 0) continue;
    const blocks: IniEndingEntry[][] = [];
    for (let i = 0; i < positions.length; i += MATE_BLOCK_SIZE) {
      blocks.push(positions.slice(i, i + MATE_BLOCK_SIZE));
    }
    levels.push({ id, positions, blocks });
  }
  return levels;
}

/**
 * Converts a shipped mate `.fns` collection into course entries. The PGN line
 * becomes a plain UCI move list, the shape the course runner already plays.
 */
export function mateEntriesFromFns(text: string, section: string): IniEndingEntry[] {
  const entries: IniEndingEntry[] = [];
  for (const entry of parseFns(text)) {
    const moves = solutionToUci(entry.fen, entry.solution);
    if (moves.length === 0) continue;
    entries.push({ section, fen: entry.fen, label: entry.label, moves });
  }
  return entries;
}

/**
 * Replays a solution line. Tokens may hold alternatives joined by `-`
 * (for example `d7d8q-d7d8r`), so the first legal alternative is used.
 */
export function buildMateLine(entry: IniEndingEntry): MateLineStep[] {
  const [pos] = positionFromFen(entry.fen);
  if (!pos) return [];
  const steps: MateLineStep[] = [];
  for (const token of entry.moves) {
    for (const alternative of token.split("-")) {
      const move = parseUci(alternative);
      if (move && pos.isLegal(move)) {
        steps.push({ move, uci: makeUci(move), san: makeSan(pos, move) });
        pos.play(move);
        break;
      }
    }
  }
  return steps;
}

/** Human-readable solution line (SAN) for the Help button. */
export function formatMateLine(entry: IniEndingEntry): string {
  return buildMateLine(entry)
    .map((step) => step.san)
    .join(" ");
}

export function emptyMateCourseProgress(levels: MateLevel[]): MateCourseProgress {
  const blocks: Record<string, MateBlockProgress[]> = {};
  for (const level of levels) {
    blocks[level.id] = level.blocks.map(() => ({
      passed: false,
      errors: 0,
      bestTimeMs: null,
    }));
  }
  return { version: 1, blocks };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

/** Keeps valid saved fields and drops entries that no longer exist. */
export function normalizeMateCourseProgress(
  levels: MateLevel[],
  saved: unknown,
): MateCourseProgress {
  const progress = emptyMateCourseProgress(levels);
  if (!isRecord(saved) || !isRecord(saved.blocks)) return progress;

  for (const level of levels) {
    const savedBlocks = saved.blocks[level.id];
    if (!Array.isArray(savedBlocks)) continue;
    progress.blocks[level.id] = progress.blocks[level.id].map((block, index) => {
      const raw = savedBlocks[index];
      if (!isRecord(raw)) return block;
      return {
        passed: raw.passed === true,
        errors:
          typeof raw.errors === "number" && Number.isFinite(raw.errors)
            ? Math.max(0, Math.floor(raw.errors))
            : 0,
        bestTimeMs:
          typeof raw.bestTimeMs === "number" && raw.bestTimeMs > 0
            ? Math.floor(raw.bestTimeMs)
            : null,
      };
    });
  }
  return progress;
}

export function isLevelUnlocked(
  progress: MateCourseProgress,
  levels: MateLevel[],
  levelIndex: number,
): boolean {
  if (levelIndex <= 0) return true;
  const previous = levels[levelIndex - 1];
  if (!previous) return false;
  const blocks = progress.blocks[previous.id] ?? [];
  return blocks.length > 0 && blocks.every((block) => block.passed);
}

export function firstUnpassedBlock(progress: MateCourseProgress, levelId: string): number {
  return (progress.blocks[levelId] ?? []).findIndex((block) => !block.passed);
}

/** Starts a fresh attempt: the block error count goes back to zero. */
export function beginMateBlock(
  progress: MateCourseProgress,
  levelId: string,
  blockIndex: number,
): MateCourseProgress {
  return updateBlock(progress, levelId, blockIndex, (block) => ({ ...block, errors: 0 }));
}

export function recordMateError(
  progress: MateCourseProgress,
  levelId: string,
  blockIndex: number,
): MateCourseProgress {
  return updateBlock(progress, levelId, blockIndex, (block) => ({
    ...block,
    errors: block.errors + 1,
  }));
}

export function completeMateBlock(
  progress: MateCourseProgress,
  levelId: string,
  blockIndex: number,
  elapsedMs: number,
): { progress: MateCourseProgress; passed: boolean } {
  const block = progress.blocks[levelId]?.[blockIndex];
  const passed = !!block && block.errors === 0 && elapsedMs > 0;
  const next = updateBlock(progress, levelId, blockIndex, (current) => ({
    passed: current.passed || passed,
    errors: passed ? 0 : current.errors,
    bestTimeMs:
      passed && (current.bestTimeMs === null || elapsedMs < current.bestTimeMs)
        ? elapsedMs
        : current.bestTimeMs,
  }));
  return { progress: next, passed };
}

function updateBlock(
  progress: MateCourseProgress,
  levelId: string,
  blockIndex: number,
  update: (block: MateBlockProgress) => MateBlockProgress,
): MateCourseProgress {
  const blocks = progress.blocks[levelId];
  if (!blocks || !blocks[blockIndex]) return progress;
  const nextBlocks = blocks.slice();
  nextBlocks[blockIndex] = update(blocks[blockIndex]);
  return {
    ...progress,
    blocks: { ...progress.blocks, [levelId]: nextBlocks },
  };
}

export function loadMateCourseProgress(
  storage: StorageLike,
  levels: MateLevel[],
): MateCourseProgress {
  try {
    const raw = storage.getItem(MATE_COURSE_STORAGE_KEY);
    return normalizeMateCourseProgress(levels, raw ? JSON.parse(raw) : null);
  } catch {
    return emptyMateCourseProgress(levels);
  }
}

export function saveMateCourseProgress(storage: StorageLike, progress: MateCourseProgress): void {
  try {
    storage.setItem(MATE_COURSE_STORAGE_KEY, JSON.stringify(progress));
  } catch {
    // Storage can be full or unavailable; the in-memory progress still works.
  }
}
