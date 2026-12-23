import { atom } from "jotai";
import { currentBoardEditingAtom, currentTabAtom } from "@/state/atoms";

/**
 * True while the active tab is in Position Setup (board editing) mode.
 * Kept in its own module so engine/coach atoms can read it without importing
 * the workbench atoms that the setup guard itself depends on.
 */
export const positionSetupActiveAtom = atom((get) =>
  get(currentTabAtom) ? get(currentBoardEditingAtom) : false,
);
