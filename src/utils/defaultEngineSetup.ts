import { GAME_SPEEDS } from "./datasetAnalysis";
import type { DefaultEngineMatrix } from "./defaultEngines";
import { catalogEntryForEngine, supportsVariant } from "./engineCatalog";
import type { Engine, LocalEngine } from "./engines";
import { VARIANTS, type VariantKey } from "./variants";

const isLocal = (engine: Engine): engine is LocalEngine => engine.type === "local";
const exposesVariants = (engine: LocalEngine) =>
  (engine.settings ?? []).some((setting) => setting.name === "UCI_Variant");

/**
 * The strongest installed engine for `variant`. Catalog engines are ranked by
 * their representative strength; an uncatalogued engine is only a fallback for
 * a variant when it exposes UCI_Variant.
 */
function bestEngineFor(engines: Engine[], variant: VariantKey): LocalEngine | null {
  const needsVariant = VARIANTS.find((item) => item.key === variant)?.engine === "variant";
  const candidates = engines.filter(isLocal).flatMap((engine) => {
    const entry = catalogEntryForEngine(engine);
    if (entry) {
      return supportsVariant(entry, variant) ? [{ engine, rating: entry.rating }] : [];
    }
    if (needsVariant && exposesVariants(engine)) return [{ engine, rating: engine.elo ?? 0 }];
    return [];
  });
  candidates.sort((a, b) => b.rating - a.rating);
  return candidates[0]?.engine ?? null;
}

/** The strongest bundled standard engine, if it is installed. */
export function bundledStandardEngine(engines: Engine[]): LocalEngine | null {
  return bestEngineFor(engines, "standard");
}

/** The strongest bundled variant-capable engine, if it is installed. */
export function bundledVariantEngine(engines: Engine[]): LocalEngine | null {
  return bestEngineFor(engines, "antichess");
}

/**
 * Out-of-the-box defaults for the installed engines, on all time controls.
 * Empty when no engine is available (macOS ships none), so the app can fall
 * back to downloadable or user engines.
 */
export function defaultEngineMatrixFor(engines: Engine[]): DefaultEngineMatrix {
  const matrix: DefaultEngineMatrix = {};
  for (const item of VARIANTS) {
    const preferred = bestEngineFor(engines, item.key);
    if (!preferred) continue;
    matrix[item.key] = Object.fromEntries(GAME_SPEEDS.map((speed) => [speed.value, preferred.id]));
  }
  return matrix;
}

/** Engines pinned in the analysis panel by default: the standard and variant engines. */
export function defaultPinnedEngineIds(engines: Engine[]): string[] {
  const ids = [bundledStandardEngine(engines)?.id, bundledVariantEngine(engines)?.id];
  return [...new Set(ids.filter((id): id is string => Boolean(id)))];
}
