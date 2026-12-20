import { INITIAL_FEN } from "chessops/fen";
import type { GameResult } from "@/bindings";
import { generateChess960Fen } from "@/utils/chess960";

export interface TournamentPairing {
    round: number;
    board: number;
    white: string;
    black: string;
    result: "1-0" | "0-1" | "1/2-1/2" | "*";
}

export type TournamentFormat = "roundRobin" | "knockout" | "custom";
export type TournamentDrawPath = "nextGame" | "armageddon" | "draw";
export interface TournamentGameRule {
    variant: "standard" | "chess960";
    remove: "none" | "whitePawn" | "blackPawn" | "whiteKnight" | "blackKnight";
    whiteMinutes: number;
    blackMinutes: number;
    increment: number;
}
export interface TournamentPlan {
    format: TournamentFormat;
    engines: string[];
    doubleRound: boolean;
    pairings: TournamentPairing[];
    gameRules: TournamentGameRule[];
    drawPath: TournamentDrawPath;
}

/**
 * PGN files allow free text between games. The full plan is kept as a comment
 * so custom pairings, rules and draw paths survive even before any game ends.
 */
export function createTournamentPgnHeader(plan: TournamentPlan): string {
    const rules = plan.gameRules.map(
        (rule, index) =>
            `; Game ${index + 1}: ${rule.variant === "chess960" ? "Chess960" : "Standard"}, handicap ${rule.remove}, ${rule.whiteMinutes}+${rule.blackMinutes} min, +${rule.increment}s`,
    );
    const pairings =
        plan.format === "custom"
            ? plan.pairings.map(
                  (pairing) =>
                      `; Pairing ${pairing.round}/${pairing.board}: ${pairing.white} vs ${pairing.black}`,
              )
            : [];
    return [
        "; Engine Tournament",
        `; Format: ${plan.format}${plan.doubleRound ? " (double round)" : ""}`,
        `; Engines: ${plan.engines.join(", ")}`,
        ...rules,
        `; Draw path: ${plan.drawPath}`,
        ...pairings,
        `; Plan: ${JSON.stringify(plan)}`,
        "",
        "",
    ].join("\n");
}

export interface TournamentScheduledGame {
    pairing: TournamentPairing;
    rule: TournamentGameRule;
    initialFen: string;
    isTiebreak: boolean;
    gameNumber: number;
}

export interface TournamentRun {
    id: string;
    tabId: string;
    activeGameId: string;
    filePath: string | null;
    plan: TournamentPlan;
    ruleFens: string[];
    pairings: TournamentPairing[];
    roundEntrants: string[];
    roundBye: string | null;
    roundWinners: string[];
    pairingIndex: number;
    gameIndex: number;
    isTiebreak: boolean;
    currentPairingResults: TournamentPairing[];
    completedGames: TournamentPairing[];
    completed: boolean;
    winner: string | null;
}

function removeStartingPiece(fen: string, remove: TournamentGameRule["remove"]): string {
    if (remove === "none") return fen;

    const [placement, ...otherFields] = fen.split(" ");
    const ranks = placement.split("/");
    const pieceByOdds = {
        whitePawn: { rank: 6, piece: "P" },
        blackPawn: { rank: 1, piece: "p" },
        whiteKnight: { rank: 7, piece: "N" },
        blackKnight: { rank: 0, piece: "n" },
    } as const;
    const { rank, piece } = pieceByOdds[remove];
    const squares: Array<string | null> = [];

    for (const token of ranks[rank]) {
        if (/\d/.test(token)) {
            for (let i = 0; i < Number(token); i++) squares.push(null);
        } else {
            squares.push(token);
        }
    }

    const squareIndex = squares.indexOf(piece);
    if (squareIndex < 0) {
        throw new Error(
            `Cannot apply tournament handicap: ${piece} is missing from its starting rank.`,
        );
    }
    squares[squareIndex] = null;

    let compressedRank = "";
    let emptySquares = 0;
    for (const square of squares) {
        if (square === null) {
            emptySquares++;
        } else {
            if (emptySquares > 0) compressedRank += String(emptySquares);
            compressedRank += square;
            emptySquares = 0;
        }
    }
    if (emptySquares > 0) compressedRank += String(emptySquares);
    ranks[rank] = compressedRank;

    return [ranks.join("/"), ...otherFields].join(" ");
}

export function createTournamentInitialFen(rule: TournamentGameRule): string {
    const startFen = rule.variant === "chess960" ? generateChess960Fen() : INITIAL_FEN;
    return removeStartingPiece(startFen, rule.remove);
}

export function createTournamentRun(
    plan: TournamentPlan,
    tabId: string,
    activeGameId: string,
    id: string,
    filePath: string | null = null,
): TournamentRun {
    if (plan.engines.length < 2) throw new Error("A tournament needs at least two engines.");
    if (plan.gameRules.length === 0) throw new Error("A tournament needs at least one game rule.");

    const pairings =
        plan.format === "knockout" ? generateKnockoutRound(plan.engines, 1) : plan.pairings;
    if (pairings.length === 0) throw new Error("The tournament has no playable pairings.");
    const entrants = new Set(plan.engines);
    if (
        pairings.some(
            (pairing) =>
                pairing.white === pairing.black ||
                !entrants.has(pairing.white) ||
                !entrants.has(pairing.black),
        )
    ) {
        throw new Error("Every tournament pairing must use two different selected engines.");
    }

    return {
        id,
        tabId,
        activeGameId,
        filePath,
        plan,
        ruleFens: plan.gameRules.map(createTournamentInitialFen),
        pairings,
        roundEntrants: plan.engines,
        roundBye:
            plan.format === "knockout" && plan.engines.length % 2 === 1 ? plan.engines[0] : null,
        roundWinners: [],
        pairingIndex: 0,
        gameIndex: 0,
        isTiebreak: false,
        currentPairingResults: [],
        completedGames: [],
        completed: false,
        winner: null,
    };
}

export function getCurrentTournamentGame(run: TournamentRun): TournamentScheduledGame | null {
    if (run.completed) return null;
    const pairing = run.pairings[run.pairingIndex];
    if (!pairing) return null;

    const ruleIndex = run.isTiebreak
        ? run.plan.drawPath === "armageddon"
            ? run.plan.gameRules.length - 1
            : (run.gameIndex + 1) % run.plan.gameRules.length
        : run.gameIndex;
    return {
        pairing,
        rule: run.plan.gameRules[ruleIndex],
        initialFen: run.ruleFens[ruleIndex],
        isTiebreak: run.isTiebreak,
        gameNumber: run.isTiebreak ? run.plan.gameRules.length + 1 : run.gameIndex + 1,
    };
}

function matchScore(results: TournamentPairing[], armageddonDraw: boolean) {
    return results.reduce(
        (score, pairing, index) => {
            const isArmageddonGame = armageddonDraw && index === results.length - 1;
            if (pairing.result === "1-0") score.white += 1;
            else if (pairing.result === "0-1") score.black += 1;
            else if (pairing.result === "1/2-1/2" && isArmageddonGame) score.black += 1;
            else if (pairing.result === "1/2-1/2") {
                score.white += 0.5;
                score.black += 0.5;
            }
            return score;
        },
        { white: 0, black: 0 },
    );
}

function completePairing(run: TournamentRun, completedGames: TournamentPairing[]): TournamentRun {
    if (run.plan.format !== "knockout") {
        const nextPairingIndex = run.pairingIndex + 1;
        const completed = nextPairingIndex >= run.pairings.length;
        return {
            ...run,
            completedGames,
            pairingIndex: nextPairingIndex,
            gameIndex: 0,
            isTiebreak: false,
            currentPairingResults: [],
            completed,
        };
    }

    const pairing = run.pairings[run.pairingIndex];
    const armageddonDraw = run.isTiebreak && run.plan.drawPath === "armageddon";
    const score = matchScore(run.currentPairingResults, armageddonDraw);
    const seedOrder = new Map(run.plan.engines.map((engine, index) => [engine, index]));
    const winner =
        score.white === score.black
            ? (seedOrder.get(pairing.white) ?? Number.MAX_SAFE_INTEGER) <=
              (seedOrder.get(pairing.black) ?? Number.MAX_SAFE_INTEGER)
                ? pairing.white
                : pairing.black
            : score.white > score.black
              ? pairing.white
              : pairing.black;
    const roundWinners = [...run.roundWinners, winner];
    const nextPairingIndex = run.pairingIndex + 1;

    if (nextPairingIndex < run.pairings.length) {
        return {
            ...run,
            completedGames,
            roundWinners,
            pairingIndex: nextPairingIndex,
            gameIndex: 0,
            isTiebreak: false,
            currentPairingResults: [],
        };
    }

    const nextRoundEntrants = [...(run.roundBye ? [run.roundBye] : []), ...roundWinners];
    if (nextRoundEntrants.length <= 1) {
        return {
            ...run,
            completedGames,
            roundWinners,
            completed: true,
            winner: nextRoundEntrants[0] ?? null,
        };
    }

    const round = run.pairings[run.pairings.length - 1].round + 1;
    const pairings = generateKnockoutRound(nextRoundEntrants, round);
    if (pairings.length === 0) {
        return {
            ...run,
            completedGames,
            roundWinners,
            completed: true,
            winner: nextRoundEntrants[0],
        };
    }
    return {
        ...run,
        completedGames,
        pairings,
        roundEntrants: nextRoundEntrants,
        roundBye: nextRoundEntrants.length % 2 === 1 ? nextRoundEntrants[0] : null,
        roundWinners: [],
        pairingIndex: 0,
        gameIndex: 0,
        isTiebreak: false,
        currentPairingResults: [],
    };
}

export function advanceTournamentRun(run: TournamentRun, result: GameResult): TournamentRun {
    if (run.completed) return run;
    const current = run.pairings[run.pairingIndex];
    if (!current) throw new Error("Tournament pairing is missing while advancing the run.");

    const pairingResult: TournamentPairing["result"] =
        result.type === "whiteWins" ? "1-0" : result.type === "blackWins" ? "0-1" : "1/2-1/2";
    const completedGames = [
        ...run.completedGames,
        { ...current, board: run.completedGames.length + 1, result: pairingResult },
    ];
    const currentPairingResults = [
        ...run.currentPairingResults,
        { ...current, result: pairingResult },
    ];

    if (!run.isTiebreak && run.gameIndex + 1 < run.plan.gameRules.length) {
        return { ...run, completedGames, currentPairingResults, gameIndex: run.gameIndex + 1 };
    }

    if (!run.isTiebreak && run.plan.drawPath !== "draw") {
        const score = matchScore(currentPairingResults, false);
        if (score.white === score.black) {
            return {
                ...run,
                completedGames,
                currentPairingResults,
                isTiebreak: true,
            };
        }
    }

    return completePairing({ ...run, currentPairingResults }, completedGames);
}

export function generateKnockoutRound(entrants: string[], round: number): TournamentPairing[] {
    if (entrants.length < 2) return [];
    const seeds = [...entrants];
    const pairings: TournamentPairing[] = [];
    let board = 1;
    // Give the highest seed a bye when a round has an odd number of entrants.
    if (seeds.length % 2 === 1) seeds.shift();
    while (seeds.length >= 2) {
        const white = seeds.shift()!;
        const black = seeds.pop()!;
        pairings.push({ round, board: board++, white, black, result: "*" });
    }
    return pairings;
}

export interface TournamentStanding {
    engine: string;
    played: number;
    wins: number;
    draws: number;
    losses: number;
    points: number;
    scorePct: number;
}

/**
 * Generates a balanced round-robin schedule using the circle method.
 * With `doubleRound = true`, each pair meets twice with swapped colors.
 */
export function generateRoundRobinSchedule(
    engines: string[],
    doubleRound = false,
): TournamentPairing[] {
    const unique = Array.from(new Set(engines.map((e) => e.trim()).filter(Boolean)));
    if (unique.length < 2) return [];

    const list = [...unique];
    if (list.length % 2 === 1) {
        list.push("__BYE__");
    }

    const n = list.length;
    const rounds = n - 1;
    const pairings: TournamentPairing[] = [];
    const rot = [...list];

    for (let r = 0; r < rounds; r++) {
        let board = 1;
        for (let i = 0; i < n / 2; i++) {
            const a = rot[i];
            const b = rot[n - 1 - i];
            if (a === "__BYE__" || b === "__BYE__") continue;
            const flip = r % 2 === 1 && i === 0;
            pairings.push({
                round: r + 1,
                board: board++,
                white: flip ? b : a,
                black: flip ? a : b,
                result: "*",
            });
        }
        // Rotate all elements except index 0
        const last = rot.pop()!;
        rot.splice(1, 0, last);
    }

    if (doubleRound) {
        const firstLegCount = pairings.length;
        for (let i = 0; i < firstLegCount; i++) {
            const p = pairings[i];
            pairings.push({
                round: p.round + rounds,
                board: p.board,
                white: p.black,
                black: p.white,
                result: "*",
            });
        }
    }

    return pairings;
}

export function computeStandings(
    engines: string[],
    pairings: TournamentPairing[],
): TournamentStanding[] {
    const map = new Map<string, TournamentStanding>();
    for (const e of engines) {
        map.set(e, {
            engine: e,
            played: 0,
            wins: 0,
            draws: 0,
            losses: 0,
            points: 0,
            scorePct: 0,
        });
    }

    for (const p of pairings) {
        if (p.result === "*") continue;
        const w = map.get(p.white);
        const b = map.get(p.black);
        if (!w || !b) continue;
        w.played++;
        b.played++;
        if (p.result === "1-0") {
            w.wins++;
            w.points += 1;
            b.losses++;
        } else if (p.result === "0-1") {
            b.wins++;
            b.points += 1;
            w.losses++;
        } else {
            w.draws++;
            b.draws++;
            w.points += 0.5;
            b.points += 0.5;
        }
    }

    const out = Array.from(map.values()).map((s) => ({
        ...s,
        scorePct: s.played > 0 ? Math.round((s.points / s.played) * 1000) / 10 : 0,
    }));
    out.sort((a, b) => b.points - a.points || b.wins - a.wins || a.engine.localeCompare(b.engine));
    return out;
}
