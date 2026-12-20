import { expect, test } from "vitest";
import { pieceImagesFromCss } from "./BoardGalleries";

test("pieceImagesFromCss maps white piece roles to their images", () => {
  const css = [
    ".pawn.white {background-image:url('data:image/svg+xml;base64,abc')}",
    ".king.white{background-image:url('data:image/png;base64,def')}",
    ".pawn.black {background-image:url('data:image/svg+xml;base64,ghi')}",
  ].join("\n");

  expect(pieceImagesFromCss(css)).toEqual({
    pawn: "data:image/svg+xml;base64,abc",
    king: "data:image/png;base64,def",
  });
});
