import { atom } from "jotai";
import { atomWithStorage } from "jotai/utils";
import { completionFromProgress, type PathProgress } from "@/utils/pathTo2000";

/** Task progress for the Path to 2000 campaign, persisted in localStorage. */
export const pathTo2000ProgressAtom = atomWithStorage<PathProgress>(
  "path-to-2000-progress",
  {},
  undefined,
  { getOnInit: true },
);

/** Level shown on the campaign map. */
export const pathTo2000SelectedLevelAtom = atom<number>(1);

/** Task opened in the runner, or null for the level/task list. */
export const pathTo2000SelectedTaskAtom = atom<string | null>(null);

/** Percent complete of the selected level, for the entry card and level header. */
export const pathTo2000LevelCompletionAtom = atom((get) =>
  completionFromProgress(get(pathTo2000ProgressAtom), get(pathTo2000SelectedLevelAtom)),
);
