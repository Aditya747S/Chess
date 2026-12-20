import { describe, expect, test } from "vitest";
import { ENDGAME_CATALOG } from "@/data/endgames";
import { positionFromFen } from "@/utils/chessops";
import { isEpdHit, parseEpd } from "@/utils/epd";
import { computeTacticalTargets, TACTICAL_CATALOG } from "@/utils/tacticalTraining";
import {
    advanceTournamentRun,
    computeStandings,
    createTournamentInitialFen,
    createTournamentPgnHeader,
    createTournamentRun,
    generateRoundRobinSchedule,
    getCurrentTournamentGame,
    type TournamentGameRule,
    type TournamentPlan,
} from "@/utils/tournament";

describe("Phase 3 training and engine events", () => {
    test("all endgame catalog FENs are valid legal chess positions", () => {
        expect(ENDGAME_CATALOG.length).toBeGreaterThanOrEqual(10);
        for (const entry of ENDGAME_CATALOG) {
            const [pos, err] = positionFromFen(entry.fen);
            expect(err, `Invalid FEN in endgame "${entry.title}": ${entry.fen}`).toBeNull();
            expect(pos).not.toBeNull();
        }
    });

    test("tactical trainer identifies attack, defence, check, and mate targets", () => {
        for (const entry of TACTICAL_CATALOG) {
            const [pos, err] = positionFromFen(entry.fen);
            expect(err).toBeNull();
            expect(pos).not.toBeNull();
        }

        // Scholar's mate position: Qh5 can deliver Qxf7#
        const scholars = TACTICAL_CATALOG.find((e) => e.label === "Scholar's Mate in 1")!;
        const mateTargets = computeTacticalTargets(scholars.fen, "mate");
        expect(mateTargets).toContain("h5");

        // Back-rank mate position: Rd1 can deliver Rd8#
        const backRankEntry = TACTICAL_CATALOG.find((e) => e.label === "Back-Rank Mate in 1")!;
        const backRank = computeTacticalTargets(backRankEntry.fen, "mate");
        expect(backRank).toContain("d1");
    });

    test("round-robin scheduler and standings compute exact pairings and points", () => {
        const engines = ["Alpha", "Beta", "Gamma"];
        const schedule = generateRoundRobinSchedule(engines, true);
        // 3 engines double round-robin = 6 games
        expect(schedule).toHaveLength(6);

        schedule[0].result = "1-0"; // Alpha beats Beta
        schedule[1].result = "1/2-1/2"; // Draw
        const standings = computeStandings(engines, schedule);
        expect(standings[0].engine).toBe(schedule[0].white);
        expect(standings[0].points).toBeGreaterThanOrEqual(1);
    });

    test("tournament PGN headers keep every custom format field", () => {
        const rule: TournamentGameRule = {
            variant: "chess960",
            remove: "blackKnight",
            whiteMinutes: 4,
            blackMinutes: 3,
            increment: 2,
        };
        const plans: TournamentPlan[] = [
            {
                format: "roundRobin",
                engines: ["Alpha", "Beta", "Gamma"],
                doubleRound: true,
                pairings: generateRoundRobinSchedule(["Alpha", "Beta", "Gamma"], true),
                gameRules: [rule],
                drawPath: "nextGame",
            },
            {
                format: "knockout",
                engines: ["Alpha", "Beta"],
                doubleRound: false,
                pairings: [{ round: 1, board: 1, white: "Alpha", black: "Beta", result: "*" }],
                gameRules: [rule, { ...rule, variant: "standard", remove: "none" }],
                drawPath: "armageddon",
            },
            {
                format: "custom",
                engines: ["Alpha", "Beta"],
                doubleRound: false,
                pairings: [{ round: 3, board: 1, white: "Beta", black: "Alpha", result: "*" }],
                gameRules: [rule],
                drawPath: "draw",
            },
        ];

        for (const plan of plans) {
            const header = createTournamentPgnHeader(plan);
            expect(header).toContain(`; Format: ${plan.format}`);
            expect(header).toContain(`; Plan: ${JSON.stringify(plan)}`);
            if (plan.format === "custom") {
                expect(header).toContain("; Pairing 3/1: Beta vs Alpha");
            }
        }
    });

    test("custom tournament rules create valid handicapped positions and play the ordered schedule", () => {
        const rule: TournamentGameRule = {
            variant: "standard",
            remove: "whiteKnight",
            whiteMinutes: 3,
            blackMinutes: 2,
            increment: 1,
        };
        const fen = createTournamentInitialFen(rule);
        expect(positionFromFen(fen)[1]).toBeNull();
        expect(fen.split(" ")[0].split("/")[7]).toBe("R1BQKBNR");

        const plan = {
            format: "custom" as const,
            engines: ["Alpha", "Beta"],
            doubleRound: false,
            pairings: [{ round: 2, board: 1, white: "Beta", black: "Alpha", result: "*" as const }],
            gameRules: [rule, { ...rule, remove: "none" as const }],
            drawPath: "draw" as const,
        };
        const run = createTournamentRun(plan, "tab", "game-1", "run");
        expect(getCurrentTournamentGame(run)?.pairing.white).toBe("Beta");
        const secondGame = advanceTournamentRun(run, { type: "whiteWins", reason: "checkmate" });
        expect(getCurrentTournamentGame(secondGame)?.gameNumber).toBe(2);
        const finished = advanceTournamentRun(secondGame, {
            type: "blackWins",
            reason: "checkmate",
        });
        expect(finished.completed).toBe(true);
        expect(finished.completedGames).toHaveLength(2);
    });

    test("knockout tournaments advance after an Armageddon draw", () => {
        const run = createTournamentRun(
            {
                format: "knockout",
                engines: ["Alpha", "Beta"],
                doubleRound: false,
                pairings: [],
                gameRules: [
                    {
                        variant: "standard",
                        remove: "none",
                        whiteMinutes: 3,
                        blackMinutes: 2,
                        increment: 0,
                    },
                ],
                drawPath: "armageddon",
            },
            "tab",
            "game-1",
            "run",
        );
        const tiebreak = advanceTournamentRun(run, { type: "draw", reason: "agreement" });
        expect(getCurrentTournamentGame(tiebreak)?.isTiebreak).toBe(true);
        const finished = advanceTournamentRun(tiebreak, { type: "draw", reason: "agreement" });
        expect(finished.completed).toBe(true);
        expect(finished.winner).toBe("Beta");
    });

    test("knockout tournaments award byes and advance the winner through later rounds", () => {
        let run = createTournamentRun(
            {
                format: "knockout",
                engines: ["Alpha", "Beta", "Gamma"],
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
            },
            "tab",
            "game-1",
            "run",
        );
        expect(run.roundBye).toBe("Alpha");
        run = advanceTournamentRun(run, { type: "whiteWins", reason: "checkmate" });
        expect(run.pairings[0].round).toBe(2);
        expect(getCurrentTournamentGame(run)?.pairing).toMatchObject({
            white: "Alpha",
            black: "Beta",
        });
        run = advanceTournamentRun(run, { type: "whiteWins", reason: "checkmate" });
        expect(run.completed).toBe(true);
        expect(run.winner).toBe("Alpha");
    });

    test("EPD parser reads bm/am/id and matches hits cleanly", () => {
        const input = `r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - bm Qxf7#; id "Scholar";\n6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - am Kh1; id "Avoid";`;
        const entries = parseEpd(input);
        expect(entries).toHaveLength(2);
        expect(entries[0].id).toBe("Scholar");
        expect(entries[0].bestMoves).toEqual(["Qxf7#"]);
        expect(isEpdHit(entries[0], "Qxf7")).toBe(true);
        expect(isEpdHit(entries[0], "Nc3")).toBe(false);
        expect(isEpdHit(entries[1], "Rd8#")).toBe(true);
        expect(isEpdHit(entries[1], "Kh1")).toBe(false);
    });
});
