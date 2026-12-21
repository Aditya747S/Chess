import { chessgroundDests } from "chessops/compat";
import { describe, expect, test } from "vitest";
import { describeMove, uciToShape } from "@/utils/coach";
import { atomicExplosionSquares, listDropMoves, positionFromFen } from "@/utils/chessops";
import {
  createTournamentInitialFen,
  createTournamentRun,
  type TournamentPlan,
} from "@/utils/tournament";
import { variantInfo } from "@/utils/variants";

describe("variant integration", () => {
  test("crazyhouse drops are listed for every piece in hand", () => {
    const [pos] = positionFromFen(
      "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR[QN] w KQkq - 0 1",
      "crazyhouse",
    );
    expect(pos).not.toBeNull();
    const drops = listDropMoves(pos!);
    expect(drops.some((move) => move.role === "queen")).toBe(true);
    expect(drops.some((move) => move.role === "knight")).toBe(true);
    expect(drops.every((move) => pos!.isLegal(move))).toBe(true);
  });

  test("drop descriptors point at the destination square", () => {
    const [pos] = positionFromFen(
      "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR[Q] w KQkq - 0 1",
      "crazyhouse",
    );
    const desc = describeMove(pos!, { role: "queen", to: 27 });
    expect(desc.from).toBe("d4");
    expect(desc.to).toBe("d4");
    expect(desc.san).toBe("Q@d4");
    expect(desc.tags).toContain("drop");
  });

  test("drop UCI becomes a circle instead of an invalid arrow", () => {
    expect(uciToShape("Q@e4", "green")).toEqual({ orig: "e4", brush: "green" });
    expect(uciToShape("e2e4", "blue")).toEqual({ orig: "e2", dest: "e4", brush: "blue" });
  });

  test("atomic explosion covers the 3x3 around the capture, clipped to the board", () => {
    expect(atomicExplosionSquares(28)).toHaveLength(9); // e4
    expect([...atomicExplosionSquares(0)].sort((a, b) => a - b)).toEqual([0, 1, 8, 9]); // a1
  });

  test("chess960 castling destinations are not rewritten as standard squares", () => {
    const [pos] = positionFromFen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
    expect(pos).not.toBeNull();
    const standard = chessgroundDests(pos!);
    const chess960 = chessgroundDests(pos!, { chess960: true });
    expect(standard.get("e1")).toContain("g1");
    expect(chess960.get("e1")).not.toContain("g1");
    expect(chess960.get("e1")).toContain("h1");
  });

  test("tournament rules accept variants and human participants", () => {
    const rule = {
      variant: "crazyhouse" as const,
      remove: "none" as const,
      whiteMinutes: 3,
      blackMinutes: 3,
      increment: 2,
    };
    expect(createTournamentInitialFen(rule)).toBe(variantInfo("crazyhouse").startFen());

    const plan: TournamentPlan = {
      format: "roundRobin",
      engines: ["Player 1", "sf"],
      humanPlayers: ["Player 1"],
      doubleRound: false,
      pairings: [{ round: 1, board: 1, white: "Player 1", black: "sf", result: "*" }],
      gameRules: [rule],
      drawPath: "draw",
    };
    const run = createTournamentRun(plan, "tab", "game", "run");
    expect(run.plan.humanPlayers).toEqual(["Player 1"]);
    expect(run.ruleFens).toEqual([variantInfo("crazyhouse").startFen()]);
  });
});
