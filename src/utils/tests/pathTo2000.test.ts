import { describe, expect, test } from "vitest";
import {
  buildCampaign,
  campaignCompletion,
  completionFromProgress,
  findMateLine,
  isLevelUnlocked,
  legalLine,
  levelCompletion,
  nextUnfinishedTask,
  parseOpeningLines,
  parsePlayers,
  recordAttempt,
  sampleEvenly,
  solutionToUci,
  stripVariations,
  type PathLevel,
  type PathProgress,
  type PathTask,
} from "@/utils/pathTo2000";

const START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

function task(id: string): PathTask {
  return {
    id,
    kind: "puzzle",
    level: 1,
    startFen: START,
    prefix: [],
    solution: [],
    label: id,
  };
}

function level(number: number, taskIds: string[]): PathLevel {
  const tasks = taskIds.map(task);
  return {
    number,
    name: `Level ${number}`,
    icon: "",
    sparring: { name: "Partner", date: "", rating: 1000, style: "balanced" },
    tasks,
    cells: tasks.map((t, i) => ({ cellId: i, task: t, status: "pending" })),
    exits: { white: 4, black: 60 },
  };
}

describe("parsePlayers", () => {
  test("keeps valid tuples and skips malformed entries", () => {
    const json = JSON.stringify([
      ["Ana", "2024-01-02", 1200, "tactical"],
      ["Bo"],
      "nope",
      ["Cid", "2024-03-04", "1500", "positional"],
      ["Dee", "2024-05-06", 1700, "balanced"],
    ]);
    expect(parsePlayers(json)).toEqual([
      { name: "Ana", date: "2024-01-02", rating: 1200, style: "tactical" },
      { name: "Dee", date: "2024-05-06", rating: 1700, style: "balanced" },
    ]);
    expect(parsePlayers("not json")).toEqual([]);
  });
});

describe("parseOpeningLines", () => {
  test("groups moves by level and ignores bad lines", () => {
    const lines = parseOpeningLines("1|e2e4 e7e5\n2|d2d4\n# comment\nx|a2a3\n1|");
    expect(lines).toEqual([
      { level: 1, moves: ["e2e4", "e7e5"] },
      { level: 2, moves: ["d2d4"] },
    ]);
  });
});

describe("solution parsing", () => {
  test("stripVariations removes nested sidelines", () => {
    expect(stripVariations("1. e4 (1. d4 (1... d5) 2. c4) e5")).toBe("1. e4  e5");
  });

  test("converts a PGN fragment to UCI moves on the main line", () => {
    expect(solutionToUci(START, "1. e4 e5 2. Nf3 (2. d4 d5) Nc6")).toEqual([
      "e2e4",
      "e7e5",
      "g1f3",
      "b8c6",
    ]);
  });

  test("handles move numbers, check marks and the trailing theme field", () => {
    const fen = "6k1/5ppp/8/8/8/8/8/R6K w - - 0 1";
    expect(solutionToUci(fen, " 52. Ra8# ( 52. Rb1 )|mate backRankMate")).toEqual(["a1a8"]);
  });

  test("stops at the first unreadable move", () => {
    expect(solutionToUci(START, "1. e4 nonsense e5")).toEqual(["e2e4"]);
  });
});

describe("legalLine", () => {
  test("cuts a line at the first illegal move", () => {
    expect(legalLine(START, ["e2e4", "e7e5", "e2e4"])).toEqual(["e2e4", "e7e5"]);
  });
});

describe("findMateLine", () => {
  test("finds a mate in one", () => {
    expect(findMateLine("6k1/5ppp/8/8/8/8/8/R6K w - - 0 1")).toEqual(["a1a8"]);
  });

  test("returns null for a quiet position", () => {
    expect(findMateLine("8/8/8/4k3/8/8/8/4K3 w - - 0 1")).toBeNull();
  });
});

describe("buildCampaign", () => {
  test("builds six Lucas levels with 64-cell boards, exits, and real task types", () => {
    const campaign = buildCampaign({
      openingsText: "1|e2e4 e7e5 g1f3 b8c6\n1|d2d4 d7d5 c2c4\n2|e2e4 c7c5 g1f3 d7d6",
      playersJson: JSON.stringify([
        ["Ana", "2024-01-02", 1200, "tactical"],
        ["Dee", "2024-05-06", 1700, "balanced"],
      ]),
      puzzleTexts: ["6k1/5ppp/8/8/8/8/8/R6K w - - 0 1|x|1. Ra8#|mate", "", "", "", "", ""],
      endingTexts: ["6k1/5ppp/8/8/8/8/8/R6K w - - 0 1", "", "", "", "", ""],
    });
    expect(campaign.levels).toHaveLength(6);
    const first = campaign.levels[0];
    expect(first.name).toBe("Beginner");
    expect(first.sparring.name).toBe("Ana");
    expect(first.cells).toHaveLength(64);
    expect(first.exits).toEqual({ white: 4, black: 60 }); // e1/e8
    expect(first.cells[4].task?.kind).toBe("exit");
    expect(first.cells[60].task?.kind).toBe("exit");
    expect(first.tasks.length).toBeGreaterThan(10);
    expect(first.tasks.some((t) => t.kind === "opening")).toBe(true);
    expect(first.tasks.some((t) => t.kind === "tamer")).toBe(true);
    expect(first.tasks.some((t) => t.kind === "ending")).toBe(true);
    expect(first.tasks.some((t) => t.kind === "coordinates")).toBe(true);
    expect(first.tasks.some((t) => t.kind === "writing")).toBe(true);
    expect(first.tasks.some((t) => t.kind === "lights")).toBe(true);
    expect(campaign.levels[5].sparring.name).toBe("Dee");
  });
});

describe("progress", () => {
  const levels = [level(1, ["a", "b", "c", "d"]), level(2, ["e"])];

  test("records attempts, keeps the best score and never un-dones a task", () => {
    let progress: PathProgress = {};
    progress = recordAttempt(progress, "a", false, 2);
    expect(progress.a).toEqual({ done: false, attempts: 1, best: 0 });
    progress = recordAttempt(progress, "a", true, 1);
    expect(progress.a).toEqual({ done: true, attempts: 2, best: 80 });
    progress = recordAttempt(progress, "a", false, 5);
    expect(progress.a).toEqual({ done: true, attempts: 3, best: 80 });
  });

  test("unlocks the next level at the threshold", () => {
    let progress: PathProgress = {};
    expect(levelCompletion(levels[0], progress)).toBe(0);
    expect(isLevelUnlocked(levels, progress, 1)).toBe(true);
    expect(isLevelUnlocked(levels, progress, 2)).toBe(false);
    for (const id of ["a", "b"]) progress = recordAttempt(progress, id, true, 0);
    expect(levelCompletion(levels[0], progress)).toBe(50);
    expect(isLevelUnlocked(levels, progress, 2)).toBe(false);
    progress = recordAttempt(progress, "c", true, 0);
    expect(levelCompletion(levels[0], progress)).toBe(75);
    expect(isLevelUnlocked(levels, progress, 2)).toBe(true);
  });

  test("picks the next unfinished task", () => {
    let progress: PathProgress = {};
    expect(nextUnfinishedTask(levels[0], progress)?.id).toBe("a");
    progress = recordAttempt(progress, "a", true, 0);
    expect(nextUnfinishedTask(levels[0], progress)?.id).toBe("b");
    for (const id of ["b", "c", "d"]) progress = recordAttempt(progress, id, true, 0);
    expect(nextUnfinishedTask(levels[0], progress)).toBeNull();
  });

  test("summarises completion for the entry card and the whole campaign", () => {
    const progress: PathProgress = {
      "1-opening-0": { done: true, attempts: 1, best: 100 },
      "2-puzzle-0": { done: true, attempts: 1, best: 100 },
    };
    expect(completionFromProgress(progress, 1)).toBe(4);
    expect(completionFromProgress(progress, 2)).toBe(4);
    expect(campaignCompletion(levels, progress)).toBe(0);
    let done: PathProgress = {};
    for (const id of ["a", "b", "c", "d", "e"]) done = recordAttempt(done, id, true, 0);
    expect(campaignCompletion(levels, done)).toBe(100);
  });
});

describe("sampleEvenly", () => {
  test("returns distinct, evenly spread items", () => {
    const picked = sampleEvenly([0, 1, 2, 3, 4, 5, 6, 7, 8, 9], 4);
    expect(picked).toEqual([0, 2, 5, 7]);
    expect(new Set(picked).size).toBe(4);
    expect(sampleEvenly([1, 2], 5)).toEqual([1, 2]);
  });
});
