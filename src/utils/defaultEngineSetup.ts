import { GAME_SPEEDS } from "./datasetAnalysis";
import type { DefaultEngineMatrix } from "./defaultEngines";
import type { Engine, LocalEngine } from "./engines";
import { VARIANTS } from "./variants";

/** Variants where a standard engine is preferred; every other variant prefers a variant engine. */
const STANDARD_VARIANTS = new Set(["standard", "chess960"]);

const isFairy = (engine: Engine) => engine.name.toLowerCase().includes("fairy");
const isStockfish = (engine: Engine) =>
  engine.type === "local" && engine.name.toLowerCase().includes("stockfish") && !isFairy(engine);

/** The bundled Stockfish, if it is installed. */
export function bundledStandardEngine(engines: Engine[]): LocalEngine | null {
  return engines.find((engine): engine is LocalEngine => isStockfish(engine)) ?? null;
}

/** The bundled Fairy-Stockfish, if it is installed. */
export function bundledVariantEngine(engines: Engine[]): LocalEngine | null {
  return (
    engines.find((engine): engine is LocalEngine => engine.type === "local" && isFairy(engine)) ??
    null
  );
}

/**
 * Out-of-the-box defaults for the engines included with the app, only when they
 * are installed: Stockfish for standard chess and Chess960, Fairy-Stockfish for
 * every other variant, on all time controls.
 */
export function defaultEngineMatrixFor(engines: Engine[]): DefaultEngineMatrix {
  const standard = bundledStandardEngine(engines);
  const variant = bundledVariantEngine(engines);
  const matrix: DefaultEngineMatrix = {};
  for (const item of VARIANTS) {
    const preferred = STANDARD_VARIANTS.has(item.key) ? standard : variant;
    if (!preferred) continue;
    matrix[item.key] = Object.fromEntries(GAME_SPEEDS.map((speed) => [speed.value, preferred.id]));
  }
  return matrix;
}

/** Engines pinned in the analysis panel by default: the included standard and variant engines. */
export function defaultPinnedEngineIds(engines: Engine[]): string[] {
  const ids = [bundledStandardEngine(engines)?.id, bundledVariantEngine(engines)?.id];
  return [...new Set(ids.filter((id): id is string => Boolean(id)))];
}
