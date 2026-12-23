import { useCallback } from "react";
import { useAtom, useSetAtom } from "jotai";
import { commands } from "@/bindings";
import { activeTabAtom, tabsAtom } from "@/state/atoms";
import { createDebouncedSessionStorage } from "@/state/store/debouncedStorage";
import { engineTournamentRunAtom, pendingCloseTabsAtom } from "@/state/workbench";
import type { TreeState } from "@/utils/treeReducer";
import { createTab, isPersistentGameOrigin, releaseTab, type Tab } from "./tabs";

const treeStorage = createDebouncedSessionStorage<TreeState>();
const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/**
 * Whether closing this tab would discard unsaved analysis. Every close path
 * (board strip, ribbon menu, status bar, shortcuts) must ask this before
 * releasing a tab.
 */
export function tabHasUnsavedChanges(tab?: Tab | null): boolean {
  if (!tab || tab.type !== "analysis" || !isPersistentGameOrigin(tab)) return false;
  return Boolean(treeStorage.getItem(tab.value)?.state?.dirty);
}

/**
 * The one implementation of closing tabs. It kills everything the tab owns
 * (engines, its game loop, a running tournament game, the stored tree) and
 * leaves an Analysis tab behind when the last one closes.
 */
export function useTabClose() {
  const [tabs, setTabs] = useAtom(tabsAtom);
  const [activeTab, setActiveTab] = useAtom(activeTabAtom);
  const [tournamentRun, setTournamentRun] = useAtom(engineTournamentRunAtom);
  const setPendingCloseTabs = useSetAtom(pendingCloseTabsAtom);

  const stopTournament = useCallback(
    (value: string): Promise<void> => {
      if (tournamentRun?.tabId !== value) return Promise.resolve();
      setTournamentRun(null);
      if (!IS_TAURI) return Promise.resolve();
      return commands
        .abortGame(tournamentRun.activeGameId)
        .then(() => {})
        .catch(() => {});
    },
    [tournamentRun, setTournamentRun],
  );

  const release = useCallback(
    (value: string) => {
      // Abort the tournament game before killing the tab's engines, or a
      // startGame in flight can register after the kill and orphan them.
      void stopTournament(value).then(() => releaseTab(value));
    },
    [stopTournament],
  );

  const closeTab = useCallback(
    (value: string, options?: { force?: boolean }): boolean => {
      const tab = tabs.find((item) => item.value === value);
      if (!tab) return false;
      if (!options?.force && tabHasUnsavedChanges(tab)) {
        setPendingCloseTabs((prev) => (prev.includes(value) ? prev : [...prev, value]));
        return false;
      }

      release(value);
      treeStorage.removeItem(value);
      setPendingCloseTabs((prev) => prev.filter((item) => item !== value));

      const index = tabs.findIndex((item) => item.value === value);
      const remaining = tabs.filter((item) => item.value !== value);
      if (remaining.length === 0) {
        setTabs([]);
        setActiveTab(null);
        void createTab({
          tab: { name: "Analysis", type: "analysis" },
          setTabs,
          setActiveTab,
        });
        return true;
      }
      setTabs(remaining);
      if (value === activeTab) {
        setActiveTab((remaining[Math.max(0, index - 1)] ?? remaining[0]).value);
      }
      return true;
    },
    [tabs, activeTab, release, setTabs, setActiveTab, setPendingCloseTabs],
  );

  const closeOtherTabs = useCallback((): number => {
    if (!activeTab) return 0;
    const others = tabs.filter((item) => item.value !== activeTab);
    const dirty = others.filter(tabHasUnsavedChanges);
    if (dirty.length > 0) {
      setPendingCloseTabs((prev) => [
        ...prev,
        ...dirty.map((item) => item.value).filter((value) => !prev.includes(value)),
      ]);
    }
    const keep = new Set([activeTab, ...dirty.map((item) => item.value)]);
    for (const item of others) {
      if (keep.has(item.value)) continue;
      release(item.value);
      treeStorage.removeItem(item.value);
    }
    setTabs((prev) => prev.filter((item) => keep.has(item.value)));
    return others.length - dirty.length;
  }, [activeTab, tabs, release, setTabs, setPendingCloseTabs]);

  return { closeTab, closeOtherTabs };
}
