import { type Color, makeSquare } from "chessops";
import type { Position } from "chessops/chess";
import { makeFen } from "chessops/fen";
import type { NormalizedGame, ScoreValue } from "@/bindings";
import { parseSanOrUci, positionFromFen } from "@/utils/chessops";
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
  /** Average win chance (0-100) after each evaluated move, per side. */
  whiteAvgWinChance: number | null;
  blackAvgWinChance: number | null;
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
  /** Chronological performance against the field, with an Elo fit of the player. */
  ratingCurve: RatingPoint[];
  estimatedRating: number | null;
  pieceErrors: PieceErrorStat[];
  timePressure: TimePressureBucket[];
  /** Average loss and error rate by move-number range. */
  moveTimeline: MoveTimelinePoint[];
  /** Destination squares of the player's moves, ranked by average loss. */
  squareErrors: SquareErrorStat[];
  /** Positions reached after 8 plies that different opening labels share. */
  transpositions: TranspositionCluster[];
  /** Least-squares trends over games, opponent rating and clock. */
  trends: TrendStat[];
  /** Per-game rows that back the dynamic chart builder. */
  samples: InsightSample[];
  /** Accuracy and ACPL per piece and game phase. */
  piecePhases: PiecePhaseStat[];
  /** Accuracy per phase split by color. */
  colorPhases: ColorPhaseAccuracy[];
  /** Score and accuracy per opponent rating quartile. */
  ratingBands: RatingBandStat[];
  /** Accuracy in won, drawn and lost games. */
  byResult: ResultAccuracyStat[];
  /** Accuracy while the position was winning, equal or losing. */
  evalStates: EvalStateStat[];
  /** Error rate right after an error vs after a clean move (tilt/clustering). */
  errorClustering: { afterError: number | null; afterGood: number | null };
  /** Average accuracy of the game after a win, draw or loss. */
  tiltAccuracy: { afterWin: number | null; afterDraw: number | null; afterLoss: number | null };
  /** Material signature of the final position, with the score of each type. */
  endgameTypes: EndgameTypeStat[];
  /** Record and accuracy per opponent. */
  headToHead: HeadToHeadStat[];
  /** Score and accuracy of the main openings per opponent rating band. */
  openingRating: OpeningRatingStat[];
  /** Average seconds per move in each phase. */
  phaseTimes: PhaseTimeStat[];
  /** Won/lost positions and how often they were converted/saved. */
  conversion: ConversionStats;
  /** Composite skill scores (0-100) for the radar. */
  radar: SkillRadarStat[];
  /** Short labels derived from the radar and accuracy spread. */
  archetypes: InsightArchetype[];
  /** Games per month. */
  activity: ActivityMonth[];
  /** Per-move engine metadata persisted with analyzed games. */
  engineAnalysis?: EngineAnalysisStats;
  /** Readable profile derived from the engine metadata. */
  engineProfile?: EngineProfile;
  /** Optional advanced summaries: filled by the Rust fast path only. */
  opponentAnalysis?: OpponentAnalysis;
  ratingAnalytics?: RatingAnalytics;
  clockAnalytics?: ClockAnalytics;
  timeMetadata?: TimeMetadata;
  eventAnalytics?: EventAnalytics;
  openingColors?: OpeningColorStat[];
  phaseOutcomes?: PhaseOutcomeStat[];
  strengths: string[];
  weaknesses: string[];
}

export interface EngineProfileStat {
  key: string;
  label: string;
  level: string;
  score: number;
  hint: string;
  tone: string;
}

export interface EngineProfileStyle {
  key: string;
  label: string;
  hint: string;
}

export interface EngineProfileError {
  key: string;
  label: string;
  count: number;
}

export interface EngineProfile {
  stats: EngineProfileStat[];
  style: EngineProfileStyle | null;
  errorProfile: EngineProfileError | null;
  headline: string | null;
}

export interface EngineAnalysisStats {
  analyzedMoves: number;
  avgDepth: number | null;
  maxDepth: number | null;
  avgNodes: number | null;
  avgNps: number | null;
  totalNodes: number | null;
  avgMultiPv: number | null;
  bestMoveMatchPct: number | null;
  wdl: { win: number; draw: number; loss: number } | null;
  wdlEngine: { win: number; draw: number; loss: number } | null;
  avgMoveElo: number | null;
  avgEloFactor: number | null;
  classes: Record<string, number>;
  indices: Record<string, number | null>;
  engines: { name: string; moves: number }[];
}

export interface OpponentAnalysis {
  games: number;
  accuracy: number | null;
  acpl: number | null;
  accuracyDiff: number | null;
  betterAccuracy: { games: number; scorePct: number | null };
  worseAccuracy: { games: number; scorePct: number | null };
  conversion: { bucket: string; games: number; scorePct: number | null }[];
  quickLosses: { opening: string; games: number }[];
  errors: {
    player: number;
    opponent: number;
    fewerGames: number;
    fewerScorePct: number | null;
    moreGames: number;
    moreScorePct: number | null;
  };
}

export interface RatingAnalytics {
  calibration: {
    label: string;
    games: number;
    expectedPct: number;
    actualPct: number;
    wins: number;
    draws: number;
    losses: number;
  }[];
  brier: number | null;
  gamesWithExpected: number;
  expectedPct: number | null;
  actualPct: number | null;
  scoreVsExpected: number | null;
  peakWindow: { index: number; date: string; performance: number } | null;
  troughWindow: { index: number; date: string; performance: number } | null;
  volatility: number;
  maxDrawdown: number;
  evalPerformance: number | null;
}

export interface ClockAnalytics {
  gamesWithClock: number;
  totalGames: number;
  avgClockDiffPct: number | null;
  avgMinClockPct: number | null;
  avgSecondsPerMove: number | null;
  movesBelow30Pct: number;
  movesBelow10Pct: number;
  flagLosses: number;
  accuracyByClock: { label: string; moves: number; accuracy: number; errorRate: number }[];
  thinkTime: {
    medianSeconds: number;
    longThinkLoss: number | null;
    longThinkMoves: number;
    shortThinkLoss: number | null;
    shortThinkMoves: number;
  } | null;
  /** Your accuracy while the opponent's clock is low. */
  opponentPressure: {
    under30: { moves: number; accuracy: number | null; errorRate: number | null };
    under10: { moves: number; accuracy: number | null; errorRate: number | null };
  };
  timeAtMove: { move: number; win: number | null; draw: number | null; loss: number | null }[];
  finalClock: { win: number | null; draw: number | null; loss: number | null };
}

export interface TimeMetadata {
  weekdays: { label: number; games: number; scorePct: number | null; accuracy: number | null }[];
  hours: { label: string; games: number; scorePct: number | null; accuracy: number | null }[];
}

export interface GroupPerformance {
  label: string | number;
  games: number;
  scorePct: number | null;
  accuracy: number | null;
  avgOpponentElo: number | null;
  performance: number | null;
}

export interface EventAnalytics {
  events: GroupPerformance[];
  sites: GroupPerformance[];
  rounds: GroupPerformance[];
}

export interface OpeningColorStat {
  opening: string;
  color: Color;
  games: number;
  scorePct: number | null;
  accuracy: number | null;
}

export interface PhaseOutcomeStat {
  outcome: "win" | "draw" | "loss";
  phase: keyof GamePhaseAccuracy;
  accuracy: number;
  games: number;
}

export interface DetectedAccount {
  player: string;
  platform: "lichess" | "chesscom";
}

export interface RatingPoint {
  index: number;
  date: string;
  opponentElo: number;
  playerElo: number | null;
  score: number;
  expected: number;
  performance: number;
  /** Average win expectancy of the player's analyzed moves, or null if unanalyzed. */
  evalScore: number | null;
  /** The player's accuracy for this game, shown as a diagnostic. */
  accuracy: number | null;
  rollingScore: number;
  rollingExpected: number;
  /** Shrunk maximum-likelihood Elo of the trailing window. */
  rollingPerformance: number;
  /** Approximate half-width of the 95% interval of `rollingPerformance`. */
  rollingPerfError: number;
}

export interface PieceErrorStat {
  role: string;
  moves: number;
  inaccuracies: number;
  mistakes: number;
  blunders: number;
  avgLossCp: number;
}

export interface TimePressureBucket {
  bucket: string;
  maxClockPct: number;
  moves: number;
  avgLossCp: number;
  errorRate: number;
}

export interface MoveTimelinePoint {
  bucket: string;
  moves: number;
  avgLossCp: number;
  errorRate: number;
}

export interface SquareErrorStat {
  square: string;
  moves: number;
  errors: number;
  avgLossCp: number;
}

export interface TranspositionCluster {
  key: string;
  games: number;
  openings: string[];
  scorePct: number;
}

export interface PiecePhaseStat {
  piece: string;
  phase: keyof GamePhaseAccuracy;
  moves: number;
  accuracy: number | null;
  acpl: number | null;
  errorRate: number;
}

export interface RatingBandStat {
  band: string;
  games: number;
  analyzedGames: number;
  scorePct: number;
  accuracy: number | null;
  acpl: number | null;
}

export interface ResultAccuracyStat {
  result: "win" | "draw" | "loss";
  games: number;
  accuracy: number | null;
  acpl: number | null;
}

export interface EvalStateStat {
  state: "winning" | "equal" | "losing";
  moves: number;
  accuracy: number | null;
  acpl: number | null;
  errorRate: number;
}

export interface ColorPhaseAccuracy {
  color: "white" | "black";
  phase: keyof GamePhaseAccuracy;
  moves: number;
  accuracy: number | null;
  acpl: number | null;
}

export interface EndgameTypeStat {
  type: string;
  games: number;
  wins: number;
  draws: number;
  losses: number;
  scorePct: number;
}

export interface HeadToHeadStat {
  opponent: string;
  games: number;
  wins: number;
  draws: number;
  losses: number;
  scorePct: number;
  accuracy: number | null;
  lastDate: string | null;
}

export interface OpeningRatingStat {
  opening: string;
  band: string;
  games: number;
  scorePct: number;
  accuracy: number | null;
}

export interface PhaseTimeStat {
  phase: keyof GamePhaseAccuracy;
  moves: number;
  avgSeconds: number;
}

export interface ConversionStats {
  winningGames: number;
  wonWinning: number;
  losingGames: number;
  savedLosing: number;
}

export type SkillKey =
  | "opening"
  | "middlegame"
  | "endgame"
  | "tactics"
  | "timeManagement"
  | "consistency"
  | "conversion";

export interface SkillRadarStat {
  skill: SkillKey;
  value: number;
}

export type InsightArchetype =
  | "converter"
  | "streaky"
  | "endgameGrinder"
  | "openingExpert"
  | "timeScrambler"
  | "clutchDefender";

export interface ActivityMonth {
  month: string;
  games: number;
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

export interface ParsedPly {
  ply: number;
  color: Color;
  san: string;
  evalAfter: ScoreValue | null;
  quality: MoveQualityKey | null;
  clockSec: number | null;
  /** Pre-computed by the Rust fast path when the database is analyzed natively. */
  piece?: string;
  toSquare?: string | null;
  phase?: keyof GamePhaseAccuracy;
  cpLoss?: number | null;
  accuracy?: number | null;
  winChanceAfter?: number | null;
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

function mean(values: number[]): number {
  return values.reduce((sum, value) => sum + value, 0) / values.length;
}

function sampleVariance(values: number[], average = mean(values)): number {
  if (values.length < 2) return 0;
  return values.reduce((sum, value) => sum + (value - average) ** 2, 0) / (values.length - 1);
}

/** Minimum games before a slice is compared with the rest. */
const MIN_CONTRAST_SAMPLES = 3;
const MAX_OBSERVATIONS_PER_SIDE = 3;

interface Observation {
  text: string;
  /** Signed effect size (standard deviations); positive is favorable. */
  effect: number;
  /** Effect weighted by sample size (t-like); used for ranking. */
  significance: number;
  /** 95% bootstrap interval of the raw mean difference, in metric units. */
  ciLow: number;
  ciHigh: number;
}

/** Small deterministic PRNG so bootstrapped intervals are stable across renders. */
function mulberry32(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function resampleMean(values: number[], random: () => number): number {
  let sum = 0;
  for (let i = 0; i < values.length; i += 1) {
    sum += values[Math.floor(random() * values.length)];
  }
  return sum / values.length;
}

const BOOTSTRAP_ITERATIONS = 120;

function bootstrapDifference(slice: number[], rest: number[]): [number, number] {
  const random = mulberry32(0x5eed);
  const diffs: number[] = [];
  for (let i = 0; i < BOOTSTRAP_ITERATIONS; i += 1) {
    diffs.push(resampleMean(slice, random) - resampleMean(rest, random));
  }
  diffs.sort((a, b) => a - b);
  return [
    diffs[Math.floor(0.025 * BOOTSTRAP_ITERATIONS)],
    diffs[Math.floor(0.975 * BOOTSTRAP_ITERATIONS) - 1],
  ];
}

const PIECE_ROLE_BY_LETTER: Record<string, string> = {
  K: "king",
  Q: "queen",
  R: "rook",
  B: "bishop",
  N: "knight",
};

function pieceRoleFromSan(san: string): string {
  if (san.startsWith("O-O")) return "king";
  return PIECE_ROLE_BY_LETTER[san[0]] ?? "pawn";
}

const ROLE_LETTER: Record<string, string> = { queen: "Q", rook: "R", bishop: "B", knight: "N" };

/** Material signature of a position, e.g. "KR vs KR" or "Pawn ending". */
function endgameTypeOf(pos: Position): string {
  const white: string[] = [];
  const black: string[] = [];
  let pawns = 0;
  for (const [, piece] of pos.board) {
    if (piece.role === "king") continue;
    if (piece.role === "pawn") {
      pawns += 1;
      continue;
    }
    (piece.color === "white" ? white : black).push(ROLE_LETTER[piece.role] ?? "?");
  }
  if (white.length === 0 && black.length === 0) {
    return pawns > 0 ? "Pawn ending" : "Bare kings";
  }
  white.sort();
  black.sort();
  const side = (pieces: string[]) => (pieces.length === 0 ? "K" : `K${pieces.join("")}`);
  return `${side(white)} vs ${side(black)}`;
}

export interface RatingGame {
  index: number;
  date: string;
  opponentElo: number;
  score: number;
  /** Average win expectancy (0-1) after the player's evaluated moves, if analyzed. */
  evalScore: number | null;
  /** The player's accuracy for this game, if analyzed. */
  accuracy: number | null;
  /** The player's own rating in this game, if known. */
  playerElo: number | null;
}

const ROLLING_WINDOW = 10;
/** How much an analyzed game's win expectancy counts against its result. */
const ANALYSIS_WEIGHT = 0.5;
/** Games of prior weight given to the player's own rating when shrinking. */
const PRIOR_GAMES = 10;

function expectedScore(opponentElo: number, rating: number): number {
  return 1 / (1 + 10 ** ((opponentElo - rating) / 400));
}

/** Elo whose expected score against `games` matches `scores` (bisection). */
function fitElo(games: RatingGame[], scores: number[]): number {
  if (games.length === 0) return 0;
  const totalScore = scores.reduce((sum, score) => sum + score, 0);
  let lo = games.reduce((min, game) => Math.min(min, game.opponentElo), Infinity) - 1000;
  let hi = games.reduce((max, game) => Math.max(max, game.opponentElo), -Infinity) + 1000;
  for (let i = 0; i < 100; i += 1) {
    const mid = (lo + hi) / 2;
    const expectedTotal = games.reduce(
      (sum, game) => sum + expectedScore(game.opponentElo, mid),
      0,
    );
    if (expectedTotal < totalScore) lo = mid;
    else hi = mid;
  }
  return (lo + hi) / 2;
}

/** Standard error of a window's Elo, from the variance of its mean score. */
function eloStandardError(scores: number[]): number {
  const n = scores.length;
  if (n === 0) return 0;
  const mean = scores.reduce((sum, score) => sum + score, 0) / n;
  const p = Math.min(0.99, Math.max(0.01, mean));
  return 400 / (Math.LN10 * Math.sqrt(n * p * (1 - p)));
}

/** Elo fit by matching total expected score, plus a rolling performance curve. */
function buildRatingCurve(games: RatingGame[]): {
  curve: RatingPoint[];
  estimatedRating: number | null;
} {
  if (games.length === 0) return { curve: [], estimatedRating: null };

  // The database query is newest-first; the curve is chronological.
  const ordered = [...games].sort((a, b) => {
    const byDate = (parseInsightsDate(a.date) ?? 0) - (parseInsightsDate(b.date) ?? 0);
    return byDate !== 0 ? byDate : a.index - b.index;
  });

  // An analyzed game's average win expectancy is a second estimate of the
  // player's score; blending it with the result damps single-game noise.
  const effectiveScore = (game: RatingGame) =>
    game.evalScore === null
      ? game.score
      : (1 - ANALYSIS_WEIGHT) * game.score + ANALYSIS_WEIGHT * game.evalScore;
  const scores = ordered.map(effectiveScore);
  const estimatedRating = Math.round(fitElo(ordered, scores));

  const expected = (opponentElo: number) => expectedScore(opponentElo, estimatedRating);
  const performance = (game: RatingGame) => {
    const clamped = Math.min(0.99, Math.max(0.01, effectiveScore(game)));
    return game.opponentElo + 400 * Math.log10(clamped / (1 - clamped));
  };
  const round3 = (value: number) => Math.round(value * 1000) / 1000;

  const curve = ordered.map((game, index) => {
    const window = ordered.slice(Math.max(0, index - ROLLING_WINDOW + 1), index + 1);
    const windowScores = window.map(effectiveScore);
    const average = (pick: (item: RatingGame) => number) =>
      window.reduce((sum, item) => sum + pick(item), 0) / window.length;

    // MLE of this window, shrunk toward the player's own rating.
    const localElo = fitElo(window, windowScores);
    const playerElos = window
      .map((item) => item.playerElo)
      .filter((elo): elo is number => elo !== null);
    const priorElo =
      playerElos.length > 0
        ? playerElos.reduce((sum, elo) => sum + elo, 0) / playerElos.length
        : null;
    const weight = priorElo === null ? 1 : window.length / (window.length + PRIOR_GAMES);
    const rollingPerformance =
      priorElo === null ? localElo : weight * localElo + (1 - weight) * priorElo;

    return {
      index: index + 1,
      date: game.date,
      opponentElo: game.opponentElo,
      playerElo: game.playerElo,
      score: game.score,
      expected: round3(expected(game.opponentElo)),
      performance: Math.round(performance(game)),
      evalScore: game.evalScore === null ? null : round3(game.evalScore),
      accuracy: game.accuracy === null ? null : round3(game.accuracy),
      rollingScore: round3(average((item) => item.score)),
      rollingExpected: round3(average((item) => expected(item.opponentElo))),
      rollingPerformance: Math.round(rollingPerformance),
      rollingPerfError: Math.round(1.96 * weight * eloStandardError(windowScores)),
    };
  });

  return { curve, estimatedRating };
}

interface MoveSample {
  gameIndex: number;
  moveNumber: number;
  phase: keyof GamePhaseAccuracy;
  cpLoss: number;
  clockSec: number | null;
  piece: string;
  error: boolean;
}

function buildMoveTimeline(samples: MoveSample[]): MoveTimelinePoint[] {
  const buckets = new Map<number, MoveSample[]>();
  for (const sample of samples) {
    const start = Math.floor((sample.moveNumber - 1) / 10) * 10 + 1;
    const items = buckets.get(start) ?? [];
    items.push(sample);
    buckets.set(start, items);
  }
  return [...buckets.entries()]
    .sort((a, b) => a[0] - b[0])
    .map(([start, items]) => ({
      bucket: `${start}-${start + 9}`,
      moves: items.length,
      avgLossCp: round1(mean(items.map((item) => item.cpLoss))),
      errorRate: round1((items.filter((item) => item.error).length / items.length) * 100),
    }));
}

interface ClockSample {
  clockSec: number;
  cpLoss: number;
  error: boolean;
}

/** Base seconds of a PGN time control: "300+0", "40/7200:1800", "180+2". */
export function timeControlSeconds(timeControl: string | null | undefined): number | null {
  const value = timeControl?.trim();
  if (!value || value === "-" || value === "?") return null;
  const first = value.split(":")[0];
  const base = (first.split("/").pop() ?? first).split("+")[0]?.trim();
  const seconds = Number(base);
  return Number.isFinite(seconds) && seconds > 0 ? seconds : null;
}

/** Clock quartiles are derived from the player's own moves, not fixed seconds. */
function buildTimePressure(samples: ClockSample[]): {
  buckets: TimePressureBucket[];
  lowestLosses: number[];
  restLosses: number[];
} {
  if (samples.length < MIN_CONTRAST_SAMPLES * 2) {
    return { buckets: [], lowestLosses: [], restLosses: [] };
  }
  const sorted = [...samples].sort((a, b) => a.clockSec - b.clockSec);
  const quantile = (q: number) =>
    sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * q))].clockSec;
  const edges = [quantile(0.25), quantile(0.5), quantile(0.75)];
  const names = [
    "Lowest clock quartile",
    "Low clock quartile",
    "Medium clock quartile",
    "High clock quartile",
  ];

  const buckets: TimePressureBucket[] = [];
  const lowestLosses: number[] = [];
  const restLosses: number[] = [];
  let min = -Infinity;
  for (const [index, max] of [...edges, Infinity].entries()) {
    const items = samples.filter((sample) => sample.clockSec > min && sample.clockSec <= max);
    min = max;
    if (items.length === 0) continue;
    if (index === 0) lowestLosses.push(...items.map((item) => item.cpLoss));
    else restLosses.push(...items.map((item) => item.cpLoss));
    buckets.push({
      bucket: names[index],
      maxClockPct: Math.round(Number.isFinite(max) ? max : sorted[sorted.length - 1].clockSec),
      moves: items.length,
      avgLossCp: round1(items.reduce((sum, item) => sum + item.cpLoss, 0) / items.length),
      errorRate: round1((items.filter((item) => item.error).length / items.length) * 100),
    });
  }
  return { buckets, lowestLosses, restLosses };
}

/** Short translation keys for the clock quartile bucket names; resolved at the render site. */
export const CLOCK_BUCKET_KEYS: Record<string, string> = {
  "Lowest clock quartile": "Insights.ClockBucket.Lowest",
  "Low clock quartile": "Insights.ClockBucket.Low",
  "Medium clock quartile": "Insights.ClockBucket.Medium",
  "High clock quartile": "Insights.ClockBucket.High",
};

/**
 * Compares one slice of games with the remaining games using a pooled
 * standardized difference, so no metric-specific cutoffs are needed.
 */
function contrastObservation(
  label: string,
  slice: number[],
  rest: number[],
  format: (value: number) => string,
  higherIsBetter = true,
): Observation | null {
  if (slice.length < MIN_CONTRAST_SAMPLES || rest.length < MIN_CONTRAST_SAMPLES) return null;
  const sliceMean = mean(slice);
  const restMean = mean(rest);
  const pooled = Math.sqrt(
    ((slice.length - 1) * sampleVariance(slice, sliceMean) +
      (rest.length - 1) * sampleVariance(rest, restMean)) /
      (slice.length + rest.length - 2),
  );
  if (!(pooled > 0)) return null;
  const effect = ((sliceMean - restMean) / pooled) * (higherIsBetter ? 1 : -1);
  // Weight the effect by the effective sample size so small groups rank lower.
  const significance =
    effect * Math.sqrt((slice.length * rest.length) / (slice.length + rest.length));
  const [ciLow, ciHigh] = bootstrapDifference(slice, rest);
  return {
    text: `${label}: ${format(sliceMean)} vs ${format(restMean)} in your other games · 95% CI ${format(ciLow)}…${format(ciHigh)}`,
    effect,
    significance,
    ciLow,
    ciHigh,
  };
}

/** Translation keys for the trend measure labels; unknown labels fall back to English. */
export const TREND_LABEL_KEYS: Record<string, string> = {
  "Accuracy over games": "Insights.Trend.AccuracyOverGames",
  "Accuracy vs opponent rating": "Insights.Trend.AccuracyVsRating",
  "Centipawn loss vs clock": "Insights.Trend.CpLossVsClock",
  "Score vs opponent rating": "Insights.Trend.ScoreVsRating",
};

export interface TrendStat {
  label: string;
  /** Change in the metric per step (per game, per 100 Elo or per minute). */
  slope: number;
  unit: string;
  r2: number;
  /** Slope over its standard error. */
  t: number;
  samples: number;
}

/** Ordinary least squares with a t-statistic for the slope. */
function linearTrend(
  label: string,
  unit: string,
  points: { x: number; y: number }[],
): TrendStat | null {
  const n = points.length;
  if (n < MIN_CONTRAST_SAMPLES) return null;
  const meanX = mean(points.map((point) => point.x));
  const meanY = mean(points.map((point) => point.y));
  const sxx = points.reduce((sum, point) => sum + (point.x - meanX) ** 2, 0);
  const sxy = points.reduce((sum, point) => sum + (point.x - meanX) * (point.y - meanY), 0);
  const syy = points.reduce((sum, point) => sum + (point.y - meanY) ** 2, 0);
  if (!(sxx > 0)) return null;
  const slope = sxy / sxx;
  const r2 = syy > 0 ? (sxy * sxy) / (sxx * syy) : 0;
  const residual = Math.max(0, syy - slope * sxy);
  const se = n > 2 ? Math.sqrt(residual / (n - 2) / sxx) : 0;
  return {
    label,
    unit,
    slope: Math.round(slope * 1000) / 1000,
    r2: Math.round(r2 * 1000) / 1000,
    t: se > 0 ? Math.round((slope / se) * 100) / 100 : 0,
    samples: n,
  };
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

/** Fewer evaluated moves than this are too noisy to describe a game. */
const MIN_ANALYSIS_MOVES = 5;

function computeGameAccuracyFromPlies(plies: ParsedPly[]): GameAccuracySummary {
  const whiteCounts = emptyCounts();
  const blackCounts = emptyCounts();
  const whitePhasesAcc = emptyPhaseAccumulators();
  const blackPhasesAcc = emptyPhaseAccumulators();

  let evalCount = 0;
  let whiteAccSum = 0;
  let whiteAcplSum = 0;
  let whiteEvalMoves = 0;
  let whiteWinSum = 0;
  let whiteWinMoves = 0;
  let blackAccSum = 0;
  let blackAcplSum = 0;
  let blackEvalMoves = 0;
  let blackWinSum = 0;
  let blackWinMoves = 0;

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
      const winChanceAfter = getWinChance(normalizeScore(evalAfter, ply.color));
      if (ply.color === "white") {
        whiteWinSum += winChanceAfter;
        whiteWinMoves += 1;
      } else {
        blackWinSum += winChanceAfter;
        blackWinMoves += 1;
      }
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
    whiteAvgWinChance:
      whiteWinMoves >= MIN_ANALYSIS_MOVES ? round1(whiteWinSum / whiteWinMoves) : null,
    blackAvgWinChance:
      blackWinMoves >= MIN_ANALYSIS_MOVES ? round1(blackWinSum / blackWinMoves) : null,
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

function countPlayersInGames(
  games: NormalizedGame[],
): Map<string, { display: string; count: number }> {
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

/** Translation keys for classifyTermination buckets; unknown buckets fall back to English. */
export const TERMINATION_KEYS: Record<string, string> = {
  "Time forfeit": "Insights.Termination.TimeForfeit",
  Resignation: "Insights.Termination.Resignation",
  Checkmate: "Common.Checkmate",
  Abandoned: "Insights.Termination.Abandoned",
  Stalemate: "Common.Stalemate",
  "Insufficient material": "Insights.Termination.InsufficientMaterial",
  Repetition: "Insights.Termination.Repetition",
  "Draw agreement": "Insights.Termination.DrawAgreement",
  "50-move rule": "Insights.Termination.FiftyMoveRule",
  Draw: "Insights.Termination.Draw",
  "Normal finish": "Insights.Termination.NormalFinish",
  "Decisive (unknown)": "Insights.Termination.DecisiveUnknown",
  Unknown: "Common.Unknown",
};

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

/** One game from the player's perspective, used for observations and charts. */
export interface InsightSample {
  index: number;
  date: string;
  color: Color;
  speed: GameSpeed;
  termination: string;
  opening: string | null;
  firstMove: string | null;
  opponentElo: number | null;
  outcome: "win" | "draw" | "loss" | null;
  accuracy: number | null;
  acpl: number | null;
  blunders: number;
  mistakes: number;
  misses: number;
  fastShare: number | null;
  /** Best and last win chance reached by this player, and their worst single loss. */
  peakWinChance: number | null;
  finalWinChance: number | null;
  worstLossCp: number;
  phaseAccuracy: Record<keyof GamePhaseAccuracy, number | null>;
  phaseAcpl: Record<keyof GamePhaseAccuracy, number | null>;
  /** Advanced per-game fields; the Rust fast path fills them, the TS preview may not. */
  plies?: number;
  playerElo?: number | null;
  opponentAccuracy?: number | null;
  opponentAcpl?: number | null;
  accuracyDiff?: number | null;
  expectedScore?: number | null;
  playerErrors?: number;
  opponentErrors?: number;
  avgClockDiffPct?: number | null;
  minClockPct?: number | null;
  finalClock?: number | null;
  avgSpent?: number | null;
  movesBelow30Pct?: number;
  movesBelow10Pct?: number;
  clockAt20Pct?: number | null;
  clockAt30Pct?: number | null;
  clockAt40Pct?: number | null;
  /** 0 = Monday … 6 = Sunday. */
  weekday?: number | null;
  hour?: number | null;
  event?: string | null;
  site?: string | null;
  round?: string | null;
}

export function computePlayerInsights(
  games: NormalizedGame[],
  playerName: string,
  parsedGames?: ReadonlyMap<number, ParsedPly[]>,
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
  const gameSamples: InsightSample[] = [];
  const ratingGames: RatingGame[] = [];
  const pieceAcc = new Map<
    string,
    {
      moves: number;
      cpLossSum: number;
      losses: number[];
      inaccuracies: number;
      mistakes: number;
      blunders: number;
    }
  >();
  const clockSamples: ClockSample[] = [];
  const moveSamples: MoveSample[] = [];
  const squareAcc = new Map<string, { moves: number; errors: number; lossSum: number }>();
  const transpositionMap = new Map<
    string,
    { games: number; openings: Set<string>; wins: number; draws: number; losses: number }
  >();
  const piecePhaseAcc = new Map<
    string,
    { accSum: number; acplSum: number; count: number; errors: number }
  >();
  const evalStateAcc = {
    winning: { accSum: 0, acplSum: 0, count: 0, errors: 0 },
    equal: { accSum: 0, acplSum: 0, count: 0, errors: 0 },
    losing: { accSum: 0, acplSum: 0, count: 0, errors: 0 },
  };
  const colorPhaseAcc = new Map<string, { accSum: number; acplSum: number; count: number }>();
  const headToHeadMap = new Map<
    string,
    {
      games: number;
      wins: number;
      draws: number;
      losses: number;
      accSum: number;
      accGames: number;
      lastDate: string | null;
    }
  >();
  const endgameMap = new Map<
    string,
    { games: number; wins: number; draws: number; losses: number }
  >();
  const phaseTimeAcc = {
    opening: { sec: 0, moves: 0 },
    middlegame: { sec: 0, moves: 0 },
    endgame: { sec: 0, moves: 0 },
  };
  let afterErrorMoves = 0;
  let afterErrorErrors = 0;
  let afterGoodMoves = 0;
  let afterGoodErrors = 0;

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
    const speed = gameSpeed(game);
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

    const plies = parsedGames?.get(game.id) ?? parseMainlineAnnotations(game.moves);
    // Time pressure is measured as a share of the starting clock, like the Rust path.
    const startClock = timeControlSeconds(game.time_control);
    const summary = computeGameAccuracyFromPlies(plies);
    const sideAccuracy = color === "white" ? summary.whiteAccuracy : summary.blackAccuracy;
    const sideAcpl = color === "white" ? summary.whiteAcpl : summary.blackAcpl;
    const sideCounts = color === "white" ? summary.whiteCounts : summary.blackCounts;
    const sidePhases = color === "white" ? summary.whitePhases : summary.blackPhases;

    const gameScore =
      outcome === "win" ? 1 : outcome === "draw" ? 0.5 : outcome === "loss" ? 0 : null;
    const sideWinChance = color === "white" ? summary.whiteAvgWinChance : summary.blackAvgWinChance;
    const playerElo = isWhite ? game.white_elo : game.black_elo;
    if (gameScore !== null && opponentElo && opponentElo > 0) {
      ratingGames.push({
        index: ratingGames.length,
        date: game.date ?? "",
        opponentElo,
        score: gameScore,
        evalScore: sideWinChance === null ? null : sideWinChance / 100,
        accuracy: sideAccuracy,
        playerElo: playerElo && playerElo > 0 ? playerElo : null,
      });
    }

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

    // Per-move samples for piece attribution, time pressure, squares and transpositions.
    const [replayStart] = positionFromFen(
      game.fen,
      game.other?.Variant ?? game.other?.variant ?? null,
    );
    let replay = replayStart;
    let positionKeyAtPly8: string | null = null;
    let prevEval: ScoreValue | null = null;
    let peakWinChance: number | null = null;
    let finalWinChance: number | null = null;
    let worstLossCp = 0;
    let prevMoveError: boolean | null = null;
    let prevWhiteClock: number | null = null;
    let prevBlackClock: number | null = null;
    for (const ply of plies) {
      const played = replay ? parseSanOrUci(replay, ply.san) : null;
      if (replay && played) {
        replay.play(played);
        if (ply.ply === 8) {
          positionKeyAtPly8 = makeFen(replay.toSetup()).split(" ").slice(0, 4).join(" ");
        }
      }
      const evalAfter = ply.evalAfter ? resolveMateZero(ply.evalAfter, ply.color) : null;
      if (ply.color === color && prevEval && evalAfter) {
        const cpLoss = ply.cpLoss ?? getCPLoss(prevEval, evalAfter, color);
        const quality = classifyByWinChanceDrop(prevEval, evalAfter, color);
        const winChance = ply.winChanceAfter ?? getWinChance(normalizeScore(evalAfter, color));
        peakWinChance = peakWinChance === null ? winChance : Math.max(peakWinChance, winChance);
        finalWinChance = winChance;
        worstLossCp = Math.max(worstLossCp, cpLoss);
        const role = ply.piece ?? pieceRoleFromSan(ply.san);
        const entry = pieceAcc.get(role) ?? {
          moves: 0,
          cpLossSum: 0,
          losses: [],
          inaccuracies: 0,
          mistakes: 0,
          blunders: 0,
        };
        entry.moves += 1;
        entry.cpLossSum += cpLoss;
        entry.losses.push(cpLoss);
        if (quality === "inaccuracy") entry.inaccuracies += 1;
        else if (quality === "mistake") entry.mistakes += 1;
        else if (quality === "blunder") entry.blunders += 1;
        pieceAcc.set(role, entry);
        const isError = quality === "mistake" || quality === "blunder";
        const moveAccuracy = ply.accuracy ?? getAccuracy(prevEval, evalAfter, color);
        const phase = ply.phase ?? phaseKeyForPly(ply.ply);

        const piecePhaseKey = `${role}|${phase}`;
        const piecePhaseEntry = piecePhaseAcc.get(piecePhaseKey) ?? {
          accSum: 0,
          acplSum: 0,
          count: 0,
          errors: 0,
        };
        piecePhaseEntry.accSum += moveAccuracy;
        piecePhaseEntry.acplSum += cpLoss;
        piecePhaseEntry.count += 1;
        if (isError) piecePhaseEntry.errors += 1;
        piecePhaseAcc.set(piecePhaseKey, piecePhaseEntry);

        const winChanceBefore = getWinChance(normalizeScore(prevEval, color));
        const evalStateEntry =
          winChanceBefore >= 65
            ? evalStateAcc.winning
            : winChanceBefore <= 35
              ? evalStateAcc.losing
              : evalStateAcc.equal;
        evalStateEntry.accSum += moveAccuracy;
        evalStateEntry.acplSum += cpLoss;
        evalStateEntry.count += 1;
        if (isError) evalStateEntry.errors += 1;

        const colorPhaseKey = `${color}|${phase}`;
        const colorPhaseEntry = colorPhaseAcc.get(colorPhaseKey) ?? {
          accSum: 0,
          acplSum: 0,
          count: 0,
        };
        colorPhaseEntry.accSum += moveAccuracy;
        colorPhaseEntry.acplSum += cpLoss;
        colorPhaseEntry.count += 1;
        colorPhaseAcc.set(colorPhaseKey, colorPhaseEntry);

        if (prevMoveError !== null) {
          if (prevMoveError) {
            afterErrorMoves += 1;
            if (isError) afterErrorErrors += 1;
          } else {
            afterGoodMoves += 1;
            if (isError) afterGoodErrors += 1;
          }
        }
        prevMoveError = isError;

        const prevClock = color === "white" ? prevWhiteClock : prevBlackClock;
        if (ply.clockSec !== null && prevClock !== null) {
          const spent = prevClock - ply.clockSec;
          if (spent >= 0 && spent < 600) {
            phaseTimeAcc[phase].sec += spent;
            phaseTimeAcc[phase].moves += 1;
          }
        }
        if (ply.clockSec !== null) {
          if (color === "white") prevWhiteClock = ply.clockSec;
          else prevBlackClock = ply.clockSec;
        }

        moveSamples.push({
          gameIndex: gameSamples.length,
          moveNumber: Math.ceil(ply.ply / 2),
          phase: phaseKeyForPly(ply.ply),
          cpLoss,
          clockSec: ply.clockSec,
          piece: role,
          error: isError,
        });
        if (played) {
          const square = makeSquare(played.to);
          const stat = squareAcc.get(square) ?? { moves: 0, errors: 0, lossSum: 0 };
          stat.moves += 1;
          stat.lossSum += cpLoss;
          if (isError) stat.errors += 1;
          squareAcc.set(square, stat);
        }
        if (ply.clockSec !== null) {
          clockSamples.push({
            clockSec: startClock
              ? Math.min(100, Math.max(0, (ply.clockSec / startClock) * 100))
              : ply.clockSec,
            cpLoss,
            error: isError,
          });
        }
      }
      prevEval = evalAfter;
    }

    if (replay) {
      const type = endgameTypeOf(replay);
      const record = endgameMap.get(type) ?? { games: 0, wins: 0, draws: 0, losses: 0 };
      record.games += 1;
      if (outcome === "win") record.wins += 1;
      else if (outcome === "draw") record.draws += 1;
      else if (outcome === "loss") record.losses += 1;
      endgameMap.set(type, record);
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
        opponent: color === "white" ? game.black || "?" : game.white || "?",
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

    const opponentName = (isWhite ? game.black : game.white)?.trim();
    if (opponentName) {
      const entry = headToHeadMap.get(opponentName) ?? {
        games: 0,
        wins: 0,
        draws: 0,
        losses: 0,
        accSum: 0,
        accGames: 0,
        lastDate: null,
      };
      entry.games += 1;
      if (outcome === "win") entry.wins += 1;
      else if (outcome === "draw") entry.draws += 1;
      else if (outcome === "loss") entry.losses += 1;
      if (isAnalyzed) {
        entry.accSum += sideAccuracy;
        entry.accGames += 1;
      }
      if (game.date && (!entry.lastDate || game.date > entry.lastDate)) {
        entry.lastDate = game.date;
      }
      headToHeadMap.set(opponentName, entry);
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

    if (positionKeyAtPly8) {
      const cluster = transpositionMap.get(positionKeyAtPly8) ?? {
        games: 0,
        openings: new Set<string>(),
        wins: 0,
        draws: 0,
        losses: 0,
      };
      cluster.games += 1;
      cluster.openings.add(opening?.key ?? "Unlabeled");
      if (outcome === "win") cluster.wins += 1;
      else if (outcome === "draw") cluster.draws += 1;
      else if (outcome === "loss") cluster.losses += 1;
      transpositionMap.set(positionKeyAtPly8, cluster);
    }

    gameSamples.push({
      index: gameSamples.length,
      date: game.date ?? "",
      color,
      speed,
      termination,
      opening: opening?.key ?? null,
      firstMove: firstPly?.san ?? null,
      opponentElo: opponentElo && opponentElo > 0 ? opponentElo : null,
      outcome,
      accuracy: isAnalyzed ? sideAccuracy : null,
      acpl: isAnalyzed ? sideAcpl : null,
      blunders: sideCounts.blunder,
      mistakes: sideCounts.mistake,
      misses: sideCounts.miss,
      fastShare: clock.spentCount > 0 ? clock.fastMoves / clock.spentCount : null,
      peakWinChance: peakWinChance === null ? null : round1(peakWinChance),
      finalWinChance: finalWinChance === null ? null : round1(finalWinChance),
      worstLossCp: round1(worstLossCp),
      phaseAccuracy: {
        opening: sidePhases.opening.accuracy,
        middlegame: sidePhases.middlegame.accuracy,
        endgame: sidePhases.endgame.accuracy,
      },
      phaseAcpl: {
        opening: sidePhases.opening.acpl,
        middlegame: sidePhases.middlegame.acpl,
        endgame: sidePhases.endgame.acpl,
      },
    });
  }

  const decided = wins + draws + losses;
  const scorePct = decided > 0 ? round1(((wins + draws * 0.5) / decided) * 100) : 0;

  const avgAccuracy =
    analyzedGames > 0 ? round1((whiteAccSum + blackAccSum) / analyzedGames) : null;
  const whiteAccuracy = whiteAnalyzedGames > 0 ? round1(whiteAccSum / whiteAnalyzedGames) : null;
  const blackAccuracy = blackAnalyzedGames > 0 ? round1(blackAccSum / blackAnalyzedGames) : null;
  const avgAcpl = analyzedGames > 0 ? round1((whiteAcplSum + blackAcplSum) / analyzedGames) : null;
  const whiteAcpl = whiteAnalyzedGames > 0 ? round1(whiteAcplSum / whiteAnalyzedGames) : null;
  const blackAcpl = blackAnalyzedGames > 0 ? round1(blackAcplSum / blackAnalyzedGames) : null;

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

  const accuracyFormat = (value: number) => `${round1(value)}%`;
  const numberFormat = (value: number) => `${round1(value)}`;
  const shareFormat = (value: number) => `${Math.round(value * 100)}%`;
  const phaseLabels: Record<keyof GamePhaseAccuracy, string> = {
    opening: "Opening",
    middlegame: "Middlegame",
    endgame: "Endgame",
  };
  const phaseKeys = Object.keys(phaseLabels) as (keyof GamePhaseAccuracy)[];

  const { curve: ratingCurve, estimatedRating } = buildRatingCurve(ratingGames);
  const analyzedSamples = gameSamples.filter(
    (sample): sample is InsightSample & { accuracy: number } => sample.accuracy !== null,
  );
  const trends = [
    linearTrend(
      "Accuracy over games",
      "pts/game",
      analyzedSamples.map((sample) => ({ x: sample.index, y: sample.accuracy })),
    ),
    linearTrend(
      "Accuracy vs opponent rating",
      "pts/100 Elo",
      analyzedSamples
        .filter((sample) => sample.opponentElo !== null)
        .map((sample) => ({ x: sample.opponentElo! / 100, y: sample.accuracy })),
    ),
    linearTrend(
      "Centipawn loss vs clock",
      "cp/%",
      clockSamples.map((sample) => ({ x: sample.clockSec, y: sample.cpLoss })),
    ),
    linearTrend(
      "Score vs opponent rating",
      "score/100 Elo",
      gameSamples
        .filter((sample) => sample.outcome !== null && sample.opponentElo !== null)
        .map((sample) => ({
          x: sample.opponentElo! / 100,
          y: sample.outcome === "win" ? 1 : sample.outcome === "draw" ? 0.5 : 0,
        })),
    ),
  ]
    .filter((trend): trend is TrendStat => trend !== null)
    .sort((a, b) => Math.abs(b.t) - Math.abs(a.t));
  const pieceErrors: PieceErrorStat[] = Array.from(pieceAcc.entries())
    .map(([role, entry]) => ({
      role,
      moves: entry.moves,
      inaccuracies: entry.inaccuracies,
      mistakes: entry.mistakes,
      blunders: entry.blunders,
      avgLossCp: round1(entry.cpLossSum / entry.moves),
    }))
    .sort((a, b) => b.moves - a.moves);
  const { buckets: timePressure, lowestLosses, restLosses } = buildTimePressure(clockSamples);
  const moveTimeline = buildMoveTimeline(moveSamples);
  const squareErrors: SquareErrorStat[] = [...squareAcc.entries()]
    .map(([square, stat]) => ({
      square,
      moves: stat.moves,
      errors: stat.errors,
      avgLossCp: round1(stat.lossSum / stat.moves),
    }))
    .sort((a, b) => b.avgLossCp - a.avgLossCp || b.errors - a.errors);
  const transpositions: TranspositionCluster[] = [...transpositionMap.entries()]
    .filter(([, cluster]) => cluster.openings.size > 1 && cluster.games > 1)
    .sort((a, b) => b[1].games - a[1].games)
    .slice(0, 10)
    .map(([key, cluster]) => {
      const decided = cluster.wins + cluster.draws + cluster.losses;
      return {
        key,
        games: cluster.games,
        openings: [...cluster.openings].slice(0, 5),
        scorePct: decided > 0 ? round1(((cluster.wins + cluster.draws * 0.5) / decided) * 100) : 0,
      };
    });

  // Deep breakdowns: pieces per phase, rating bands, eval states, endgames, form.
  const piecePhases: PiecePhaseStat[] = [...piecePhaseAcc.entries()]
    .map(([key, entry]) => {
      const [piece, phase] = key.split("|") as [string, keyof GamePhaseAccuracy];
      return {
        piece,
        phase,
        moves: entry.count,
        accuracy: entry.count > 0 ? round1(entry.accSum / entry.count) : null,
        acpl: entry.count > 0 ? round1(entry.acplSum / entry.count) : null,
        errorRate: entry.count > 0 ? round1((entry.errors / entry.count) * 100) : 0,
      };
    })
    .sort(
      (a, b) =>
        a.piece.localeCompare(b.piece) || phaseKeys.indexOf(a.phase) - phaseKeys.indexOf(b.phase),
    );

  const evalStates: EvalStateStat[] = (["winning", "equal", "losing"] as const).map((state) => {
    const entry = evalStateAcc[state];
    return {
      state,
      moves: entry.count,
      accuracy: entry.count > 0 ? round1(entry.accSum / entry.count) : null,
      acpl: entry.count > 0 ? round1(entry.acplSum / entry.count) : null,
      errorRate: entry.count > 0 ? round1((entry.errors / entry.count) * 100) : 0,
    };
  });

  const colorPhases: ColorPhaseAccuracy[] = [...colorPhaseAcc.entries()]
    .map(([key, entry]) => {
      const [color, phase] = key.split("|") as ["white" | "black", keyof GamePhaseAccuracy];
      return {
        color,
        phase,
        moves: entry.count,
        accuracy: entry.count > 0 ? round1(entry.accSum / entry.count) : null,
        acpl: entry.count > 0 ? round1(entry.acplSum / entry.count) : null,
      };
    })
    .sort(
      (a, b) =>
        a.color.localeCompare(b.color) || phaseKeys.indexOf(a.phase) - phaseKeys.indexOf(b.phase),
    );

  const ratingBandOf = ratingSlotResolver(gameSamples);
  const ratingBandMap = new Map<
    string,
    {
      games: number;
      score: number;
      accSum: number;
      accGames: number;
      acplSum: number;
      acplGames: number;
    }
  >();
  for (const sample of gameSamples) {
    const band = ratingBandOf(sample.opponentElo);
    if (!band) continue;
    const entry = ratingBandMap.get(band) ?? {
      games: 0,
      score: 0,
      accSum: 0,
      accGames: 0,
      acplSum: 0,
      acplGames: 0,
    };
    entry.games += 1;
    if (sample.outcome) {
      entry.score += sample.outcome === "win" ? 1 : sample.outcome === "draw" ? 0.5 : 0;
    }
    if (sample.accuracy !== null) {
      entry.accSum += sample.accuracy;
      entry.accGames += 1;
    }
    if (sample.acpl !== null) {
      entry.acplSum += sample.acpl;
      entry.acplGames += 1;
    }
    ratingBandMap.set(band, entry);
  }
  const ratingBands: RatingBandStat[] = [...ratingBandMap.entries()]
    .map(([band, entry]) => ({
      band,
      games: entry.games,
      analyzedGames: entry.accGames,
      scorePct: entry.games > 0 ? round1((entry.score / entry.games) * 100) : 0,
      accuracy: entry.accGames > 0 ? round1(entry.accSum / entry.accGames) : null,
      acpl: entry.acplGames > 0 ? round1(entry.acplSum / entry.acplGames) : null,
    }))
    .sort((a, b) => Number(a.band.split("–")[0]) - Number(b.band.split("–")[0]));

  const byResult: ResultAccuracyStat[] = (["win", "draw", "loss"] as const).map((result) => {
    const items = gameSamples.filter((sample) => sample.outcome === result);
    const accuracies = items
      .map((sample) => sample.accuracy)
      .filter((value): value is number => value !== null);
    const acpls = items
      .map((sample) => sample.acpl)
      .filter((value): value is number => value !== null);
    return {
      result,
      games: items.length,
      accuracy: accuracies.length > 0 ? round1(mean(accuracies)) : null,
      acpl: acpls.length > 0 ? round1(mean(acpls)) : null,
    };
  });

  // Game samples arrive newest-first; tilt looks forward in time.
  const chronologicalSamples = [...gameSamples].reverse();
  const tiltBuckets = {
    afterWin: [] as number[],
    afterDraw: [] as number[],
    afterLoss: [] as number[],
  };
  for (let i = 1; i < chronologicalSamples.length; i += 1) {
    const previous = chronologicalSamples[i - 1];
    const current = chronologicalSamples[i];
    if (!previous.outcome || current.accuracy === null) continue;
    if (previous.outcome === "win") tiltBuckets.afterWin.push(current.accuracy);
    else if (previous.outcome === "draw") tiltBuckets.afterDraw.push(current.accuracy);
    else tiltBuckets.afterLoss.push(current.accuracy);
  }
  const tiltAccuracy = {
    afterWin: tiltBuckets.afterWin.length > 0 ? round1(mean(tiltBuckets.afterWin)) : null,
    afterDraw: tiltBuckets.afterDraw.length > 0 ? round1(mean(tiltBuckets.afterDraw)) : null,
    afterLoss: tiltBuckets.afterLoss.length > 0 ? round1(mean(tiltBuckets.afterLoss)) : null,
  };

  const errorClustering = {
    afterError: afterErrorMoves > 0 ? round1((afterErrorErrors / afterErrorMoves) * 100) : null,
    afterGood: afterGoodMoves > 0 ? round1((afterGoodErrors / afterGoodMoves) * 100) : null,
  };

  const phaseTimes: PhaseTimeStat[] = phaseKeys
    .map((phase) => ({
      phase,
      moves: phaseTimeAcc[phase].moves,
      avgSeconds:
        phaseTimeAcc[phase].moves > 0
          ? round1(phaseTimeAcc[phase].sec / phaseTimeAcc[phase].moves)
          : 0,
    }))
    .filter((entry) => entry.moves > 0);

  const endgameTypes: EndgameTypeStat[] = [...endgameMap.entries()]
    .map(([type, record]) => {
      const decided = record.wins + record.draws + record.losses;
      return {
        type,
        games: record.games,
        wins: record.wins,
        draws: record.draws,
        losses: record.losses,
        scorePct: decided > 0 ? round1(((record.wins + record.draws * 0.5) / decided) * 100) : 0,
      };
    })
    .sort((a, b) => b.games - a.games)
    .slice(0, 8);

  const headToHead: HeadToHeadStat[] = [...headToHeadMap.entries()]
    .map(([opponent, entry]) => {
      const decided = entry.wins + entry.draws + entry.losses;
      return {
        opponent,
        games: entry.games,
        wins: entry.wins,
        draws: entry.draws,
        losses: entry.losses,
        scorePct: decided > 0 ? round1(((entry.wins + entry.draws * 0.5) / decided) * 100) : 0,
        accuracy: entry.accGames > 0 ? round1(entry.accSum / entry.accGames) : null,
        lastDate: entry.lastDate,
      };
    })
    .sort((a, b) => b.games - a.games || b.scorePct - a.scorePct)
    .slice(0, 10);

  const openingBandMap = new Map<
    string,
    {
      opening: string;
      band: string;
      games: number;
      score: number;
      accSum: number;
      accGames: number;
    }
  >();
  for (const sample of gameSamples) {
    if (!sample.opening || sample.opponentElo === null) continue;
    const band = ratingBandOf(sample.opponentElo);
    if (!band) continue;
    const key = `${sample.opening}|${band}`;
    const entry = openingBandMap.get(key) ?? {
      opening: sample.opening,
      band,
      games: 0,
      score: 0,
      accSum: 0,
      accGames: 0,
    };
    entry.games += 1;
    if (sample.outcome) {
      entry.score += sample.outcome === "win" ? 1 : sample.outcome === "draw" ? 0.5 : 0;
    }
    if (sample.accuracy !== null) {
      entry.accSum += sample.accuracy;
      entry.accGames += 1;
    }
    openingBandMap.set(key, entry);
  }
  const openingRating: OpeningRatingStat[] = [...openingBandMap.values()]
    .filter((entry) => entry.games >= 2)
    .map((entry) => ({
      opening: entry.opening,
      band: entry.band,
      games: entry.games,
      scorePct: round1((entry.score / entry.games) * 100),
      accuracy: entry.accGames > 0 ? round1(entry.accSum / entry.accGames) : null,
    }))
    .sort((a, b) => b.games - a.games)
    .slice(0, 12);

  let winningGames = 0;
  let wonWinning = 0;
  let losingGames = 0;
  let savedLosing = 0;
  for (const sample of gameSamples) {
    if (sample.peakWinChance !== null && sample.peakWinChance >= 70) {
      winningGames += 1;
      if (sample.outcome === "win") wonWinning += 1;
    }
    if (sample.finalWinChance !== null && sample.finalWinChance <= 30) {
      losingGames += 1;
      if (sample.outcome !== "loss") savedLosing += 1;
    }
  }
  const conversion: ConversionStats = { winningGames, wonWinning, losingGames, savedLosing };

  const clamp100 = (value: number) => Math.max(0, Math.min(100, Math.round(value)));
  const accuracyValues = analyzedSamples.map((sample) => sample.accuracy);
  const accuracySpread = accuracyValues.length >= 2 ? Math.sqrt(sampleVariance(accuracyValues)) : 0;
  const totalTagged = Object.values(moveCounts).reduce((sum, value) => sum + value, 0);
  const cleanShare =
    totalTagged > 0
      ? ((moveCounts.good + moveCounts.brilliant + moveCounts.interesting) / totalTagged) * 100
      : null;
  const overallLoss = moveSamples.length > 0 ? mean(moveSamples.map((move) => move.cpLoss)) : null;
  const lowestClockLoss = timePressure.length > 0 ? timePressure[0].avgLossCp : null;
  const timeManagementScore =
    lowestClockLoss !== null && overallLoss !== null
      ? clamp100(100 - Math.max(0, lowestClockLoss - overallLoss) * 2)
      : null;
  const conversionScore = winningGames > 0 ? (wonWinning / winningGames) * 100 : null;
  const radar: SkillRadarStat[] = (
    [
      { skill: "opening", value: phases.opening.accuracy ?? 0 },
      { skill: "middlegame", value: phases.middlegame.accuracy ?? 0 },
      { skill: "endgame", value: phases.endgame.accuracy ?? 0 },
      { skill: "tactics", value: cleanShare ?? 0 },
      { skill: "timeManagement", value: timeManagementScore ?? 0 },
      { skill: "consistency", value: clamp100(100 - accuracySpread * 4) },
      { skill: "conversion", value: conversionScore ?? 0 },
    ] satisfies SkillRadarStat[]
  ).filter((entry) => entry.value > 0);

  const archetypes: InsightArchetype[] = [];
  if (conversionScore !== null && conversionScore >= 70) archetypes.push("converter");
  if (accuracySpread > 7) archetypes.push("streaky");
  if ((phases.endgame.accuracy ?? 0) > (phases.opening.accuracy ?? 0) + 5) {
    archetypes.push("endgameGrinder");
  }
  if ((phases.opening.accuracy ?? 0) > (phases.endgame.accuracy ?? 0) + 5) {
    archetypes.push("openingExpert");
  }
  if (timeManagementScore !== null && timeManagementScore < 50) archetypes.push("timeScrambler");
  if (losingGames >= 3 && savedLosing / losingGames >= 0.5) archetypes.push("clutchDefender");

  const activityMap = new Map<string, number>();
  for (const sample of gameSamples) {
    const ms = parseInsightsDate(sample.date);
    if (ms === null) continue;
    const date = new Date(ms);
    const key = `${date.getUTCFullYear()}.${String(date.getUTCMonth() + 1).padStart(2, "0")}`;
    activityMap.set(key, (activityMap.get(key) ?? 0) + 1);
  }
  const activity: ActivityMonth[] = [...activityMap.entries()]
    .map(([month, games]) => ({ month, games }))
    .sort((a, b) => a.month.localeCompare(b.month));

  interface ObservationMetric {
    label: string;
    value: (sample: InsightSample) => number | null;
    format: (value: number) => string;
    higherIsBetter?: boolean;
  }
  const metrics: ObservationMetric[] = [
    { label: "Accuracy", value: (s) => s.accuracy, format: accuracyFormat },
    {
      label: "Average centipawn loss",
      value: (s) => s.acpl,
      format: numberFormat,
      higherIsBetter: false,
    },
    {
      label: "Blunders per game",
      value: (s) => s.blunders,
      format: numberFormat,
      higherIsBetter: false,
    },
    {
      label: "Mistakes per game",
      value: (s) => s.mistakes,
      format: numberFormat,
      higherIsBetter: false,
    },
    {
      label: "Missed wins per game",
      value: (s) => s.misses,
      format: numberFormat,
      higherIsBetter: false,
    },
    {
      label: "Fast-move share",
      value: (s) => s.fastShare,
      format: shareFormat,
      higherIsBetter: false,
    },
    {
      label: "Score",
      value: (s) =>
        s.outcome === null ? null : s.outcome === "win" ? 1 : s.outcome === "draw" ? 0.5 : 0,
      format: shareFormat,
    },
  ];

  const eloValues = gameSamples
    .map((sample) => sample.opponentElo)
    .filter((elo): elo is number => elo !== null)
    .sort((a, b) => a - b);
  const medianElo = eloValues.length > 0 ? eloValues[Math.floor(eloValues.length / 2)] : null;
  const midpoint = Math.ceil(gameSamples.length / 2);

  const groupings: { group: (sample: InsightSample) => string | null }[] = [
    { group: (s) => (s.color === "white" ? "White" : "Black") },
    { group: (s) => (s.speed !== "unknown" ? s.speed : null) },
    { group: (s) => s.termination },
    { group: (s) => s.opening },
    { group: (s) => s.firstMove },
    {
      group: (s) =>
        medianElo === null || s.opponentElo === null
          ? null
          : s.opponentElo >= medianElo
            ? "Stronger opponents"
            : "Weaker opponents",
    },
    {
      group: (s) =>
        gameSamples.length < 6 ? null : s.index < midpoint ? "Recent games" : "Earlier games",
    },
  ];

  const observations: Observation[] = [];
  for (const grouping of groupings) {
    const groups = new Map<string, InsightSample[]>();
    for (const sample of gameSamples) {
      const key = grouping.group(sample);
      if (!key) continue;
      const items = groups.get(key) ?? [];
      items.push(sample);
      groups.set(key, items);
    }
    if (groups.size < 2) continue;
    for (const [name, members] of groups) {
      for (const metric of metrics) {
        const slice = members.map(metric.value).filter((value): value is number => value !== null);
        const rest = [...groups.entries()]
          .filter(([other]) => other !== name)
          .flatMap(([, items]) => items.map(metric.value))
          .filter((value): value is number => value !== null);
        const observation = contrastObservation(
          `${metric.label} (${name})`,
          slice,
          rest,
          metric.format,
          metric.higherIsBetter ?? true,
        );
        if (observation) observations.push(observation);
      }
    }
  }

  for (const phase of phaseKeys) {
    const values = (key: keyof GamePhaseAccuracy) =>
      gameSamples
        .map((sample) => sample.phaseAccuracy[key])
        .filter((value): value is number => value !== null);
    const observation = contrastObservation(
      `${phaseLabels[phase]} accuracy`,
      values(phase),
      phaseKeys.filter((item) => item !== phase).flatMap(values),
      accuracyFormat,
    );
    if (observation) observations.push(observation);
  }

  for (const [role, entry] of pieceAcc) {
    const rest = [...pieceAcc.entries()]
      .filter(([other]) => other !== role)
      .flatMap(([, item]) => item.losses);
    const observation = contrastObservation(
      `Average centipawn loss (${role})`,
      entry.losses,
      rest,
      numberFormat,
      false,
    );
    if (observation) observations.push(observation);
  }

  const timePressureObservation = contrastObservation(
    "Average centipawn loss (Lowest clock quartile)",
    lowestLosses,
    restLosses,
    numberFormat,
    false,
  );
  if (timePressureObservation) observations.push(timePressureObservation);

  const strengths = observations
    .filter((observation) => observation.effect > 0)
    .sort((a, b) => b.significance - a.significance)
    .slice(0, MAX_OBSERVATIONS_PER_SIDE)
    .map((observation) => observation.text);
  const weaknesses = observations
    .filter((observation) => observation.effect < 0)
    .sort((a, b) => a.significance - b.significance)
    .slice(0, MAX_OBSERVATIONS_PER_SIDE)
    .map((observation) => observation.text);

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
    ratingCurve,
    estimatedRating,
    pieceErrors,
    timePressure,
    moveTimeline,
    squareErrors,
    transpositions,
    trends,
    samples: gameSamples,
    piecePhases,
    colorPhases,
    ratingBands,
    byResult,
    evalStates,
    errorClustering,
    tiltAccuracy,
    endgameTypes,
    headToHead,
    openingRating,
    phaseTimes,
    conversion,
    radar,
    archetypes,
    activity,
    strengths,
    weaknesses,
  };
}

export type InsightMetricKey =
  | "accuracy"
  | "acpl"
  | "score"
  | "blunders"
  | "mistakes"
  | "misses"
  | "fastShare"
  | "peakWinChance"
  | "finalWinChance"
  | "worstLoss"
  | "opponentAccuracy"
  | "accuracyDiff"
  | "expectedScore"
  | "clockDiff"
  | "minClock"
  | "playerErrors"
  | "opponentErrors";

export type InsightDimensionKey =
  | "opening"
  | "phase"
  | "opponentRating"
  | "speed"
  | "color"
  | "termination"
  | "firstMove"
  | "form"
  | "result"
  | "month"
  | "weekday"
  | "hour"
  | "event"
  | "site"
  | "round";

export type InsightAggregation = "average" | "median" | "games";

export const INSIGHT_AGGREGATIONS: { key: InsightAggregation; label: string }[] = [
  { key: "average", label: "Average" },
  { key: "median", label: "Median" },
  { key: "games", label: "Games" },
];

/** Translation keys for the labels above; resolved at the render site. */
export const INSIGHT_AGGREGATION_KEYS: Record<InsightAggregation, string> = {
  average: "Insights.Aggregation.Average",
  median: "Insights.Aggregation.Median",
  games: "Insights.Aggregation.Games",
};

export interface InsightMetricInfo {
  key: InsightMetricKey;
  label: string;
  format: (value: number) => string;
  supportsPhase: boolean;
}

export const INSIGHT_METRICS: InsightMetricInfo[] = [
  { key: "accuracy", label: "Accuracy", format: (v) => `${round1(v)}%`, supportsPhase: true },
  { key: "acpl", label: "Avg centipawn loss", format: (v) => `${round1(v)}`, supportsPhase: true },
  { key: "score", label: "Score", format: (v) => `${Math.round(v * 100)}%`, supportsPhase: false },
  {
    key: "blunders",
    label: "Blunders per game",
    format: (v) => `${round1(v)}`,
    supportsPhase: false,
  },
  {
    key: "mistakes",
    label: "Mistakes per game",
    format: (v) => `${round1(v)}`,
    supportsPhase: false,
  },
  {
    key: "misses",
    label: "Missed wins per game",
    format: (v) => `${round1(v)}`,
    supportsPhase: false,
  },
  {
    key: "fastShare",
    label: "Fast-move share",
    format: (v) => `${Math.round(v * 100)}%`,
    supportsPhase: false,
  },
  {
    key: "peakWinChance",
    label: "Peak win chance",
    format: (v) => `${round1(v)}%`,
    supportsPhase: false,
  },
  {
    key: "finalWinChance",
    label: "Final win chance",
    format: (v) => `${round1(v)}%`,
    supportsPhase: false,
  },
  {
    key: "worstLoss",
    label: "Worst loss (cp)",
    format: (v) => `${round1(v)}`,
    supportsPhase: false,
  },
  {
    key: "opponentAccuracy",
    label: "Opponent accuracy",
    format: (v) => `${round1(v)}%`,
    supportsPhase: false,
  },
  {
    key: "accuracyDiff",
    label: "Accuracy difference",
    format: (v) => `${v > 0 ? "+" : ""}${round1(v)}%`,
    supportsPhase: false,
  },
  {
    key: "expectedScore",
    label: "Expected score",
    format: (v) => `${Math.round(v * 100)}%`,
    supportsPhase: false,
  },
  {
    key: "clockDiff",
    label: "Clock difference",
    format: (v) => `${v > 0 ? "+" : ""}${Math.round(v)}%`,
    supportsPhase: false,
  },
  {
    key: "minClock",
    label: "Lowest clock",
    format: (v) => `${Math.round(v)}%`,
    supportsPhase: false,
  },
  {
    key: "playerErrors",
    label: "Your errors per game",
    format: (v) => `${round1(v)}`,
    supportsPhase: false,
  },
  {
    key: "opponentErrors",
    label: "Opponent errors per game",
    format: (v) => `${round1(v)}`,
    supportsPhase: false,
  },
];

export const INSIGHT_METRIC_KEYS: Record<InsightMetricKey, string> = {
  accuracy: "Insights.Metric.Accuracy",
  acpl: "Insights.Metric.AvgCentipawnLoss",
  score: "Insights.Score",
  blunders: "Insights.Metric.BlundersPerGame",
  mistakes: "Insights.Metric.MistakesPerGame",
  misses: "Insights.Metric.MissedWinsPerGame",
  fastShare: "Insights.Metric.FastMoveShare",
  peakWinChance: "Insights.Metric.PeakWinChance",
  finalWinChance: "Insights.Metric.FinalWinChance",
  worstLoss: "Insights.Metric.WorstLoss",
  opponentAccuracy: "Insights.Metric.OpponentAccuracy",
  accuracyDiff: "Insights.Metric.AccuracyDiff",
  expectedScore: "Insights.Metric.ExpectedScore",
  clockDiff: "Insights.Metric.ClockDiff",
  minClock: "Insights.Metric.MinClock",
  playerErrors: "Insights.Metric.YourErrors",
  opponentErrors: "Insights.Metric.OpponentErrors",
};

export const INSIGHT_DIMENSIONS: { key: InsightDimensionKey; label: string }[] = [
  { key: "opening", label: "Opening" },
  { key: "phase", label: "Game phase" },
  { key: "opponentRating", label: "Opponent rating" },
  { key: "speed", label: "Time control" },
  { key: "color", label: "Color" },
  { key: "termination", label: "Termination" },
  { key: "firstMove", label: "First move" },
  { key: "form", label: "Recent form" },
  { key: "result", label: "Result" },
  { key: "month", label: "Month" },
  { key: "weekday", label: "Weekday" },
  { key: "hour", label: "Hour of day" },
  { key: "event", label: "Event" },
  { key: "site", label: "Site" },
  { key: "round", label: "Round" },
];

export const INSIGHT_DIMENSION_KEYS: Record<InsightDimensionKey, string> = {
  opening: "Insights.Opening",
  phase: "Insights.Dimension.GamePhase",
  opponentRating: "Insights.Dimension.OpponentRating",
  speed: "Insights.Dimension.TimeControl",
  color: "Insights.Dimension.Color",
  termination: "Insights.Dimension.Termination",
  firstMove: "Insights.Dimension.FirstMove",
  form: "Insights.Dimension.RecentForm",
  result: "Board.Analysis.Result",
  month: "Insights.Dimension.Month",
  weekday: "Insights.Dimension.Weekday",
  hour: "Insights.Dimension.Hour",
  event: "Insights.Dimension.Event",
  site: "Insights.Dimension.Site",
  round: "Insights.Dimension.Round",
};

export interface InsightChartPoint {
  label: string;
  value: number;
  games: number;
}

const sampleMetricValue = (sample: InsightSample, metric: InsightMetricKey): number | null => {
  switch (metric) {
    case "accuracy":
      return sample.accuracy;
    case "acpl":
      return sample.acpl;
    case "score":
      return sample.outcome === null
        ? null
        : sample.outcome === "win"
          ? 1
          : sample.outcome === "draw"
            ? 0.5
            : 0;
    case "blunders":
      return sample.blunders;
    case "mistakes":
      return sample.mistakes;
    case "misses":
      return sample.misses;
    case "fastShare":
      return sample.fastShare;
    case "peakWinChance":
      return sample.peakWinChance;
    case "finalWinChance":
      return sample.finalWinChance;
    case "worstLoss":
      return sample.worstLossCp;
    case "opponentAccuracy":
      return sample.opponentAccuracy ?? null;
    case "accuracyDiff":
      return sample.accuracyDiff ?? null;
    case "expectedScore":
      return sample.expectedScore ?? null;
    case "clockDiff":
      return sample.avgClockDiffPct ?? null;
    case "minClock":
      return sample.minClockPct ?? null;
    case "playerErrors":
      return sample.playerErrors ?? null;
    case "opponentErrors":
      return sample.opponentErrors ?? null;
  }
};

/** Localized short weekday name, index 0 = Monday. */
function weekdayLabel(index: number): string {
  // 2024-01-01 was a Monday.
  return new Intl.DateTimeFormat(undefined, { weekday: "short" }).format(
    new Date(2024, 0, 1 + index),
  );
}

/** Splits opponents into up to four equally populated rating bands. */
function ratingSlotResolver(samples: InsightSample[]): (elo: number | null) => string | null {
  const sorted = samples
    .map((sample) => sample.opponentElo)
    .filter((elo): elo is number => elo !== null)
    .sort((a, b) => a - b);
  if (sorted.length === 0) return () => null;

  const count = Math.min(4, sorted.length);
  const edges = Array.from(
    { length: count + 1 },
    (_, i) => sorted[Math.min(sorted.length - 1, Math.floor((sorted.length * i) / count))],
  );
  const ranges: { label: string; max: number }[] = [];
  for (let i = 0; i < count; i += 1) {
    const min = edges[i];
    const max = edges[i + 1];
    const label = min === max ? `${min}` : `${min}–${max}`;
    if (ranges[ranges.length - 1]?.label === label) continue;
    ranges.push({ label, max });
  }

  return (elo) => {
    if (elo === null) return null;
    return ranges.find((range) => elo <= range.max)?.label ?? ranges[ranges.length - 1].label;
  };
}

/**
 * Groups per-game samples by a dimension and aggregates one metric
 * (average, median, or just the number of games).
 * Ordered dimensions keep their natural order; unordered ones rank by value.
 */
export function buildInsightChart(
  samples: InsightSample[],
  metric: InsightMetricKey,
  dimension: InsightDimensionKey,
  aggregation: InsightAggregation = "average",
): InsightChartPoint[] {
  const metricInfo = INSIGHT_METRICS.find((item) => item.key === metric);
  if (!metricInfo || (dimension === "phase" && !metricInfo.supportsPhase)) return [];
  if (dimension === "phase" && aggregation === "games") return [];

  const groups = new Map<string, number[]>();
  const add = (label: string | null, value: number | null) => {
    if (!label) return;
    if (aggregation !== "games" && (value === null || !Number.isFinite(value))) return;
    const values = groups.get(label) ?? [];
    values.push(aggregation === "games" ? 1 : (value as number));
    groups.set(label, values);
  };

  if (dimension === "phase") {
    const phaseLabels: Record<keyof GamePhaseAccuracy, string> = {
      opening: "Opening",
      middlegame: "Middlegame",
      endgame: "Endgame",
    };
    for (const sample of samples) {
      for (const phase of ["opening", "middlegame", "endgame"] as const) {
        add(
          phaseLabels[phase],
          metric === "accuracy" ? sample.phaseAccuracy[phase] : sample.phaseAcpl[phase],
        );
      }
    }
  } else {
    const ratingSlot = dimension === "opponentRating" ? ratingSlotResolver(samples) : null;
    const half = Math.ceil(samples.length / 2);
    for (const sample of samples) {
      const value = sampleMetricValue(sample, metric);
      switch (dimension) {
        case "opening":
          add(sample.opening, value);
          break;
        case "opponentRating":
          add(ratingSlot?.(sample.opponentElo) ?? null, value);
          break;
        case "speed":
          add(sample.speed === "unknown" ? null : sample.speed, value);
          break;
        case "color":
          add(sample.color === "white" ? "White" : "Black", value);
          break;
        case "termination":
          add(sample.termination, value);
          break;
        case "firstMove":
          add(sample.firstMove, value);
          break;
        case "form":
          add(
            samples.length < 6 ? null : sample.index < half ? "Recent games" : "Earlier games",
            value,
          );
          break;
        case "result":
          add(
            sample.outcome === "win"
              ? "Win"
              : sample.outcome === "draw"
                ? "Draw"
                : sample.outcome === "loss"
                  ? "Loss"
                  : null,
            value,
          );
          break;
        case "month": {
          const ms = parseInsightsDate(sample.date);
          add(
            ms === null
              ? null
              : `${new Date(ms).getUTCFullYear()}.${String(new Date(ms).getUTCMonth() + 1).padStart(2, "0")}`,
            value,
          );
          break;
        }
        case "weekday":
          add(sample.weekday == null ? null : weekdayLabel(sample.weekday), value);
          break;
        case "hour":
          add(
            sample.hour == null
              ? null
              : `${Math.floor(sample.hour / 3) * 3}–${Math.floor(sample.hour / 3) * 3 + 2}`,
            value,
          );
          break;
        case "event":
          add(sample.event ?? null, value);
          break;
        case "site":
          add(sample.site ?? null, value);
          break;
        case "round":
          add(sample.round?.trim().match(/\d+/)?.[0] ?? null, value);
          break;
      }
    }
  }

  const points = [...groups.entries()].map(([label, values]) => {
    const sorted = [...values].sort((a, b) => a - b);
    const value =
      aggregation === "median"
        ? (sorted[Math.floor((sorted.length - 1) / 2)] +
            sorted[Math.ceil((sorted.length - 1) / 2)]) /
          2
        : aggregation === "games"
          ? values.length
          : values.reduce((sum, item) => sum + item, 0) / values.length;
    return { label, value: Math.round(value * 1000) / 1000, games: values.length };
  });

  if (dimension === "phase") return points;
  if (dimension === "form") {
    return points.sort(
      (a, b) => (a.label === "Earlier games" ? 0 : 1) - (b.label === "Earlier games" ? 0 : 1),
    );
  }
  if (dimension === "opponentRating") {
    return points.sort((a, b) => Number(a.label.split("–")[0]) - Number(b.label.split("–")[0]));
  }
  if (dimension === "month") {
    return points.sort((a, b) => a.label.localeCompare(b.label));
  }
  if (dimension === "weekday") {
    const order = Array.from({ length: 7 }, (_, index) => weekdayLabel(index));
    return points.sort((a, b) => order.indexOf(a.label) - order.indexOf(b.label));
  }
  if (dimension === "hour") {
    return points.sort((a, b) => Number(a.label.split("–")[0]) - Number(b.label.split("–")[0]));
  }
  if (dimension === "round") {
    return points.sort((a, b) => Number(a.label) - Number(b.label));
  }
  if (dimension === "result") {
    const order = ["Win", "Draw", "Loss"];
    return points.sort((a, b) => order.indexOf(a.label) - order.indexOf(b.label));
  }
  return points.sort((a, b) => b.value - a.value || b.games - a.games);
}

/**
 * Translation keys for the category labels produced by buildInsightChart.
 * Labels that are already user data (opening names, rating ranges, dates) are absent
 * and fall back to the raw label at the render site.
 */
export const INSIGHT_CHART_LABEL_KEYS: Record<string, string> = {
  White: "Common.White",
  Black: "Common.Black",
  Win: "Insights.Result.Win",
  Draw: "Insights.Result.Draw",
  Loss: "Insights.Result.Loss",
  Opening: "Insights.Opening",
  Middlegame: "Board.Analysis.Middlegame",
  Endgame: "Board.Analysis.Endgame",
  "Earlier games": "Insights.Group.EarlierGames",
  "Recent games": "Insights.Group.RecentGames",
  "Stronger opponents": "Insights.Group.StrongerOpponents",
  "Weaker opponents": "Insights.Group.WeakerOpponents",
  bullet: "TimeControl.Bullet",
  blitz: "TimeControl.Blitz",
  rapid: "TimeControl.Rapid",
  classical: "TimeControl.Classical",
  correspondence: "TimeControl.Correspondence",
  ...TERMINATION_KEYS,
};
