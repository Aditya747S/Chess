import { atom } from "jotai";
import { atomWithStorage, createJSONStorage } from "jotai/utils";
import { enginesAtom } from "./atoms";
import {
  clampRange,
  defaultRanges,
  ELO_FLAVOURS_KEY,
  ELO_RANGES_KEY,
  eloOpponentEngines,
  emptyEloFlavours,
  isEloFlavour,
  isValidRange,
  parseEloFlavours,
  parseEloRanges,
  updateRating,
  type EloFlavour,
  type EloFlavoursState,
  type EloRange,
  type EloRanges,
} from "@/utils/eloFlavours";

const STORAGE_OPTS = { getOnInit: true } as const;

/**
 * localStorage adapter that validates on read, so corrupt or old data never
 * reaches the UI. Falls back to the default state when storage is unavailable.
 */
const validatedStorage = {
  getItem: (key: string): string | null => {
    if (typeof localStorage === "undefined") return null;
    try {
      const raw = localStorage.getItem(key);
      return raw ? JSON.stringify(parseEloFlavours(JSON.parse(raw))) : null;
    } catch {
      return null;
    }
  },
  setItem: (key: string, value: string): void => {
    if (typeof localStorage === "undefined") return;
    try {
      localStorage.setItem(key, value);
    } catch {
      // Storage can be full or blocked; the in-memory atom still works.
    }
  },
  removeItem: (key: string): void => {
    if (typeof localStorage === "undefined") return;
    try {
      localStorage.removeItem(key);
    } catch {
      // Ignore, same as above.
    }
  },
};

const eloFlavoursStorageAtom = atomWithStorage<EloFlavoursState>(
  ELO_FLAVOURS_KEY,
  emptyEloFlavours(),
  createJSONStorage<EloFlavoursState>(() => validatedStorage),
  STORAGE_OPTS,
);

/** Every flavour's profile, keyed by flavour id. */
export const eloFlavoursAtom = atom((get) => get(eloFlavoursStorageAtom));

/** localStorage adapter for ranges: validates on read like the profiles one. */
const validatedRangesStorage = {
  ...validatedStorage,
  getItem: (key: string): string | null => {
    if (typeof localStorage === "undefined") return null;
    try {
      const raw = localStorage.getItem(key);
      return raw ? JSON.stringify(parseEloRanges(JSON.parse(raw))) : null;
    } catch {
      return null;
    }
  },
};

const eloRangesStorageAtom = atomWithStorage<EloRanges>(
  ELO_RANGES_KEY,
  defaultRanges(),
  createJSONStorage<EloRanges>(() => validatedRangesStorage),
  STORAGE_OPTS,
);

/** Selected Elo range per flavour. */
export const eloRangesAtom = atom((get) => get(eloRangesStorageAtom));

/** Stores one flavour's range; inverted ranges are rejected. */
export const eloSetRangeAtom = atom(
  null,
  (get, set, input: { flavour: EloFlavour; range: EloRange }) => {
    if (!isValidRange(input.range)) return;
    set(eloRangesStorageAtom, {
      ...get(eloRangesStorageAtom),
      [input.flavour]: clampRange(input.range, input.flavour),
    });
  },
);

/** Flavour the rated game window and ribbon show by default. */
const selectedFlavourStorageAtom = atomWithStorage<EloFlavour>(
  "elo-flavour-selected",
  "lichess",
  undefined,
  STORAGE_OPTS,
);

/** Selected flavour, falling back to Lichess if storage holds an unknown one. */
export const eloFlavourSelectedAtom = atom(
  (get) => {
    const value = get(selectedFlavourStorageAtom);
    return isEloFlavour(value) ? value : "lichess";
  },
  (_get, set, flavour: EloFlavour) => set(selectedFlavourStorageAtom, flavour),
);

/** Profile of the currently selected flavour. */
export const eloProfileAtom = atom(
  (get) => get(eloFlavoursStorageAtom).profiles[get(eloFlavourSelectedAtom)],
);

/** Local engines usable as Elo-rated opponents, loaded ones first. */
export const eloOpponentEnginesAtom = atom((get) => eloOpponentEngines(get(enginesAtom) ?? []));

/** Whether at least one compatible local engine exists, so Elo play can be offered. */
export const eloPlayAvailableAtom = atom((get) => get(eloOpponentEnginesAtom).length > 0);

export interface EloResultInput {
  flavour: EloFlavour;
  opponentElo: number;
  /** Win 1, draw 0.5, loss 0. */
  score: number;
}

/** Records one finished game in exactly one flavour's profile. */
export const eloRecordAtom = atom(null, (get, set, input: EloResultInput) => {
  const state = get(eloFlavoursStorageAtom);
  const profile = state.profiles[input.flavour] ?? emptyEloFlavours().profiles[input.flavour];
  set(eloFlavoursStorageAtom, {
    ...state,
    profiles: {
      ...state.profiles,
      [input.flavour]: updateRating(profile, input.opponentElo, input.score),
    },
  });
});

export const eloResetAtom = atom(null, (_get, set) => {
  set(eloFlavoursStorageAtom, emptyEloFlavours());
});
