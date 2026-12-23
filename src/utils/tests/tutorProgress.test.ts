import { describe, expect, test } from "vitest";
import {
  emptyTutorProgress,
  getGradeProgress,
  isRivalUnlocked,
  levelPassed,
  loadTutorProgress,
  nextRecommendedRival,
  parseTutorProgress,
  recordTutorGame,
  remainingHints,
  requiredPointsForElo,
  resetTutorProgress,
  saveTutorProgress,
  summarizeTutorProgress,
  totalTutorPoints,
  TUTOR_PROGRESS_KEY,
  type TutorGradeId,
  type TutorProgress,
  type TutorProgressStorage,
} from "@/utils/tutorProgress";

function passBoth(gradeId: TutorGradeId, progress: TutorProgress = emptyTutorProgress()) {
  const first = recordTutorGame(progress, {
    rivalId: "rival",
    gradeId,
    color: "white",
    won: true,
  });
  return recordTutorGame(first, {
    rivalId: "rival",
    gradeId,
    color: "black",
    won: true,
  });
}

function memoryStorage(): TutorProgressStorage {
  const items = new Map<string, string>();
  return {
    getItem: (key) => items.get(key) ?? null,
    setItem: (key, value) => void items.set(key, value),
    removeItem: (key) => void items.delete(key),
  };
}

describe("tutor progress", () => {
  test("Elo groups gate rivals by accumulated points", () => {
    expect(requiredPointsForElo(1200)).toBe(0);
    expect(requiredPointsForElo(1999)).toBe(0);
    expect(requiredPointsForElo(2000)).toBe(600);
    expect(requiredPointsForElo(2400)).toBe(600);
    expect(requiredPointsForElo(2401)).toBe(1800);
    expect(requiredPointsForElo(2599)).toBe(1800);
    expect(requiredPointsForElo(2600)).toBe(3600);
    expect(requiredPointsForElo(2799)).toBe(3600);
    expect(requiredPointsForElo(2800)).toBe(6000);
    expect(requiredPointsForElo(3400)).toBe(6000);

    expect(isRivalUnlocked(2000, 599)).toBe(false);
    expect(isRivalUnlocked(2000, 600)).toBe(true);
    expect(isRivalUnlocked(2800, 5999)).toBe(false);
  });

  test("a level passes only after winning as both colours", () => {
    let progress = emptyTutorProgress();
    progress = recordTutorGame(progress, {
      rivalId: "rival",
      gradeId: "beginner",
      color: "white",
      won: true,
    });
    expect(levelPassed(getGradeProgress(progress, "rival", "beginner"))).toBe(false);
    expect(getGradeProgress(progress, "rival", "beginner").points).toBe(0);

    progress = recordTutorGame(progress, {
      rivalId: "rival",
      gradeId: "beginner",
      color: "black",
      won: false,
    });
    expect(levelPassed(getGradeProgress(progress, "rival", "beginner"))).toBe(false);

    progress = recordTutorGame(progress, {
      rivalId: "rival",
      gradeId: "beginner",
      color: "black",
      won: true,
    });
    expect(levelPassed(getGradeProgress(progress, "rival", "beginner"))).toBe(true);
  });

  test("points are level x grade value and awarded once", () => {
    expect(getGradeProgress(passBoth("beginner"), "rival", "beginner").points).toBe(5);
    expect(getGradeProgress(passBoth("amateur"), "rival", "amateur").points).toBe(20);
    expect(getGradeProgress(passBoth("gm"), "rival", "gm").points).toBe(960);

    const passed = passBoth("beginner");
    const replayed = recordTutorGame(passed, {
      rivalId: "rival",
      gradeId: "beginner",
      color: "white",
      won: true,
    });
    expect(getGradeProgress(replayed, "rival", "beginner").points).toBe(5);
    expect(totalTutorPoints(replayed)).toBe(5);
    expect(summarizeTutorProgress(replayed).passedLevels).toBe(1);
  });

  test("hints are a per-game budget that cannot go below zero", () => {
    expect(remainingHints("beginner", 0)).toBe(7);
    expect(remainingHints("beginner", 6)).toBe(1);
    expect(remainingHints("beginner", 7)).toBe(0);
    expect(remainingHints("beginner", 12)).toBe(0);
    expect(remainingHints("gm", 0)).toBe(0);

    const progress = recordTutorGame(emptyTutorProgress(), {
      rivalId: "rival",
      gradeId: "beginner",
      color: "white",
      won: false,
      hintsUsed: 3,
    });
    expect(getGradeProgress(progress, "rival", "beginner").hintsUsed).toBe(3);
    expect(summarizeTutorProgress(progress).hintsUsed).toBe(3);
  });

  test("reset clears progress", () => {
    const progress = passBoth("master");
    expect(totalTutorPoints(progress)).toBeGreaterThan(0);
    expect(resetTutorProgress()).toEqual(emptyTutorProgress());
    expect(totalTutorPoints(resetTutorProgress())).toBe(0);
  });

  test("recommends the lowest unlocked rival with an unpassed grade", () => {
    const rivals = [
      { id: "strong", elo: 2800 },
      { id: "weak", elo: 1500 },
    ];
    expect(nextRecommendedRival(rivals, emptyTutorProgress())?.id).toBe("weak");
  });

  test("persists a versioned schema and ignores unknown versions", () => {
    const storage = memoryStorage();
    const progress = passBoth("candidate-master");
    saveTutorProgress(storage, progress);
    expect(storage.getItem(TUTOR_PROGRESS_KEY)).toContain('"version":1');
    expect(loadTutorProgress(storage)).toEqual(progress);

    expect(parseTutorProgress({ version: 0, rivals: {} })).toEqual(emptyTutorProgress());
    expect(parseTutorProgress(null)).toEqual(emptyTutorProgress());

    storage.setItem(TUTOR_PROGRESS_KEY, "not json");
    expect(loadTutorProgress(storage)).toEqual(emptyTutorProgress());
  });
});
