import { atom } from "jotai";
import { atomWithStorage } from "jotai/utils";
import type { GameDrillStats, HalfMateProgress } from "@/utils/gameDerivedTraining";

/** Whether the game-derived training window is open. */
export const gameDerivedTrainingOpenAtom = atom(false);

/** Errors, attempts and best times for the game-derived drills. */
export const gameDrillStatsAtom = atomWithStorage<GameDrillStats>(
  "wb-game-drill-stats",
  {},
  undefined,
  { getOnInit: true },
);

/** Solved lines, tries and best times for the staged mate drills. */
export const halfMateProgressAtom = atomWithStorage<HalfMateProgress>(
  "wb-half-mate-progress",
  {},
  undefined,
  { getOnInit: true },
);
