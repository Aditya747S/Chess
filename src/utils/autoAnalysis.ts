import type { ScoreValue } from "@/bindings";
import { getVariationLine } from "./chess";
import {
  analysisIndices,
  classifyGap,
  cpToWdl,
  eloFactor as eloWeight,
  evalInfo,
  evaluateDif,
  moveElo,
  type AnalysisIndices,
  type MoveClass,
} from "./lucasAnalysis";
import { formatScore, getWinChance, moveAccuracy, scoreToCp } from "./score";
import { type TreeNode, treeIterator } from "./treeReducer";

/** A line as the engine reported it, from the side to move at that position. */
export type EngineLine = {
  score: ScoreValue;
  uciMoves?: string[];
  sanMoves?: string[];
  /** Engine win/draw/loss estimate, when the engine reports one. */
  wdl?: [number, number, number] | null;
};

/** One played move plus the engine lines of the position before (and optionally after) it. */
export type AnnotationInput = {
  ply: number;
  /** Stable identity for tree nodes; defaults to the ply. */
  id?: string;
  playedSan: string;
  playedUci?: string;
  /** FEN of the position before the move, for position-based WDL. */
  fen?: string;
  /** Side that played the move, for the position-based indices. */
  color?: "white" | "black";
  /** Engine lines at the position before the move, best first. */
  lines?: EngineLine[] | null;
  /** Engine lines at the position after the move, best first. */
  replyLines?: EngineLine[] | null;
};

export type MoveAnnotationKind = "better" | "mistake" | "blunder";

export type MoveAnnotation = {
  id?: string;
  ply: number;
  playedSan: string;
  bestSan: string;
  bestScore: number;
  playedScore: number;
  deltaCp: number;
  kind: MoveAnnotationKind;
  /** Lichess-style accuracy of the played move, 0-100. */
  accuracy: number;
  winChanceBefore: number;
  winChanceAfter: number;
  /** Lucas Chess' per-move Elo estimate, 200-3300. */
  estimatedElo: number;
  /** Lucas Chess' mate-aware move class. */
  classification: MoveClass;
  /** Weight of the move in the Elo average (1, 2, 6 or 12). */
  eloFactor: number;
  /** Position-based WDL in 0-1000, or the engine's own estimate. */
  wdl?: [number, number, number] | null;
  /** Lucas' summary indices for the position before the move. */
  indices?: AnalysisIndices | null;
};

export type AnnotationThresholds = {
  improvementThreshold?: number;
  mistakeThreshold?: number;
  blunderThreshold?: number;
};

export const DEFAULT_IMPROVEMENT_CP = 50;
export const DEFAULT_MISTAKE_CP = 100;
export const DEFAULT_BLUNDER_CP = 200;

const MATE_THRESHOLD = 9000;

export { scoreToCp };

/** Score text for an annotation; mate is collapsed because the distance is not kept. */
export function formatAnnotationScore(cp: number): string {
  if (Math.abs(cp) >= MATE_THRESHOLD) {
    return `${cp >= 0 ? "+" : "-"}M`;
  }
  return formatScore({ type: "cp", value: cp });
}

/** Lucas Chess' estimate of the Elo a move was played at, from the eval gap. */
export function estimateMoveElo(bestCp: number, playedCp: number): number {
  return moveElo(evaluateDif({ cp: bestCp, mate: 0 }, { cp: playedCp, mate: 0 }));
}

/** The played move's score, from the mover's point of view. */
function playedScoreOf(input: AnnotationInput): ScoreValue | null {
  const lines = input.lines ?? [];
  const line =
    lines.find(
      (item) =>
        (input.playedUci && item.uciMoves?.[0] === input.playedUci) ||
        (input.playedSan && item.sanMoves?.[0] === input.playedSan),
    ) ?? null;
  if (line) return line.score;
  const reply = input.replyLines?.[0];
  // The reply is the opponent's score after the move, so flip it.
  if (reply) {
    return reply.score.type === "cp"
      ? { type: "cp", value: -reply.score.value }
      : { type: "mate", value: -reply.score.value };
  }
  return null;
}

/**
 * Per-move annotations from engine lines. Only moves where the engine found a
 * clearly better line are kept; the same ply (or id) is annotated at most once.
 */
export function computeMoveAnnotations(
  entries: AnnotationInput[],
  thresholds: AnnotationThresholds = {},
): MoveAnnotation[] {
  const improvement = thresholds.improvementThreshold ?? DEFAULT_IMPROVEMENT_CP;
  const mistake = thresholds.mistakeThreshold ?? DEFAULT_MISTAKE_CP;
  const blunder = thresholds.blunderThreshold ?? DEFAULT_BLUNDER_CP;

  const byKey = new Map<string, MoveAnnotation>();
  for (const entry of entries) {
    const bestLine = entry.lines?.[0];
    if (!bestLine) continue;
    const playedValue = playedScoreOf(entry);
    if (playedValue === null) continue;

    const bestScore = scoreToCp(bestLine.score);
    const playedScore = scoreToCp(playedValue);
    const deltaCp = Math.max(0, bestScore - playedScore);
    if (deltaCp < improvement) continue;

    const bestInfo = evalInfo(bestLine.score);
    const playedInfo = evalInfo(playedValue);
    const dif = evaluateDif(bestInfo, playedInfo);
    const classification = classifyGap(dif);

    const annotation: MoveAnnotation = {
      id: entry.id,
      ply: entry.ply,
      playedSan: entry.playedSan,
      bestSan: bestLine.sanMoves?.[0] ?? "",
      bestScore,
      playedScore,
      deltaCp,
      kind: deltaCp >= blunder ? "blunder" : deltaCp >= mistake ? "mistake" : "better",
      accuracy: moveAccuracy(bestScore, playedScore),
      winChanceBefore: getWinChance(bestScore),
      winChanceAfter: getWinChance(playedScore),
      estimatedElo: moveElo(dif),
      classification,
      eloFactor: eloWeight(classification),
      wdl: entry.fen
        ? cpToWdl(playedInfo.cp, playedInfo.mate, entry.fen)
        : (bestLine.wdl ?? null),
      indices: entry.fen
        ? analysisIndices(
            entry.fen,
            entry.color !== "black",
            (entry.lines ?? []).map((line) => line.score),
          )
        : null,
    };

    const key = entry.id ?? String(entry.ply);
    const previous = byKey.get(key);
    if (!previous || annotation.deltaCp > previous.deltaCp) byKey.set(key, annotation);
  }

  return [...byKey.values()].sort((a, b) => a.ply - b.ply);
}

/** A tree move with the UCI line that reaches it, ready for engine lookups. */
export type NotationMoveEntry = AnnotationInput & {
  path: number[];
  movesBefore: string[];
  movesAfter: string[];
};

// Engine lines update many times per second; the tree walk only changes when
// the tree does.
const entryCache = new WeakMap<TreeNode, Map<string, NotationMoveEntry[]>>();

/** Every move in the tree with its path and UCI line. */
export function collectNotationMoves(root: TreeNode, variant?: string | null): NotationMoveEntry[] {
  const cacheKey = variant ?? "";
  const cached = entryCache.get(root)?.get(cacheKey);
  if (cached) return cached;

  const entries: NotationMoveEntry[] = [];
  // DFS visits a parent before its children, so the FEN before each move can be
  // looked up from the path of the node above it.
  const fenByPath = new Map<string, string>([["", root.fen]]);
  for (const { position, node } of treeIterator(root)) {
    if (position.length === 0 || !node.san || node.san === "NULL") continue;
    const movesAfter = getVariationLine(root, position, false, variant);
    if (movesAfter.length !== position.length) continue;
    entries.push({
      id: position.join("."),
      path: position,
      ply: node.halfMoves,
      playedSan: node.san,
      playedUci: movesAfter[movesAfter.length - 1],
      fen: fenByPath.get(position.slice(0, -1).join(".")) ?? root.fen,
      color: node.halfMoves % 2 === 1 ? "white" : "black",
      movesBefore: movesAfter.slice(0, -1),
      movesAfter,
    });
    fenByPath.set(position.join("."), node.fen);
  }
  const byVariant = entryCache.get(root) ?? new Map<string, NotationMoveEntry[]>();
  byVariant.set(cacheKey, entries);
  entryCache.set(root, byVariant);
  return entries;
}

/**
 * Joins tree moves with the engine lines stored under `${rootFen}:${moves}`,
 * exactly like the eval listener keys them, and returns annotations by node id.
 */
export function annotateNotation(
  entries: NotationMoveEntry[],
  rootFen: string,
  linesAt: (key: string) => EngineLine[] | undefined,
  thresholds?: AnnotationThresholds,
): Map<string, MoveAnnotation> {
  const annotated = computeMoveAnnotations(
    entries.map((entry) => ({
      ...entry,
      lines: linesAt(`${rootFen}:${entry.movesBefore.join(",")}`),
      replyLines: linesAt(`${rootFen}:${entry.movesAfter.join(",")}`),
    })),
    thresholds,
  );
  return new Map(
    annotated.map((annotation) => [annotation.id ?? String(annotation.ply), annotation]),
  );
}
