/**
 * Per-move and per-position analysis values ported from Lucas Chess:
 * the mate-aware quality/Elo model (AnalysisEval.py), the position-based WDL
 * estimate (AnalysisWDL.py) and the summary indices (AnalysisIndexes.py plus
 * the .formula files).
 */

import type { ScoreValue } from "@/bindings";
import { positionFromFen } from "./chessops";
import { scoreToCp } from "./score";

// Defaults from Configuration.py.
export const EVAL_LIMIT_SCORE = 2000;
export const EVAL_CURVE_DEGREE = 30;
export const EVAL_MATE_HUMAN = 15;
export const EVAL_DIFMATE_INACCURACY = 3;
export const EVAL_DIFMATE_MISTAKE = 12;
export const EVAL_DIFMATE_BLUNDER = 20;
export const EVAL_BLUNDER = 15.5;
export const EVAL_MISTAKE = 7.5;
export const EVAL_INACCURACY = 3.3;
export const EVAL_MAX_ELO = 3300;
export const EVAL_MIN_ELO = 200;

export type MoveClass = "inaccuracy" | "mistake" | "blunder" | null;

/** A score split the way Lucas Chess keeps it: centipawns plus mate distance. */
export interface EvalInfo {
  cp: number;
  /** 0 = no mate, positive = mating, negative = getting mated. */
  mate: number;
}

export function evalInfo(score: ScoreValue): EvalInfo {
  if (score.type === "mate") {
    // Lucas uses 0 for "no mate"; our mate 0 means already mated.
    return { cp: scoreToCp(score), mate: score.value === 0 ? -1 : score.value };
  }
  return { cp: score.value, mate: 0 };
}

/** Lucas' "lv" curve: centipawns mapped to a 0-100 quality scale. */
export function lv(cp: number): number {
  const negative = cp < 0;
  const base = (value: number) => 200 / (1 + Math.exp((-EVAL_CURVE_DEGREE * value) / 10000)) - 100;
  const scaled = Math.min(Math.max((base(Math.abs(cp)) * 50) / base(EVAL_LIMIT_SCORE), 0), 50);
  return 50 + (negative ? -scaled : scaled);
}

function lvDif(bestCp: number, playedCp: number): number {
  return lv(bestCp) - lv(playedCp);
}

/** Mate-aware quality gap, exactly the branches of AnalysisEval.evaluate_dif. */
export function evaluateDif(best: EvalInfo, played: EvalInfo): number {
  if (best.mate === 0 && played.mate === 0) {
    return lvDif(best.cp, played.cp);
  }
  if (played.mate === 0) {
    let extra = 0;
    if (best.mate > EVAL_MATE_HUMAN) {
      extra = EVAL_INACCURACY;
    } else {
      const difference = EVAL_MATE_HUMAN - best.mate;
      if (difference >= EVAL_DIFMATE_BLUNDER) extra = EVAL_BLUNDER;
      else if (difference >= EVAL_DIFMATE_MISTAKE) extra = EVAL_MISTAKE;
      else if (difference >= EVAL_DIFMATE_INACCURACY) extra = EVAL_INACCURACY;
    }
    return lvDif(EVAL_LIMIT_SCORE, played.cp) + extra;
  }
  if (best.mate === 0 && played.mate < 0) {
    return Math.max(lvDif(best.cp, played.cp), EVAL_MISTAKE);
  }
  if (best.mate > 0 !== played.mate > 0) {
    return EVAL_BLUNDER;
  }
  const difference = Math.abs(best.mate - played.mate);
  if (difference >= EVAL_DIFMATE_BLUNDER) return EVAL_BLUNDER;
  if (difference >= EVAL_DIFMATE_MISTAKE) return EVAL_MISTAKE;
  if (difference >= EVAL_DIFMATE_INACCURACY) return EVAL_INACCURACY;
  return 0;
}

export function classifyGap(dif: number): MoveClass {
  if (dif >= EVAL_BLUNDER) return "blunder";
  if (dif >= EVAL_MISTAKE) return "mistake";
  if (dif >= EVAL_INACCURACY) return "inaccuracy";
  return null;
}

/** Util.calculate_accuracy: Lichess-style accuracy using Lucas' win-rate curve. */
export function lucasAccuracy(best: EvalInfo, played: EvalInfo): number {
  if (played.cp >= best.cp) return 100;
  const winPercent = (cp: number) => {
    const clamped = Math.max(-10000, Math.min(10000, cp));
    return 50 + 50 * (2 / (1 + Math.exp(-0.00368208 * clamped)) - 1);
  };
  const diff = Math.max(0, winPercent(best.cp) - winPercent(played.cp));
  const accuracy = 103.1668 * Math.exp(-0.04354 * diff) - 3.1669;
  return Math.round(Math.max(0, Math.min(100, accuracy)) * 100) / 100;
}

/** AnalysisIndexes.lb_levels: Lucas' qualitative labels for index values. */
export function indexLevel(value: number): string {
  if (value < 0) return "Extremely low";
  if (value < 5) return "Very low";
  if (value < 15) return "Low";
  if (value < 35) return "Moderate";
  if (value < 55) return "High";
  if (value < 85) return "Very high";
  return "Extreme";
}

export type GamePhase = "opening" | "middlegame" | "endgame";

const PHASE_PIECE_VALUES: Record<string, number> = { N: 1, B: 1, R: 2, Q: 4, n: 1, b: 1, r: 2, q: 4 };

function fenBoard(fen: string): Map<string, string> {
  const board = new Map<string, string>();
  const placement = fen.trim().split(/\s+/)[0] ?? "";
  const ranks = placement.split("/");
  for (let rank = 0; rank < 8; rank++) {
    let file = 0;
    for (const token of ranks[rank] ?? "") {
      if (/\d/.test(token)) {
        file += Number(token);
      } else {
        board.set(`${"abcdefgh"[file]}${8 - rank}`, token);
        file += 1;
      }
    }
  }
  return board;
}

/** Position.phase(): estimate the game phase from remaining material and development. */
export function positionPhase(fen: string): GamePhase {
  const [placement = "", , castles = "-"] = fen.trim().split(/\s+/);
  const board = fenBoard(placement);
  let npm = 0;
  for (const piece of board.values()) npm += PHASE_PIECE_VALUES[piece] ?? 0;
  if (npm < 10) return "endgame";

  const isHomeMinor = (square: string, pieces: string) => {
    const piece = board.get(square);
    return Boolean(piece && pieces.includes(piece));
  };
  let whiteDeveloped = 0;
  for (const square of ["b1", "c1", "f1", "g1"]) {
    if (!isHomeMinor(square, "NB")) whiteDeveloped += 1;
  }
  let blackDeveloped = 0;
  for (const square of ["b8", "c8", "f8", "g8"]) {
    if (!isHomeMinor(square, "nb")) blackDeveloped += 1;
  }
  if (whiteDeveloped >= 3 && blackDeveloped >= 3) return "middlegame";
  if (!castles.includes("K") && !castles.includes("Q") && whiteDeveloped === 4) {
    return "middlegame";
  }
  if (!castles.includes("k") && !castles.includes("q") && blackDeveloped === 4) {
    return "middlegame";
  }
  return npm >= 20 ? "opening" : "middlegame";
}

/** AnalysisEval.elo: the Elo a move was played at. */
export function moveElo(dif: number): number {
  const blunder2 = EVAL_BLUNDER * 1.5;
  if (dif > blunder2) return EVAL_MIN_ELO;
  if (dif === 0) return EVAL_MAX_ELO;
  let max = EVAL_MAX_ELO;
  if (dif >= EVAL_BLUNDER) max *= 0.1;
  else if (dif >= EVAL_MISTAKE) max *= 0.3;
  else if (dif >= EVAL_INACCURACY) max *= 0.6;
  const range = Math.max(max - EVAL_MIN_ELO, 0);
  return Math.floor(((blunder2 - dif / 10) * range) / blunder2 + EVAL_MIN_ELO);
}

/** Move.factor_elo: how much a bad move weighs in the Elo average. */
export function eloFactor(classification: MoveClass): number {
  if (classification === "blunder") return 12;
  if (classification === "mistake") return 6;
  if (classification === "inaccuracy") return 2;
  return 1;
}

const WDL_PIECE_VALUES: Record<string, number> = { p: 1, n: 3, b: 3, r: 5, q: 9 };
const WDL_AS = [-72.32565836, 185.93832038, -144.58862193, 416.44950446];
const WDL_BS = [83.86794042, -136.06112997, 69.98820887, 47.62901433];

function winRateParams(fen: string): [number, number] {
  let material = 0;
  for (const ch of fen.trim().split(" ")[0] ?? "") {
    material += WDL_PIECE_VALUES[ch.toLowerCase()] ?? 0;
  }
  const m = Math.max(17, Math.min(78, material)) / 58;
  const a = ((WDL_AS[0] * m + WDL_AS[1]) * m + WDL_AS[2]) * m + WDL_AS[3];
  const b = ((WDL_BS[0] * m + WDL_BS[1]) * m + WDL_BS[2]) * m + WDL_BS[3];
  return [a, b];
}

/** AnalysisWDL.cp_to_wdl: win/draw/loss in 0-1000 for the exact position. */
export function cpToWdl(cp: number, mate: number, fen: string): [number, number, number] {
  if (mate) return mate > 0 ? [1000, 0, 0] : [0, 0, 1000];
  if (cp >= 2000) return [1000, 0, 0];
  if (cp <= -2000) return [0, 0, 1000];
  const [a, b] = winRateParams(fen);
  const v = (cp * a) / 100;
  const wr = (x: number) => Math.trunc(0.5 + 1000 / (1 + Math.exp((a - x) / b)));
  const win = wr(v);
  const loss = wr(-v);
  return [win, 1000 - win - loss, loss];
}

const INDEX_PIECE_VALUES: Record<string, number> = {
  king: 3,
  queen: 9.9,
  rook: 5.5,
  bishop: 3.5,
  knight: 3.1,
  pawn: 1,
};

export interface AnalysisIndices {
  complexity: number;
  efficientMobility: number;
  narrowness: number;
  piecesActivity: number;
  exchangeTendency: number;
  winProbability: number;
  positionalPressure: number;
  materialAsymmetry: number;
  gameStage: number;
}

export const EMPTY_INDICES: AnalysisIndices = {
  complexity: 0,
  efficientMobility: 0,
  narrowness: 0,
  piecesActivity: 0,
  exchangeTendency: 0,
  winProbability: 0,
  positionalPressure: 0,
  materialAsymmetry: 0,
  gameStage: 0,
};

/**
 * The variables AnalysisIndexes._compute_context_variables builds from the
 * board and the engine's MultiPV, then each .formula expression. A formula
 * that would raise in Python (division by zero) stays 0, like its eval guard.
 */
export function analysisIndices(
  fen: string,
  isWhite: boolean,
  lines: ScoreValue[],
): AnalysisIndices {
  const [pos] = positionFromFen(fen);
  if (!pos || lines.length === 0) return EMPTY_INDICES;

  let totalMaterial = 0;
  let whiteMaterial = 0;
  let blackMaterial = 0;
  let whitePieces = 0;
  let blackPieces = 0;
  for (const [, piece] of pos.board) {
    if (!piece) continue;
    const value = INDEX_PIECE_VALUES[piece.role] ?? 0;
    totalMaterial += value;
    if (piece.color === "white") {
      whitePieces += 1;
      whiteMaterial += value;
    } else {
      blackPieces += 1;
      blackMaterial += value;
    }
  }

  const pieces = whitePieces + blackPieces;
  const piecesSide = isWhite ? whitePieces : blackPieces;
  const materialSide = isWhite ? whiteMaterial : blackMaterial;
  const evalCp = scoreToCp(lines[0]) * (isWhite ? 1 : -1);

  const base = scoreToCp(lines[0]);
  let gmo = 0;
  let gmo34 = 0;
  let gmo68 = 0;
  let gmo100 = 0;
  for (const score of lines) {
    const diff = Math.abs(scoreToCp(score) - base);
    if (diff < 34) gmo34 += 1;
    else if (diff < 68) gmo68 += 1;
    else if (diff < 101) gmo100 += 1;
  }
  gmo = gmo34 + gmo68 ** 0.8 + gmo100 ** 0.5;

  let moves = 0;
  for (const dests of pos.allDests().values()) moves += dests.size();

  const parts = fen.split(" ");
  const turn = parts[1] ?? "w";
  const fullMove = Number(parts[5]) || 1;
  const plm = (fullMove - 1) * 2 + (turn === "b" ? 1 : 0);
  const stm = isWhite ? 1 : -1;

  const guard = (value: number) => (Number.isFinite(value) ? value : 0);

  return {
    complexity:
      materialSide > 0
        ? guard(((gmo * moves * pieces) / 200) * ((0.5 * totalMaterial) / materialSide))
        : 0,
    efficientMobility: moves > 0 ? guard((100 * (gmo - 1)) / moves) : 0,
    narrowness:
      gmo > 0 && moves > 0 && piecesSide > 0
        ? guard(
            10 *
              (pieces / (gmo ** 0.5 * moves ** 0.5)) *
              ((0.5 * pieces) / piecesSide) *
              ((0.5 * totalMaterial) / materialSide),
          )
        : 0,
    piecesActivity:
      piecesSide > 0 && pieces > 0 && totalMaterial > 0
        ? guard(
            20 *
              ((gmo ** 0.5 * moves ** 0.5) / piecesSide) *
              ((2 * piecesSide) / pieces) *
              ((2 * materialSide) / totalMaterial),
          )
        : 0,
    exchangeTendency:
      piecesSide > 0 && materialSide > 0
        ? guard(100 * ((16 / piecesSide) * (45.1 / materialSide)) ** 0.5 - 100 - plm)
        : 0,
    winProbability:
      totalMaterial > 0 ? guard(Math.abs((100 * evalCp) / (2 * totalMaterial)) ** 0.9) : 0,
    positionalPressure: guard(stm * evalCp - (2 * materialSide - totalMaterial)),
    materialAsymmetry:
      pieces > 0
        ? guard(
            ((Math.abs(2 * piecesSide - pieces) + 1) *
              (Math.abs(2 * materialSide - totalMaterial) + 1) -
              1) **
              1.6 /
              (0.005 * pieces),
          )
        : 0,
    gameStage: guard((pieces * totalMaterial) / (3 * (plm + 0.001))),
  };
}
