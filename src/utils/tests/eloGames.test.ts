// Vitest runs in Node, but the project does not install @types/node.
// @ts-ignore
import { readFileSync } from "node:fs";
import { parseUci } from "chessops";
import { Chess } from "chessops/chess";
import { INITIAL_FEN, parseFen } from "chessops/fen";
import { describe, expect, test } from "vitest";
import {
  eloBandLevel,
  opponentEloFor,
  opponentMovesFor,
  parseEloGameIndex,
  parseEloGameRecords,
  pickEloGame,
  type EloGameRecord,
} from "@/utils/eloGames";

const SAMPLE = [
  {
    m: "e2e4 e7e5 g1f3 b8c6 f1b5",
    w: "White",
    b: "Black",
    we: 1510,
    be: 1602,
    r: "1-0",
    o: "Ruy Lopez",
    s: "white",
  },
  { m: "bad", s: "white" },
  { m: "e2e4", s: "nobody" },
];

describe("Elo game records", () => {
  test("validates generated records", () => {
    const records = parseEloGameRecords(SAMPLE);
    expect(records).toHaveLength(1);
    expect(records[0].moves).toEqual(["e2e4", "e7e5", "g1f3", "b8c6", "f1b5"]);
    expect(records[0].whiteElo).toBe(1510);
    expect(records[0].fen).toBeUndefined();
    expect(parseEloGameRecords("nope")).toEqual([]);
  });

  test("reads optional starting FEN and uses it for side parity", () => {
    const [record] = parseEloGameRecords([
      {
        m: "e1g1 e7e5 f1c4",
        w: "A",
        b: "B",
        we: 1500,
        be: 1500,
        r: "*",
        o: "",
        s: "white",
        f: "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 2",
      },
    ]);
    expect(record.fen).toContain(" w ");
    // White to move in the FEN, so opponent (black) plays plies 1,3,...
    expect(opponentMovesFor(record, "white")).toEqual(["e7e5"]);
    expect(opponentMovesFor(record, "black")).toEqual(["e1g1", "f1c4"]);
  });

  test("band levels and opponent Elo follow the selected side", () => {
    expect(eloBandLevel(1500)).toBe(15);
    expect(eloBandLevel(1599)).toBe(15);
    const record = parseEloGameRecords(SAMPLE)[0];
    expect(opponentEloFor(record, "white")).toBe(1602);
    expect(opponentEloFor(record, "black")).toBe(1510);
  });

  test("opponent moves are only the other side's plies", () => {
    const record = parseEloGameRecords(SAMPLE)[0];
    expect(opponentMovesFor(record, "white")).toEqual(["e7e5", "b8c6"]);
    expect(opponentMovesFor(record, "black")).toEqual(["e2e4", "g1f3", "f1b5"]);
  });

  test("picking prefers games where the source player had the same side", () => {
    const records: EloGameRecord[] = [
      { ...parseEloGameRecords(SAMPLE)[0], side: "black" },
      { ...parseEloGameRecords(SAMPLE)[0], side: "white" },
    ];
    expect(pickEloGame(records, "white", () => 0)?.side).toBe("white");
    expect(pickEloGame(records, "black", () => 0.9)?.side).toBe("black");
    expect(pickEloGame([], "white")).toBeNull();
  });

  test("the shipped FIDE band is complete and every game is legal", () => {
    const index = parseEloGameIndex(
      JSON.parse(readFileSync("public/training/elo/fide/index.json", "utf8")),
    );
    expect(index.length).toBeGreaterThan(0);
    const entry = index.find((item) => item.level === 15)!;
    const games = parseEloGameRecords(
      JSON.parse(readFileSync("public/training/elo/fide/15.json", "utf8")),
    );
    expect(games).toHaveLength(entry.count);

    for (const record of games) {
      const pos = Chess.fromSetup(parseFen(INITIAL_FEN).unwrap()).unwrap();
      for (const uci of record.moves) {
        const move = parseUci(uci)!;
        expect(pos.isLegal(move), `${record.white}-${record.black} ${uci}`).toBe(true);
        pos.play(move);
      }
    }
  });
});
