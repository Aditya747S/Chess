import { createDebouncedSessionStorage } from "@/state/store/debouncedStorage";
import type { TreeState } from "@/utils/treeReducer";
import { isPersistentGameOrigin, type Tab } from "./tabs";

const treeStorage = createDebouncedSessionStorage<TreeState>();

/**
 * Whether closing this tab would discard unsaved analysis. Every close path
 * (board strip, ribbon menu, status bar, shortcuts) must ask this
 * before releasing a tab.
 */
export function tabHasUnsavedChanges(tab?: Tab | null): boolean {
  if (!tab || tab.type !== "analysis" || !isPersistentGameOrigin(tab)) return false;
  return Boolean(treeStorage.getItem(tab.value)?.state?.dirty);
}
