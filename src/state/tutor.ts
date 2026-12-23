import { atom } from "jotai";
import { atomWithStorage } from "jotai/utils";
import {
  emptyTutorProgress,
  recordTutorGame,
  summarizeTutorProgress,
  TUTOR_PROGRESS_KEY,
  type TutorGameInput,
  type TutorGradeId,
  type TutorProgress,
} from "@/utils/tutorProgress";

/** Grade and rival selected in the rated-game tutor section. */
export const tutorGradeAtom = atom<TutorGradeId>("beginner");
export const tutorRivalAtom = atom<string | null>(null);

const tutorProgressStorageAtom = atomWithStorage<TutorProgress>(
  TUTOR_PROGRESS_KEY,
  emptyTutorProgress(),
  undefined,
  { getOnInit: true },
);

/** Persisted progress, derived for read-only consumers. */
export const tutorProgressAtom = atom((get) => get(tutorProgressStorageAtom));
export const tutorSummaryAtom = atom((get) =>
  summarizeTutorProgress(get(tutorProgressStorageAtom)),
);

export const tutorRecordAtom = atom(null, (get, set, input: TutorGameInput) => {
  set(tutorProgressStorageAtom, recordTutorGame(get(tutorProgressStorageAtom), input));
});

export const tutorResetAtom = atom(null, (_get, set) => {
  set(tutorProgressStorageAtom, emptyTutorProgress());
});
