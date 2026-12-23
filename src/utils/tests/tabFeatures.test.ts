import { describe, expect, test } from "vitest";
import { hasBoardFeatures, hasDockLayout } from "@/utils/tabFeatures";

describe("tab feature availability", () => {
  test("dock layout only renders on workspace tabs", () => {
    expect(hasDockLayout("play")).toBe(true);
    expect(hasDockLayout("analysis")).toBe(true);
    expect(hasDockLayout("puzzles")).toBe(true);
    expect(hasDockLayout("new")).toBe(false);
    expect(hasDockLayout("gm")).toBe(false);
    expect(hasDockLayout(undefined)).toBe(false);
  });

  test("board features only render on play and analysis tabs", () => {
    expect(hasBoardFeatures("play")).toBe(true);
    expect(hasBoardFeatures("analysis")).toBe(true);
    expect(hasBoardFeatures("puzzles")).toBe(false);
    expect(hasBoardFeatures("gm")).toBe(false);
    expect(hasBoardFeatures(undefined)).toBe(false);
  });
});
