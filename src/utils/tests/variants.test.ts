import { describe, expect, test } from "vitest";
import { parseFen } from "chessops/fen";
import { Chess } from "chessops";
import {
  ANTICHESS_INITIAL_FEN,
  antichessFromFen,
  chooseBestAntichessMove,
} from "@/utils/antichess";
import { generateChess960Fen } from "@/utils/chess960";
import { positionFromFen } from "@/utils/chessops";

describe("New Game variant engine support", () => {
  test("generateChess960Fen always produces valid Shredder-FEN accepted by chessops", () => {
    for (let i = 0; i < 30; i++) {
      const fen = generateChess960Fen();
      const parsed = parseFen(fen);
      expect(parsed.isOk).toBe(true);
      const pos = Chess.fromSetup(parsed.unwrap());
      expect(pos.isOk).toBe(true);

      // Must use Shredder-FEN file letters (not KQkq) so CastlingMode::detect enables UCI_Chess960
      const castlingField = fen.split(" ")[2];
      expect(castlingField).toMatch(/^[A-H]{2}[a-h]{2}$/);
    }
  });

  test("Antichess starting position is valid and engine selects a legal move", () => {
    const [pos, err] = positionFromFen(ANTICHESS_INITIAL_FEN, "Antichess");
    expect(err).toBeNull();
    expect(pos).not.toBeNull();

    const move = chooseBestAntichessMove(ANTICHESS_INITIAL_FEN);
    expect(move).not.toBeNull();
    const ac = antichessFromFen(ANTICHESS_INITIAL_FEN)!;
    expect(ac.isLegal(move!)).toBe(true);
  });

  test("Antichess engine obeys mandatory capture rule", () => {
    // White pawn on e4 can capture Black pawn on d5 — MUST capture
    const fen = "4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1";
    const move = chooseBestAntichessMove(fen);
    expect(move).not.toBeNull();
    const ac = antichessFromFen(fen)!;
    expect(ac.isLegal(move!)).toBe(true);
    // e4 (28) -> d5 (35) is the only legal move
    expect(move).toEqual({ from: 28, to: 35 });
  });
});
