/**
 * Shared model for the long-term training campaigns.
 *
 * Every campaign is a graph of nodes; each node carries one task and the ids
 * that must be finished before it unlocks. Progress is stored per node as
 * `{ done, attempts, best }`, so the four campaigns and the mixed washing
 * queue all share one small data shape.
 *
 * The builders are pure: they take the text of the bundled training files and
 * return campaigns, which keeps them easy to test without a browser. The
 * `loadCampaigns` helper fetches those files once per session.
 */

import { parseUci } from "chessops";
import { positionFromFen } from "@/utils/chessops";
import { parseEverestStr, type EverestTour } from "@/utils/everestTours";
import { legalLine, parseOpeningLines, playUci, solutionToUci } from "@/utils/pathTo2000";
import { normalizeFen, parseEndingsIni, parseFns } from "@/utils/trainingFormats";

// ------------------------------------------------------------------ constants

export const CAMPAIGN_IDS = ["map", "railway", "everest", "washer"] as const;
export type CampaignId = (typeof CAMPAIGN_IDS)[number];

export const CAMPAIGN_TITLES: Record<CampaignId, string> = {
  map: "Training on a map",
  railway: "Transsiberian Railway",
  everest: "Expeditions to the Everest",
  washer: "The Washing Machine",
};

export const TRAINING_DATA_ROOT = "/training";

/** A small, fixed slice of the bundled tactic files. */
export const TACTIC_FILES = [
  "Pin_0.fns",
  "Decoy_0.fns",
  "Deflection_0.fns",
  "Interference_0.fns",
] as const;

/** Lucas Chess' Everest tourneys; optional, so a missing file falls back. */
export const EVEREST_FILES = ["fide_openings.str", "gm_openings.str", "tourneys.str"] as const;

export const WASH_CYCLES_REQUIRED = 2;

/** Defaults for an engine-follow task. */
export const ENGINE_FOLLOW_TOLERANCE_CP = 25;
export const ENGINE_FOLLOW_TRIES = 3;

// ---------------------------------------------------------------------- types

export type CampaignTaskKind = "puzzle" | "ending" | "opening" | "engineFollow";

export type CampaignTask = {
  id: string;
  kind: CampaignTaskKind;
  /** Position the runner starts from. */
  fen: string;
  /** UCI moves from `fen`; the runner owns who plays which ply. */
  solution: string[];
  label: string;
  hint?: string;
  /** engineFollow only: accepted centipawn loss for a user move. */
  toleranceCp?: number;
  /** engineFollow only: wrong tries allowed for the whole segment. */
  maxTries?: number;
};

export type CampaignNode = {
  id: string;
  campaign: CampaignId;
  task: CampaignTask;
  /** Node ids that must be done before this one unlocks. */
  prerequisites: string[];
  /** Position in the campaign view (grid index, station, altitude segment). */
  stage: number;
  row?: number;
  col?: number;
  /** Extra line for route/altitude views. */
  caption?: string;
};

export type Campaign = {
  id: CampaignId;
  title: string;
  nodes: CampaignNode[];
};

export type TaskProgress = { done: boolean; attempts: number; best: number };
export type CampaignProgress = Record<string, TaskProgress>;

export type WashItem = {
  nodeId: string;
  campaign: CampaignId;
  label: string;
  /** Consecutive clean cycles; the item is washed at WASH_CYCLES_REQUIRED. */
  cycles: number;
};
export type WashQueue = WashItem[];

export type TaskSeed = { fen: string; solution: string[]; label?: string };

export type CampaignSource = {
  mateTexts: string[];
  endingTexts: string[];
  tacticTexts: string[];
  openingText: string;
  /** Optional Everest `.str` files; packaged apps may not bundle them. */
  everestTexts?: string[];
};

export type CampaignSet = Record<CampaignId, Campaign>;

// ------------------------------------------------------------- native readers

function flipTurn(fen: string): string {
  const parts = fen.split(" ");
  if (parts.length < 2) return fen;
  parts[1] = parts[1] === "b" ? "w" : "b";
  return parts.join(" ");
}

/** The bundled mate list omits the side to move; the solution move tells us. */
function withTurnFor(fen: string, uci: string): string | null {
  const move = parseUci(uci);
  if (!move) return null;
  for (const candidate of [fen, flipTurn(fen)]) {
    const [pos] = positionFromFen(candidate);
    if (pos?.isLegal(move)) return candidate;
  }
  return null;
}

/**
 * `mate*.lst` lines are `FEN,move|FEN,move|...`: one mate position and its
 * first move per segment.
 */
export function parseMateList(text: string, limit = Number.POSITIVE_INFINITY): TaskSeed[] {
  const out: TaskSeed[] = [];
  for (const raw of text.split(/\r?\n/)) {
    if (out.length >= limit) break;
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    for (const segment of line.split("|")) {
      if (out.length >= limit) break;
      const [fenPart, movePart] = segment.split(",");
      if (!fenPart || !movePart) continue;
      const move = movePart.trim();
      const fen = withTurnFor(normalizeFen(fenPart.trim()), move);
      if (fen) out.push({ fen, solution: [move] });
    }
  }
  return out;
}

/** Resolves `a1a2-b1b2` alternatives, keeping the first legal move per token. */
export function resolveAlternatives(fen: string, tokens: string[]): string[] {
  const out: string[] = [];
  let current = fen;
  for (const token of tokens) {
    for (const alternative of token.split("-")) {
      const next = playUci(current, alternative);
      if (!next) continue;
      out.push(alternative);
      current = next;
      break;
    }
  }
  return out;
}

/** Endgame catalogs: `FEN|label|moves`, only entries with a playable line. */
export function parseEndingTasks(text: string, limit = Number.POSITIVE_INFINITY): TaskSeed[] {
  const out: TaskSeed[] = [];
  for (const entry of parseEndingsIni(text)) {
    if (out.length >= limit) break;
    if (entry.moves.length === 0) continue;
    const solution = resolveAlternatives(entry.fen, entry.moves);
    if (solution.length === 0) continue;
    out.push({
      fen: entry.fen,
      solution,
      label: entry.label || entry.section,
    });
  }
  return out;
}

/** Tactic `.fns` files: FEN, label and a PGN solution fragment. */
export function parsePuzzleTasks(text: string, limit = Number.POSITIVE_INFINITY): TaskSeed[] {
  const out: TaskSeed[] = [];
  for (const entry of parseFns(text)) {
    if (out.length >= limit) break;
    const solution = solutionToUci(entry.fen, entry.solution);
    if (solution.length === 0) continue;
    out.push({ fen: entry.fen, solution, label: entry.label });
  }
  return out;
}

// ------------------------------------------------------------------ builders

export const MAP_COUNTRIES = [
  { id: "norway", name: "Norway" },
  { id: "scotland", name: "Scotland" },
  { id: "france", name: "France" },
  { id: "spain", name: "Spain" },
  { id: "italy", name: "Italy" },
  { id: "greece", name: "Greece" },
  { id: "egypt", name: "Egypt" },
  { id: "india", name: "India" },
  { id: "china", name: "China" },
  { id: "japan", name: "Japan" },
  { id: "brazil", name: "Brazil" },
  { id: "argentina", name: "Argentina" },
] as const;

export const RAILWAY_STATIONS = [
  "Moscow",
  "Kazan",
  "Yekaterinburg",
  "Novosibirsk",
  "Vladivostok",
] as const;

export const EVEREST_SEGMENTS = [
  { id: "base", name: "Base Camp", altitude: 5364 },
  { id: "khumbu", name: "Khumbu Icefall", altitude: 5943 },
  { id: "camp1", name: "Camp I", altitude: 6065 },
  { id: "camp2", name: "Camp II", altitude: 6400 },
  { id: "lhotse", name: "Lhotse Face", altitude: 6700 },
  { id: "camp3", name: "Camp III", altitude: 7300 },
  { id: "yellow", name: "Yellow Band", altitude: 7500 },
  { id: "camp4", name: "Camp IV", altitude: 7900 },
  { id: "balcony", name: "The Balcony", altitude: 8400 },
  { id: "south", name: "South Summit", altitude: 8690 },
  { id: "summit", name: "Summit", altitude: 8849 },
  { id: "descent", name: "Descent", altitude: 6500 },
] as const;

function pick<T>(items: readonly T[], index: number): T | undefined {
  return items.length === 0 ? undefined : items[index % items.length];
}

function makeNode(
  campaign: CampaignId,
  stage: number,
  seed: TaskSeed,
  kind: CampaignTaskKind,
  prerequisites: string[],
  caption?: string,
): CampaignNode {
  const id = `${campaign}-${stage}`;
  return {
    id,
    campaign,
    prerequisites,
    stage,
    caption,
    task: {
      id,
      kind,
      fen: seed.fen,
      solution: seed.solution,
      label: seed.label ?? `${CAMPAIGN_TITLES[campaign]} ${stage + 1}`,
      hint: seed.solution[0],
    },
  };
}

/**
 * A 4x3 country grid. Each country unlocks from its left neighbour, and the
 * first country of a row unlocks from the first country of the row above.
 */
export function buildMapCampaign(mates: TaskSeed[], endings: TaskSeed[]): Campaign {
  const pool: { seed: TaskSeed; kind: CampaignTaskKind }[] = [];
  const total = Math.max(mates.length, endings.length);
  for (let i = 0; i < total; i++) {
    const mate = mates[i];
    if (mate) pool.push({ seed: mate, kind: "puzzle" });
    const ending = endings[i];
    if (ending) pool.push({ seed: ending, kind: "ending" });
  }

  const cols = 4;
  const nodes: CampaignNode[] = [];
  for (let i = 0; i < MAP_COUNTRIES.length && i < pool.length; i++) {
    const row = Math.floor(i / cols);
    const col = i % cols;
    const prerequisites: string[] = [];
    if (col > 0) prerequisites.push(`map-${i - 1}`);
    else if (row > 0) prerequisites.push(`map-${(row - 1) * cols}`);
    const entry = pool[i];
    const node = makeNode(
      "map",
      i,
      { ...entry.seed, label: MAP_COUNTRIES[i].name },
      entry.kind,
      prerequisites,
    );
    node.row = row;
    node.col = col;
    nodes.push(node);
  }
  return { id: "map", title: CAMPAIGN_TITLES.map, nodes };
}

/** Five stations alternating tactic, ending and opening tasks. */
export function buildRailwayCampaign(
  tactics: TaskSeed[],
  endings: TaskSeed[],
  openings: { level: number; moves: string[] }[],
): Campaign {
  const openingSeeds: TaskSeed[] = [];
  openings.forEach((line, index) => {
    const fen = legalLineStart(line.moves);
    const solution = legalLineFromStart(line.moves);
    if (fen && solution.length > 0) {
      openingSeeds.push({ fen, solution, label: `Opening line ${index + 1}` });
    }
  });

  const pools: Record<"puzzle" | "ending" | "opening", TaskSeed[]> = {
    puzzle: tactics,
    ending: endings,
    opening: openingSeeds,
  };
  const order: ("puzzle" | "ending" | "opening")[] = [
    "puzzle",
    "ending",
    "opening",
    "puzzle",
    "ending",
  ];

  const nodes: CampaignNode[] = [];
  let lastId: string | null = null;
  for (let i = 0; i < RAILWAY_STATIONS.length; i++) {
    const kind = order[i];
    const seed = pick(pools[kind], i);
    if (!seed) continue;
    const node = makeNode(
      "railway",
      i,
      { ...seed, label: RAILWAY_STATIONS[i] },
      kind,
      lastId ? [lastId] : [],
    );
    nodes.push(node);
    lastId = node.id;
  }
  return { id: "railway", title: CAMPAIGN_TITLES.railway, nodes };
}

function legalLineStart(moves: string[]): string {
  const line = legalLine(FEN_START, moves);
  const prefix = line.slice(0, -1);
  let fen = FEN_START;
  for (const uci of prefix) {
    const next = playUci(fen, uci);
    if (!next) break;
    fen = next;
  }
  return fen;
}

function legalLineFromStart(moves: string[]): string[] {
  const line = legalLine(FEN_START, moves);
  return line.slice(-1);
}

const FEN_START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/**
 * Twelve altitude segments. Each is an engine-follow position taken from an
 * opening line or a grandmaster endgame, with a centipawn tolerance and a
 * limited number of tries.
 */
export function buildEverestCampaign(
  openings: { level: number; moves: string[] }[],
  gmEndings: TaskSeed[],
  tours: EverestTour[] = [],
): Campaign {
  const openingSeeds: TaskSeed[] = [];
  openings.forEach((line) => {
    const legal = legalLine(FEN_START, line.moves);
    if (legal.length < 4) return;
    const cut = Math.min(4, legal.length - 2);
    let fen = FEN_START;
    for (const uci of legal.slice(0, cut)) {
      fen = playUci(fen, uci) ?? fen;
    }
    openingSeeds.push({ fen, solution: legal.slice(cut), label: `Opening line ${line.level}` });
  });

  // Real Everest games: cut the opening in, follow the rest of the game.
  const tourSeeds: TaskSeed[] = [];
  for (const tour of tours) {
    for (const game of tour.games) {
      const start = game.fen ?? FEN_START;
      const legal = legalLine(start, game.moves);
      if (legal.length < 4) continue;
      const cut = Math.min(4, legal.length - 2);
      let fen = start;
      for (const uci of legal.slice(0, cut)) {
        fen = playUci(fen, uci) ?? fen;
      }
      const players = [game.labels.White, game.labels.Black].filter(Boolean).join(" - ");
      const label = [tour.name, players].filter(Boolean).join(": ");
      tourSeeds.push({ fen, solution: legal.slice(cut), label: label || undefined });
    }
  }

  // Prefer the real tours; keep the generated seeds when the files are absent.
  const openingPool = tourSeeds.length > 0 ? tourSeeds : openingSeeds;
  const endingPool = gmEndings.length > 0 ? gmEndings : tourSeeds;

  const nodes: CampaignNode[] = [];
  let lastId: string | null = null;
  for (let i = 0; i < EVEREST_SEGMENTS.length; i++) {
    const seed = i % 2 === 0 ? pick(openingPool, i / 2) : pick(endingPool, (i - 1) / 2);
    if (!seed) continue;
    const node = makeNode(
      "everest",
      i,
      { ...seed, label: EVEREST_SEGMENTS[i].name },
      "engineFollow",
      lastId ? [lastId] : [],
      `${EVEREST_SEGMENTS[i].altitude} m`,
    );
    node.task.toleranceCp = ENGINE_FOLLOW_TOLERANCE_CP;
    node.task.maxTries = ENGINE_FOLLOW_TRIES;
    nodes.push(node);
    lastId = node.id;
  }
  return { id: "everest", title: CAMPAIGN_TITLES.everest, nodes };
}

/** Washing machine: a mixed cycle of mate, tactic and ending tasks. */
export function buildWasherCampaign(
  mates: TaskSeed[],
  tactics: TaskSeed[],
  endings: TaskSeed[],
): Campaign {
  const pool: { seed: TaskSeed; kind: CampaignTaskKind }[] = [];
  const total = Math.max(mates.length, tactics.length, endings.length);
  for (let i = 0; i < total; i++) {
    const mate = mates[i];
    if (mate) pool.push({ seed: mate, kind: "puzzle" });
    const tactic = tactics[i];
    if (tactic) pool.push({ seed: tactic, kind: "puzzle" });
    const ending = endings[i];
    if (ending) pool.push({ seed: ending, kind: "ending" });
  }

  const nodes: CampaignNode[] = [];
  let lastId: string | null = null;
  for (let i = 0; i < pool.length; i++) {
    const { seed, kind } = pool[i];
    const node = makeNode("washer", i, { ...seed, label: seed.label ?? `Cycle ${i + 1}` }, kind, lastId ? [lastId] : []);
    nodes.push(node);
    lastId = node.id;
  }
  return { id: "washer", title: CAMPAIGN_TITLES.washer, nodes };
}

/** Builds every campaign from the already-loaded native training text. */
export function buildCampaigns(source: CampaignSource): CampaignSet {
  const mates = source.mateTexts.flatMap((text) => parseMateList(text, 24));
  const endings = source.endingTexts.flatMap((text) => parseEndingTasks(text, 24));
  const tactics = source.tacticTexts.flatMap((text) => parsePuzzleTasks(text, 12));
  const openings = parseOpeningLines(source.openingText);
  const tours = (source.everestTexts ?? []).flatMap((text) => parseEverestStr(text));
  return {
    map: buildMapCampaign(mates, endings),
    railway: buildRailwayCampaign(tactics, endings, openings),
    everest: buildEverestCampaign(openings, endings, tours),
    washer: buildWasherCampaign(mates.slice(0, 12), tactics, endings.slice(0, 12)),
  };
}

export function campaignList(campaigns: CampaignSet): Campaign[] {
  return CAMPAIGN_IDS.map((id) => campaigns[id]);
}

// ------------------------------------------------------------------- loading

const textCache = new Map<string, Promise<string>>();

function fetchText(url: string): Promise<string> {
  const cached = textCache.get(url);
  if (cached) return cached;
  const request = fetch(url).then((response) => {
    if (!response.ok) throw new Error(`${response.status} ${url}`);
    return response.text();
  });
  textCache.set(url, request);
  request.catch(() => textCache.delete(url));
  return request;
}

let campaignCache: Promise<CampaignSet> | null = null;

/** Loads the bundled files once and caches the built campaigns for the session. */
export function loadCampaigns(): Promise<CampaignSet> {
  if (campaignCache) return campaignCache;
  const request = Promise.all([
    Promise.all(
      ["mate1.lst", "mate2.lst", "mate3.lst", "mate4.lst"].map((name) =>
        fetchText(`${TRAINING_DATA_ROOT}/mate/${name}`),
      ),
    ),
    Promise.all(
      ["endings0.ini", "endings1.ini", "endingsM.ini"].map((name) =>
        fetchText(`${TRAINING_DATA_ROOT}/${name}`),
      ),
    ),
    Promise.all(TACTIC_FILES.map((name) => fetchText(`${TRAINING_DATA_ROOT}/tactics/${name}`))),
    fetchText(`${TRAINING_DATA_ROOT}/path-to-2000/list_level_openings.txt`),
    Promise.all(
      EVEREST_FILES.map((name) =>
        fetchText(`${TRAINING_DATA_ROOT}/library/IntFiles/Everest/${name}`).catch(() => ""),
      ),
    ),
  ]).then(([mateTexts, endingTexts, tacticTexts, openingText, everestTexts]) =>
    buildCampaigns({ mateTexts, endingTexts, tacticTexts, openingText, everestTexts }),
  );
  campaignCache = request;
  request.catch(() => {
    campaignCache = null;
  });
  return request;
}

// ------------------------------------------------------------------ progress

export function isNodeUnlocked(node: CampaignNode, progress: CampaignProgress): boolean {
  return node.prerequisites.every((id) => progress[id]?.done === true);
}

export function isNodeComplete(node: CampaignNode, progress: CampaignProgress): boolean {
  return progress[node.id]?.done === true;
}

/**
 * Records one attempt. A correct attempt marks the node done, the attempt
 * counter always grows and `best` keeps the highest score (100 - 20 per error).
 */
export function recordCampaignAttempt(
  progress: CampaignProgress,
  nodeId: string,
  correct: boolean,
  errors = 0,
): CampaignProgress {
  const previous = progress[nodeId] ?? { done: false, attempts: 0, best: 0 };
  const score = correct ? Math.max(0, 100 - errors * 20) : 0;
  return {
    ...progress,
    [nodeId]: {
      done: previous.done || correct,
      attempts: previous.attempts + 1,
      best: Math.max(previous.best, score),
    },
  };
}

export function campaignDoneCount(campaign: Campaign, progress: CampaignProgress): number {
  return campaign.nodes.filter((node) => isNodeComplete(node, progress)).length;
}

export function campaignCompletion(campaign: Campaign, progress: CampaignProgress): number {
  if (campaign.nodes.length === 0) return 0;
  return Math.round((campaignDoneCount(campaign, progress) / campaign.nodes.length) * 100);
}

export function isCampaignComplete(campaign: Campaign, progress: CampaignProgress): boolean {
  return (
    campaign.nodes.length > 0 && campaignDoneCount(campaign, progress) === campaign.nodes.length
  );
}

/** First unlocked, unfinished node: what the Continue button opens. */
export function nextCampaignNode(
  campaign: Campaign,
  progress: CampaignProgress,
): CampaignNode | null {
  return (
    campaign.nodes.find(
      (node) => isNodeUnlocked(node, progress) && !isNodeComplete(node, progress),
    ) ?? null
  );
}

/** Finds a node anywhere in the set, used by the washing queue. */
export function findCampaignNode(
  campaigns: CampaignSet,
  nodeId: string,
): { campaign: Campaign; node: CampaignNode } | null {
  for (const campaign of campaignList(campaigns)) {
    const node = campaign.nodes.find((entry) => entry.id === nodeId);
    if (node) return { campaign, node };
  }
  return null;
}

// ---------------------------------------------------------------- wash queue

/** Queues an errored position. A duplicate keeps its existing clean cycles. */
export function enqueueWash(queue: WashQueue, item: Omit<WashItem, "cycles">): WashQueue {
  if (queue.some((entry) => entry.nodeId === item.nodeId)) return queue;
  return [...queue, { ...item, cycles: 0 }];
}

/**
 * Records one washing cycle: a clean run adds a cycle (and removes the item at
 * WASH_CYCLES_REQUIRED), a dirty run sends it back to zero.
 */
export function recordWashCycle(queue: WashQueue, nodeId: string, clean: boolean): WashQueue {
  return queue.flatMap((entry) => {
    if (entry.nodeId !== nodeId) return [entry];
    if (!clean) return [{ ...entry, cycles: 0 }];
    const cycles = entry.cycles + 1;
    return cycles >= WASH_CYCLES_REQUIRED ? [] : [{ ...entry, cycles }];
  });
}

export function washRemaining(queue: WashQueue): number {
  return queue.reduce((sum, entry) => sum + Math.max(0, WASH_CYCLES_REQUIRED - entry.cycles), 0);
}
