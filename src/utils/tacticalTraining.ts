export type TacticalDrillMode = "attack" | "defence" | "check" | "mate";

export const TACTICAL_JUMP_SCHEDULE = [3, 5, 9, 17] as const;
export const TACTICAL_REINFORCEMENT_THRESHOLD = 10;
export const TACTICAL_REPETITION_STORAGE_KEY = "tactical-repetition-v1";

export type TacticalRepetitionPhase =
  | "main"
  | "repeat-original"
  | "repeat-random"
  | "reinforcement";

export interface TacticalReinforcement {
  ids: string[];
  cursor: number;
  /** 1-based clean cycle being attempted. */
  cycle: number;
  /** Clean solves completed in the current cycle. */
  clean: number;
}

/**
 * Jump-drill state: the cursor hops through the catalog by 3, 5, 9 and 17,
 * then the catalog is repeated in original order followed by a shuffled pass.
 * Errors rewind the cursor and enough errored positions start a reinforcement
 * cycle that must be solved clean twice.
 */
export interface TacticalRepetitionState {
  version: 1;
  order: string[];
  cursor: number;
  jumpStep: number;
  visited: number[];
  errors: Record<string, number>;
  errored: string[];
  phase: TacticalRepetitionPhase;
  repeatQueue: string[];
  repeatCursor: number;
  reinforcement: TacticalReinforcement | null;
  /** Errored-position count at which the last reinforcement cycle started. */
  reinforcedAt: number;
  seed: number;
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function clampIndex(value: unknown, length: number): number {
  if (typeof value !== "number" || !Number.isFinite(value) || length <= 0) return 0;
  return Math.min(length - 1, Math.max(0, Math.floor(value)));
}

function nextSeed(seed: number): number {
  return (seed * 1664525 + 1013904223) >>> 0;
}

export function shuffleTacticalIds(ids: string[], seed: number): string[] {
  const result = ids.slice();
  let state = seed >>> 0;
  for (let i = result.length - 1; i > 0; i--) {
    state = nextSeed(state);
    const j = state % (i + 1);
    [result[i], result[j]] = [result[j], result[i]];
  }
  return result;
}

export function createTacticalRepetition(order: string[], seed = 1): TacticalRepetitionState {
  return {
    version: 1,
    order: order.slice(),
    cursor: 0,
    jumpStep: 0,
    visited: [],
    errors: {},
    errored: [],
    phase: "main",
    repeatQueue: [],
    repeatCursor: 0,
    reinforcement: null,
    reinforcedAt: 0,
    seed,
  };
}

export function currentTacticalId(state: TacticalRepetitionState): string | null {
  if (state.reinforcement) {
    return state.reinforcement.ids[state.reinforcement.cursor] ?? null;
  }
  if (state.phase === "main") return state.order[state.cursor] ?? null;
  return state.repeatQueue[state.repeatCursor] ?? null;
}

export function errorTotal(state: TacticalRepetitionState): number {
  return Object.values(state.errors).reduce((sum, count) => sum + count, 0);
}

/** 1..4 positions, based on which error quartile the running total is in. */
export function rewindForError(totalErrors: number, positionCount: number): number {
  if (positionCount <= 0) return 1;
  return Math.min(4, Math.max(1, Math.ceil((totalErrors * 4) / positionCount)));
}

function withError(state: TacticalRepetitionState, id: string): TacticalRepetitionState {
  return {
    ...state,
    errors: { ...state.errors, [id]: (state.errors[id] ?? 0) + 1 },
    errored: state.errored.includes(id) ? state.errored : [...state.errored, id],
  };
}

export function advanceTactical(
  state: TacticalRepetitionState,
  correct: boolean,
): TacticalRepetitionState {
  const id = currentTacticalId(state);
  let next = state;
  if (!correct && id) next = withError(next, id);

  if (next.phase === "reinforcement" && next.reinforcement) {
    const reinforcement = next.reinforcement;
    if (correct) {
      let cursor = reinforcement.cursor + 1;
      let clean = reinforcement.clean + 1;
      let cycle = reinforcement.cycle;
      if (cursor >= reinforcement.ids.length) {
        cursor = 0;
        if (clean >= reinforcement.ids.length) {
          cycle += 1;
          clean = 0;
        } else {
          clean = 0;
        }
      }
      if (cycle > 2) {
        next = {
          ...next,
          reinforcement: null,
          phase: "main",
          cursor: 0,
          jumpStep: 0,
          repeatQueue: [],
          repeatCursor: 0,
        };
      } else {
        next = {
          ...next,
          reinforcement: { ...reinforcement, cursor, clean, cycle },
        };
      }
    } else {
      // A cycle is only clean when it has no errors; restart the first cycle.
      next = {
        ...next,
        reinforcement: { ...reinforcement, cursor: 0, cycle: 1, clean: 0 },
      };
    }
  } else if (next.phase === "repeat-original" || next.phase === "repeat-random") {
    if (correct) {
      const cursor = next.repeatCursor + 1;
      if (cursor < next.repeatQueue.length) {
        next = { ...next, repeatCursor: cursor };
      } else if (next.phase === "repeat-original") {
        next = {
          ...next,
          phase: "repeat-random",
          repeatQueue: shuffleTacticalIds(next.order, next.seed),
          repeatCursor: 0,
          seed: nextSeed(next.seed),
        };
      } else {
        next = {
          ...next,
          phase: "main",
          cursor: 0,
          jumpStep: 0,
          visited: [],
          repeatQueue: [],
          repeatCursor: 0,
        };
      }
    } else {
      const rewind = rewindForError(errorTotal(next), next.order.length);
      next = { ...next, repeatCursor: Math.max(0, next.repeatCursor - rewind) };
    }
  } else if (correct) {
    const visited = next.visited.includes(next.cursor)
      ? next.visited
      : [...next.visited, next.cursor];
    const jump = TACTICAL_JUMP_SCHEDULE[next.jumpStep % TACTICAL_JUMP_SCHEDULE.length];
    const cursor = (next.cursor + jump) % Math.max(1, next.order.length);
    const allSeen = next.order.length > 0 && visited.length >= next.order.length;
    next = allSeen
      ? {
          ...next,
          visited,
          jumpStep: next.jumpStep + 1,
          cursor,
          phase: "repeat-original",
          repeatQueue: next.order.slice(),
          repeatCursor: 0,
        }
      : { ...next, visited, jumpStep: next.jumpStep + 1, cursor };
  } else {
    const rewind = rewindForError(errorTotal(next), next.order.length);
    next = { ...next, cursor: Math.max(0, next.cursor - rewind) };
  }

  if (
    next.errored.length >= TACTICAL_REINFORCEMENT_THRESHOLD &&
    next.errored.length > next.reinforcedAt &&
    !next.reinforcement
  ) {
    next = {
      ...next,
      phase: "reinforcement",
      reinforcement: {
        ids: next.errored.slice(),
        cursor: 0,
        cycle: 1,
        clean: 0,
      },
      reinforcedAt: next.errored.length,
    };
  }

  return next;
}

export function normalizeTacticalRepetition(
  order: string[],
  saved: unknown,
): TacticalRepetitionState {
  const base = createTacticalRepetition(order);
  if (!isRecord(saved)) return base;
  if (
    !Array.isArray(saved.order) ||
    saved.order.length !== order.length ||
    saved.order.some((id, index) => id !== order[index])
  ) {
    return base;
  }

  const errors: Record<string, number> = {};
  if (isRecord(saved.errors)) {
    for (const id of order) {
      const count = saved.errors[id];
      if (typeof count === "number" && Number.isFinite(count) && count > 0) {
        errors[id] = Math.floor(count);
      }
    }
  }

  const errored = Array.isArray(saved.errored)
    ? saved.errored.filter((id): id is string => typeof id === "string" && order.includes(id))
    : [];
  const visited = Array.isArray(saved.visited)
    ? saved.visited.filter(
        (index): index is number => typeof index === "number" && index >= 0 && index < order.length,
      )
    : [];

  let phase: TacticalRepetitionPhase =
    saved.phase === "repeat-original" ||
    saved.phase === "repeat-random" ||
    saved.phase === "reinforcement"
      ? saved.phase
      : "main";

  const repeatQueue = Array.isArray(saved.repeatQueue)
    ? saved.repeatQueue.filter((id): id is string => typeof id === "string" && order.includes(id))
    : [];

  let reinforcement: TacticalReinforcement | null = null;
  const rawReinforcement = saved.reinforcement;
  if (isRecord(rawReinforcement) && Array.isArray(rawReinforcement.ids)) {
    const ids = rawReinforcement.ids.filter(
      (id): id is string => typeof id === "string" && order.includes(id),
    );
    if (ids.length > 0) {
      reinforcement = {
        ids,
        cursor: clampIndex(rawReinforcement.cursor, ids.length),
        cycle:
          typeof rawReinforcement.cycle === "number" && rawReinforcement.cycle > 0
            ? Math.min(2, Math.floor(rawReinforcement.cycle))
            : 1,
        clean:
          typeof rawReinforcement.clean === "number" && rawReinforcement.clean >= 0
            ? Math.min(ids.length, Math.floor(rawReinforcement.clean))
            : 0,
      };
      phase = "reinforcement";
    }
  }
  if (phase === "reinforcement" && !reinforcement) phase = "main";
  if ((phase === "repeat-original" || phase === "repeat-random") && repeatQueue.length === 0) {
    phase = "main";
  }

  return {
    ...base,
    cursor: clampIndex(saved.cursor, order.length),
    jumpStep:
      typeof saved.jumpStep === "number" && saved.jumpStep >= 0 ? Math.floor(saved.jumpStep) : 0,
    visited,
    errors,
    errored,
    phase,
    repeatQueue,
    repeatCursor: clampIndex(saved.repeatCursor, Math.max(1, repeatQueue.length)),
    reinforcement,
    reinforcedAt:
      typeof saved.reinforcedAt === "number" && saved.reinforcedAt >= 0
        ? Math.floor(saved.reinforcedAt)
        : 0,
    seed: typeof saved.seed === "number" && Number.isFinite(saved.seed) ? saved.seed >>> 0 : 1,
  };
}

export function loadTacticalRepetition(
  storage: StorageLike,
  order: string[],
): TacticalRepetitionState {
  try {
    const raw = storage.getItem(TACTICAL_REPETITION_STORAGE_KEY);
    return normalizeTacticalRepetition(order, raw ? JSON.parse(raw) : null);
  } catch {
    return createTacticalRepetition(order);
  }
}

export function saveTacticalRepetition(storage: StorageLike, state: TacticalRepetitionState): void {
  try {
    storage.setItem(TACTICAL_REPETITION_STORAGE_KEY, JSON.stringify(state));
  } catch {
    // Storage can be full or unavailable; the in-memory queue still works.
  }
}
