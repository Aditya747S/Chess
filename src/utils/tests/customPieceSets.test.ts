import { describe, expect, test } from "vitest";
import {
  type CustomPieceSet,
  customPieceSetCss,
  matchCustomPieceFile,
  missingCustomPieces,
} from "../customPieceSets";

describe("custom piece sets", () => {
  test("reads side and piece from common filenames", () => {
    expect(matchCustomPieceFile("wK.svg")).toBe("white-king");
    expect(matchCustomPieceFile("black-queen.png")).toBe("black-queen");
    expect(matchCustomPieceFile("king_white.svg")).toBe("white-king");
    expect(matchCustomPieceFile("bishop-black.svg")).toBe("black-bishop");
    expect(matchCustomPieceFile("bq.svg")).toBe("black-queen");
    expect(matchCustomPieceFile("queenwhite.png")).toBe("white-queen");
    expect(matchCustomPieceFile("logo.png")).toBeNull();
  });

  test("reports the pieces still missing", () => {
    expect(missingCustomPieces({ "white-king": "data:image/svg+xml,a" })).toHaveLength(11);
  });

  test("builds stylesheet rules from the stored images", () => {
    const set = {
      id: "custom-1",
      name: "Test",
      createdAt: 0,
      images: { "white-king": "data:image/svg+xml,a" },
    } as CustomPieceSet;
    expect(customPieceSetCss(set)).toBe(
      ".king.white { background-image: url('data:image/svg+xml,a'); }",
    );
  });
});
