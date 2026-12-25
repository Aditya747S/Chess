import type { Color } from "chessops";
import type { ScoreValue } from "@/bindings";
import { getMainLine } from "./chess";
import { positionFromFen } from "./chessops";
import type { AnnotatedLine } from "./annotatedPgn";
import {
  analysisIndices,
  classifyGap,
  cpToWdl,
  eloFactor,
  evalInfo,
  evaluateDif,
  indexLevel,
  lucasAccuracy,
  moveElo,
  positionPhase,
  type AnalysisIndices,
  type GamePhase,
  type MoveClass,
} from "./lucasAnalysis";
import { scoreToCp } from "./score";
import type { TreeNode } from "./treeReducer";

export type SummaryGroup =
  | "brilliant"
  | "great"
  | "best"
  | "interesting"
  | "playable"
  | "dubious"
  | "mistake"
  | "blunder"
  | "notAnalyzed";

export interface GameReportMove {
  index: number;
  moveNumber: number;
  color: Color;
  san: string;
  uci: string;
  phase: GamePhase;
  bestSan: string | null;
  bestUci: string | null;
  /** Evaluation after the move, from White's perspective. */
  evalAfter: ScoreValue | null;
  /** Difference in pawns/mate from the mover's perspective. */
  diffText: string;
  diffCp: number | null;
  accuracy: number | null;
  elo: number | null;
  eloAvg: number | null;
  eloFactor: number;
  classification: MoveClass;
  group: SummaryGroup;
  wdl: [number, number, number] | null;
  indices: AnalysisIndices | null;
  timeSeconds: number | null;
  isAnalyzed: boolean;
}

export interface SummaryCategory {
  key: SummaryGroup | "total" | "good" | "bad";
  label: string;
  white: number;
  black: number;
  total: number;
  isGroup?: boolean;
}

export interface IndexRow {
  key: string;
  label: string;
  unit: "%" | "pws";
  white: number;
  black: number;
  total: number;
  whiteLabel?: string;
  blackLabel?: string;
  totalLabel?: string;
}

export interface EloRow {
  label: string;
  white: number;
  black: number;
  total: number;
}

export interface GraphPoint {
  index: number;
  moveNumber: number;
  color: Color;
  label: string;
  whiteEvalPawns: number | null;
  lostPawns: number;
  elo: number | null;
  eloAvg: number | null;
  accuracy: number | null;
  diffText: string;
}

export interface GameAnalysisReport {
  moves: GameReportMove[];
  summary: SummaryCategory[];
  indexes: IndexRow[];
  eloRows: EloRow[];
  graph: GraphPoint[];
  analyzedWhite: number;
  analyzedBlack: number;
  analyzedTotal: number;
}

const PHASE_ORDER: Record<GamePhase, number> = { opening: 0, middlegame: 1, endgame: 2 };

const SUMMARY_LABELS: Record<SummaryGroup, string> = {
  brilliant: "Brilliant moves",
  great: "Great moves",
  best: "Best moves",
  interesting: "Interesting moves",
  playable: "Playable moves",
  dubious: "Dubious moves",
  mistake: "Mistakes",
  blunder: "Blunders",
  notAnalyzed: "Not analysed",
};

function negate(score: ScoreValue): ScoreValue {
  return { type: score.type, value: -score.value };
}

/** Convert a White-POV engine score to the mover's perspective. */
function toMoverScore(score: ScoreValue, color: Color): ScoreValue {
  return color === "white" ? score : negate(score);
}

function matchesMove(line: AnnotatedLine, uci: string, san: string): boolean {
  const firstUci = line.uciMoves?.[0];
  if (uci && firstUci && firstUci.slice(0, 4) === uci.slice(0, 4)) return true;
  return Boolean(san && line.sanMoves?.[0] === san);
}

function formatDifference(best: ScoreValue, played: ScoreValue): { text: string; cp: number } {
  if (best.type === "mate" || played.type === "mate") {
    const bestMate = best.type === "mate" ? best.value : 0;
    const playedMate = played.type === "mate" ? played.value : 0;
    const cp = Math.max(0, scoreToCp(best) - scoreToCp(played));
    if (bestMate) {
      if (playedMate) {
        const delta = -bestMate + playedMate;
        return { text: delta === 0 ? "" : `M↓${Math.abs(delta)}`, cp };
      }
      return { text: `M↓${Math.abs(bestMate)}`, cp };
    }
    return { text: "⨠M", cp };
  }
  const cp = Math.max(0, scoreToCp(best) - scoreToCp(played));
  return { text: cp ? (cp / 100).toFixed(2) : "", cp };
}

function qualityGroup(
  node: TreeNode,
  classification: MoveClass,
  dif: number,
  isBest: boolean,
): SummaryGroup {
  if (node.annotations.includes("!!")) return "brilliant";
  if (node.annotations.includes("!")) return "great";
  if (node.annotations.includes("!?")) return "interesting";
  if (classification === "blunder") return "blunder";
  if (classification === "mistake") return "mistake";
  if (classification === "inaccuracy") return "dubious";
  if (isBest || dif <= 0.05) return "best";
  return "playable";
}

function moveTimeSeconds(node: TreeNode, parentClock?: number): number | null {
  if (typeof node.elapsedTime === "number" && node.elapsedTime > 0) return node.elapsedTime;
  if (parentClock !== undefined && node.clock !== undefined) {
    const elapsed = parentClock - node.clock;
    if (elapsed > 0) return elapsed;
  }
  return null;
}

function emptyCounts() {
  return { white: 0, black: 0 };
}

function addSide(target: { white: number; black: number }, color: Color) {
  if (color === "white") target.white += 1;
  else target.black += 1;
}

function pct(value: number, total: number): number {
  if (!total) return 0;
  return (value * 100) / total;
}

/** Build the full Lucas-style game analysis report from the tree and report lines. */
export function buildGameAnalysisReport(
  root: TreeNode,
  variant?: string | null,
  reportLines?: AnnotatedLine[][] | null,
): GameAnalysisReport {
  const mainLine = getMainLine(root, variant);

  const nodes: { node: TreeNode; parent: TreeNode; index: number }[] = [];
  let parent = root;
  let node = root.children[0];
  let index = 0;
  while (node) {
    nodes.push({ node, parent, index });
    parent = node;
    node = node.children[0];
    index += 1;
  }

  const eloBuckets: Record<
    Color,
    Record<GamePhase | "all", { sum: number; weight: number }>
  > = {
    white: {
      opening: { sum: 0, weight: 0 },
      middlegame: { sum: 0, weight: 0 },
      endgame: { sum: 0, weight: 0 },
      all: { sum: 0, weight: 0 },
    },
    black: {
      opening: { sum: 0, weight: 0 },
      middlegame: { sum: 0, weight: 0 },
      endgame: { sum: 0, weight: 0 },
      all: { sum: 0, weight: 0 },
    },
  };
  const cumulativeElo: Record<Color, { sum: number; weight: number }> = {
    white: { sum: 0, weight: 0 },
    black: { sum: 0, weight: 0 },
  };
  const indexSums: Record<Color, { count: number; values: AnalysisIndices }> = {
    white: { count: 0, values: emptyIndexValues() },
    black: { count: 0, values: emptyIndexValues() },
  };
  const lostScore: Record<Color, number> = { white: 0, black: 0 };
  const domination: Record<Color, number> = { white: 0, black: 0 };
  const accuracySum: Record<Color, number> = { white: 0, black: 0 };

  const moves: GameReportMove[] = [];
  const graph: GraphPoint[] = [];
  let lastPhase: GamePhase = "opening";

  for (const entry of nodes) {
    const { node: current, parent: previous, index: moveIndex } = entry;
    const color: Color = current.halfMoves % 2 === 1 ? "white" : "black";
    const moveNumber = Math.ceil(current.halfMoves / 2);
    const san = current.san ?? "";
    const uci = mainLine[moveIndex] ?? "";
    const rawPhase = positionPhase(previous.fen);
    const phase: GamePhase =
      PHASE_ORDER[rawPhase] < PHASE_ORDER[lastPhase] ? lastPhase : rawPhase;
    lastPhase = phase;

    const linesBefore: AnnotatedLine[] =
      reportLines?.[moveIndex] ??
      (previous.score ? [{ score: previous.score.value }] : []);
    const bestLine = linesBefore[0] ?? null;
    const afterScore =
      current.score?.value ?? reportLines?.[moveIndex + 1]?.[0]?.score ?? null;
    const isAnalyzed = Boolean(bestLine);

    const timeSeconds = moveTimeSeconds(current, previous.clock);
    const group: SummaryGroup = isAnalyzed ? "playable" : "notAnalyzed";
    let diffText = "";
    let diffCp: number | null = null;
    let accuracy: number | null = null;
    let elo: number | null = null;
    let eloAvg: number | null = null;
    let eloWeight = 1;
    let classification: MoveClass = null;
    let wdl: [number, number, number] | null = null;
    let indices: AnalysisIndices | null = null;
    let resolvedGroup: SummaryGroup = group;

    if (bestLine) {
      const playedLine = linesBefore.find((line) => matchesMove(line, uci, san));
      const playedWhite = playedLine?.score ?? afterScore;
      if (playedWhite) {
        const bestMover = toMoverScore(bestLine.score, color);
        const playedMover = toMoverScore(playedWhite, color);
        const bestInfo = evalInfo(bestMover);
        const playedInfo = evalInfo(playedMover);
        const dif = evaluateDif(bestInfo, playedInfo);
        classification = classifyGap(dif);
        const difference = formatDifference(bestMover, playedMover);
        diffText = difference.text;
        diffCp = difference.cp;
        accuracy = lucasAccuracy(bestInfo, playedInfo);
        elo = moveElo(dif);
        eloWeight = eloFactor(classification);
        const bestUci = bestLine.uciMoves?.[0] ?? "";
        const isBest =
          (bestUci && uci && bestUci.slice(0, 4) === uci.slice(0, 4)) ||
          (Boolean(san) && bestLine.sanMoves?.[0] === san);
        resolvedGroup = qualityGroup(current, classification, dif, Boolean(isBest));
        wdl = cpToWdl(playedInfo.cp, playedInfo.mate, previous.fen);
        const lineScores = linesBefore.map((line) => line.score);
        indices = analysisIndices(previous.fen, color === "white", lineScores);

        const cumulative = cumulativeElo[color];
        cumulative.sum += elo * eloWeight;
        cumulative.weight += eloWeight;
        eloAvg = cumulative.weight ? Math.round(cumulative.sum / cumulative.weight) : null;

        const bucket = eloBuckets[color][phase];
        bucket.sum += elo * eloWeight;
        bucket.weight += eloWeight;
        const allBucket = eloBuckets[color].all;
        allBucket.sum += elo * eloWeight;
        allBucket.weight += eloWeight;

        lostScore[color] += Math.max(0, bestInfo.cp - playedInfo.cp) / 100;
        accuracySum[color] += accuracy;
        if (playedInfo.cp > 100) domination[color] += 1;
        else if (playedInfo.cp < -100) domination[color === "white" ? "black" : "white"] += 1;

        if (indices) {
          indexSums[color].count += 1;
          for (const key of Object.keys(indexSums[color].values) as (keyof AnalysisIndices)[]) {
            indexSums[color].values[key] += indices[key];
          }
        }

        const whiteEval = color === "white" ? playedInfo.cp : -playedInfo.cp;
        graph.push({
          index: moveIndex,
          moveNumber,
          color,
          label: `${moveNumber}.${color === "white" ? "" : ".."}${san}`,
          whiteEvalPawns: whiteEval / 100,
          lostPawns: Math.max(0, bestInfo.cp - playedInfo.cp) / 100,
          elo,
          eloAvg,
          accuracy,
          diffText,
        });
      }
    }

    moves.push({
      index: moveIndex,
      moveNumber,
      color,
      san,
      uci,
      phase,
      bestSan: bestLine?.sanMoves?.[0] ?? null,
      bestUci: bestLine?.uciMoves?.[0] ?? null,
      evalAfter: bestLine ? (afterScore ?? null) : afterScore,
      diffText,
      diffCp,
      accuracy,
      elo,
      eloAvg,
      eloFactor: eloWeight,
      classification,
      group: resolvedGroup,
      wdl,
      indices,
      timeSeconds,
      isAnalyzed,
    });
  }

  const analyzedWhite = moves.filter((move) => move.isAnalyzed && move.color === "white").length;
  const analyzedBlack = moves.filter((move) => move.isAnalyzed && move.color === "black").length;
  const analyzedTotal = analyzedWhite + analyzedBlack;

  const summary = summarizeMoves(moves);

  const totalAnalyzedCount = indexSums.white.count + indexSums.black.count;
  const avgIndices = (color: Color): AnalysisIndices => {
    const entry = indexSums[color];
    if (!entry.count) return emptyIndexValues();
    const result = emptyIndexValues();
    for (const key of Object.keys(result) as (keyof AnalysisIndices)[]) {
      result[key] = entry.values[key] / entry.count;
    }
    return result;
  };
  const whiteIdx = avgIndices("white");
  const blackIdx = avgIndices("black");
  const totalIdx = emptyIndexValues();
  for (const key of Object.keys(totalIdx) as (keyof AnalysisIndices)[]) {
    totalIdx[key] = (whiteIdx[key] + blackIdx[key]) / 2;
  }
  const sideAcc = (color: Color) => {
    const count = color === "white" ? analyzedWhite : analyzedBlack;
    return count ? accuracySum[color] / count : 0;
  };
  const whiteAcc = sideAcc("white");
  const blackAcc = sideAcc("black");
  const totalAcc = analyzedTotal ? (accuracySum.white + accuracySum.black) / analyzedTotal : 0;
  const sideAvgLost = (color: Color) => {
    const count = color === "white" ? analyzedWhite : analyzedBlack;
    return count ? lostScore[color] / count : 0;
  };
  const indexRow = (
    key: string,
    label: string,
    unit: "%" | "pws",
    values: { white: number; black: number; total: number },
    level: boolean,
  ): IndexRow => ({
    key,
    label,
    unit,
    white: values.white,
    black: values.black,
    total: values.total,
    whiteLabel: level ? indexLevel(values.white) : undefined,
    blackLabel: level ? indexLevel(values.black) : undefined,
    totalLabel: level ? indexLevel(values.total) : undefined,
  });
  const pctOr = (count: number, total: number) => pct(count, total);
  const indexRows: IndexRow[] = [
    indexRow(
      "averageLost",
      "Average lost scores",
      "pws",
      { white: sideAvgLost("white"), black: sideAvgLost("black"), total: (sideAvgLost("white") + sideAvgLost("black")) / 2 },
      false,
    ),
    indexRow(
      "domination",
      "Domination",
      "%",
      {
        white: pctOr(domination.white, totalAnalyzedCount),
        black: pctOr(domination.black, totalAnalyzedCount),
        total: pctOr(domination.white + domination.black, totalAnalyzedCount),
      },
      false,
    ),
    indexRow("complexity", "Complexity", "%", { white: whiteIdx.complexity, black: blackIdx.complexity, total: totalIdx.complexity }, true),
    indexRow("efficientMobility", "Efficient mobility", "%", { white: whiteIdx.efficientMobility, black: blackIdx.efficientMobility, total: totalIdx.efficientMobility }, true),
    indexRow("narrowness", "Narrowness", "%", { white: whiteIdx.narrowness, black: blackIdx.narrowness, total: totalIdx.narrowness }, true),
    indexRow("piecesActivity", "Pieces activity", "%", { white: whiteIdx.piecesActivity, black: blackIdx.piecesActivity, total: totalIdx.piecesActivity }, true),
    indexRow("exchangeTendency", "Exchange tendency", "%", { white: whiteIdx.exchangeTendency, black: blackIdx.exchangeTendency, total: totalIdx.exchangeTendency }, true),
    indexRow("accuracy", "Accuracy", "%", { white: whiteAcc, black: blackAcc, total: totalAcc }, false),
  ];

  const bucketValue = (color: Color, phase: GamePhase | "all") => {
    const bucket = eloBuckets[color][phase];
    return bucket.weight ? Math.round(bucket.sum / bucket.weight) : 0;
  };
  const totalElo = (phase: GamePhase | "all") => {
    const white = bucketValue("white", phase);
    const black = bucketValue("black", phase);
    if (!white && !black) return 0;
    if (!white) return black;
    if (!black) return white;
    return Math.round((white + black) / 2);
  };
  const eloRows: EloRow[] = [
    { label: "Elo performance", white: bucketValue("white", "all"), black: bucketValue("black", "all"), total: totalElo("all") },
    { label: "Opening", white: bucketValue("white", "opening"), black: bucketValue("black", "opening"), total: totalElo("opening") },
    { label: "Middlegame", white: bucketValue("white", "middlegame"), black: bucketValue("black", "middlegame"), total: totalElo("middlegame") },
    { label: "Endgame", white: bucketValue("white", "endgame"), black: bucketValue("black", "endgame"), total: totalElo("endgame") },
  ];

  return {
    moves,
    summary,
    indexes: indexRows,
    eloRows,
    graph,
    analyzedWhite,
    analyzedBlack,
    analyzedTotal,
  };
}

function emptyIndexValues(): AnalysisIndices {
  return {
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
}

export { SUMMARY_LABELS };

/** Lucas GridSummary rows for a set of moves (optionally filtered by phase). */
export function summarizeMoves(moves: GameReportMove[]): SummaryCategory[] {
  const groupCounts = new Map<SummaryGroup, { white: number; black: number }>();
  for (const group of Object.keys(SUMMARY_LABELS) as SummaryGroup[]) {
    groupCounts.set(group, emptyCounts());
  }
  for (const move of moves) {
    addSide(groupCounts.get(move.group)!, move.color);
  }
  const analyzedWhite = moves.filter((move) => move.isAnalyzed && move.color === "white").length;
  const analyzedBlack = moves.filter((move) => move.isAnalyzed && move.color === "black").length;
  const countRow = (
    key: SummaryCategory["key"],
    label: string,
    counts: { white: number; black: number },
    isGroup = false,
  ): SummaryCategory => ({
    key,
    label,
    white: counts.white,
    black: counts.black,
    total: counts.white + counts.black,
    isGroup,
  });
  const goodGroups: SummaryGroup[] = ["brilliant", "great", "best", "interesting", "playable"];
  const badGroups: SummaryGroup[] = ["dubious", "mistake", "blunder"];
  const sumGroups = (groups: SummaryGroup[]) => {
    const result = emptyCounts();
    for (const group of groups) {
      const counts = groupCounts.get(group)!;
      result.white += counts.white;
      result.black += counts.black;
    }
    return result;
  };
  return [
    countRow("good", "Good moves", sumGroups(goodGroups), true),
    countRow("brilliant", SUMMARY_LABELS.brilliant, groupCounts.get("brilliant")!),
    countRow("great", SUMMARY_LABELS.great, groupCounts.get("great")!),
    countRow("best", SUMMARY_LABELS.best, groupCounts.get("best")!),
    countRow("interesting", SUMMARY_LABELS.interesting, groupCounts.get("interesting")!),
    countRow("playable", SUMMARY_LABELS.playable, groupCounts.get("playable")!),
    countRow("bad", "Bad moves", sumGroups(badGroups), true),
    countRow("dubious", SUMMARY_LABELS.dubious, groupCounts.get("dubious")!),
    countRow("mistake", SUMMARY_LABELS.mistake, groupCounts.get("mistake")!),
    countRow("blunder", SUMMARY_LABELS.blunder, groupCounts.get("blunder")!),
    countRow("total", "Total", { white: analyzedWhite, black: analyzedBlack }, true),
    countRow("notAnalyzed", SUMMARY_LABELS.notAnalyzed, groupCounts.get("notAnalyzed")!),
  ];
}
