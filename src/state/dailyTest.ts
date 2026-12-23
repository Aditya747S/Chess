import { atomWithStorage } from "jotai/utils";
import {
  CHALLENGE_101_STORAGE_KEY,
  DAILY_TEST_STORAGE_KEY,
  type HistoryMap,
  STRENGTH_STORAGE_KEY,
  type StrengthAttempt,
} from "@/utils/dailyTest";

/** Daily test results by date, persisted in localStorage. */
export const dailyTestHistoryAtom = atomWithStorage<HistoryMap>(
  DAILY_TEST_STORAGE_KEY,
  {},
  undefined,
  { getOnInit: true },
);

/** Challenge 101 day totals by date. */
export const challenge101HistoryAtom = atomWithStorage<HistoryMap>(
  CHALLENGE_101_STORAGE_KEY,
  {},
  undefined,
  { getOnInit: true },
);

/** Strength estimate attempts, newest first. */
export const strengthAttemptsAtom = atomWithStorage<StrengthAttempt[]>(
  STRENGTH_STORAGE_KEY,
  [],
  undefined,
  { getOnInit: true },
);
