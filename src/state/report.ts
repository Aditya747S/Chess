import { atom } from "jotai";
import { atomFamily } from "jotai/utils";
import type { AnnotatedLine } from "@/utils/annotatedPgn";

/** Engine lines captured by the last report run, kept per tab across panel remounts. */
export const reportLinesFamily = atomFamily((_tab: string) => atom<AnnotatedLine[][] | null>(null));
/** Whether the full game-report dock is open for a tab. */
export const reportOpenFamily = atomFamily((_tab: string) => atom(false));
/** Whether the report dock is collapsed to its restore bar. */
export const reportMinimizedFamily = atomFamily((_tab: string) => atom(false));
// Report ids currently running (e.g. `report_${tab}`), used for close guards.
export const runningReportIdsAtom = atom<string[]>([]);
// Tabs waiting for confirmation before closing while a report is running.
export const pendingReportCloseTabsAtom = atom<string[]>([]);
