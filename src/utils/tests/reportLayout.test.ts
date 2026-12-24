import type { MosaicNode } from "react-mosaic-component";
import { describe, expect, test } from "vitest";
import { placeReportBesideBoard } from "../reportLayout";

type View = "left" | "right" | "report" | "extra";

describe("placeReportBesideBoard", () => {
  test("wraps the board on the right and keeps the outer split", () => {
    const layout: MosaicNode<View> = {
      direction: "row",
      first: "left",
      second: "right",
      splitPercentage: 68,
    };

    expect(placeReportBesideBoard(layout, "right", "left", "report")).toEqual({
      direction: "row",
      first: {
        direction: "row",
        first: "left",
        second: "report",
        splitPercentage: 55,
      },
      second: "right",
      splitPercentage: 68,
    });
  });

  test("wraps the board on the left", () => {
    const layout: MosaicNode<View> = {
      direction: "row",
      first: "left",
      second: "right",
      splitPercentage: 68,
    };

    expect(placeReportBesideBoard(layout, "left", "left", "report")).toEqual({
      direction: "row",
      first: {
        direction: "row",
        first: "report",
        second: "left",
        splitPercentage: 45,
      },
      second: "right",
      splitPercentage: 68,
    });
  });

  test("places the report inside the branch that actually holds the board", () => {
    const layout: MosaicNode<View> = {
      direction: "row",
      first: "extra",
      second: {
        direction: "column",
        first: "left",
        second: "right",
        splitPercentage: 60,
      },
      splitPercentage: 25,
    };

    expect(placeReportBesideBoard(layout, "right", "left", "report")).toEqual({
      direction: "row",
      first: "extra",
      second: {
        direction: "column",
        first: {
          direction: "row",
          first: "left",
          second: "report",
          splitPercentage: 55,
        },
        second: "right",
        splitPercentage: 60,
      },
      splitPercentage: 25,
    });
  });

  test("leaves a layout without the board alone", () => {
    const layout: MosaicNode<View> = {
      direction: "row",
      first: "extra",
      second: "report",
      splitPercentage: 50,
    };

    expect(placeReportBesideBoard(layout, "left", "left", "report")).toBe(layout);
  });
});
