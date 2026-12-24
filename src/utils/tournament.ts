import type { GameResult } from "@/bindings";
import { type VariantKey, variantInfo } from "@/utils/variants";

export interface TournamentPairing {
  round: number;
  board: number;
  white: string;
  black: string;
  result: "1-0" | "0-1" | "1/2-1/2" | "*";
}

export type TournamentFormat = "roundRobin" | "knockout" | "custom" | "swiss";
export type TournamentDrawPath = "nextGame" | "armageddon" | "draw";
export type TournamentTieBreak =
  | "buchholz"
  | "sonnebornBerger"
  | "directEncounter"
  | "wins"
  | "progressive"
  | "gamesBlack";
export const DEFAULT_TIE_BREAKS: TournamentTieBreak[] = ["buchholz", "sonnebornBerger", "directEncounter", "wins"];
export interface TournamentPoints {
  win: number;
  draw: number;
  loss: number;
}
export const DEFAULT_TOURNAMENT_POINTS: TournamentPoints = { win: 1, draw: 0.5, loss: 0 };
export const DEFAULT_BYE_POINTS = 1;
/** Opponent name used for a Swiss bye in the completed-games list. */
export const SWISS_BYE = "__bye__";
export interface TournamentGameRule {
  variant: VariantKey;
  remove: "none" | "whitePawn" | "blackPawn" | "whiteKnight" | "blackKnight";
  whiteMinutes: number;
  blackMinutes: number;
  increment: number;
  /** Optional opening FEN for this game (standard chess only). */
  openingFen?: string;
}
export interface TournamentPlan {
  format: TournamentFormat;
  engines: string[];
  /** Participant names that are humans rather than engines. */
  humanPlayers?: string[];
  doubleRound: boolean;
  pairings: TournamentPairing[];
  gameRules: TournamentGameRule[];
  drawPath: TournamentDrawPath;
  /** Swiss only: number of rounds. Defaults from the participant count. */
  rounds?: number;
  /** Points for a win, draw and loss. Defaults to 1 / 0.5 / 0. */
  points?: TournamentPoints;
  /** Swiss/RR standings tiebreak order. */
  tieBreaks?: TournamentTieBreak[];
  /** Points awarded for a bye (Swiss/odd rounds). Defaults to 1. */
  byePoints?: number;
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
  dirPath: string | null;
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
  const info = variantInfo(rule.variant);
  const startFen = info.startFen();
  // A chosen opening replaces the start position (and any handicap).
  if (info.key === "standard" && rule.openingFen) {
    const fen = rule.openingFen.trim();
    // EPD lines usually omit the halfmove clock and move number.
    return fen.split(/\s+/).length >= 6 ? fen : `${fen.split(/\s+/).slice(0, 4).join(" ")} 0 1`;
  }
  // Handicaps assume the standard back ranks; other variants start as-is.
  if (info.key !== "standard" && info.key !== "chess960") return startFen;
  return removeStartingPiece(startFen, rule.remove);
}

export function createTournamentRun(
  plan: TournamentPlan,
  tabId: string,
  activeGameId: string,
  id: string,
  dirPath: string | null = null,
): TournamentRun {
  if (plan.engines.length < 2) throw new Error("A tournament needs at least two engines.");
  if (plan.gameRules.length === 0) throw new Error("A tournament needs at least one game rule.");

  const swissRound =
    plan.format === "swiss" ? generateSwissRound(plan.engines, [], 1, plan.points, { tieBreaks: plan.tieBreaks, byePoints: plan.byePoints }) : null;
  const pairings =
    plan.format === "knockout"
      ? generateKnockoutRound(plan.engines, 1)
      : (swissRound?.pairings ?? plan.pairings);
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

  const knockoutBye =
    !swissRound && plan.format === "knockout" && plan.engines.length % 2 === 1 ? plan.engines[0] : null;
  return {
    id,
    tabId,
    activeGameId,
    dirPath,
    plan,
    ruleFens: plan.gameRules.map(createTournamentInitialFen),
    pairings,
    roundEntrants: plan.engines,
    roundBye: swissRound?.bye ?? knockoutBye,
    roundWinners: [],
    pairingIndex: 0,
    gameIndex: 0,
    isTiebreak: false,
    currentPairingResults: [],
    completedGames: swissRound?.bye
      ? [swissByePairing(1, swissRound.bye, pairings.length + 1)]
      : knockoutBye
        ? [swissByePairing(1, knockoutBye, pairings.length + 1)]
        : [],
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
  if (run.plan.format === "swiss") {
    return completeSwissPairing(run, completedGames);
  }
  if (run.plan.format !== "knockout") {
    const nextPairingIndex = run.pairingIndex + 1;
    const completed = nextPairingIndex >= run.pairings.length;
    const standings = completed
      ? computeStandings(run.plan.engines, completedGames, run.plan.points, { tieBreaks: run.plan.tieBreaks, byePoints: run.plan.byePoints })
      : [];
    return {
      ...run,
      completedGames,
      pairingIndex: nextPairingIndex,
      gameIndex: 0,
      isTiebreak: false,
      currentPairingResults: [],
      completed,
      winner: completed ? standings[0]?.engine ?? null : run.winner,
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
  const nextBye = nextRoundEntrants.length % 2 === 1 ? nextRoundEntrants[0] : null;
  return {
    ...run,
    completedGames: nextBye
      ? [...completedGames, swissByePairing(round, nextBye, completedGames.length + 1)]
      : completedGames,
    pairings,
    roundEntrants: nextRoundEntrants,
    roundBye: nextBye,
    roundWinners: [],
    pairingIndex: 0,
    gameIndex: 0,
    isTiebreak: false,
    currentPairingResults: [],
  };
}

function swissByePairing(round: number, player: string, board: number): TournamentPairing {
  return { round, board, white: player, black: SWISS_BYE, result: "1-0" };
}

function completeSwissPairing(
  run: TournamentRun,
  completedGames: TournamentPairing[],
): TournamentRun {
  const nextPairingIndex = run.pairingIndex + 1;
  const base = {
    ...run,
    completedGames,
    gameIndex: 0,
    isTiebreak: false,
    currentPairingResults: [],
  };
  if (nextPairingIndex < run.pairings.length) {
    return { ...base, pairingIndex: nextPairingIndex };
  }

  const currentRound = run.pairings[run.pairings.length - 1]?.round ?? 1;
  const totalRounds = swissRoundCount(run.plan);
  const options = { tieBreaks: run.plan.tieBreaks, byePoints: run.plan.byePoints };
  if (currentRound >= totalRounds) {
    const standings = computeStandings(run.plan.engines, completedGames, run.plan.points, options);
    return {
      ...base,
      pairingIndex: nextPairingIndex,
      completed: true,
      winner: standings[0]?.engine ?? null,
    };
  }

  const round = currentRound + 1;
  const next = generateSwissRound(run.plan.engines, completedGames, round, run.plan.points, options);
  if (next.pairings.length === 0) {
    const standings = computeStandings(run.plan.engines, completedGames, run.plan.points, options);
    return {
      ...base,
      pairingIndex: nextPairingIndex,
      completed: true,
      winner: standings[0]?.engine ?? null,
    };
  }
  return {
    ...base,
    pairings: next.pairings,
    roundEntrants: run.plan.engines,
    roundBye: next.bye,
    roundWinners: [],
    pairingIndex: 0,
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

  // Only knockout matches use tiebreak/armageddon resolution.
  if (
    !run.isTiebreak &&
    run.plan.format === "knockout" &&
    run.plan.drawPath !== "draw"
  ) {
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
  buchholz: number;
  sonnebornBerger: number;
  directEncounter: number;
  progressive: number;
  gamesBlack: number;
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

export function defaultSwissRounds(players: number): number {
  return Math.max(1, Math.ceil(Math.log2(Math.max(1, players))));
}

export function swissRoundCount(plan: TournamentPlan): number {
  return Math.max(1, plan.rounds ?? defaultSwissRounds(plan.engines.length));
}

interface SwissColorRecord {
  white: number;
  black: number;
  last: "w" | "b" | null;
}

function preferSwissWhite(
  colors: Map<string, SwissColorRecord>,
  seed: Map<string, number>,
  a: string,
  b: string,
): boolean {
  const ca = colors.get(a) ?? { white: 0, black: 0, last: null };
  const cb = colors.get(b) ?? { white: 0, black: 0, last: null };
  const diffA = ca.white - ca.black;
  const diffB = cb.white - cb.black;
  if (diffA !== diffB) return diffA < diffB;
  if (ca.last !== cb.last) {
    if (ca.last === "b") return true;
    if (cb.last === "b") return false;
  }
  return (seed.get(a) ?? 0) <= (seed.get(b) ?? 0);
}

function findSwissPairs(
  remaining: string[],
  hasPlayed: (a: string, b: string) => boolean,
  budget: { left: number },
): Array<[string, string]> | null {
  if (remaining.length === 0) return [];
  if (budget.left-- <= 0) return null;
  const [first, ...rest] = remaining;
  for (let i = 0; i < rest.length; i++) {
    if (hasPlayed(first, rest[i])) continue;
    const tail = findSwissPairs(
      rest.filter((_, index) => index !== i),
      hasPlayed,
      budget,
    );
    if (tail) return [[first, rest[i]], ...tail];
  }
  return null;
}

function greedySwissPairs(
  remaining: string[],
  hasPlayed: (a: string, b: string) => boolean,
): Array<[string, string]> {
  const pool = [...remaining];
  const pairs: Array<[string, string]> = [];
  while (pool.length >= 2) {
    const first = pool.shift()!;
    const index = Math.max(
      0,
      pool.findIndex((opponent) => !hasPlayed(first, opponent)),
    );
    pairs.push([first, pool.splice(index, 1)[0]]);
  }
  return pairs;
}

/**
 * Pairs one Swiss round from the completed games: score groups first, no repeat
 * opponents when a legal pairing exists, alternating colors, and a bye for the
 * lowest-ranked player with the fewest byes.
 */
export function generateSwissRound(
  engines: string[],
  completedGames: TournamentPairing[],
  round: number,
  points: TournamentPoints = DEFAULT_TOURNAMENT_POINTS,
  options: { tieBreaks?: TournamentTieBreak[]; byePoints?: number } = {},
): { pairings: TournamentPairing[]; bye: string | null; standings: TournamentStanding[] } {
  const players = Array.from(new Set(engines.filter(Boolean)));
  const standings = computeStandings(players, completedGames, points, options);
  const order = standings.map((standing) => standing.engine);
  const seed = new Map(players.map((engine, index) => [engine, index]));
  const played = new Map(players.map((engine) => [engine, new Set<string>()]));
  const colors = new Map(
    players.map((engine) => [engine, { white: 0, black: 0, last: null } as SwissColorRecord]),
  );
  const byes = new Map(players.map((engine) => [engine, 0]));

  for (const game of completedGames) {
    if (game.result === "*") continue;
    if (game.black === SWISS_BYE) {
      byes.set(game.white, (byes.get(game.white) ?? 0) + 1);
      continue;
    }
    const white = colors.get(game.white);
    const black = colors.get(game.black);
    if (!white || !black) continue;
    white.white++;
    white.last = "w";
    black.black++;
    black.last = "b";
    played.get(game.white)?.add(game.black);
    played.get(game.black)?.add(game.white);
  }

  const pool = [...order];
  let bye: string | null = null;
  if (pool.length % 2 === 1) {
    const lowestFirst = [...pool].reverse();
    const fewest = Math.min(...lowestFirst.map((engine) => byes.get(engine) ?? 0));
    bye = lowestFirst.find((engine) => (byes.get(engine) ?? 0) === fewest) ?? lowestFirst[0];
    pool.splice(pool.indexOf(bye), 1);
  }

  const hasPlayed = (a: string, b: string) => played.get(a)?.has(b) ?? false;
  const pairs =
    findSwissPairs(pool, hasPlayed, { left: 5000 }) ?? greedySwissPairs(pool, hasPlayed);
  const pairings = pairs.map(([a, b], index) => {
    const aIsWhite = preferSwissWhite(colors, seed, a, b);
    return {
      round,
      board: index + 1,
      white: aIsWhite ? a : b,
      black: aIsWhite ? b : a,
      result: "*" as const,
    };
  });

  return { pairings, bye, standings };
}

export function computeStandings(
  engines: string[],
  pairings: TournamentPairing[],
  points: TournamentPoints = DEFAULT_TOURNAMENT_POINTS,
  options: { tieBreaks?: TournamentTieBreak[]; byePoints?: number } = {},
): TournamentStanding[] {
  const tieBreaks = options.tieBreaks ?? [];
  const byePoints = options.byePoints ?? points.win;
  const map = new Map<string, TournamentStanding>();
  for (const e of engines) {
    map.set(e, { engine: e, played: 0, wins: 0, draws: 0, losses: 0, points: 0, scorePct: 0, buchholz: 0, sonnebornBerger: 0, directEncounter: 0, progressive: 0, gamesBlack: 0 });
  }
  const byRound = new Map<string, Array<{ round: number; points: number }>>();

  for (const p of pairings) {
    if (p.result === "*") continue;
    const w = map.get(p.white);
    if (!w) continue;
    if (p.black === SWISS_BYE) {
      w.played++; w.wins++; w.points += byePoints;
      byRound.set(p.white, [...(byRound.get(p.white) ?? []), { round: p.round, points: byePoints }]);
      continue;
    }
    const b = map.get(p.black);
    if (!b) continue;
    w.played++; b.played++;
    if (p.result === "1-0") {
      w.wins++; w.points += points.win; b.losses++; b.points += points.loss;
      byRound.set(p.white, [...(byRound.get(p.white) ?? []), { round: p.round, points: points.win }]);
      byRound.set(p.black, [...(byRound.get(p.black) ?? []), { round: p.round, points: points.loss }]);
    } else if (p.result === "0-1") {
      b.wins++; b.points += points.win; w.losses++; w.points += points.loss;
      byRound.set(p.white, [...(byRound.get(p.white) ?? []), { round: p.round, points: points.loss }]);
      byRound.set(p.black, [...(byRound.get(p.black) ?? []), { round: p.round, points: points.win }]);
    } else {
      w.draws++; b.draws++; w.points += points.draw; b.points += points.draw;
      byRound.set(p.white, [...(byRound.get(p.white) ?? []), { round: p.round, points: points.draw }]);
      byRound.set(p.black, [...(byRound.get(p.black) ?? []), { round: p.round, points: points.draw }]);
    }
    b.gamesBlack++;
  }

  const scoreOf = (name: string) => map.get(name)?.points ?? 0;
  for (const p of pairings) {
    if (p.result === "*" || p.black === SWISS_BYE) continue;
    const w = map.get(p.white);
    const b = map.get(p.black);
    if (!w || !b) continue;
    w.buchholz += scoreOf(p.black);
    b.buchholz += scoreOf(p.white);
    if (p.result === "1-0") { w.sonnebornBerger += scoreOf(p.black); b.directEncounter += 0; w.directEncounter += 1; }
    else if (p.result === "0-1") { b.sonnebornBerger += scoreOf(p.white); b.directEncounter += 1; }
    else { w.sonnebornBerger += scoreOf(p.black) / 2; b.sonnebornBerger += scoreOf(p.white) / 2; w.directEncounter += 0.5; b.directEncounter += 0.5; }
  }
  for (const [name, rounds] of byRound) {
    const s = map.get(name);
    if (!s) continue;
    let total = 0;
    for (const r of rounds.sort((a, b) => a.round - b.round)) { total += r.points; s.progressive += total; }
  }

  const tieValue = (s: TournamentStanding, tb: TournamentTieBreak) => {
    switch (tb) {
      case "buchholz": return s.buchholz;
      case "sonnebornBerger": return s.sonnebornBerger;
      case "directEncounter": return s.directEncounter;
      case "wins": return s.wins;
      case "progressive": return s.progressive;
      case "gamesBlack": return s.gamesBlack;
    }
  };

  const out = Array.from(map.values()).map((s) => ({ ...s, scorePct: s.played > 0 ? Math.round((s.points / s.played) * 1000) / 10 : 0 }));
  out.sort((a, b) => {
    if (b.points !== a.points) return b.points - a.points;
    for (const tb of tieBreaks) { const diff = tieValue(b, tb) - tieValue(a, tb); if (diff !== 0) return diff; }
    return a.engine.localeCompare(b.engine);
  });
  return out;
}
