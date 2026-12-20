import type { Color } from "chessops";
import type { NormalizedGame, ScoreValue } from "@/bindings";
import { type GameSpeed, gameSpeed } from "@/utils/datasetAnalysis";
import { getAccuracy, getCPLoss, getWinChance, INITIAL_SCORE, normalizeScore } from "@/utils/score";

export interface MoveQualityCounts {
  brilliant: number;
  good: number;
  interesting: number;
  inaccuracy: number;
  mistake: number;
  blunder: number;
  miss: number;
}

export interface SideRecord {
  wins: number;
  draws: number;
  losses: number;
}

export interface TerminationStat {
  key: string;
  count: number;
}

export interface TimeManagementStats {
  moves: number;
  avgMoveSeconds: number;
  fastMoves: number;
  finalWhiteSec: number | null;
  finalBlackSec: number | null;
}

export interface SpeedPerformance {
  speed: GameSpeed;
  record: SideRecord;
}

export interface MovePatterns {
  captures: number;
  checks: number;
  mates: number;
  castles: number;
  promotions: number;
}

export interface FirstMoveStat {
  move: string;
  games: number;
  wins: number;
  draws: number;
  losses: number;
  scorePct: number;
}

export interface GameLengthStats {
  avgPlies: number;
  avgWinPlies: number | null;
  avgLossPlies: number | null;
}

export type MoveQualityKey = keyof MoveQualityCounts;

export interface PhaseAccuracy {
  accuracy: number | null;
  acpl: number | null;
  moveCount: number;
}

export interface GamePhaseAccuracy {
  opening: PhaseAccuracy;
  middlegame: PhaseAccuracy;
  endgame: PhaseAccuracy;
}

export interface GameAccuracySummary {
  whiteAccuracy: number | null;
  blackAccuracy: number | null;
  whiteAcpl: number | null;
  blackAcpl: number | null;
  evalCount: number;
  whiteCounts: MoveQualityCounts;
  blackCounts: MoveQualityCounts;
  whitePhases: GamePhaseAccuracy;
  blackPhases: GamePhaseAccuracy;
}

export interface OpeningPerformance {
  key: string;
  eco: string | null;
  name: string | null;
  games: number;
  wins: number;
  draws: number;
  losses: number;
  scorePct: number;
  analyzedGames: number;
  avgAccuracy: number | null;
}

export interface PlayerInsights {
  player: string;
  games: number;
  wins: number;
  draws: number;
  losses: number;
  scorePct: number;
  analyzedGames: number;
  gameTrend: {
    index: number;
    date: string;
    opponent: string;
    color: "W" | "B";
    accuracy: number;
    acpl: number;
  }[];
  whiteGames: number;
  blackGames: number;
  whiteAnalyzedGames: number;
  blackAnalyzedGames: number;
  avgAccuracy: number | null;
  whiteAccuracy: number | null;
  blackAccuracy: number | null;
  avgAcpl: number | null;
  whiteAcpl: number | null;
  blackAcpl: number | null;
  moveCounts: MoveQualityCounts;
  phases: GamePhaseAccuracy;
  whiteRecord: SideRecord;
  blackRecord: SideRecord;
  avgOpponentElo: number | null;
  performanceRating: number | null;
  longestWinStreak: number;
  longestLossStreak: number;
  /** Positive = current win streak, negative = current loss streak, 0 = draw or none. */
  currentStreak: number;
  terminations: TerminationStat[];
  timeManagement: TimeManagementStats | null;
  whitePerformance: number | null;
  blackPerformance: number | null;
  speedRecords: SpeedPerformance[];
  movePatterns: MovePatterns;
  firstMoves: FirstMoveStat[];
  gameLength: GameLengthStats | null;
  openings: OpeningPerformance[];
  bestOpenings: OpeningPerformance[];
  worstOpenings: OpeningPerformance[];
  strengths: string[];
  weaknesses: string[];
}

export interface DetectedAccount {
  player: string;
  platform: "lichess" | "chesscom";
}

export function parseInsightsDate(date: string | null | undefined): number | null {
  const match = date?.match(/^(\d{4})\.(\d{2})\.(\d{2})$/);
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const ms = Date.UTC(year, month - 1, day);
  const check = new Date(ms);
  if (
    check.getUTCFullYear() !== year ||
    check.getUTCMonth() !== month - 1 ||
    check.getUTCDate() !== day
  ) {
    return null;
  }
  return ms;
}

export function formatInsightsDate(ms: number): string {
  const date = new Date(ms);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getUTCFullYear()}.${pad(date.getUTCMonth() + 1)}.${pad(date.getUTCDate())}`;
}

interface ParsedPly {
  ply: number;
  color: Color;
  san: string;
  evalAfter: ScoreValue | null;
  quality: MoveQualityKey | null;
  clockSec: number | null;
}

interface PhaseAccumulator {
  accuracySum: number;
  acplSum: number;
  count: number;
}

function emptyCounts(): MoveQualityCounts {
  return {
    brilliant: 0,
    good: 0,
    interesting: 0,
    inaccuracy: 0,
    mistake: 0,
    blunder: 0,
    miss: 0,
  };
}

function emptyPhaseAccumulators(): Record<keyof GamePhaseAccuracy, PhaseAccumulator> {
  return {
    opening: { accuracySum: 0, acplSum: 0, count: 0 },
    middlegame: { accuracySum: 0, acplSum: 0, count: 0 },
    endgame: { accuracySum: 0, acplSum: 0, count: 0 },
  };
}

function finalizePhase(acc: PhaseAccumulator): PhaseAccuracy {
  if (acc.count === 0) {
    return { accuracy: null, acpl: null, moveCount: 0 };
  }
  return {
    accuracy: round1(acc.accuracySum / acc.count),
    acpl: round1(acc.acplSum / acc.count),
    moveCount: acc.count,
  };
}

function round1(value: number): number {
  return Math.round(value * 10) / 10;
}

function nagToQuality(token: string): MoveQualityKey | null {
  switch (token) {
    case "$3":
    case "!!":
      return "brilliant";
    case "$1":
    case "!":
      return "good";
    case "$5":
    case "!?":
      return "interesting";
    case "$6":
    case "?!":
      return "inaccuracy";
    case "$2":
    case "?":
      return "mistake";
    case "$4":
    case "??":
      return "blunder";
    default:
      return null;
  }
}

function parseEvalTag(comment: string): ScoreValue | null {
  const match = comment.match(/\[%eval\s+([^\s\]}]+)/i);
  if (!match) return null;
  const raw = match[1].trim().split(",")[0];
  if (!raw) return null;

  const mateMatch = raw.match(/^([+-]?)(?:#|M)([+-]?\d+)$/i);
  if (mateMatch) {
    const signPrefix = mateMatch[1] === "-" ? -1 : 1;
    const value = Number.parseInt(mateMatch[2], 10);
    if (!Number.isFinite(value)) return null;
    if (value === 0) return { type: "mate", value: 0 };
    return { type: "mate", value: value < 0 ? value : value * signPrefix };
  }

  const pawns = Number.parseFloat(raw);
  if (!Number.isFinite(pawns)) return null;
  return { type: "cp", value: Math.round(pawns * 100) };
}

function parseClockTag(comment: string): number | null {
  const match = comment.match(/\[%clk\s+(\d+):(\d{1,2}):(\d{1,2}(?:\.\d+)?)\]/i);
  if (!match) return null;
  const seconds = Number(match[1]) * 3600 + Number(match[2]) * 60 + Number(match[3]);
  return Number.isFinite(seconds) ? seconds : null;
}

function isResultToken(token: string): boolean {
  return token === "1-0" || token === "0-1" || token === "1/2-1/2" || token === "*";
}

function splitSanQuality(token: string): { san: string; quality: MoveQualityKey | null } {
  const match = token.match(/^(.+?)(!!|\?\?|!\?|\?!|!|\?)$/);
  if (!match) return { san: token, quality: null };
  return { san: match[1], quality: nagToQuality(match[2]) };
}

/**
 * Parses mainline plies, [%eval ...] tags, and move-quality NAGs from a PGN moves string.
 * Nested variations (...) and PGN headers [...] are skipped so accuracy reflects only the played game.
 */
export function parseMainlineAnnotations(movesPgn: string): ParsedPly[] {
  if (!movesPgn || movesPgn.trim().length === 0) return [];

  const plies: ParsedPly[] = [];
  let i = 0;
  let variationDepth = 0;
  let nextColor: Color = "white";
  let lastMovePly: ParsedPly | null = null;
  const len = movesPgn.length;

  while (i < len) {
    const ch = movesPgn[i];

    // Skip whitespace
    if (/\s/.test(ch)) {
      i += 1;
      continue;
    }

    // Comments {...}
    if (ch === "{") {
      const end = movesPgn.indexOf("}", i + 1);
      const comment = end === -1 ? movesPgn.slice(i + 1) : movesPgn.slice(i + 1, end);
      if (variationDepth === 0 && lastMovePly) {
        const parsedEval = parseEvalTag(comment);
        if (parsedEval) {
          lastMovePly.evalAfter = parsedEval;
        }
        const parsedClock = parseClockTag(comment);
        if (parsedClock !== null) {
          lastMovePly.clockSec = parsedClock;
        }
      }
      i = end === -1 ? len : end + 1;
      continue;
    }

    // Variations (...)
    if (ch === "(") {
      variationDepth += 1;
      i += 1;
      continue;
    }
    if (ch === ")") {
      variationDepth = Math.max(0, variationDepth - 1);
      i += 1;
      continue;
    }

    if (variationDepth > 0) {
      i += 1;
      continue;
    }

    // Line comments ;...
    if (ch === ";") {
      const end = movesPgn.indexOf("\n", i + 1);
      i = end === -1 ? len : end + 1;
      continue;
    }

    // Header lines [...]
    if (ch === "[") {
      const end = movesPgn.indexOf("]", i + 1);
      i = end === -1 ? len : end + 1;
      continue;
    }

    // Read next token
    let end = i;
    while (end < len && !/[\s{}()[\];]/.test(movesPgn[end])) {
      end += 1;
    }
    const token = movesPgn.slice(i, end);
    i = end;

    if (!token || isResultToken(token)) continue;

    // Move numbers (e.g. 1., 1..., 24.)
    const blackNumMatch = token.match(/^\d+\.\.\.$/);
    if (blackNumMatch) {
      nextColor = "black";
      continue;
    }
    if (/^\d+\.$/.test(token)) {
      nextColor = "white";
      continue;
    }
    // Joined move number + move (e.g. 1.e4 or 1...e5)
    let moveToken = token;
    const joinedBlack = token.match(/^\d+\.\.\.(.+)$/);
    const joinedWhite = token.match(/^\d+\.(.+)$/);
    if (joinedBlack) {
      nextColor = "black";
      moveToken = joinedBlack[1];
    } else if (joinedWhite) {
      nextColor = "white";
      moveToken = joinedWhite[1];
    }

    // Numeric NAG ($1, $2, etc.)
    if (moveToken.startsWith("$")) {
      const quality = nagToQuality(moveToken);
      if (quality && lastMovePly && !lastMovePly.quality) {
        lastMovePly.quality = quality;
      }
      continue;
    }

    if (isResultToken(moveToken) || moveToken === "...") continue;

    const { quality, san } = splitSanQuality(moveToken);
    const plyObj: ParsedPly = {
      ply: plies.length + 1,
      color: nextColor,
      san,
      evalAfter: null,
      quality,
      clockSec: null,
    };
    plies.push(plyObj);
    lastMovePly = plyObj;
    nextColor = nextColor === "white" ? "black" : "white";
  }

  return plies;
}

function resolveMateZero(score: ScoreValue, colorJustMoved: Color): ScoreValue {
  if (score.type === "mate" && score.value === 0) {
    return { type: "mate", value: colorJustMoved === "white" ? 1 : -1 };
  }
  return score;
}

function phaseKeyForPly(ply: number): keyof GamePhaseAccuracy {
  if (ply <= 24) return "opening";
  if (ply <= 60) return "middlegame";
  return "endgame";
}

function classifyByWinChanceDrop(
  prev: ScoreValue,
  next: ScoreValue,
  color: Color,
): MoveQualityKey | null {
  const prevCP = normalizeScore(prev, color);
  const nextCP = normalizeScore(next, color);
  const drop = getWinChance(prevCP) - getWinChance(nextCP);
  if (drop > 20) return "blunder";
  if (drop > 10) return "mistake";
  if (drop > 5) return "inaccuracy";
  return null;
}

/**
 * Computes Lichess-style win-chance accuracy, ACPL, phase breakdown, and move quality counts
 * for both sides using real [%eval ...] tags and NAG annotations stored in `movesPgn`.
 */
export function computeGameAccuracy(movesPgn: string): GameAccuracySummary {
  return computeGameAccuracyFromPlies(parseMainlineAnnotations(movesPgn));
}

function computeGameAccuracyFromPlies(plies: ParsedPly[]): GameAccuracySummary {
  const whiteCounts = emptyCounts();
  const blackCounts = emptyCounts();
  const whitePhasesAcc = emptyPhaseAccumulators();
  const blackPhasesAcc = emptyPhaseAccumulators();

  let evalCount = 0;
  let whiteAccSum = 0;
  let whiteAcplSum = 0;
  let whiteEvalMoves = 0;
  let blackAccSum = 0;
  let blackAcplSum = 0;
  let blackEvalMoves = 0;

  let prevEval: ScoreValue | null = null;

  for (let idx = 0; idx < plies.length; idx += 1) {
    const ply = plies[idx];
    const counts = ply.color === "white" ? whiteCounts : blackCounts;
    const phaseAcc =
      ply.color === "white"
        ? whitePhasesAcc[phaseKeyForPly(ply.ply)]
        : blackPhasesAcc[phaseKeyForPly(ply.ply)];

    const evalAfter = ply.evalAfter ? resolveMateZero(ply.evalAfter, ply.color) : null;
    if (evalAfter) {
      evalCount += 1;
    }

    const evalBefore = prevEval ?? (idx === 0 && evalAfter ? INITIAL_SCORE.value : null);

    let moveQuality = ply.quality;

    if (evalBefore && evalAfter) {
      const acc = getAccuracy(evalBefore, evalAfter, ply.color);
      const cpLoss = getCPLoss(evalBefore, evalAfter, ply.color);

      if (ply.color === "white") {
        whiteAccSum += acc;
        whiteAcplSum += cpLoss;
        whiteEvalMoves += 1;
      } else {
        blackAccSum += acc;
        blackAcplSum += cpLoss;
        blackEvalMoves += 1;
      }

      phaseAcc.accuracySum += acc;
      phaseAcc.acplSum += cpLoss;
      phaseAcc.count += 1;

      const beforeWinChance = getWinChance(normalizeScore(evalBefore, ply.color));
      const afterWinChance = getWinChance(normalizeScore(evalAfter, ply.color));
      const canRelabel =
        !moveQuality ||
        moveQuality === "inaccuracy" ||
        moveQuality === "mistake" ||
        moveQuality === "blunder";
      if (canRelabel && beforeWinChance >= 70 && afterWinChance < 50) {
        // Chess.com-style "Miss": a winning position was thrown away.
        moveQuality = "miss";
      } else if (!moveQuality) {
        moveQuality = classifyByWinChanceDrop(evalBefore, evalAfter, ply.color);
      }
    }

    if (moveQuality) {
      counts[moveQuality] += 1;
    }

    prevEval = evalAfter;
  }

  return {
    whiteAccuracy: whiteEvalMoves > 0 ? round1(whiteAccSum / whiteEvalMoves) : null,
    blackAccuracy: blackEvalMoves > 0 ? round1(blackAccSum / blackEvalMoves) : null,
    whiteAcpl: whiteEvalMoves > 0 ? round1(whiteAcplSum / whiteEvalMoves) : null,
    blackAcpl: blackEvalMoves > 0 ? round1(blackAcplSum / blackEvalMoves) : null,
    evalCount,
    whiteCounts,
    blackCounts,
    whitePhases: {
      opening: finalizePhase(whitePhasesAcc.opening),
      middlegame: finalizePhase(whitePhasesAcc.middlegame),
      endgame: finalizePhase(whitePhasesAcc.endgame),
    },
    blackPhases: {
      opening: finalizePhase(blackPhasesAcc.opening),
      middlegame: finalizePhase(blackPhasesAcc.middlegame),
      endgame: finalizePhase(blackPhasesAcc.endgame),
    },
  };
}

function getHeaderValue(game: NormalizedGame, keys: string[]): string | null {
  if (game.other) {
    for (const key of keys) {
      const val = game.other[key];
      if (typeof val === "string" && val.trim().length > 0) {
        return val.trim();
      }
    }
  }
  if (game.moves) {
    for (const key of keys) {
      const match = game.moves.match(new RegExp(`\\[${key}\\s+"([^"]+)"\\]`, "i"));
      if (match?.[1]?.trim()) {
        return match[1].trim();
      }
    }
  }
  return null;
}

export function getOpeningLabel(
  game: NormalizedGame,
): { eco: string | null; name: string | null; key: string } | null {
  const eco = getHeaderValue(game, ["ECO", "eco"]);
  const name = getHeaderValue(game, ["Opening", "opening"]);
  if (!eco && !name) return null;
  const key = eco && name ? `${eco}: ${name}` : (name ?? eco ?? "Unknown");
  return { eco, name, key };
}

function countPlayersInGames(games: NormalizedGame[]): Map<string, { display: string; count: number }> {
  const counts = new Map<string, { display: string; count: number }>();
  for (const game of games) {
    for (const raw of [game.white, game.black]) {
      const name = raw?.trim();
      if (!name || name === "?") continue;
      const key = name.toLowerCase();
      const prev = counts.get(key);
      if (prev) {
        prev.count += 1;
      } else {
        counts.set(key, { display: name, count: 1 });
      }
    }
  }
  return counts;
}

export function listPlayersFromGames(games: NormalizedGame[]): { name: string; count: number }[] {
  return Array.from(countPlayersInGames(games).values())
    .map((entry) => ({ name: entry.display, count: entry.count }))
    .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
}

/**
 * Detects whether a database belongs to a Lichess or Chess.com user account
 * from its title/filename and matches the account owner inside the loaded games.
 */
export function detectAccountPlayer(
  dbTitle: string | undefined,
  dbFile: string | undefined,
  games: NormalizedGame[],
): DetectedAccount | null {
  const combined = `${dbTitle ?? ""} ${dbFile ?? ""}`.toLowerCase();
  let platform: "lichess" | "chesscom" | null = null;
  if (combined.includes("lichess")) platform = "lichess";
  else if (combined.includes("chesscom") || combined.includes("chess.com")) platform = "chesscom";
  if (!platform || games.length === 0) return null;

  const baseName = (dbTitle ?? dbFile ?? "")
    .replace(/^.*[/\\]/, "")
    .replace(/\.(db3?|sqlite|pgn)$/i, "");
  const prefixMatch = baseName.match(/^(.+?)[_\-\s]+(?:lichess|chess\.?com)$/i);
  const candidate = prefixMatch?.[1]?.trim().toLowerCase();

  const counts = countPlayersInGames(games);
  if (candidate && counts.has(candidate)) {
    return { player: counts.get(candidate)!.display, platform };
  }

  let top: { display: string; count: number } | null = null;
  for (const entry of counts.values()) {
    if (!top || entry.count > top.count) top = entry;
  }
  if (!top) return null;
  return { player: top.display, platform };
}

function addPhaseSummary(target: PhaseAccumulator, source: PhaseAccuracy) {
  if (source.moveCount > 0 && source.accuracy !== null && source.acpl !== null) {
    target.accuracySum += source.accuracy * source.moveCount;
    target.acplSum += source.acpl * source.moveCount;
    target.count += source.moveCount;
  }
}

function emptySideRecord(): SideRecord {
  return { wins: 0, draws: 0, losses: 0 };
}

function recordScorePct(record: SideRecord): number {
  const decided = record.wins + record.draws + record.losses;
  return decided > 0 ? round1(((record.wins + record.draws * 0.5) / decided) * 100) : 0;
}

/**
 * Maps a platform termination string (Lichess `Termination`, Chess.com `Termination`,
 * or Lichess `Status`) to a stable human-readable bucket.
 */
export function classifyTermination(game: NormalizedGame): string {
  const raw = (
    game.other?.Termination ??
    game.other?.termination ??
    game.other?.Status ??
    ""
  ).trim();
  const text = raw.toLowerCase();
  if (text.includes("time") || text.includes("forfeit")) return "Time forfeit";
  if (text.includes("resign")) return "Resignation";
  if (text.includes("mate")) return "Checkmate";
  if (text.includes("abandon")) return "Abandoned";
  if (text.includes("stalemate")) return "Stalemate";
  if (text.includes("insufficient")) return "Insufficient material";
  if (text.includes("repetition")) return "Repetition";
  if (text.includes("agreement")) return "Draw agreement";
  if (text.includes("fifty") || text.includes("50-move")) return "50-move rule";
  if (text.includes("draw")) return "Draw";
  if (text.includes("normal")) return "Normal finish";
  if (game.result === "1/2-1/2") return "Draw";
  if (game.result === "1-0" || game.result === "0-1") return "Decisive (unknown)";
  return "Unknown";
}

/** FIDE-style performance rating from the opponent average and the player's score percentage. */
export function computePerformanceRating(opponentAvgElo: number, scorePct: number): number {
  const p = Math.min(0.999, Math.max(0.001, scorePct / 100));
  const dp = Math.max(-800, Math.min(800, 400 * Math.log10(p / (1 - p))));
  return Math.round(opponentAvgElo + dp);
}

function summarizeClockUsage(plies: ParsedPly[]): {
  spentSum: number;
  spentCount: number;
  fastMoves: number;
  finalWhiteSec: number | null;
  finalBlackSec: number | null;
} {
  let whitePrev: number | null = null;
  let blackPrev: number | null = null;
  let finalWhiteSec: number | null = null;
  let finalBlackSec: number | null = null;
  let spentSum = 0;
  let spentCount = 0;
  let fastMoves = 0;

  for (const ply of plies) {
    if (ply.clockSec === null) continue;
    if (ply.clockSec < 10) fastMoves += 1;
    const prev = ply.color === "white" ? whitePrev : blackPrev;
    if (prev !== null) {
      // Increment is unknown, so a clock that grew is dropped rather than counted as negative.
      const spent = prev - ply.clockSec;
      if (spent >= 0 && spent < 600) {
        spentSum += spent;
        spentCount += 1;
      }
    }
    if (ply.color === "white") {
      whitePrev = ply.clockSec;
      finalWhiteSec = ply.clockSec;
    } else {
      blackPrev = ply.clockSec;
      finalBlackSec = ply.clockSec;
    }
  }

  return { spentSum, spentCount, fastMoves, finalWhiteSec, finalBlackSec };
}

export function computePlayerInsights(
  games: NormalizedGame[],
  playerName: string,
): PlayerInsights {
  const target = playerName.trim().toLowerCase();
  const moveCounts = emptyCounts();
  const phaseAcc = emptyPhaseAccumulators();

  let totalGames = 0;
  let wins = 0;
  let draws = 0;
  let losses = 0;
  let analyzedGames = 0;
  const gameTrend: PlayerInsights["gameTrend"] = [];
  let whiteGames = 0;
  let blackGames = 0;
  let whiteAnalyzedGames = 0;
  let blackAnalyzedGames = 0;
  let whiteAccSum = 0;
  let blackAccSum = 0;
  let whiteAcplSum = 0;
  let blackAcplSum = 0;

  const whiteRecord = emptySideRecord();
  const blackRecord = emptySideRecord();
  const outcomesChronological: ("win" | "draw" | "loss")[] = [];
  const terminationMap = new Map<string, number>();
  let opponentEloSum = 0;
  let opponentEloCount = 0;
  let timeSpentSum = 0;
  let timeMoveCount = 0;
  let timeFastMoves = 0;
  let finalWhiteSum = 0;
  let finalWhiteCount = 0;
  let finalBlackSum = 0;
  let finalBlackCount = 0;
  const speedMap = new Map<GameSpeed, SideRecord>();
  const firstMoveMap = new Map<
    string,
    { games: number; wins: number; draws: number; losses: number }
  >();
  const movePatterns: MovePatterns = {
    captures: 0,
    checks: 0,
    mates: 0,
    castles: 0,
    promotions: 0,
  };
  let lengthSum = 0;
  let lengthCount = 0;
  let winPlySum = 0;
  let winPlyCount = 0;
  let lossPlySum = 0;
  let lossPlyCount = 0;
  let whiteOppSum = 0;
  let whiteOppCount = 0;
  let blackOppSum = 0;
  let blackOppCount = 0;

  interface OpeningAcc {
    key: string;
    eco: string | null;
    name: string | null;
    games: number;
    wins: number;
    draws: number;
    losses: number;
    analyzedGames: number;
    accSum: number;
  }
  const openingMap = new Map<string, OpeningAcc>();

  for (const game of games) {
    const isWhite = game.white?.trim().toLowerCase() === target;
    const isBlack = game.black?.trim().toLowerCase() === target;
    if (!isWhite && !isBlack) continue;

    // Self-play games are skipped for unambiguous side attribution
    if (isWhite && isBlack) continue;

    const color: Color = isWhite ? "white" : "black";
    totalGames += 1;
    if (isWhite) whiteGames += 1;
    else blackGames += 1;

    let outcome: "win" | "draw" | "loss" | null = null;
    if (game.result === "1-0") outcome = isWhite ? "win" : "loss";
    else if (game.result === "0-1") outcome = isBlack ? "win" : "loss";
    else if (game.result === "1/2-1/2") outcome = "draw";

    if (outcome === "win") wins += 1;
    else if (outcome === "draw") draws += 1;
    else if (outcome === "loss") losses += 1;

    if (outcome) {
      outcomesChronological.push(outcome);
      const record = isWhite ? whiteRecord : blackRecord;
      if (outcome === "win") record.wins += 1;
      else if (outcome === "draw") record.draws += 1;
      else record.losses += 1;

      const speed = gameSpeed(game);
      let speedRecord = speedMap.get(speed);
      if (!speedRecord) {
        speedRecord = emptySideRecord();
        speedMap.set(speed, speedRecord);
      }
      if (outcome === "win") speedRecord.wins += 1;
      else if (outcome === "draw") speedRecord.draws += 1;
      else speedRecord.losses += 1;
    }

    const opponentElo = isWhite ? game.black_elo : game.white_elo;
    if (opponentElo && opponentElo > 0) {
      opponentEloSum += opponentElo;
      opponentEloCount += 1;
      if (isWhite) {
        whiteOppSum += opponentElo;
        whiteOppCount += 1;
      } else {
        blackOppSum += opponentElo;
        blackOppCount += 1;
      }
    }

    const termination = classifyTermination(game);
    terminationMap.set(termination, (terminationMap.get(termination) ?? 0) + 1);

    const plies = parseMainlineAnnotations(game.moves);
    const summary = computeGameAccuracyFromPlies(plies);
    const sideAccuracy = color === "white" ? summary.whiteAccuracy : summary.blackAccuracy;
    const sideAcpl = color === "white" ? summary.whiteAcpl : summary.blackAcpl;
    const sideCounts = color === "white" ? summary.whiteCounts : summary.blackCounts;
    const sidePhases = color === "white" ? summary.whitePhases : summary.blackPhases;

    moveCounts.brilliant += sideCounts.brilliant;
    moveCounts.good += sideCounts.good;
    moveCounts.interesting += sideCounts.interesting;
    moveCounts.inaccuracy += sideCounts.inaccuracy;
    moveCounts.mistake += sideCounts.mistake;
    moveCounts.blunder += sideCounts.blunder;
    moveCounts.miss += sideCounts.miss;

    const clock = summarizeClockUsage(plies);
    timeSpentSum += clock.spentSum;
    timeMoveCount += clock.spentCount;
    timeFastMoves += clock.fastMoves;
    if (clock.finalWhiteSec !== null) {
      finalWhiteSum += clock.finalWhiteSec;
      finalWhiteCount += 1;
    }
    if (clock.finalBlackSec !== null) {
      finalBlackSum += clock.finalBlackSec;
      finalBlackCount += 1;
    }

    const gameLength = game.ply_count ?? plies.length;
    if (gameLength > 0) {
      lengthSum += gameLength;
      lengthCount += 1;
      if (outcome === "win") {
        winPlySum += gameLength;
        winPlyCount += 1;
      } else if (outcome === "loss") {
        lossPlySum += gameLength;
        lossPlyCount += 1;
      }
    }

    for (const ply of plies) {
      if (ply.color !== color) continue;
      const san = ply.san;
      if (san.includes("x")) movePatterns.captures += 1;
      if (san.endsWith("#")) movePatterns.mates += 1;
      else if (san.endsWith("+")) movePatterns.checks += 1;
      if (san.startsWith("O-O")) movePatterns.castles += 1;
      if (san.includes("=")) movePatterns.promotions += 1;
    }

    const firstPly = plies.find((ply) => ply.color === color);
    if (firstPly) {
      const entry = firstMoveMap.get(firstPly.san) ?? {
        games: 0,
        wins: 0,
        draws: 0,
        losses: 0,
      };
      entry.games += 1;
      if (outcome === "win") entry.wins += 1;
      else if (outcome === "draw") entry.draws += 1;
      else if (outcome === "loss") entry.losses += 1;
      firstMoveMap.set(firstPly.san, entry);
    }

    const isAnalyzed = sideAccuracy !== null && sideAcpl !== null;
    if (isAnalyzed) {
      analyzedGames += 1;
      gameTrend.push({
        index: gameTrend.length + 1,
        date: game.date ?? "",
        opponent: color === "white" ? (game.black || "?") : (game.white || "?"),
        color: color === "white" ? "W" : "B",
        accuracy: sideAccuracy,
        acpl: sideAcpl,
      });
      if (color === "white") {
        whiteAnalyzedGames += 1;
        whiteAccSum += sideAccuracy;
        whiteAcplSum += sideAcpl;
      } else {
        blackAnalyzedGames += 1;
        blackAccSum += sideAccuracy;
        blackAcplSum += sideAcpl;
      }
      addPhaseSummary(phaseAcc.opening, sidePhases.opening);
      addPhaseSummary(phaseAcc.middlegame, sidePhases.middlegame);
      addPhaseSummary(phaseAcc.endgame, sidePhases.endgame);
    }

    const opening = getOpeningLabel(game);
    if (opening) {
      let acc = openingMap.get(opening.key);
      if (!acc) {
        acc = {
          key: opening.key,
          eco: opening.eco,
          name: opening.name,
          games: 0,
          wins: 0,
          draws: 0,
          losses: 0,
          analyzedGames: 0,
          accSum: 0,
        };
        openingMap.set(opening.key, acc);
      }
      acc.games += 1;
      if (outcome === "win") acc.wins += 1;
      else if (outcome === "draw") acc.draws += 1;
      else if (outcome === "loss") acc.losses += 1;
      if (isAnalyzed) {
        acc.analyzedGames += 1;
        acc.accSum += sideAccuracy;
      }
    }
  }

  const decided = wins + draws + losses;
  const scorePct = decided > 0 ? round1(((wins + draws * 0.5) / decided) * 100) : 0;

  const avgAccuracy =
    analyzedGames > 0 ? round1((whiteAccSum + blackAccSum) / analyzedGames) : null;
  const whiteAccuracy =
    whiteAnalyzedGames > 0 ? round1(whiteAccSum / whiteAnalyzedGames) : null;
  const blackAccuracy =
    blackAnalyzedGames > 0 ? round1(blackAccSum / blackAnalyzedGames) : null;
  const avgAcpl =
    analyzedGames > 0 ? round1((whiteAcplSum + blackAcplSum) / analyzedGames) : null;
  const whiteAcpl =
    whiteAnalyzedGames > 0 ? round1(whiteAcplSum / whiteAnalyzedGames) : null;
  const blackAcpl =
    blackAnalyzedGames > 0 ? round1(blackAcplSum / blackAnalyzedGames) : null;

  const avgOpponentElo =
    opponentEloCount > 0 ? Math.round(opponentEloSum / opponentEloCount) : null;
  const performanceRating =
    avgOpponentElo !== null && decided > 0
      ? computePerformanceRating(avgOpponentElo, scorePct)
      : null;

  let longestWinStreak = 0;
  let longestLossStreak = 0;
  let streakRun = 0;
  for (const outcome of [...outcomesChronological].reverse()) {
    if (outcome === "win") {
      streakRun = streakRun > 0 ? streakRun + 1 : 1;
      longestWinStreak = Math.max(longestWinStreak, streakRun);
    } else if (outcome === "loss") {
      streakRun = streakRun < 0 ? streakRun - 1 : -1;
      longestLossStreak = Math.max(longestLossStreak, -streakRun);
    } else {
      streakRun = 0;
    }
  }
  let currentStreak = 0;
  for (let i = outcomesChronological.length - 1; i >= 0; i -= 1) {
    const outcome = outcomesChronological[i];
    if (outcome === "draw") break;
    if (currentStreak === 0) currentStreak = outcome === "win" ? 1 : -1;
    else if (currentStreak > 0 && outcome === "win") currentStreak += 1;
    else if (currentStreak < 0 && outcome === "loss") currentStreak -= 1;
    else break;
  }

  const terminations: TerminationStat[] = Array.from(terminationMap.entries())
    .map(([key, count]) => ({ key, count }))
    .sort((a, b) => b.count - a.count || a.key.localeCompare(b.key));

  const timeManagement: TimeManagementStats | null =
    timeMoveCount > 0
      ? {
          moves: timeMoveCount,
          avgMoveSeconds: round1(timeSpentSum / timeMoveCount),
          fastMoves: timeFastMoves,
          finalWhiteSec: finalWhiteCount > 0 ? Math.round(finalWhiteSum / finalWhiteCount) : null,
          finalBlackSec: finalBlackCount > 0 ? Math.round(finalBlackSum / finalBlackCount) : null,
        }
      : null;

  const whitePerformance =
    whiteOppCount > 0 && whiteRecord.wins + whiteRecord.draws + whiteRecord.losses > 0
      ? computePerformanceRating(
          Math.round(whiteOppSum / whiteOppCount),
          recordScorePct(whiteRecord),
        )
      : null;
  const blackPerformance =
    blackOppCount > 0 && blackRecord.wins + blackRecord.draws + blackRecord.losses > 0
      ? computePerformanceRating(
          Math.round(blackOppSum / blackOppCount),
          recordScorePct(blackRecord),
        )
      : null;

  const speedRecords: SpeedPerformance[] = Array.from(speedMap.entries())
    .map(([speed, record]) => ({ speed, record }))
    .sort(
      (a, b) =>
        b.record.wins +
          b.record.draws +
          b.record.losses -
          (a.record.wins + a.record.draws + a.record.losses) || a.speed.localeCompare(b.speed),
    );

  const firstMoves: FirstMoveStat[] = Array.from(firstMoveMap.entries())
    .map(([move, entry]) => {
      const decided = entry.wins + entry.draws + entry.losses;
      return {
        move,
        games: entry.games,
        wins: entry.wins,
        draws: entry.draws,
        losses: entry.losses,
        scorePct: decided > 0 ? round1(((entry.wins + entry.draws * 0.5) / decided) * 100) : 0,
      };
    })
    .sort((a, b) => b.games - a.games || b.scorePct - a.scorePct);

  const lengthStats: GameLengthStats | null =
    lengthCount > 0
      ? {
          avgPlies: Math.round(lengthSum / lengthCount),
          avgWinPlies: winPlyCount > 0 ? Math.round(winPlySum / winPlyCount) : null,
          avgLossPlies: lossPlyCount > 0 ? Math.round(lossPlySum / lossPlyCount) : null,
        }
      : null;

  const phases: GamePhaseAccuracy = {
    opening: finalizePhase(phaseAcc.opening),
    middlegame: finalizePhase(phaseAcc.middlegame),
    endgame: finalizePhase(phaseAcc.endgame),
  };

  const openings: OpeningPerformance[] = Array.from(openingMap.values())
    .map((o) => {
      const oDecided = o.wins + o.draws + o.losses;
      return {
        key: o.key,
        eco: o.eco,
        name: o.name,
        games: o.games,
        wins: o.wins,
        draws: o.draws,
        losses: o.losses,
        scorePct: oDecided > 0 ? round1(((o.wins + o.draws * 0.5) / oDecided) * 100) : 0,
        analyzedGames: o.analyzedGames,
        avgAccuracy: o.analyzedGames > 0 ? round1(o.accSum / o.analyzedGames) : null,
      };
    })
    .sort((a, b) => b.games - a.games || b.scorePct - a.scorePct);

  const frequentOpenings = openings.filter((o) => o.games >= 2);
  const rankingPool = frequentOpenings.length >= 2 ? frequentOpenings : openings;
  const bestOpenings = [...rankingPool]
    .sort((a, b) => {
      if (b.scorePct !== a.scorePct) return b.scorePct - a.scorePct;
      if ((b.avgAccuracy ?? -1) !== (a.avgAccuracy ?? -1)) {
        return (b.avgAccuracy ?? -1) - (a.avgAccuracy ?? -1);
      }
      return b.games - a.games;
    })
    .slice(0, 3);
  const worstOpenings = [...rankingPool]
    .sort((a, b) => {
      if (a.scorePct !== b.scorePct) return a.scorePct - b.scorePct;
      if ((a.avgAccuracy ?? 101) !== (b.avgAccuracy ?? 101)) {
        return (a.avgAccuracy ?? 101) - (b.avgAccuracy ?? 101);
      }
      return b.games - a.games;
    })
    .slice(0, 3);

  const strengths: string[] = [];
  const weaknesses: string[] = [];

  if (avgAccuracy !== null) {
    if (avgAccuracy >= 85) {
      strengths.push(`High overall accuracy (${avgAccuracy}% across ${analyzedGames} analyzed games).`);
    } else if (avgAccuracy < 72) {
      weaknesses.push(`Low overall accuracy (${avgAccuracy}% across ${analyzedGames} analyzed games).`);
    }
  }

  if (whiteAccuracy !== null && blackAccuracy !== null) {
    const gap = round1(whiteAccuracy - blackAccuracy);
    if (gap >= 4) {
      strengths.push(`Stronger with White (${whiteAccuracy}% vs ${blackAccuracy}% with Black).`);
      weaknesses.push(`Black accuracy trails White by ${gap} points.`);
    } else if (gap <= -4) {
      strengths.push(`Stronger with Black (${blackAccuracy}% vs ${whiteAccuracy}% with White).`);
      weaknesses.push(`White accuracy trails Black by ${Math.abs(gap)} points.`);
    }
  }

  const phaseEntries: { label: string; data: PhaseAccuracy }[] = [
    { label: "Opening", data: phases.opening },
    { label: "Middlegame", data: phases.middlegame },
    { label: "Endgame", data: phases.endgame },
  ].filter((p) => p.data.accuracy !== null && p.data.moveCount >= 10);

  if (phaseEntries.length >= 2) {
    const sorted = [...phaseEntries].sort((a, b) => b.data.accuracy! - a.data.accuracy!);
    const bestPhase = sorted[0];
    const worstPhase = sorted[sorted.length - 1];
    if (bestPhase.data.accuracy! - worstPhase.data.accuracy! >= 3) {
      strengths.push(
        `Best phase: ${bestPhase.label} (${bestPhase.data.accuracy}% avg accuracy, ${bestPhase.data.acpl} ACPL).`,
      );
      weaknesses.push(
        `Needs work in ${worstPhase.label} (${worstPhase.data.accuracy}% avg accuracy, ${worstPhase.data.acpl} ACPL).`,
      );
    }
  }

  if (analyzedGames > 0) {
    const blundersPerGame = round1(moveCounts.blunder / analyzedGames);
    const mistakesPerGame = round1(moveCounts.mistake / analyzedGames);
    if (blundersPerGame >= 1.5) {
      weaknesses.push(`Frequent blunders (${blundersPerGame} per analyzed game, ${moveCounts.blunder} total).`);
    } else if (blundersPerGame <= 0.5) {
      strengths.push(`Very few blunders (${blundersPerGame} per analyzed game).`);
    }
    if (mistakesPerGame >= 2.5) {
      weaknesses.push(`High mistake rate (${mistakesPerGame} per analyzed game, ${moveCounts.mistake} total).`);
    }
    const missesPerGame = round1(moveCounts.miss / analyzedGames);
    if (missesPerGame >= 0.5) {
      weaknesses.push(
        `Missed winning chances (${missesPerGame} per analyzed game, ${moveCounts.miss} total).`,
      );
    }
  }

  if (timeManagement && timeManagement.moves > 0) {
    const fastShare = timeManagement.fastMoves / timeManagement.moves;
    if (fastShare > 0.1) {
      weaknesses.push(
        `Often short on time (${timeManagement.fastMoves} moves played under 10 seconds).`,
      );
    }
  }

  if (moveCounts.brilliant > 0) {
    strengths.push(`Found ${moveCounts.brilliant} brilliant move${moveCounts.brilliant === 1 ? "" : "s"} (!!).`);
  }

  if (bestOpenings.length > 0 && bestOpenings[0].scorePct >= 60) {
    strengths.push(
      `Strongest opening: ${bestOpenings[0].key} (${bestOpenings[0].scorePct}% in ${bestOpenings[0].games} game${bestOpenings[0].games === 1 ? "" : "s"}).`,
    );
  }
  if (worstOpenings.length > 0 && worstOpenings[0].scorePct <= 40 && worstOpenings[0].key !== bestOpenings[0]?.key) {
    weaknesses.push(
      `Struggles in ${worstOpenings[0].key} (${worstOpenings[0].scorePct}% in ${worstOpenings[0].games} game${worstOpenings[0].games === 1 ? "" : "s"}).`,
    );
  }

  return {
    player: playerName,
    games: totalGames,
    wins,
    draws,
    losses,
    scorePct,
    analyzedGames,
    gameTrend: gameTrend.reverse().map((point, idx) => ({ ...point, index: idx + 1 })),
    whiteGames,
    blackGames,
    whiteAnalyzedGames,
    blackAnalyzedGames,
    avgAccuracy,
    whiteAccuracy,
    blackAccuracy,
    avgAcpl,
    whiteAcpl,
    blackAcpl,
    moveCounts,
    phases,
    whiteRecord,
    blackRecord,
    avgOpponentElo,
    performanceRating,
    longestWinStreak,
    longestLossStreak,
    currentStreak,
    terminations,
    timeManagement,
    whitePerformance,
    blackPerformance,
    speedRecords,
    movePatterns,
    firstMoves,
    gameLength: lengthStats,
    openings,
    bestOpenings,
    worstOpenings,
    strengths,
    weaknesses,
  };
}
