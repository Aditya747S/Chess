import { invoke } from "@tauri-apps/api/core";
import type { EngineConfig } from "@/bindings";
import { commands } from "@/bindings";
import type { Engine } from "./engines";
import { unwrap } from "./unwrap";
import { rulesFromVariant, variantInfo } from "./variants";

const configCache = new Map<string, EngineConfig | null>();
const dryRunCache = new Map<string, Promise<boolean>>();

/** Spawns an engine once per path and caches its advertised UCI options. */
export async function getEngineConfigCached(path: string): Promise<EngineConfig | null> {
  if (configCache.has(path)) return configCache.get(path) ?? null;
  try {
    const config = unwrap(await commands.getEngineConfig(path));
    configCache.set(path, config);
    return config;
  } catch {
    configCache.set(path, null);
    return null;
  }
}

/**
 * Reads an engine's own UCI_Variant option list instead of assuming what it
 * supports, so custom and new engines work without code changes.
 */
export function configSupportsVariant(
  config: EngineConfig | null,
  variant: string,
): boolean {
  if (variantInfo(variant).engine === "any") return true;
  if (!config) return false;
  const option = config.options.find(
    (item) => item.value.name.toLowerCase() === "uci_variant",
  );
  if (!option) return false;
  if (option.type !== "combo") return true;
  const uciName = rulesFromVariant(variant);
  // Engines use different names for the same rules ("giveaway" for Antichess).
  return option.value.var.some((name) => rulesFromVariant(name) === uciName);
}

export async function engineCanPlayVariant(
  engine: Engine | null | undefined,
  variant: string,
  fen?: string,
): Promise<boolean> {
  if (variantInfo(variant).engine === "any") return Boolean(engine);
  if (!engine || engine.type !== "local") return false;
  const config = await getEngineConfigCached(engine.path);
  if (!configSupportsVariant(config, variant)) return false;
  return engineDryRunVariant(engine, variant, fen);
}

/**
 * Actually feeds a variant position to the engine in a throwaway process.
 * Catches engines that advertise a variant but reject its FEN or move
 * notation, without touching the game or analysis engine processes.
 */
export async function engineDryRunVariant(
  engine: Engine,
  variant: string,
  fen?: string,
): Promise<boolean> {
  if (!engine || engine.type !== "local") return false;
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) return true;

  const position = fen ?? variantInfo(variant).startFen();
  const key = `${engine.path}|${variant}|${position}`;
  const cached = dryRunCache.get(key);
  if (cached) return cached;

  const run = (async () => {
    const rules = rulesFromVariant(variant);
    const uciOptions = [
      ...(engine.settings ?? [])
        .filter((setting) => !["multipv", "uci_variant"].includes(setting.name.toLowerCase()))
        .map((setting) => ({
          name: setting.name,
          value: setting.value?.toString() ?? "",
        })),
      ...(rules === "chess" ? [] : [{ name: "UCI_Variant", value: rules }]),
    ];
    try {
      await invoke("probe_engine_variant", {
        engine: engine.path,
        fen: position,
        uciOptions,
        movetimeMs: 150,
      });
      return true;
    } catch {
      return false;
    }
  })();

  dryRunCache.set(key, run);
  return run;
}
