import { atomWithStorage } from "jotai/utils";
import type { BestScores } from "@/utils/visionTraining";

/** Personal bests for the Board Vision drills, persisted in localStorage. */
export const visionBestScoresAtom = atomWithStorage<BestScores>(
  "wb-vision-best-scores",
  {},
  undefined,
  { getOnInit: true },
);
