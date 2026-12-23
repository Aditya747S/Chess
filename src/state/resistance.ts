import { atom } from "jotai";
import { atomWithStorage } from "jotai/utils";

export interface ResistanceRecord {
  bestPlies: number;
  lastResult: "won" | "failed" | null;
  lastPlies: number;
}

const RESISTANCE_RECORD_KEY = "resistance-record";

const emptyRecord: ResistanceRecord = { bestPlies: 0, lastResult: null, lastPlies: 0 };

const resistanceRecordStorageAtom = atomWithStorage<ResistanceRecord>(
  RESISTANCE_RECORD_KEY,
  emptyRecord,
  undefined,
  { getOnInit: true },
);

/** Persisted best survival and the last finished run. */
export const resistanceRecordAtom = atom((get) => get(resistanceRecordStorageAtom));

export const resistanceBestAtom = atom((get) => get(resistanceRecordStorageAtom).bestPlies);

export const resistanceRecordResultAtom = atom(
  null,
  (get, set, input: { plies: number; won: boolean }) => {
    const previous = get(resistanceRecordStorageAtom);
    set(resistanceRecordStorageAtom, {
      bestPlies: Math.max(previous.bestPlies, input.plies),
      lastResult: input.won ? "won" : "failed",
      lastPlies: input.plies,
    });
  },
);
