import type { EngineConfig } from "@/bindings";
import { commands } from "@/bindings";
import type { Engine } from "./engines";
import { unwrap } from "./unwrap";
import { rulesFromVariant, variantInfo } from "./variants";

const configCache = new Map<string, EngineConfig | null>();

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
  return option.value.var.some((name) => name.toLowerCase() === uciName);
}

export async function engineCanPlayVariant(
  engine: Engine | null | undefined,
  variant: string,
): Promise<boolean> {
  if (variantInfo(variant).engine === "any") return Boolean(engine);
  if (!engine || engine.type !== "local") return false;
  return configSupportsVariant(await getEngineConfigCached(engine.path), variant);
}
