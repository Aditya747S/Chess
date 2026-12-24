import { atom } from "jotai";
import { atomFamily, atomWithStorage } from "jotai/utils";
import { currentTabAtom, engineMovesFamily } from "@/state/atoms";
import { annotateNotation, collectNotationMoves, type MoveAnnotation } from "@/utils/autoAnalysis";
import type { TreeNode } from "@/utils/treeReducer";

export const autoAnalysisEnabledAtom = atomWithStorage<boolean>(
  "wb-auto-analysis",
  false,
  undefined,
  { getOnInit: true },
);

/** Read or toggle auto analysis; a boolean sets it, nothing flips it. */
export const autoAnalysisToggleAtom = atom(
  (get) => get(autoAnalysisEnabledAtom),
  (_get, set, value?: boolean) => set(autoAnalysisEnabledAtom, (previous) => value ?? !previous),
);

/** What the controller last handed to the annotation pass for one tab. */
export type AutoAnalysisSource = {
  engineId: string;
  rootFen: string;
  variant: string | null;
  root: TreeNode;
};

export const autoAnalysisSourceFamily = atomFamily((_tab: string) =>
  atom<AutoAnalysisSource | null>(null),
);

/** Whether the kibitzer should search for this tab right now (position not over). */
export const autoAnalysisActiveFamily = atomFamily((_tab: string) => atom<boolean>(false));

const EMPTY_ANNOTATIONS: Map<string, MoveAnnotation> = new Map();

/**
 * True while an analysis tab has a source and the user left auto analysis on.
 * The eval listener includes this in its kibitzer gate, so no extra process
 * is started: it drives the primary kibitzer it already owns.
 */
export const autoAnalysisNeededAtom = atom((get) => {
  const tab = get(currentTabAtom);
  if (!tab || tab.type !== "analysis") return false;
  if (!get(autoAnalysisEnabledAtom)) return false;
  return get(autoAnalysisActiveFamily(tab.value));
});

/** Per-move annotations by node id, read from the primary kibitzer's lines. */
export const autoAnalysisAnnotationsFamily = atomFamily((tab: string) =>
  atom((get) => {
    if (!get(autoAnalysisEnabledAtom)) return EMPTY_ANNOTATIONS;
    const source = get(autoAnalysisSourceFamily(tab));
    if (!source) return EMPTY_ANNOTATIONS;
    const engineMoves = get(engineMovesFamily({ tab, engine: source.engineId }));
    return annotateNotation(
      collectNotationMoves(source.root, source.variant),
      source.rootFen,
      (key) =>
        engineMoves.get(key)?.map((line) => ({
          score: line.score.value,
          uciMoves: line.uciMoves,
          sanMoves: line.sanMoves,
          wdl: line.score.wdl,
        })),
    );
  }),
);
