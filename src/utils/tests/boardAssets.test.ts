import { describe, expect, it } from "vitest";
import { normalizeBoardImage, normalizePieceSet } from "../boardAssets";

describe("board asset normalization", () => {
  it("replaces 2D assets that do not exist in 3D mode", () => {
    expect(normalizeBoardImage("aero-blue.svg", true)).toBe("Classic-Blue.png");
    expect(normalizePieceSet("merida", true)).toBe("Staunton");
  });

  it("replaces 3D assets that do not exist in 2D mode", () => {
    expect(normalizeBoardImage("Jade.png", false)).toBe("aero-blue.svg");
    expect(normalizePieceSet("Basic", false)).toBe("merida");
  });

  it("keeps assets that are valid for the selected mode", () => {
    expect(normalizeBoardImage("Jade.png", true)).toBe("Jade.png");
    expect(normalizePieceSet("Wood", true)).toBe("Wood");
    expect(normalizeBoardImage("wood3.jpg", false)).toBe("wood3.jpg");
    expect(normalizePieceSet("staunty", false)).toBe("staunty");
  });
});
