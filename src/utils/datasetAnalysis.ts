import { isNormal, makeUci, parseUci } from "chessops";
import { makeSan } from "chessops/san";
import { makeFen } from "chessops/fen";
import { commands, type EngineOption, type GoMode, type MoveAnalysis, type NormalizedGame } from "@/bindings";
import {
  analysisIndices,
  classifyGap,
  cpToWdl,
  eloFactor as eloWeight,
  evalInfo,
  evaluateDif,
  moveElo,
  type AnalysisIndices,
} from "@/utils/lucasAnalysis";
import { getAnnotation, getWinChance, moveAccuracy } from "@/utils/score";
import { getPGN, parsePGN } from "@/utils/chess";
import { positionFromFen } from "@/utils/chessops";
import { query_games } from "@/utils/db";
import { createNode, type GameHeaders, type TreeNode } from "@/utils/treeReducer";
import type { EngineSettings } from "@/utils/engines";
import { variantKey } from "@/utils/variants";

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

export const DATASET_PAGE_SIZE = 500;

export type GameSpeed =
  | "bullet"
  | "blitz"
  | "rapid"
  | "classical"
  | "correspondence"
  | "unknown";

export interface DatasetFilters {
  variants: "all" | "standard" | "variants";
  /** Empty means every speed. */
  speeds: GameSpeed[];
}

export const DEFAULT_DATASET_FILTERS: DatasetFilters = { variants: "all", speeds: [] };

export interface DatasetStreamOptions {
  /** Inclusive date bounds in the database's YYYY.MM.DD format. */
  startDate?: string;
  endDate?: string;
  /** Stream only the most recent N games, newest first. */
  lastN?: number | null;
}

export const GAME_SPEEDS: { value: GameSpeed; label: string }[] = [
  { value: "bullet", label: "Bullet" },
  { value: "blitz", label: "Blitz" },
  { value: "rapid", label: "Rapid" },
  { value: "classical", label: "Classical" },
  { value: "correspondence", label: "Correspondence" },
];

/** Translation keys for GameSpeed labels; resolved at the render site. */
export const GAME_SPEED_KEYS: Record<GameSpeed, string> = {
  bullet: "TimeControl.Bullet",
  blitz: "TimeControl.Blitz",
  rapid: "TimeControl.Rapid",
  classical: "TimeControl.Classical",
  correspondence: "TimeControl.Correspondence",
  unknown: "Common.Unknown",
};

export interface DatasetBucket {
  games: number;
  analyzed: number;
  plies: number;
}

export function gameVariantName(game: NormalizedGame): string {
  return game.other?.Variant ?? game.other?.variant ?? "Standard";
}

export function speedFromSeconds(baseSeconds: number, incrementSeconds = 0): GameSpeed {
  const estimated = Math.max(0, baseSeconds) + Math.max(0, incrementSeconds) * 40;
  if (estimated < 180) return "bullet";
  if (estimated < 480) return "blitz";
  if (estimated < 1500) return "rapid";
  return "classical";
}

export function gameSpeed(game: NormalizedGame): GameSpeed {
  const event = (game.event ?? "").toLowerCase();
  const fromEvent = speedFromText(event);
  if (fromEvent) return fromEvent;

  const tc = (game.time_control || game.other?.TimeControl || "").trim();
  if (tc && tc !== "-") {
    const [basePart, incPart] = (tc.split(":").pop() ?? "").split("+");
    const base = Number(basePart);
    const increment = Number(incPart ?? 0);
    if (Number.isFinite(base) && base > 0) {
      return speedFromSeconds(base, Number.isFinite(increment) ? increment : 0);
    }
  }

  return "unknown";
}

function speedFromText(text: string): GameSpeed | null {
  if (text.includes("correspondence")) return "correspondence";
  if (text.includes("bullet")) return "bullet";
  if (text.includes("blitz")) return "blitz";
  if (text.includes("rapid")) return "rapid";
  if (text.includes("classical")) return "classical";
  return null;
}

export function matchesDatasetFilters(game: NormalizedGame, filters: DatasetFilters): boolean {
  const variant = variantKey(gameVariantName(game));
  if (filters.variants === "standard" && variant !== "standard") return false;
  if (filters.variants === "variants" && variant === "standard") return false;
  if (filters.speeds.length > 0 && !filters.speeds.includes(gameSpeed(game))) return false;
  return true;
}

export function datasetBucketKey(game: NormalizedGame): string {
  return `${variantKey(gameVariantName(game))}|${gameSpeed(game)}`;
}

export function summarizeDatasetBuckets(
  buckets: Map<string, DatasetBucket>,
  filters: DatasetFilters,
): { totalGames: number; alreadyAnalyzed: number; avgPlies: number } {
  let totalGames = 0;
  let alreadyAnalyzed = 0;
  let totalPlies = 0;
  for (const [key, bucket] of buckets) {
    if (!matchesBucketKey(key, filters)) continue;
    totalGames += bucket.games;
    alreadyAnalyzed += bucket.analyzed;
    totalPlies += bucket.plies;
  }
  return {
    totalGames,
    alreadyAnalyzed,
    avgPlies: totalGames > 0 ? Math.max(10, Math.round(totalPlies / totalGames)) : 70,
  };
}

export function datasetBucketsIncludeVariants(
  buckets: Map<string, DatasetBucket>,
  filters: DatasetFilters,
): boolean {
  for (const key of buckets.keys()) {
    const [variant] = key.split("|") as [string, GameSpeed];
    if (variant !== "standard" && matchesBucketKey(key, filters)) return true;
  }
  return false;
}

function matchesBucketKey(key: string, filters: DatasetFilters): boolean {
  const [variant, speed] = key.split("|") as [string, GameSpeed];
  if (filters.variants === "standard" && variant !== "standard") return false;
  if (filters.variants === "variants" && variant === "standard") return false;
  if (filters.speeds.length > 0 && !filters.speeds.includes(speed)) return false;
  return true;
}

/** Streams a database page by page so huge datasets never sit in memory. */
export async function* streamDatasetGames(
  file: string,
  filter?: (game: NormalizedGame) => boolean,
  options: DatasetStreamOptions = {},
): AsyncGenerator<NormalizedGame> {
  const lastN =
    options.lastN && options.lastN > 0 ? Math.floor(options.lastN) : null;
  let page = 1;
  let seen = 0;
  while (true) {
    const res = await query_games(file, {
      start_date: options.startDate || undefined,
      end_date: options.endDate || undefined,
      options: {
        page,
        pageSize: DATASET_PAGE_SIZE,
        skipCount: page > 1,
        sort: lastN === null ? "id" : "date",
        direction: lastN === null ? "asc" : "desc",
      },
    });
    if (res.data.length === 0) return;
    for (const game of res.data) {
      if (lastN !== null && seen >= lastN) return;
      seen += 1;
      if (!filter || filter(game)) yield game;
    }
    if (res.data.length < DATASET_PAGE_SIZE) return;
    page += 1;
  }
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

/** Everything the engine reported for one played move, as PGN comment tags. */
export interface MoveAnalysisMeta {
  engine?: string | null;
  depth?: number | null;
  nodes?: number | null;
  nps?: number | null;
  multipv?: number | null;
  bestMove?: string | null;
  bestSan?: string | null;
  bestCp?: number | null;
  playedCp?: number | null;
  cpLoss?: number | null;
  accuracy?: number | null;
  winChance?: number | null;
  moveElo?: number | null;
  classification?: string | null;
  eloFactor?: number | null;
  wdl?: [number, number, number] | null;
  wdlEngine?: [number, number, number] | null;
  indices?: AnalysisIndices | null;
}

const ANALYSIS_META_TAG = /\[%wb[A-Za-z]+\s[^\]]*\]/g;

function metaText(value: string): string {
  return value.replace(/[\]{}]/g, "").replace(/\s+/g, " ").trim();
}

/**
 * Serializes the analysis metadata as `[%wbKey value]` PGN tags. The `%wb`
 * prefix keeps them out of the way of standard tags, and every value is a
 * single token or a plain phrase so any PGN reader can ignore them safely.
 */
export function formatAnalysisMeta(meta: MoveAnalysisMeta): string {
  const tags: string[] = [];
  const push = (key: string, value: string | number | null | undefined, decimals = 0) => {
    if (value === null || value === undefined || value === "") return;
    const text =
      typeof value === "number"
        ? Number.isFinite(value)
          ? String(Math.round(value * 10 ** decimals) / 10 ** decimals)
          : ""
        : metaText(value);
    if (text) tags.push(`[%wb${key} ${text}]`);
  };
  push("Engine", meta.engine);
  push("Depth", meta.depth);
  push("Nodes", meta.nodes);
  push("Nps", meta.nps);
  push("MultiPv", meta.multipv);
  push("Best", meta.bestMove);
  push("BestSan", meta.bestSan);
  push("BestCp", meta.bestCp);
  push("PlayedCp", meta.playedCp);
  push("CpLoss", meta.cpLoss);
  push("Accuracy", meta.accuracy, 1);
  push("WinChance", meta.winChance, 1);
  push("MoveElo", meta.moveElo);
  push("Class", meta.classification);
  push("EloFactor", meta.eloFactor);
  if (meta.wdl) push("Wdl", meta.wdl.join(","));
  if (meta.wdlEngine) push("WdlEngine", meta.wdlEngine.join(","));
  for (const [key, value] of Object.entries(meta.indices ?? {})) {
    push(key, value, 1);
  }
  return tags.join(" ");
}

/** Removes a previous run's metadata so re-analysis updates instead of duplicates. */
export function stripAnalysisMeta(comment: string): string {
  return comment.replace(ANALYSIS_META_TAG, " ").replace(/\s+/g, " ").trim();
}

export function mergeAnalysisMeta(comment: string, meta: string): string {
  return [stripAnalysisMeta(comment), meta].filter(Boolean).join(" ");
}

/**
 * Injects engine evaluations, NAG annotations, the full per-move engine
 * metadata and optional best-move variations into a game's move tree so it can
 * be persisted permanently into the DB.
 */
export interface AnalysisSummary {
  accuracyTotal: number;
  accuracyWhite: number;
  accuracyBlack: number;
  moves: number;
  themes: string[];
}

export function injectAnalysisIntoTree(
  root: TreeNode,
  analysis: MoveAnalysis[],
  options: { showVariations: boolean; engineName?: string | null },
  variant?: string | null,
): AnalysisSummary {
  let cur: TreeNode | undefined = root;
  let parent: TreeNode | undefined;
  let i = 0;
  const summary = {
    total: 0,
    white: 0,
    black: 0,
    moves: 0,
    whiteMoves: 0,
    blackMoves: 0,
    themes: new Set<string>(),
  };

  while (cur !== undefined && i < analysis.length) {
    const [pos] = positionFromFen(cur.fen, variant);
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

      // i is the position after the move; i - 1 is the position it was played from.
      if (i > 0) {
        const before = analysis[i - 1]?.best ?? [];
        const after = analysis[i]?.best ?? [];
        const bestLine = before[0] ?? null;
        const afterLine = after[0] ?? null;
        const playedUci = cur.move ? makeUci(cur.move) : null;
        const playedLine = playedUci
          ? before.find((line) => line.uciMoves[0] === playedUci)
          : undefined;
        const bestInfo = bestLine ? evalInfo(bestLine.score.value) : null;
        // The reply's score is from the opponent's side, so negate it.
        const playedInfo = playedLine
          ? evalInfo(playedLine.score.value)
          : afterLine
            ? evalInfo({
                type: afterLine.score.value.type,
                value: -afterLine.score.value.value,
              })
            : null;
        const bestCp = bestInfo?.cp ?? null;
        const playedCp = playedInfo?.cp ?? null;
        const dif = bestInfo && playedInfo ? evaluateDif(bestInfo, playedInfo) : null;
        const classification = dif !== null ? classifyGap(dif) : null;
        const cpLoss =
          bestCp !== null && playedCp !== null ? Math.max(0, bestCp - playedCp) : null;
        const accuracyValue =
          bestCp !== null && playedCp !== null ? moveAccuracy(bestCp, playedCp) : null;
        if (accuracyValue !== null) {
          summary.total += accuracyValue;
          summary.moves += 1;
          if (color === "white") {
            summary.white += accuracyValue;
            summary.whiteMoves += 1;
          } else {
            summary.black += accuracyValue;
            summary.blackMoves += 1;
          }
        }
        if (cur.san) {
          if (cur.san.includes("#")) summary.themes.add("mate");
          else if (cur.san.includes("+")) summary.themes.add("check");
          if (cur.san.includes("=")) summary.themes.add("promotion");
          if (cur.san.startsWith("O-O")) summary.themes.add("castle");
          if (cur.san.includes("x")) summary.themes.add("capture");
        }
        if (analysis[i].is_sacrifice) summary.themes.add("sacrifice");
        cur.comment = mergeAnalysisMeta(
          cur.comment,
          formatAnalysisMeta({
            engine: options.engineName,
            depth: bestLine?.depth,
            nodes: bestLine?.nodes,
            nps: bestLine?.nps,
            multipv: before.length || null,
            bestMove: bestLine?.uciMoves[0],
            bestSan: bestLine?.sanMoves?.[0],
            bestCp,
            playedCp,
            cpLoss,
            accuracy: accuracyValue,
            winChance: playedCp !== null ? getWinChance(playedCp) : null,
            moveElo: dif !== null ? moveElo(dif) : null,
            classification,
            eloFactor: eloWeight(classification),
            wdl: parent && playedInfo ? cpToWdl(playedInfo.cp, playedInfo.mate, parent.fen) : null,
            wdlEngine: bestLine?.score.wdl ?? null,
            indices:
              parent && bestLine
                ? analysisIndices(
                    parent.fen,
                    color === "white",
                    before.map((line) => line.score.value),
                  )
                : null,
          }),
        );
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
        const [parentPos] = positionFromFen(parent.fen, variant);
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

  return {
    accuracyTotal: summary.moves > 0 ? summary.total / summary.moves : 0,
    accuracyWhite: summary.whiteMoves > 0 ? summary.white / summary.whiteMoves : 0,
    accuracyBlack: summary.blackMoves > 0 ? summary.black / summary.blackMoves : 0,
    moves: summary.moves,
    themes: [...summary.themes],
  };
}

export async function injectAnalysisIntoGamePgn(
  game: NormalizedGame,
  analysis: MoveAnalysis[],
  options: { showVariations: boolean; engineName?: string | null },
): Promise<string> {
  const tree = await parsePGN(game.moves, game.fen, gameVariantName(game));
  const summary = injectAnalysisIntoTree(tree.root, analysis, options, gameVariantName(game));
  const headers = buildGameHeaders(game);
  const extra: Record<string, string> = {};
  if (summary.moves > 0) {
    extra.WhiteAccuracy = summary.accuracyWhite.toFixed(2);
    extra.BlackAccuracy = summary.accuracyBlack.toFixed(2);
    extra.TotalAccuracy = summary.accuracyTotal.toFixed(2);
  }
  if (summary.themes.length > 0) extra.TacticThemes = summary.themes.join(",");
  headers.other = { ...(headers.other ?? {}), ...extra };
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
    if (cur.move) ucis.push(makeUci(cur.move));
    cur = cur.children[0];
  }
  return ucis;
}
