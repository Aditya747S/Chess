import { isNormal, parseUci } from "chessops";
import { makeSan } from "chessops/san";
import { makeFen } from "chessops/fen";
import { commands, type EngineOption, type GoMode, type MoveAnalysis, type NormalizedGame } from "@/bindings";
import { getAnnotation } from "@/utils/score";
import { getPGN, parsePGN } from "@/utils/chess";
import { positionFromFen } from "@/utils/chessops";
import { createNode, type GameHeaders, type TreeNode } from "@/utils/treeReducer";
import type { EngineSettings } from "@/utils/engines";

export interface SystemResources {
  cpuCores: number;
  totalRamMb: number;
  usableRamMb: number;
  source: "tauri" | "browser";
}

export type DatasetGoMode = Exclude<GoMode, { t: "Infinite" }>;

export interface DatasetAnalysisConfig {
  databaseFile: string;
  engineId: string;
  coresPerAnalysis: number;
  ramPerAnalysisMb: number;
  parallelAnalyses: number;
  goMode: DatasetGoMode;
  skipAlreadyAnalyzed: boolean;
  annotateVariations: boolean;
}

export interface FeasibilityResult {
  ok: boolean;
  errors: string[];
  warnings: string[];
  totalCoresRequested: number;
  totalRamRequestedMb: number;
  cpuUtilizationPct: number;
  ramUtilizationPct: number;
}

export interface DatasetTimeEstimate {
  totalSeconds: number;
  perGameSeconds: number;
  totalPositions: number;
  formatted: string;
}

export async function detectSystemResources(): Promise<SystemResources> {
  const cpuCores =
    typeof navigator !== "undefined" && navigator.hardwareConcurrency
      ? Math.max(1, Math.floor(navigator.hardwareConcurrency))
      : 4;

  try {
    const totalRamMb = await commands.memorySize();
    if (Number.isFinite(totalRamMb) && totalRamMb > 0) {
      return {
        cpuCores,
        totalRamMb,
        usableRamMb: Math.max(512, Math.floor(totalRamMb * 0.8)),
        source: "tauri",
      };
    }
  } catch {
    // Browser preview without Tauri backend
  }

  const deviceMemGb =
    typeof navigator !== "undefined" &&
    "deviceMemory" in navigator &&
    typeof (navigator as { deviceMemory?: number }).deviceMemory === "number"
      ? (navigator as { deviceMemory?: number }).deviceMemory!
      : 8;
  const totalRamMb = Math.max(1024, Math.round(deviceMemGb * 1024));
  return {
    cpuCores,
    totalRamMb,
    usableRamMb: Math.max(512, Math.floor(totalRamMb * 0.8)),
    source: "browser",
  };
}

export function validateAnalysisResources(
  config: Pick<
    DatasetAnalysisConfig,
    "coresPerAnalysis" | "ramPerAnalysisMb" | "parallelAnalyses"
  >,
  resources: SystemResources,
): FeasibilityResult {
  const errors: string[] = [];
  const warnings: string[] = [];

  const cores = Math.floor(config.coresPerAnalysis);
  const ram = Math.floor(config.ramPerAnalysisMb);
  const parallel = Math.floor(config.parallelAnalyses);

  if (!Number.isFinite(cores) || cores < 1) {
    errors.push("Cores per analysis must be at least 1.");
  }
  if (!Number.isFinite(parallel) || parallel < 1) {
    errors.push("Parallel analyses must be at least 1.");
  }
  if (!Number.isFinite(ram) || ram < 16) {
    errors.push("RAM (Hash) per analysis must be at least 16 MB.");
  }
  if (ram > 65536) {
    errors.push("RAM per analysis cannot exceed 65,536 MB (64 GB).");
  }

  const safeCores = Math.max(0, cores || 0);
  const safeParallel = Math.max(0, parallel || 0);
  const safeRam = Math.max(0, ram || 0);

  const totalCoresRequested = safeCores * safeParallel;
  const totalRamRequestedMb = safeRam * safeParallel;

  const cpuUtilizationPct =
    resources.cpuCores > 0 ? Math.round((totalCoresRequested / resources.cpuCores) * 100) : 0;
  const ramUtilizationPct =
    resources.usableRamMb > 0 ? Math.round((totalRamRequestedMb / resources.usableRamMb) * 100) : 0;

  if (totalCoresRequested > resources.cpuCores) {
    errors.push(
      `Requested ${totalCoresRequested} CPU cores (${safeCores} × ${safeParallel} parallel), but only ${resources.cpuCores} cores are available.`,
    );
  } else if (totalCoresRequested === resources.cpuCores && resources.cpuCores >= 2) {
    warnings.push(
      `Using all ${resources.cpuCores} CPU cores leaves no headroom for the UI or OS.`,
    );
  }

  if (totalRamRequestedMb > resources.usableRamMb) {
    errors.push(
      `Requested ${formatRam(totalRamRequestedMb)} (${formatRam(safeRam)} × ${safeParallel} parallel), exceeding safe usable RAM (${formatRam(resources.usableRamMb)} of ${formatRam(resources.totalRamMb)} total).`,
    );
  } else if (totalRamRequestedMb > resources.usableRamMb * 0.75) {
    warnings.push(
      `Using ${ramUtilizationPct}% of safe usable RAM (${formatRam(totalRamRequestedMb)} / ${formatRam(resources.usableRamMb)}). System may slow down.`,
    );
  }

  if (safeParallel > 1 && safeCores >= 4 && totalCoresRequested <= resources.cpuCores) {
    warnings.push(
      `Running ${safeParallel} parallel engines with ${safeCores} threads each may cause heavy cache contention.`,
    );
  }

  return {
    ok: errors.length === 0,
    errors,
    warnings,
    totalCoresRequested,
    totalRamRequestedMb,
    cpuUtilizationPct,
    ramUtilizationPct,
  };
}

export function formatRam(mb: number): string {
  if (mb >= 1024) {
    const gb = mb / 1024;
    return `${Number.isInteger(gb) ? gb : gb.toFixed(1)} GB`;
  }
  return `${Math.round(mb)} MB`;
}

export function formatDuration(totalSeconds: number): string {
  if (!Number.isFinite(totalSeconds) || totalSeconds <= 0) return "0s";
  const rounded = Math.ceil(totalSeconds);
  const days = Math.floor(rounded / 86400);
  const hours = Math.floor((rounded % 86400) / 3600);
  const minutes = Math.floor((rounded % 3600) / 60);
  const seconds = rounded % 60;

  if (days > 0) return hours > 0 ? `${days}d ${hours}h` : `${days}d`;
  if (hours > 0) return minutes > 0 ? `${hours}h ${minutes}m` : `${hours}h`;
  if (minutes > 0) return seconds > 0 ? `${minutes}m ${seconds}s` : `${minutes}m`;
  return `${seconds}s`;
}

/**
 * Estimates wall-clock time to analyze a batch of games.
 * - Time mode uses exact configured milliseconds per position + small engine overhead.
 * - Depth mode uses an empirical curve adjusted by diminishing-return thread scaling.
 */
export function estimateDatasetAnalysisTime(
  gamesToAnalyze: number,
  avgPliesPerGame: number,
  goMode: GoMode,
  parallelAnalyses: number,
  coresPerAnalysis: number,
): DatasetTimeEstimate {
  const games = Math.max(0, Math.floor(gamesToAnalyze));
  const plies = Math.max(1, avgPliesPerGame);
  const parallel = Math.max(1, Math.floor(parallelAnalyses));
  const cores = Math.max(1, Math.floor(coresPerAnalysis));

  const totalPositions = Math.round(games * plies);
  if (games === 0) {
    return { totalSeconds: 0, perGameSeconds: 0, totalPositions: 0, formatted: "0s" };
  }

  let secondsPerPosition: number;
  switch (goMode.t) {
    case "Time":
      secondsPerPosition = Math.max(0.05, goMode.c / 1000) + 0.03;
      break;
    case "Depth": {
      const depth = Math.max(1, goMode.c);
      // Baseline single-thread seconds/position curve for modern UCI engines
      const singleThreadSec =
        depth <= 8
          ? 0.04 * (depth / 8)
          : 0.06 * Math.pow(1.42, Math.min(depth, 34) - 8);
      const threadSpeedup = 1 + 0.55 * Math.log2(cores);
      secondsPerPosition = Math.max(0.03, singleThreadSec / threadSpeedup) + 0.02;
      break;
    }
    case "Nodes": {
      const nodes = Math.max(1000, goMode.c);
      const nps = 650_000 * (1 + 0.6 * Math.log2(cores));
      secondsPerPosition = Math.max(0.03, nodes / nps) + 0.02;
      break;
    }
    default:
      secondsPerPosition = 0.5;
      break;
  }

  const perGameSeconds = plies * secondsPerPosition + 0.35; // process startup + DB save overhead
  const parallelEfficiency = parallel === 1 ? 1 : 0.92;
  const totalSeconds = (games * perGameSeconds) / (parallel * parallelEfficiency);

  return {
    totalSeconds,
    perGameSeconds,
    totalPositions,
    formatted: formatDuration(totalSeconds),
  };
}

/**
 * Checks whether a game's stored PGN already contains engine evaluation data.
 * Games with `[%eval` remain preserved across syncs and are skipped by default.
 */
export function isGameAnalyzed(movesPgn: string): boolean {
  return /\[%eval\s+[#+-]?\d/i.test(movesPgn);
}

/**
 * Applies explicit per-analysis `Threads` and `Hash` UCI options without
 * duplicating existing entries in the engine's default settings.
 */
export function buildEngineUciOptions(
  baseSettings: EngineSettings | null | undefined,
  coresPerAnalysis: number,
  ramPerAnalysisMb: number,
): EngineOption[] {
  const map = new Map<string, string>();
  for (const s of baseSettings ?? []) {
    if (s.value !== undefined && s.value !== null) {
      map.set(s.name, String(s.value));
    }
  }
  map.set("Threads", String(Math.max(1, Math.floor(coresPerAnalysis))));
  map.set("Hash", String(Math.max(16, Math.floor(ramPerAnalysisMb))));

  return Array.from(map.entries()).map(([name, value]) => ({ name, value }));
}

export function buildGameHeaders(game: NormalizedGame): GameHeaders {
  return {
    id: game.id,
    fen: game.fen,
    event: game.event || "?",
    site: game.site || "?",
    date: game.date ?? "????.??.??",
    time: game.time ?? undefined,
    round: game.round ?? "?",
    white: game.white || "?",
    white_elo: game.white_elo ?? undefined,
    black: game.black || "?",
    black_elo: game.black_elo ?? undefined,
    result: game.result || "*",
    time_control: game.time_control ?? undefined,
    other: (game.other as Record<string, string>) ?? undefined,
  };
}

/**
 * Injects engine evaluations, NAG annotations, and optional best-move variations
 * into a game's move tree so it can be persisted permanently into the DB.
 */
export function injectAnalysisIntoTree(
  root: TreeNode,
  analysis: MoveAnalysis[],
  options: { showVariations: boolean },
): void {
  let cur: TreeNode | undefined = root;
  let parent: TreeNode | undefined;
  let i = 0;

  while (cur !== undefined && i < analysis.length) {
    const [pos] = positionFromFen(cur.fen);
    if (pos && !pos.isEnd() && analysis[i].best.length > 0) {
      cur.score = analysis[i].best[0].score;
      cur.depth = analysis[i].best[0].depth ?? null;

      const prevScore = i > 0 ? (analysis[i - 1].best[0]?.score ?? null) : null;
      const prevMoves = i > 0 ? analysis[i - 1].best : [];
      const prevprevScore = i > 1 ? (analysis[i - 2].best[0]?.score ?? null) : null;
      const curScore = analysis[i].best[0].score;
      const color = cur.halfMoves % 2 === 1 ? "white" : "black";

      const annotation = getAnnotation(
        prevprevScore?.value || null,
        prevScore?.value || null,
        curScore.value,
        color,
        prevMoves,
        analysis[i].is_sacrifice,
        cur.san || "",
      );

      if (annotation && !cur.annotations.includes(annotation)) {
        cur.annotations = [...cur.annotations, annotation];
      }

      if (
        options.showVariations &&
        annotation &&
        (annotation === "??" || annotation === "?" || annotation === "?!") &&
        parent &&
        i > 0 &&
        analysis[i - 1].best.length > 0
      ) {
        const bestMoveUci = analysis[i - 1].best[0].uciMoves[0];
        const [parentPos] = positionFromFen(parent.fen);
        if (parentPos && bestMoveUci) {
          const bestMove = parseUci(bestMoveUci);
          if (bestMove) {
            const exists = parent.children.some(
              (c) =>
                c.move &&
                isNormal(c.move) &&
                isNormal(bestMove) &&
                c.move.from === bestMove.from &&
                c.move.to === bestMove.to &&
                c.move.promotion === bestMove.promotion,
            );
            if (!exists) {
              const san = makeSan(parentPos, bestMove);
              parentPos.play(bestMove);
              const varNode = createNode({
                fen: makeFen(parentPos.toSetup()),
                move: bestMove,
                san,
                halfMoves: parent.halfMoves + 1,
              });
              let cursor = varNode;
              const pv = analysis[i - 1].best[0].uciMoves;
              for (let j = 1; j < Math.min(pv.length, 8); j++) {
                const nextMove = parseUci(pv[j]);
                if (!nextMove) break;
                const nextSan = makeSan(parentPos, nextMove);
                parentPos.play(nextMove);
                const nextNode = createNode({
                  fen: makeFen(parentPos.toSetup()),
                  move: nextMove,
                  san: nextSan,
                  halfMoves: cursor.halfMoves + 1,
                });
                cursor.children.push(nextNode);
                cursor = nextNode;
              }
              parent.children.push(varNode);
            }
          }
        }
      }
    }

    parent = cur;
    cur = cur.children[0];
    i += 1;
  }
}

export async function injectAnalysisIntoGamePgn(
  game: NormalizedGame,
  analysis: MoveAnalysis[],
  options: { showVariations: boolean },
): Promise<string> {
  const tree = await parsePGN(game.moves, game.fen);
  injectAnalysisIntoTree(tree.root, analysis, options);
  const headers = buildGameHeaders(game);
  return getPGN(tree.root, {
    headers,
    glyphs: true,
    comments: true,
    variations: options.showVariations,
    extraMarkups: true,
  });
}

export function extractMainlineUcisFromRoot(root: TreeNode): string[] {
  const ucis: string[] = [];
  let cur = root.children[0];
  while (cur) {
    if (cur.move && isNormal(cur.move)) {
      const from =
        String.fromCharCode(97 + (cur.move.from % 8)) + String(Math.floor(cur.move.from / 8) + 1);
      const to =
        String.fromCharCode(97 + (cur.move.to % 8)) + String(Math.floor(cur.move.to / 8) + 1);
      const promo = cur.move.promotion ? cur.move.promotion[0] : "";
      ucis.push(`${from}${to}${promo}`);
    }
    cur = cur.children[0];
  }
  return ucis;
}
