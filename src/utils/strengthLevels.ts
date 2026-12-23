import type { EngineOption, GoMode } from "@/bindings";

/**
 * One calibrated strength package for a target Elo.
 *
 * Levels are deliberately engine-agnostic: the same package is used with any
 * engine, and `strengthLevelFor` adapts the parts the engine cannot honour
 * (for example UCI_Elo on an engine that has no such option).
 */
export type StrengthLevel = {
  /** Target UCI_Elo, only used when the engine advertises UCI_Elo support. */
  uciElo?: number;
  /** Search depth cap for engines without UCI_Elo, and a floor when Elo is used. */
  depth?: number;
  /** Node cap for engines without UCI_Elo. */
  nodes?: number;
  /** Centipawn window used by weaker levels to pick an imperfect move. */
  randomWindowCp?: number;
  /** Chance of picking a move from `randomWindowCp` instead of the best move. */
  randomChance?: number;
};

export type StrengthEngineInfo = {
  minElo?: number | null;
  maxElo?: number | null;
  /** Whether the engine advertises UCI_Elo/UCI_LimitStrength. Defaults to true. */
  supportsElo?: boolean;
};

type StrengthSetting = {
  name: string;
  value: string | number | boolean | null;
};

const TABLE: ReadonlyArray<{ elo: number; level: StrengthLevel }> = [
  {
    elo: 800,
    level: { uciElo: 800, depth: 1, nodes: 2_000, randomWindowCp: 400, randomChance: 0.5 },
  },
  {
    elo: 1000,
    level: { uciElo: 1000, depth: 2, nodes: 5_000, randomWindowCp: 300, randomChance: 0.4 },
  },
  {
    elo: 1200,
    level: { uciElo: 1200, depth: 3, nodes: 10_000, randomWindowCp: 250, randomChance: 0.3 },
  },
  {
    elo: 1400,
    level: { uciElo: 1400, depth: 4, nodes: 20_000, randomWindowCp: 200, randomChance: 0.25 },
  },
  {
    elo: 1600,
    level: { uciElo: 1600, depth: 6, nodes: 40_000, randomWindowCp: 150, randomChance: 0.2 },
  },
  {
    elo: 1800,
    level: { uciElo: 1800, depth: 8, nodes: 80_000, randomWindowCp: 100, randomChance: 0.15 },
  },
  {
    elo: 2000,
    level: { uciElo: 2000, depth: 10, nodes: 150_000, randomWindowCp: 60, randomChance: 0.1 },
  },
  {
    elo: 2200,
    level: { uciElo: 2200, depth: 12, nodes: 300_000, randomWindowCp: 40, randomChance: 0.05 },
  },
  {
    elo: 2400,
    level: { uciElo: 2400, depth: 14, nodes: 600_000, randomWindowCp: 20, randomChance: 0 },
  },
  {
    elo: 2600,
    level: { uciElo: 2600, depth: 16, nodes: 1_200_000, randomWindowCp: 0, randomChance: 0 },
  },
];

export const MIN_STRENGTH_ELO = TABLE[0].elo;
export const MAX_STRENGTH_ELO = TABLE[TABLE.length - 1].elo;

/**
 * The calibrated package for a target Elo, clamped to the table's range.
 * Strength is monotonic: higher targets never get a lower depth/node cap, a
 * lower UCI_Elo, or a wider random window.
 */
export function strengthLevel(elo: number): StrengthLevel {
  const target = Number.isFinite(elo) ? elo : MIN_STRENGTH_ELO;
  let level = TABLE[0].level;
  for (const entry of TABLE) {
    if (target >= entry.elo) level = entry.level;
  }
  return { ...level };
}

/** Clamp an Elo to an engine's advertised UCI_Elo range (either bound optional). */
export function clampStrengthElo(
  elo: number,
  minElo?: number | null,
  maxElo?: number | null,
): number {
  let value = elo;
  if (minElo != null) value = Math.max(value, minElo);
  if (maxElo != null) value = Math.min(value, maxElo);
  return value;
}

/**
 * A level adapted to one engine. Engines with UCI_Elo support get the exact
 * requested Elo, clamped to the engine's advertised bounds (or the table range
 * when it advertises none); depth/nodes still come from the table. Engines
 * without UCI_Elo get depth/nodes only, so the level is never a promise the
 * engine cannot keep.
 */
export function strengthLevelFor(elo: number, engine?: StrengthEngineInfo): StrengthLevel {
  const level = strengthLevel(elo);
  if (engine?.supportsElo === false) {
    return { depth: level.depth, nodes: level.nodes };
  }
  const target = Number.isFinite(elo) ? Math.round(elo) : MIN_STRENGTH_ELO;
  const hasBounds = engine?.minElo != null || engine?.maxElo != null;
  const uciElo = hasBounds
    ? clampStrengthElo(target, engine?.minElo, engine?.maxElo)
    : clampStrengthElo(target, MIN_STRENGTH_ELO, MAX_STRENGTH_ELO);
  return { ...level, uciElo };
}

/** Depth floor when UCI_Elo already sets the strength; a low depth cap would double-weaken it. */
export const MIN_ELO_DEPTH = 16;

/**
 * Turn a level into the engine options and `go` mode a game start needs.
 *
 * One dial per engine: if the level has a UCI_Elo, that sets the strength and
 * the search gets a generous depth (never a low cap). Otherwise depth/nodes is
 * the only dial, and stale strength options are removed so they cannot fight it.
 */
export function strengthSetupFor(
  level: StrengthLevel,
  baseSettings: readonly StrengthSetting[] = [],
): { options: EngineOption[]; go: GoMode } {
  const base: EngineOption[] = baseSettings.map((setting) => ({
    name: setting.name,
    value: setting.value?.toString() ?? "",
  }));

  if (level.uciElo !== undefined) {
    const seen = new Set<string>();
    const options = base.map((option) => {
      if (option.name === "UCI_LimitStrength") {
        seen.add(option.name);
        return { ...option, value: "true" };
      }
      if (option.name === "UCI_Elo") {
        seen.add(option.name);
        return { ...option, value: String(level.uciElo) };
      }
      return option;
    });
    if (!seen.has("UCI_LimitStrength")) options.push({ name: "UCI_LimitStrength", value: "true" });
    if (!seen.has("UCI_Elo")) options.push({ name: "UCI_Elo", value: String(level.uciElo) });
    return {
      options,
      go: { t: "Depth", c: Math.max(MIN_ELO_DEPTH, level.depth ?? MIN_ELO_DEPTH) },
    };
  }

  const options = base.filter(
    (option) => option.name !== "UCI_LimitStrength" && option.name !== "UCI_Elo",
  );
  const go: GoMode =
    level.depth !== undefined
      ? { t: "Depth", c: level.depth }
      : { t: "Nodes", c: level.nodes ?? 100_000 };
  return { options, go };
}
