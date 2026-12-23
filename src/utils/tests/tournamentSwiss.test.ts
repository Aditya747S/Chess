import { describe, expect, test } from "vitest";
import {
  advanceTournamentRun,
  computeStandings,
  createTournamentRun,
  generateSwissRound,
  SWISS_BYE,
  type TournamentPairing,
  type TournamentPlan,
} from "@/utils/tournament";

const pairing = (
  round: number,
  board: number,
  white: string,
  black: string,
  result: TournamentPairing["result"] = "*",
): TournamentPairing => ({ round, board, white, black, result });

const swissPlan = (engines: string[], rounds: number): TournamentPlan => ({
  format: "swiss",
  engines,
  doubleRound: false,
  pairings: [],
  gameRules: [
    {
      variant: "standard",
      remove: "none",
      whiteMinutes: 3,
      blackMinutes: 3,
      increment: 0,
    },
  ],
  drawPath: "draw",
  rounds,
});

describe("Swiss pairing", () => {
  test("gives the bye to the lowest-ranked player with the fewest byes", () => {
    const players = ["A", "B", "C", "D", "E"];
    const first = generateSwissRound(players, [], 1);
    expect(first.bye).toBe("E");
    expect(first.pairings).toHaveLength(2);

    const second = generateSwissRound(players, [pairing(1, 3, "E", SWISS_BYE, "1-0")], 2);
    expect(second.bye).toBe("D");
  });

  test("avoids repeat opponents when a legal pairing exists", () => {
    const players = ["A", "B", "C", "D", "E", "F"];
    const history = [
      pairing(1, 1, "A", "B", "1-0"),
      pairing(1, 2, "C", "D", "1-0"),
      pairing(1, 3, "E", "F", "1-0"),
    ];
    const next = generateSwissRound(players, history, 2);
    const played = new Set(history.map((game) => [game.white, game.black].sort().join(":")));
    expect(next.pairings).toHaveLength(3);
    for (const game of next.pairings) {
      expect(played.has([game.white, game.black].sort().join(":"))).toBe(false);
    }
  });

  test("alternates colours, giving white to the player who had black", () => {
    expect(generateSwissRound(["A", "B"], [], 1).pairings[0]).toMatchObject({
      white: "A",
      black: "B",
    });
    const next = generateSwissRound(["A", "B"], [pairing(1, 1, "A", "B", "1-0")], 2);
    expect(next.pairings[0]).toMatchObject({ white: "B", black: "A" });
  });
});

describe("Swiss standings", () => {
  test("orders by points and honours custom win/draw/loss points", () => {
    const games = [
      pairing(1, 1, "A", "B", "1-0"),
      pairing(1, 2, "C", "D", "1/2-1/2"),
      pairing(1, 3, "E", SWISS_BYE, "1-0"),
    ];
    const engines = ["A", "B", "C", "D", "E"];
    expect(computeStandings(engines, games).map((standing) => standing.engine)).toEqual([
      "A",
      "E",
      "C",
      "D",
      "B",
    ]);
    expect(
      computeStandings(engines, games, { win: 3, draw: 1, loss: 0 }).map(
        (standing) => `${standing.engine}${standing.points}`,
      ),
    ).toEqual(["A3", "E3", "C1", "D1", "B0"]);
  });
});

describe("Swiss tournament run", () => {
  test("records the first-round bye in the run", () => {
    const run = createTournamentRun(swissPlan(["A", "B", "C"], 1), "tab", "game-1", "run");
    expect(run.roundBye).toBe("C");
    expect(run.completedGames).toEqual([
      expect.objectContaining({ white: "C", black: SWISS_BYE, result: "1-0" }),
    ]);
  });

  test("runs a deterministic six-player three-round simulation", () => {
    let run = createTournamentRun(
      swissPlan(["A", "B", "C", "D", "E", "F"], 3),
      "tab",
      "game-1",
      "run",
    );
    const played = new Set<string>();
    const results = ["whiteWins", "blackWins", "draw"] as const;

    for (let round = 1; round <= 3; round++) {
      expect(run.pairings).toHaveLength(3);
      expect(run.pairings.every((game) => game.round === round)).toBe(true);
      const roundPairings = [...run.pairings];
      for (let index = 0; index < roundPairings.length; index++) {
        const key = [roundPairings[index].white, roundPairings[index].black].sort().join(":");
        expect(played.has(key)).toBe(false);
        played.add(key);
        const kind = results[index % results.length];
        run = advanceTournamentRun(
          run,
          kind === "draw"
            ? { type: "draw", reason: "agreement" }
            : { type: kind, reason: "checkmate" },
        );
      }
    }

    expect(run.completed).toBe(true);
    expect(run.completedGames).toHaveLength(9);
    const standings = computeStandings(run.plan.engines, run.completedGames);
    expect(run.winner).toBe(standings[0].engine);
    expect(standings.every((standing) => standing.played === 3)).toBe(true);
  });
});
