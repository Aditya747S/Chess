/**
 * Progress model for graded tutor games against engine rivals.
 *
 * Every rival has one record per grade. A grade is passed only after winning
 * with both colours; a pass awards `level x grade value` points, and the
 * accumulated points unlock stronger (higher Elo) rivals.
 */

export const TUTOR_GRADES = [
  { id: "beginner", label: "Beginner", level: 1, hints: 7, points: 5 },
  { id: "amateur", label: "Amateur", level: 2, hints: 5, points: 10 },
  { id: "candidate-master", label: "Candidate Master", level: 3, hints: 3, points: 20 },
  { id: "master", label: "Master", level: 4, hints: 2, points: 40 },
  { id: "candidate-gm", label: "Candidate GM", level: 5, hints: 1, points: 80 },
  { id: "gm", label: "GM", level: 6, hints: 0, points: 160 },
] as const;

export type TutorGrade = (typeof TUTOR_GRADES)[number];
export type TutorGradeId = TutorGrade["id"];

/** Elo of a rival without a known rating: low enough to be unlocked from the start. */
export const DEFAULT_RIVAL_ELO = 1500;

export const TUTOR_PROGRESS_KEY = "tutor-progress";
export const TUTOR_PROGRESS_VERSION = 1;

export interface TutorGradeProgress {
  whiteWon: boolean;
  blackWon: boolean;
  hintsUsed: number;
  points: number;
}

export interface TutorProgress {
  version: typeof TUTOR_PROGRESS_VERSION;
  /** rivalId -> gradeId -> record */
  rivals: Record<string, Record<string, TutorGradeProgress>>;
}

export interface TutorSummary {
  points: number;
  passedLevels: number;
  hintsUsed: number;
}

export interface TutorGameInput {
  rivalId: string;
  gradeId: TutorGradeId;
  color: "white" | "black";
  won: boolean;
  hintsUsed?: number;
}

export interface TutorRival {
  id: string;
  name?: string;
  elo: number;
}

export function gradeById(id: TutorGradeId): TutorGrade {
  return TUTOR_GRADES.find((grade) => grade.id === id) ?? TUTOR_GRADES[0];
}

/** Points a passed grade is worth: its level times its grade value. */
export function gradeLevelPoints(id: TutorGradeId): number {
  const grade = gradeById(id);
  return grade.level * grade.points;
}

/** Hints left in the current game for a grade. */
export function remainingHints(id: TutorGradeId, hintsUsed: number): number {
  return Math.max(0, gradeById(id).hints - Math.max(0, hintsUsed));
}

/**
 * Points needed to play a rival of this Elo:
 * <2000 -> 0, 2000-2400 -> 600, 2401-2599 -> 1800, 2600-2799 -> 3600,
 * 2800-3400 -> 6000.
 */
export function requiredPointsForElo(elo: number): number {
  if (!Number.isFinite(elo) || elo < 2000) return 0;
  if (elo <= 2400) return 600;
  if (elo <= 2599) return 1800;
  if (elo <= 2799) return 3600;
  return 6000;
}

export function isRivalUnlocked(elo: number, points: number): boolean {
  return points >= requiredPointsForElo(elo);
}

export function emptyGradeProgress(): TutorGradeProgress {
  return { whiteWon: false, blackWon: false, hintsUsed: 0, points: 0 };
}

export function emptyTutorProgress(): TutorProgress {
  return { version: TUTOR_PROGRESS_VERSION, rivals: {} };
}

export function getGradeProgress(
  progress: TutorProgress,
  rivalId: string,
  gradeId: TutorGradeId,
): TutorGradeProgress {
  return { ...emptyGradeProgress(), ...progress.rivals[rivalId]?.[gradeId] };
}

/** A level is passed only by winning as both white and black. */
export function levelPassed(record: TutorGradeProgress): boolean {
  return record.whiteWon && record.blackWon;
}

export function totalTutorPoints(progress: TutorProgress): number {
  let total = 0;
  for (const grades of Object.values(progress.rivals)) {
    for (const record of Object.values(grades)) total += record.points;
  }
  return total;
}

export function summarizeTutorProgress(progress: TutorProgress): TutorSummary {
  let points = 0;
  let passedLevels = 0;
  let hintsUsed = 0;
  for (const grades of Object.values(progress.rivals)) {
    for (const record of Object.values(grades)) {
      points += record.points;
      hintsUsed += record.hintsUsed;
      if (levelPassed(record)) passedLevels += 1;
    }
  }
  return { points, passedLevels, hintsUsed };
}

/** Records one finished game. Points are awarded once, when both colours are won. */
export function recordTutorGame(progress: TutorProgress, input: TutorGameInput): TutorProgress {
  const current = getGradeProgress(progress, input.rivalId, input.gradeId);
  const next: TutorGradeProgress = {
    ...current,
    hintsUsed: current.hintsUsed + Math.max(0, Math.floor(input.hintsUsed ?? 0)),
  };
  if (input.won) {
    if (input.color === "white") next.whiteWon = true;
    else next.blackWon = true;
  }
  if (next.points === 0 && levelPassed(next)) {
    next.points = gradeLevelPoints(input.gradeId);
  }

  const unchanged =
    next.whiteWon === current.whiteWon &&
    next.blackWon === current.blackWon &&
    next.hintsUsed === current.hintsUsed &&
    next.points === current.points;
  if (unchanged) return progress;

  return {
    ...progress,
    rivals: {
      ...progress.rivals,
      [input.rivalId]: {
        ...progress.rivals[input.rivalId],
        [input.gradeId]: next,
      },
    },
  };
}

/** First unlocked rival that still has an unpassed grade, in ascending Elo. */
export function nextRecommendedRival(
  rivals: readonly TutorRival[],
  progress: TutorProgress,
): TutorRival | null {
  const points = totalTutorPoints(progress);
  const ordered = [...rivals].sort((a, b) => a.elo - b.elo);
  for (const rival of ordered) {
    if (!isRivalUnlocked(rival.elo, points)) continue;
    const complete = TUTOR_GRADES.every((grade) =>
      levelPassed(getGradeProgress(progress, rival.id, grade.id)),
    );
    if (!complete) return rival;
  }
  return null;
}

export function resetTutorProgress(): TutorProgress {
  return emptyTutorProgress();
}

/** Validates and normalizes persisted data; unknown versions reset to empty. */
export function parseTutorProgress(raw: unknown): TutorProgress {
  if (!raw || typeof raw !== "object") return emptyTutorProgress();
  const value = raw as { version?: unknown; rivals?: unknown };
  if (value.version !== TUTOR_PROGRESS_VERSION) return emptyTutorProgress();
  if (!value.rivals || typeof value.rivals !== "object") return emptyTutorProgress();

  const rivals: TutorProgress["rivals"] = {};
  for (const [rivalId, rawGrades] of Object.entries(value.rivals as Record<string, unknown>)) {
    if (!rawGrades || typeof rawGrades !== "object") continue;
    const grades: Record<string, TutorGradeProgress> = {};
    for (const [gradeId, rawRecord] of Object.entries(rawGrades as Record<string, unknown>)) {
      if (!rawRecord || typeof rawRecord !== "object") continue;
      const record = rawRecord as Partial<TutorGradeProgress>;
      grades[gradeId] = {
        whiteWon: record.whiteWon === true,
        blackWon: record.blackWon === true,
        hintsUsed:
          typeof record.hintsUsed === "number" && Number.isFinite(record.hintsUsed)
            ? Math.max(0, Math.floor(record.hintsUsed))
            : 0,
        points:
          typeof record.points === "number" && Number.isFinite(record.points)
            ? Math.max(0, record.points)
            : 0,
      };
    }
    rivals[rivalId] = grades;
  }
  return { version: TUTOR_PROGRESS_VERSION, rivals };
}

export interface TutorProgressStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export function loadTutorProgress(storage: TutorProgressStorage): TutorProgress {
  try {
    const raw = storage.getItem(TUTOR_PROGRESS_KEY);
    return raw ? parseTutorProgress(JSON.parse(raw)) : emptyTutorProgress();
  } catch {
    return emptyTutorProgress();
  }
}

export function saveTutorProgress(storage: TutorProgressStorage, progress: TutorProgress): void {
  storage.setItem(TUTOR_PROGRESS_KEY, JSON.stringify(progress));
}

export function clearTutorProgress(storage: TutorProgressStorage): void {
  storage.removeItem(TUTOR_PROGRESS_KEY);
}
