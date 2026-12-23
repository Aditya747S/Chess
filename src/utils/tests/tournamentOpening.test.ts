import { describe, expect, it } from "vitest";
import { createTournamentInitialFen, type TournamentGameRule } from "@/utils/tournament";

const rule = (openingFen?: string): TournamentGameRule => ({
  variant: "standard",
  remove: "none",
  whiteMinutes: 3,
  blackMinutes: 3,
  increment: 2,
  openingFen,
});

describe("tournament opening", () => {
  it("completes a 4-field EPD FEN with clock fields", () => {
    expect(
      createTournamentInitialFen(rule("r1bq1rk1/2p1bppp/p7/1p1nn3/8/1BP5/PP1P1PPP/RNBQR1K1 w - -")),
    ).toBe("r1bq1rk1/2p1bppp/p7/1p1nn3/8/1BP5/PP1P1PPP/RNBQR1K1 w - - 0 1");
  });

  it("keeps an already complete FEN untouched", () => {
    const fen = "r2q1rk1/2p1bppp/p1np1n2/1p6/3pP1b1/1BP1BN2/PP3PPP/RN1QR1K1 w - - 0 14";
    expect(createTournamentInitialFen(rule(fen))).toBe(fen);
  });

  it("ignores the opening outside standard chess", () => {
    const fen = "r1bq1rk1/2p1bppp/p7/1p1nn3/8/1BP5/PP1P1PPP/RNBQR1K1 w - -";
    expect(createTournamentInitialFen({ ...rule(fen), variant: "atomic" })).not.toContain(fen);
  });

  it("falls back to the start position without an opening", () => {
    expect(createTournamentInitialFen(rule())).toContain("rnbqkbnr/pppppppp");
  });
});
