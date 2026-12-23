import { ENGINE_CATALOG, type EngineCatalogEntry, catalogEntryForEngine } from "./engineCatalog";
import type { Engine, LocalEngine } from "./engines";

export type FunEnginePreset = { name: string; elo: number };

const VARIANT_TIER_NAMES = [
  "Pawn Storm Pete",
  "Rookie Rook",
  "Knight Owl",
  "Bishop Bandit",
  "Queen Bee",
  "Sharp Shooter",
  "Checkmate Charlie",
  "Grandmaster Grace",
] as const;

const STANDARD_TIER_NAMES = [
  "Casual Carla",
  "Coffeehouse Carl",
  "Tactical Tina",
  "Club Champion Cleo",
  "Attacking Ace",
  "GM Final Boss",
] as const;

const roundDownTo100 = (value: number) => Math.floor(value / 100) * 100;
const roundUpTo100 = (value: number) => Math.ceil(value / 100) * 100;

/** Beginner-to-master presets spread across a strength range, rounded to the ladder grid. */
function tierPresets(names: readonly string[], min: number, max: number): FunEnginePreset[] {
  const floor = roundDownTo100(min);
  const ceiling = roundUpTo100(max);
  if (names.length <= 1) return names.map((name) => ({ name, elo: ceiling }));
  const step = (ceiling - floor) / (names.length - 1);
  return names.map((name, index) => ({ name, elo: Math.round((floor + index * step) / 10) * 10 }));
}

const strengthRange = (entry: EngineCatalogEntry) => entry.uciElo ?? entry.eloBand;

const entriesWithStrength = ENGINE_CATALOG.filter((entry) => entry.uciElo || entry.skill);

/** Widest low end, so the variant ladder can start at the weakest honest floor. */
const variantSources = entriesWithStrength.filter((entry) => strengthRange(entry).min > 0);
const variantSource = (variantSources.length > 0 ? variantSources : entriesWithStrength).reduce<
  EngineCatalogEntry | undefined
>(
  (best, entry) => (!best || strengthRange(entry).min < strengthRange(best).min ? entry : best),
  undefined,
);

/** Strongest engine that exposes UCI Elo, for the standard-only ladder. */
const standardSource =
  [...entriesWithStrength].filter((entry) => entry.uciElo).sort((a, b) => b.rating - a.rating)[0] ??
  variantSource;

/**
 * Fun engines made from a variant-capable engine. The range comes from the
 * catalog entry with the lowest honest Elo floor, so beginners are included.
 * The preset Elo is a target label; `createFunEngines` clamps the UCI_Elo it sends.
 */
export const funEnginePresets: readonly FunEnginePreset[] = variantSource
  ? tierPresets(
      VARIANT_TIER_NAMES,
      strengthRange(variantSource).min,
      strengthRange(variantSource).max,
    )
  : [];

/**
 * Fun engines made from a standard engine; standard chess only. The range comes
 * from the strongest catalog engine that exposes UCI Elo. The preset Elo is a
 * target label; `createFunEngines` clamps the UCI_Elo it sends.
 */
export const standardFunEnginePresets: readonly FunEnginePreset[] = standardSource
  ? tierPresets(
      STANDARD_TIER_NAMES,
      strengthRange(standardSource).min,
      strengthRange(standardSource).max,
    )
  : [];

const strengthOptions = new Set(["UCI_LimitStrength", "UCI_Elo", "Skill Level"]);

const isLocal = (engine: Engine): engine is LocalEngine => engine.type === "local";
const exposesVariants = (engine: LocalEngine) =>
  (engine.settings ?? []).some((setting) => setting.name === "UCI_Variant");

/**
 * Honest UCI_Elo bounds across the catalog, used when an engine is unknown.
 * A preset's Elo is a target; the value sent to the engine is clamped here, so
 * a level never claims more strength than the binary can deliver.
 */
export const FUN_ENGINE_ELO_RANGE = {
  min: Math.max(
    0,
    roundDownTo100(Math.min(...ENGINE_CATALOG.map((entry) => strengthRange(entry).min))),
  ),
  max: roundUpTo100(Math.max(...ENGINE_CATALOG.map((entry) => strengthRange(entry).max))),
} as const;

/** The UCI_Elo range a fun engine seeded from `base` should stay inside. */
export function funEngineEloRange(base: LocalEngine): { min: number; max: number } {
  const entry = catalogEntryForEngine(base);
  if (!entry) return FUN_ENGINE_ELO_RANGE;
  return strengthRange(entry);
}

/** Variant-capable engine (Fairy-Stockfish), used for the all-variant fun engines. */
export function findVariantEngine(engines: Engine[]): LocalEngine | null {
  return (
    engines.find(
      (engine): engine is LocalEngine =>
        isLocal(engine) && (engine.name.toLowerCase().includes("fairy") || exposesVariants(engine)),
    ) ?? null
  );
}

const exposesUciElo = (engine: LocalEngine) =>
  (engine.settings ?? []).some((setting) => setting.name.toLowerCase() === "uci_elo") ||
  Boolean(catalogEntryForEngine(engine)?.uciElo);

/** Standard-only engine that can be strength-limited, used for the standard fun engines. */
export function findStandardEngine(engines: Engine[]): LocalEngine | null {
  const standard = engines.filter(
    (engine): engine is LocalEngine => isLocal(engine) && !exposesVariants(engine),
  );
  return standard.find(exposesUciElo) ?? standard[0] ?? null;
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
  const eloRange = funEngineEloRange(base);

  return presets.map((enginePreset) => {
    const uciElo = Math.min(Math.max(enginePreset.elo, eloRange.min), eloRange.max);
    return {
      ...base,
      id: crypto.randomUUID(),
      name: uniqueName(enginePreset.name),
      elo: enginePreset.elo,
      loaded: true,
      settings: [
        ...(base.settings ?? []).filter((setting) => !strengthOptions.has(setting.name)),
        { name: "UCI_LimitStrength", value: true },
        { name: "UCI_Elo", value: uciElo },
      ],
    };
  });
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
