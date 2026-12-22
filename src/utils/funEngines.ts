import type { Engine, LocalEngine } from "./engines";

export type FunEnginePreset = { name: string; elo: number };

/**
 * Fun engines made from a variant-capable engine (Fairy-Stockfish). They play
 * every variant. Fairy-Stockfish's UCI_Elo floor is 500, so the ladder starts there.
 */
export const funEnginePresets: readonly FunEnginePreset[] = [
  { name: "Pawn Storm Pete", elo: 500 },
  { name: "Rookie Rook", elo: 800 },
  { name: "Knight Owl", elo: 1100 },
  { name: "Bishop Bandit", elo: 1400 },
  { name: "Queen Bee", elo: 1700 },
  { name: "Sharp Shooter", elo: 2000 },
  { name: "Checkmate Charlie", elo: 2400 },
  { name: "Grandmaster Grace", elo: 2700 },
];

/**
 * Fun engines made from a standard engine (Stockfish); standard chess only.
 * Stockfish's UCI_Elo floor is 1320, so the ladder starts at 1300 and the top
 * tier is full strength, which is where "GM Final Boss" lives.
 */
export const standardFunEnginePresets: readonly FunEnginePreset[] = [
  { name: "Casual Carla", elo: 1300 },
  { name: "Coffeehouse Carl", elo: 1700 },
  { name: "Tactical Tina", elo: 2100 },
  { name: "Club Champion Cleo", elo: 2500 },
  { name: "Attacking Ace", elo: 2850 },
  { name: "GM Final Boss", elo: 3200 },
];

const strengthOptions = new Set(["UCI_LimitStrength", "UCI_Elo", "Skill Level"]);

const isLocal = (engine: Engine): engine is LocalEngine => engine.type === "local";
const exposesVariants = (engine: LocalEngine) =>
  (engine.settings ?? []).some((setting) => setting.name === "UCI_Variant");

/** Variant-capable engine (Fairy-Stockfish), used for the all-variant fun engines. */
export function findVariantEngine(engines: Engine[]): LocalEngine | null {
  return (
    engines.find(
      (engine): engine is LocalEngine =>
        isLocal(engine) && (engine.name.toLowerCase().includes("fairy") || exposesVariants(engine)),
    ) ?? null
  );
}

/** Standard-only engine (Stockfish), used for the standard fun engines. */
export function findStandardEngine(engines: Engine[]): LocalEngine | null {
  return (
    engines.find((engine): engine is LocalEngine => isLocal(engine) && !exposesVariants(engine)) ??
    null
  );
}

/** Presets not yet in the list, ignoring the " 2" suffixes added for duplicates. */
export function missingFunEnginePresets(
  engines: Engine[],
  presets: readonly FunEnginePreset[] = funEnginePresets,
): FunEnginePreset[] {
  const names = engines.map((engine) => engine.name);
  return presets.filter(
    (preset) => !names.some((name) => name === preset.name || name.startsWith(`${preset.name} `)),
  );
}

/**
 * One engine entry per strength tier, all sharing the base engine's binary.
 * Each gets a unique name (suffixed if taken) that the user can rename later.
 */
export function createFunEngines(
  base: LocalEngine,
  existing: Engine[],
  presets: readonly FunEnginePreset[] = funEnginePresets,
): LocalEngine[] {
  const taken = new Set(existing.map((engine) => engine.name));
  const uniqueName = (name: string) => {
    let candidate = name;
    for (let i = 2; taken.has(candidate); i++) candidate = `${name} ${i}`;
    taken.add(candidate);
    return candidate;
  };

  return presets.map((enginePreset) => ({
    ...base,
    id: crypto.randomUUID(),
    name: uniqueName(enginePreset.name),
    elo: enginePreset.elo,
    loaded: true,
    settings: [
      ...(base.settings ?? []).filter((setting) => !strengthOptions.has(setting.name)),
      { name: "UCI_LimitStrength", value: true },
      { name: "UCI_Elo", value: enginePreset.elo },
    ],
  }));
}

export type FunEngineSeeds = { variant: boolean; standard: boolean };

/** Fun engines still to create for the available engines, plus the updated seed flags. */
export function planFunEngines(
  engines: Engine[],
  seeded: FunEngineSeeds,
): { created: LocalEngine[]; seeds: FunEngineSeeds } {
  const seeds = { ...seeded };
  const created: LocalEngine[] = [];

  const add = (
    base: LocalEngine | null,
    presets: readonly FunEnginePreset[],
    key: keyof FunEngineSeeds,
  ) => {
    if (seeds[key] || !base) return;
    seeds[key] = true;
    const all = [...engines, ...created];
    const missing = missingFunEnginePresets(all, presets);
    if (missing.length > 0) created.push(...createFunEngines(base, all, missing));
  };

  add(findVariantEngine(engines), funEnginePresets, "variant");
  add(findStandardEngine(engines), standardFunEnginePresets, "standard");
  return { created, seeds };
}
