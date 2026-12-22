import type { Engine, LocalEngine } from "./engines";

export type FunEnginePreset = { name: string; elo: number };

/** Strength tiers for the built-in fun engines. Elo is a display name only;
 * the real strength comes from UCI_LimitStrength + UCI_Elo on the engine. */
export const funEnginePresets: readonly FunEnginePreset[] = [
  { name: "Pawn Storm Pete", elo: 800 },
  { name: "Rookie Rook", elo: 1100 },
  { name: "Knight Owl", elo: 1400 },
  { name: "Bishop Bandit", elo: 1650 },
  { name: "Queen Bee", elo: 1900 },
  { name: "Sharp Shooter", elo: 2100 },
  { name: "Checkmate Charlie", elo: 2400 },
  { name: "Grandmaster Grace", elo: 2700 },
];

/** Presets not yet in the list, ignoring the " 2" suffixes added for duplicates. */
export function missingFunEnginePresets(engines: Engine[]): FunEnginePreset[] {
  const names = engines.map((engine) => engine.name);
  return funEnginePresets.filter(
    (preset) => !names.some((name) => name === preset.name || name.startsWith(`${preset.name} `)),
  );
}

/** Fun engines need a variant-capable engine; Fairy-Stockfish is the one the app ships. */
export function findVariantEngine(engines: Engine[]): LocalEngine | null {
  return (
    engines.find(
      (engine): engine is LocalEngine =>
        engine.type === "local" &&
        (engine.name.toLowerCase().includes("fairy") ||
          (engine.settings ?? []).some((setting) => setting.name === "UCI_Variant")),
    ) ?? null
  );
}

const strengthOptions = new Set(["UCI_LimitStrength", "UCI_Elo", "Skill Level"]);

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
