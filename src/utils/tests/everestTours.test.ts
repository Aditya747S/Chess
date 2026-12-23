import { describe, expect, test } from "vitest";
import { decodeXpv, parseEverestStr } from "@/utils/everestTours";

const SAMPLE = `[
  {'TOURNEY': 'Test Open', 'GAMES': [
    {'LABELS': [['Event', 'Test Open'], ['White', 'O\\'Neil, Pat'], ['Black', 'Doe, Jane']], 'XPV': 'FVn^@Osd\\n'},
    {'LABELS': [['Event', 'Test Open'], ['FEN', '4k3/8/8/8/8/8/4P3/4K3 w - - 0 1']], 'XPV': 'FV'},
  ]},
]`;

describe("Everest .str reader", () => {
  test("reads tourneys, labels and decoded UCI moves", () => {
    const tours = parseEverestStr(SAMPLE);
    expect(tours).toHaveLength(1);
    expect(tours[0].name).toBe("Test Open");
    expect(tours[0].games[0].labels.White).toBe("O'Neil, Pat");
    expect(tours[0].games[0].moves).toEqual(["e2e4", "e7e5", "g1f3", "b8c6"]);
    expect(tours[0].games[1].fen).toBe("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1");
    expect(tours[0].games[1].moves).toEqual(["e2e4"]);
  });

  test("decodes a FEN prefix and promotions", () => {
    expect(decodeXpv("|4k3/8/8/8/8/8/4P3/4K3 w - - 0 1|FV")).toEqual({
      fen: "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1",
      moves: ["e2e4"],
    });
    // e7e8q: e7 -> n, e8 -> v, promotion queen -> 2.
    expect(decodeXpv("nv2").moves).toEqual(["e7e8q"]);
  });

  test("tolerates empty or broken text", () => {
    expect(parseEverestStr("")).toEqual([]);
    expect(parseEverestStr("not a python literal")).toEqual([]);
    expect(parseEverestStr("[{'TOURNEY': 'x'}]")).toEqual([]);
    expect(decodeXpv("FV!")).toEqual({ moves: ["e2e4"] });
  });
});
