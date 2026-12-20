import { expect, test } from "vitest";
import type { PuzzleDatabaseInfo } from "@/bindings";
import { isPuzzleDatabaseInstalled } from "../puzzles";

function puzzleDb(title: string): PuzzleDatabaseInfo {
  return {
    title,
    description: "",
    puzzleCount: 1,
    storageSize: BigInt(1),
    path: `/puzzles/${title}`,
  };
}

test("matches installed puzzle databases with or without duckdb extension", () => {
  expect(
    isPuzzleDatabaseInstalled([puzzleDb("Lichess Puzzles 2026.duckdb")], "Lichess Puzzles 2026"),
  ).toBe(true);
  expect(
    isPuzzleDatabaseInstalled([puzzleDb("Lichess Puzzles 2026")], "Lichess Puzzles 2026.duckdb"),
  ).toBe(true);
  expect(
    isPuzzleDatabaseInstalled([puzzleDb("Lichess Puzzles 2026.db3")], "Lichess Puzzles 2026"),
  ).toBe(true);
});

test("does not treat other puzzle databases as installed", () => {
  expect(isPuzzleDatabaseInstalled([], "Lichess Puzzles 2026")).toBe(false);
  expect(
    isPuzzleDatabaseInstalled([puzzleDb("Other Puzzles.duckdb")], "Lichess Puzzles 2026"),
  ).toBe(false);
});
