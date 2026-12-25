import type { DefaultEngineMatrix } from "./defaultEngines";
import { type Engine, engineSupportsVariant } from "./engines";
import { variantKey } from "./variants";

/**
 * First default engine for this variant that is installed, not playing the
 * game and able to handle the variant. Used as the automatic kibitzer.
 */
export function findDefaultKibitzer(
  engines: Engine[],
  playingIds: Set<string>,
  variant: string | null | undefined,
  matrix: DefaultEngineMatrix,
): Engine | null {
  const bySpeed = matrix[variantKey(variant)];
  if (!bySpeed) return null;
  for (const id of Object.values(bySpeed)) {
    const engine = engines.find((item) => item.id === id);
    if (engine && !playingIds.has(engine.id) && engineSupportsVariant(engine, variant)) {
      return engine;
    }
  }
  return null;
}

/** Loaded engines that can analyze this variant and are not playing the game. */
export function findCompatibleKibitzers(
  engines: Engine[],
  playingIds: Set<string>,
  variant: string | null | undefined,
): Engine[] {
  return engines.filter(
    (engine) =>
      engine.loaded && !playingIds.has(engine.id) && engineSupportsVariant(engine, variant),
  );
}

const KIBITZER_SUFFIX = "::kibitzer";

/** A kibitzer process running the same binary as another engine gets its own id. */
export function kibitzerInstanceId(engineId: string): string {
  return engineId.endsWith(KIBITZER_SUFFIX) ? engineId : `${engineId}${KIBITZER_SUFFIX}`;
}

export function isKibitzerInstance(engineId: string): boolean {
  return engineId.endsWith(KIBITZER_SUFFIX);
}

export function asKibitzerInstance(engine: Engine): Engine {
  return {
    ...engine,
    id: kibitzerInstanceId(engine.id),
    name: `${engine.name} (Kibitzer)`,
    loaded: true,
  };
}

/**
 * Engines the coach may use: a loaded non-playing kibitzer first, otherwise the
 * playing engine started as a second process from the same binary.
 */
export function findKibitzerEngines(
  engines: Engine[],
  playingIds: Set<string>,
  variant: string | null | undefined,
  matrix?: DefaultEngineMatrix,
): Engine[] {
  // The configured default wins, including a second process of a playing binary.
  const configured = matrix ? findDefaultKibitzer(engines, new Set(), variant, matrix) : null;
  if (configured) {
    return [
      configured.loaded && !playingIds.has(configured.id)
        ? configured
        : asKibitzerInstance(configured),
    ];
  }

  const compatible = engines.filter(
    (engine) => engine.loaded && engineSupportsVariant(engine, variant),
  );
  const idle = compatible.filter((engine) => !playingIds.has(engine.id));
  const idleLocal = idle.find((engine) => engine.type === "local");
  if (idleLocal) return [idleLocal];
  if (idle.length > 0) return [idle[0]];

  const playingLocal = compatible.find(
    (engine) => engine.type === "local" && playingIds.has(engine.id),
  );
  if (playingLocal) return [asKibitzerInstance(playingLocal)];
  const playing = compatible.find((engine) => playingIds.has(engine.id));
  return playing ? [asKibitzerInstance(playing)] : [];
}
