import { describe, expect, it } from "vitest";
import {
  decodeXpv,
  filterGamesBySide,
  gamesMatchingMoves,
  gmAssetUrl,
  gmCollectionFileName,
  loadGmGames,
  mergeGmCollections,
  mostCommonMove,
  moveFrequency,
  parseXgm,
  parseXgmLine,
} from "@/utils/gmGames";

const PROMO_CODE: Record<string, string> = { q: "2", r: "3", b: "4", n: "5" };

function squareCode(square: string): number {
  return (square.charCodeAt(1) - 49) * 8 + (square.charCodeAt(0) - 97) + 58;
}

function encodeXpv(moves: string[]): string {
  return moves
    .map((move) => {
      const promotion = move[4] ? PROMO_CODE[move[4]] : "";
      return `${String.fromCharCode(squareCode(move.slice(0, 2)))}${String.fromCharCode(
        squareCode(move.slice(2, 4)),
      )}${promotion}`;
    })
    .join("");
}

function gameLine(moves: string[], color = "W", opponent = "Rival, One"): string {
  return `${encodeXpv(moves)}|Test Open|${opponent}|2020.01.01|C20|1-0|${color}`;
}

describe("xpv decoding", () => {
  it("expands square pairs and keeps the move order", () => {
    expect(decodeXpv(encodeXpv(["e2e4", "e7e5", "g1f3"]))).toEqual(["e2e4", "e7e5", "g1f3"]);
  });

  it("encodes a known move as the documented characters", () => {
    expect(encodeXpv(["e2e4"])).toBe("FV");
    expect(decodeXpv("FV")).toEqual(["e2e4"]);
  });

  it("decodes a real collection prefix", () => {
    expect(decodeXpv("CKph<Cxg;L")).toEqual(["b2b3", "g7g6", "c1b2", "g8f6", "b1c3"]);
  });

  it("decodes promotions", () => {
    expect(decodeXpv(encodeXpv(["e7e8q", "a2a1n"]))).toEqual(["e7e8q", "a2a1n"]);
  });

  it("rejects truncated and undecodable variations", () => {
    expect(decodeXpv("F")).toBeNull();
    expect(decodeXpv("F!")).toBeNull();
    expect(decodeXpv("FV9")).toBeNull();
    expect(decodeXpv("2FV")).toBeNull();
  });
});

describe("xgm parsing", () => {
  it("reads the headers and moves of a line", () => {
    const game = parseXgmLine(gameLine(["d2d4", "d7d5"], "B", "Other, Player"));
    expect(game).toMatchObject({
      event: "Test Open",
      opponent: "Other, Player",
      date: "2020.01.01",
      opening: "C20",
      result: "1-0",
      color: "B",
      moves: ["d2d4", "d7d5"],
    });
  });

  it("skips malformed and undecodable lines", () => {
    const text = [
      gameLine(["e2e4"]),
      "not enough fields|1-0",
      "F!|Event|Opponent|2020|A00|1-0|W",
      "",
      gameLine(["c2c4"], "B"),
    ].join("\n");
    expect(parseXgm(text).map((game) => game.moves[0])).toEqual(["e2e4", "c2c4"]);
  });

  it("filters by colour", () => {
    const games = parseXgm(`${gameLine(["e2e4"], "W")}\n${gameLine(["d2d4"], "B")}`);
    expect(filterGamesBySide(games, "white").map((game) => game.moves[0])).toEqual(["e2e4"]);
    expect(filterGamesBySide(games, "black").map((game) => game.moves[0])).toEqual(["d2d4"]);
  });

  it("matches a played move prefix", () => {
    const games = parseXgm(
      `${gameLine(["e2e4", "e7e5"])}\n${gameLine(["e2e4", "c7c5"])}\n${gameLine(["d2d4"])}`,
    );
    expect(gamesMatchingMoves(games, ["e2e4"])).toHaveLength(2);
    expect(gamesMatchingMoves(games, ["e2e4", "c7c5"])).toHaveLength(1);
    expect(gamesMatchingMoves(games, ["e2e4", "d7d5"])).toHaveLength(0);
  });

  it("ranks the next move by frequency", () => {
    const games = parseXgm(
      [gameLine(["e2e4", "e7e5"]), gameLine(["e2e4", "e7e5"]), gameLine(["e2e4", "c7c5"])].join(
        "\n",
      ),
    );
    expect(moveFrequency(games, 1)).toEqual([
      { move: "e7e5", count: 2, total: 3 },
      { move: "c7c5", count: 1, total: 3 },
    ]);
    expect(mostCommonMove(games, 1)).toBe("e7e5");
    expect(mostCommonMove(games, 9)).toBeNull();
  });
});

describe("collection loading", () => {
  it("asks for the capitalised file and parses its content", async () => {
    const requested: string[] = [];
    const games = await loadGmGames("carlsen", async (fileName) => {
      requested.push(fileName);
      return gameLine(["e2e4"]);
    });
    expect(requested).toEqual(["Carlsen.xgm"]);
    expect(games).toHaveLength(1);
  });

  it("returns an empty list when the collection is missing", async () => {
    await expect(loadGmGames("Tal", async () => null)).resolves.toEqual([]);
    expect(gmCollectionFileName("tal")).toBe("Tal.xgm");
  });
});

describe("bundled collection merging", () => {
  it("dedupes by GM name and lets a downloaded collection win", () => {
    const merged = mergeGmCollections(
      [{ gm: "Carlsen", name: "Carlsen, Magnus" }],
      [
        { gm: "carlsen", name: "Old Carlsen entry" },
        { gm: "Tal", name: "Tal, Mikhail" },
      ],
    );

    expect(merged).toEqual([
      { gm: "Carlsen", name: "Carlsen, Magnus" },
      { gm: "Tal", name: "Tal, Mikhail" },
    ]);
  });

  it("maps a GM name to its bundled asset path", () => {
    expect(gmCollectionFileName("polgarj")).toBe("Polgarj.xgm");
    expect(gmAssetUrl("Polgarj.xgm")).toBe("/training/gm/Polgarj.xgm");
  });
});
