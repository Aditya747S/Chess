import { atom, useAtom, type PrimitiveAtom, type useStore } from "jotai";
import { atomFamily } from "jotai/utils";

/** Settings of one Play like a GM tab. `gameKey` null means every game. */
export interface GmTabConfig {
  gm: string;
  side: "white" | "black";
  gameKey?: string | null;
}

/** Settings of one Path to 2000 tab. `taskId` null means no task selected. */
export interface PathTabConfig {
  level: number;
  taskId?: string | null;
}

/** Settings of one Campaigns tab. `nodeId` null means no position selected. */
export interface CampaignTabConfig {
  campaignId: string;
  nodeId?: string | null;
}

// One atom per tab id, so two tabs of the same feature never share settings.
export const gmTabConfigAtom = atomFamily((_tabId: string) => atom<GmTabConfig | null>(null));
export const pathTabConfigAtom = atomFamily((_tabId: string) => atom<PathTabConfig | null>(null));
export const campaignTabConfigAtom = atomFamily((_tabId: string) =>
  atom<CampaignTabConfig | null>(null),
);

/** Reads and writes a tab's config atom from a component. */
export function useTrainingTabConfig<T>(
  family: (tabId: string) => PrimitiveAtom<T | null>,
  tabId: string,
) {
  return useAtom(family(tabId));
}

type ConfigStore = Pick<ReturnType<typeof useStore>, "set">;

/**
 * Writes a config atom for an id that was just generated, before the tab that
 * reads it mounts. Casts through `unknown` because the store is generic.
 */
export function writeTrainingTabConfig<T>(
  store: ConfigStore,
  family: (tabId: string) => PrimitiveAtom<T | null>,
  tabId: string,
  config: T,
): void {
  store.set(family(tabId) as PrimitiveAtom<unknown>, config);
}
