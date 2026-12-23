import type { Color } from "chessops";

/** Engine score as reported by UCI: always from the side to move. */
export interface EngineScore {
  type: "cp" | "mate";
  value: number;
}

export interface ResistanceConfig {
  /** The user fails while the evaluation stays below this (user POV). */
  thresholdCp: number;
  /** Consecutive plies below the threshold that break the resistance. */
  strikeLimit: number;
  /** Survival target for a long game. */
  targetPlies: number;
}

export const DEFAULT_RESISTANCE_CONFIG: ResistanceConfig = {
  thresholdCp: -100,
  strikeLimit: 3,
  targetPlies: 60,
};

/** Mate scores are folded onto this sentinel so they compare like centipawns. */
export const MATE_CP = 10000;

export interface ResistanceState {
  currentCp: number | null;
  minCp: number | null;
  strikes: number;
  plies: number;
  longestPlies: number;
  failed: boolean;
  won: boolean;
  /** Last ply that was counted, so repeated engine updates cannot double-count. */
  lastPly: number;
}

export function createResistanceState(bestPlies = 0): ResistanceState {
  return {
    currentCp: null,
    minCp: null,
    strikes: 0,
    plies: 0,
    longestPlies: bestPlies,
    failed: false,
    won: false,
    lastPly: -1,
  };
}

/** Flip an engine score from the mover's side to the user's point of view. */
export function normalizeScoreToUser(score: EngineScore, mover: Color, user: Color): EngineScore {
  const sign = mover === user ? 1 : -1;
  return { type: score.type, value: score.value * sign };
}

/** Convert a normalized score to centipawns (mate becomes a signed sentinel). */
export function scoreToCp(score: EngineScore): number {
  if (score.type === "mate") {
    return score.value === 0 ? 0 : Math.sign(score.value) * MATE_CP;
  }
  return Math.max(-MATE_CP, Math.min(MATE_CP, score.value));
}

/**
 * Fold one evaluation into the resistance run. `scoreCp` is already from the
 * user's point of view; `null` means no evaluation is available yet.
 */
export function evaluateResistance(
  state: ResistanceState,
  scoreCp: number | null,
  ply: number,
  config: ResistanceConfig = DEFAULT_RESISTANCE_CONFIG,
): ResistanceState {
  if (state.failed || state.won) return state;
  if (scoreCp === null || !Number.isFinite(scoreCp)) return state;
  if (ply < state.lastPly) return state;

  const minCp = state.minCp === null ? scoreCp : Math.min(state.minCp, scoreCp);

  // Several engine updates can describe the same position; keep the latest
  // eval but count the ply (and its strike) only once.
  if (ply === state.lastPly) return { ...state, currentCp: scoreCp, minCp };

  const strikes = scoreCp < config.thresholdCp ? state.strikes + 1 : 0;
  const plies = state.plies + 1;
  const failed = strikes >= config.strikeLimit;
  const won = !failed && plies >= config.targetPlies;

  return {
    currentCp: scoreCp,
    minCp,
    strikes,
    plies,
    longestPlies: Math.max(state.longestPlies, plies),
    failed,
    won,
    lastPly: ply,
  };
}

export function formatResistanceScore(cp: number | null): string {
  if (cp === null) return "-";
  if (Math.abs(cp) >= MATE_CP) return cp > 0 ? "M+" : "M-";
  const pawns = cp / 100;
  return `${pawns >= 0 ? "+" : "-"}${Math.abs(pawns).toFixed(2)}`;
}

/** Compact one-line summary for logs and the UI. */
export function formatResistanceSummary(
  state: ResistanceState,
  config: ResistanceConfig = DEFAULT_RESISTANCE_CONFIG,
): string {
  const status = state.failed ? "failed" : state.won ? "survived" : "running";
  const current = formatResistanceScore(state.currentCp);
  const min = formatResistanceScore(state.minCp);
  return `${status} ${current} (min ${min}) ${state.strikes}/${config.strikeLimit} strikes ${state.plies}/${config.targetPlies} plies`;
}
