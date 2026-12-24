/**
 * Path to 2000 (Lucas Chess): 6 levels, each a 64-cell campaign board.
 * Uses bundled Lucas resources (openings, k30 players, puzzles/endings .fns).
 */
import { type Chess, isNormal, makeUci, type NormalMove, parseUci } from "chessops";
import { INITIAL_FEN, makeFen } from "chessops/fen";
import { makeSan, parseSan } from "chessops/san";
import { positionFromFen } from "@/utils/chessops";
import { parseFns } from "@/utils/trainingFormats";

export const DATA_ROOT = "/training/path-to-2000";
export const LEVEL_COUNT = 6;
export const UNLOCK_THRESHOLD = 60;

/** How many tasks of each kind are picked per level (legacy summary). */
export const TASK_MIX = { openings: 8, puzzles: 12, endings: 6 } as const;
export const PLANNED_TASKS_PER_LEVEL = TASK_MIX.openings + TASK_MIX.puzzles + TASK_MIX.endings;

// Lucas Chess Path to 2000 level names.
export const LEVEL_NAMES = [
  "Beginner",
  "Amateur",
  "Club player",
  "Tournament player",
  "Candidate master",
  "Expert",
] as const;

export const LEVEL_ICONS = [
  "run.svg",
  "miniatura.svg",
  "finales.svg",
  "bateria.svg",
  "doma.svg",
  "certificado.svg",
] as const;

export const TASK_ICONS = {
  opening: "unscramblemoves.svg",
  puzzle: "turnonlights.svg",
  ending: "finales.svg",
  play: "play.svg",
  replay: "replay.svg",
  tamer: "tamer.svg",
  miniature: "miniatura.svg",
  coordinates: "coordinates.svg",
  writing: "escribir.svg",
  unscramble: "unscramblemoves.svg",
  lights: "turnonlights.svg",
} as const;

export type PathTaskKind =
  | "opening"
  | "puzzle"
  | "ending"
  | "play"
  | "replay"
  | "tamer"
  | "miniature"
  | "coordinates"
  | "writing"
  | "unscramble"
  | "lights"
  | "exit";

export type PathPlayer = { name: string; date: string; rating: number; style: string };

export type PathTask = {
  id: string;
  kind: PathTaskKind;
  level: number;
  startFen: string;
  prefix: string[];
  solution: string[];
  label: string;
  hint?: string;
  /** For coordinates/writing/lights/unscramble tasks. */
  prompt?: string;
  /** Coordinates: target squares. Writing: SAN moves to type. Lights: initial on squares. */
  data?: string[];
};

export type CellState = {
  cellId: number; // 0..63
  task: PathTask | null;
  status: "pending" | "open" | "solved";
};

export type TransportState = { credits: number; active: "horse" | "bishop" | "rook" };

export type PathLevel = {
  number: number;
  name: string;
  icon: string;
  sparring: PathPlayer;
  tasks: PathTask[]; // derived from board cells (compat)
  cells: CellState[];
  exits: { white: number; black: number };
};

export type PathCampaign = { levels: PathLevel[] };

export type PathSource = {
  openingsText: string;
  playersJson: string;
  puzzleTexts: string[];
  endingTexts: string[];
};

export type TaskProgress = { done: boolean; attempts: number; best: number };
export type PathProgress = Record<string, TaskProgress>;

export type PathBoardState = {
  activeCell: number;
  transport: TransportState;
  // per-level solved cell ids stored via task progress ids.
};

export const TRANSPORT_COST: Record<TransportState["active"], number> = {
  horse: 3,
  bishop: 4,
  rook: 5,
};
export const INITIAL_CREDITS = 10;

// ------------------------------------------------------------- native readers

export function parsePlayers(json: string): PathPlayer[] {
  let raw: unknown;
  try {
    raw = JSON.parse(json);
  } catch {
    return [];
  }
  if (!Array.isArray(raw)) return [];
  const players: PathPlayer[] = [];
  for (const entry of raw) {
    if (!Array.isArray(entry) || entry.length < 4) continue;
    const [name, date, rating, style] = entry;
    if (typeof name !== "string" || typeof date !== "string") continue;
    if (typeof rating !== "number" || typeof style !== "string") continue;
    players.push({ name, date, rating, style });
  }
  return players;
}

export type OpeningLine = { level: number; moves: string[] };

export function parseOpeningLines(text: string): OpeningLine[] {
  const lines: OpeningLine[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const [levelText, movesText = ""] = line.split("|");
    const level = Number.parseInt(levelText, 10);
    if (!Number.isFinite(level) || level < 1) continue;
    const moves = movesText.trim().split(/\s+/).filter(Boolean);
    if (moves.length === 0) continue;
    lines.push({ level, moves });
  }
  return lines;
}

// ------------------------------------------------------------- solution lines

/** Removes parenthesised variations, keeping the main line. */
export function stripVariations(pgn: string): string {
  let out = "";
  let depth = 0;
  for (const char of pgn) {
    if (char === "(") depth++;
    else if (char === ")") depth = Math.max(0, depth - 1);
    else if (depth === 0) out += char;
  }
  return out;
}

const RESULT_TOKENS = new Set(["1-0", "0-1", "1/2-1/2", "*", "...", "e.p."]);

function sanToken(token: string): string | null {
  let san = token
    .replace(/^\d+\.(\.\.)?/, "")
    .replace(/\$\d+/g, "")
    .replace(/[!?]+$/, "")
    .trim();
  if (!san || RESULT_TOKENS.has(san) || /^\d+\.*$/.test(san)) return null;
  // Lucas writes double check as "++"; chessops accepts a single suffix.
  san = san.replace(/[+#]+$/, (suffix) => (suffix.includes("#") ? "#" : "+"));
  san = san.replace(/^0-0-0/, "O-O-O").replace(/^0-0/, "O-O");
  return san;
}

/**
 * Converts a `.fns` solution PGN fragment into UCI moves from `fen`.
 * The third `|` field also carries theme tags, so everything after the first
 * remaining `|` is ignored. Stops at the first move that cannot be parsed.
 */
export function solutionToUci(fen: string, solution: string): string[] {
  const [pos] = positionFromFen(fen);
  if (!pos) return [];
  const mainLine = stripVariations(solution.split("|")[0] ?? "");
  const moves: string[] = [];
  for (const token of mainLine.split(/\s+/)) {
    const san = sanToken(token);
    if (!san) continue;
    const move = parseSan(pos, san) ?? parseSan(pos, san.replace(/[+#]+$/, ""));
    if (!move) break;
    moves.push(makeUci(move));
    pos.play(move);
  }
  return moves;
}

/** Applies one UCI move, returning the new FEN or null when it is illegal. */
export function playUci(fen: string, uci: string): string | null {
  const [pos] = positionFromFen(fen);
  const move = parseUci(uci);
  if (!pos || !move || !pos.isLegal(move)) return null;
  pos.play(move);
  return makeFen(pos.toSetup());
}

/** UCI moves of a line that are actually legal, cut at the first illegal one. */
export function legalLine(fen: string, moves: string[]): string[] {
  const out: string[] = [];
  let current = fen;
  for (const uci of moves) {
    const next = playUci(current, uci);
    if (!next) break;
    out.push(uci);
    current = next;
  }
  return out;
}

/** SAN line for a UCI move list, used for readable opening task labels. */
export function uciLineToSan(fen: string, moves: string[]): string[] {
  const [pos] = positionFromFen(fen);
  if (!pos) return [];
  const out: string[] = [];
  let number = pos.fullmoves;
  for (const uci of moves) {
    const move = parseUci(uci);
    if (!move || !isNormal(move) || !pos.isLegal(move)) break;
    const san = makeSan(pos, move);
    out.push(pos.turn === "white" ? `${number}. ${san}` : san);
    if (pos.turn === "black") number++;
    pos.play(move);
  }
  return out;
}

// ----------------------------------------------------------------- mate search

const MATE_MAX_PLIES = 5;
const MATE_NODE_BUDGET = 20_000;

function legalMoves(pos: Chess): NormalMove[] {
  const moves: NormalMove[] = [];
  for (const [from, dests] of pos.allDests()) {
    for (const to of dests) {
      const piece = pos.board.get(from);
      if (piece?.role === "pawn" && (to < 8 || to >= 56)) {
        moves.push({ from, to, promotion: "queen" });
        moves.push({ from, to, promotion: "knight" });
      } else {
        moves.push({ from, to });
      }
    }
  }
  return moves;
}

type Budget = { nodes: number };

function mateLine(
  pos: Chess,
  plies: number,
  budget: Budget,
  memo: Map<string, string[] | null>,
): string[] | null {
  if (plies <= 0 || budget.nodes <= 0) return null;
  const key = `${makeFen(pos.toSetup())}|${plies}`;
  const cached = memo.get(key);
  if (cached !== undefined) return cached;
  budget.nodes--;
  memo.set(key, null);
  for (const move of legalMoves(pos)) {
    const child = pos.clone();
    child.play(move);
    const uci = makeUci(move);
    if (child.isCheckmate()) {
      memo.set(key, [uci]);
      return [uci];
    }
    if (plies < 3 || child.isStalemate() || child.isInsufficientMaterial()) continue;
    const replies = legalMoves(child);
    if (replies.length === 0) continue;
    let allMated = true;
    let worst: string[] | null = null;
    for (const reply of replies) {
      const grand = child.clone();
      grand.play(reply);
      const line = mateLine(grand, plies - 2, budget, memo);
      if (!line) {
        allMated = false;
        break;
      }
      if (!worst || line.length + 1 > worst.length) {
        worst = [makeUci(reply), ...line];
      }
    }
    if (allMated && worst) {
      const line = [uci, ...worst];
      memo.set(key, line);
      return line;
    }
  }
  return null;
}

/**
 * A forced-mate line from the winning position, shortest practical depth.
 * Returns null when there is no mate in range or the search budget runs out.
 */
export function findMateLine(fen: string, maxPlies = MATE_MAX_PLIES): string[] | null {
  const [pos] = positionFromFen(fen);
  if (!pos) return null;
  return mateLine(pos, maxPlies, { nodes: MATE_NODE_BUDGET }, new Map());
}

/** Cheap defensive reply when no engine is available. */
export function pickDefenderMove(fen: string): string | null {
  const [pos] = positionFromFen(fen);
  if (!pos) return null;
  const values: Record<string, number> = {
    pawn: 1,
    knight: 3,
    bishop: 3,
    rook: 5,
    queen: 9,
  };
  let best: { uci: string; score: number } | null = null;
  for (const move of legalMoves(pos)) {
    const child = pos.clone();
    const captured = child.board.get(move.to);
    child.play(move);
    let score = captured ? (values[captured.role] ?? 0) * 10 : 0;
    if (child.isCheck()) score += 3;
    if (move.promotion) score += values[move.promotion] ?? 0;
    const uci = makeUci(move);
    if (!best || score > best.score || (score === best.score && uci < best.uci)) {
      best = { uci, score };
    }
  }
  return best?.uci ?? null;
}

export function cellToA1h8(cellId: number): string {
  const row = Math.floor(cellId / 8);
  const col = cellId % 8;
  return "abcdefgh"[col] + String(row + 1);
}
export function a1h8ToCell(square: string): number | null {
  if (square.length < 2) return null;
  const col = "abcdefgh".indexOf(square[0].toLowerCase());
  const row = Number.parseInt(square[1], 10) - 1;
  if (col < 0 || row < 0 || row > 7) return null;
  return row * 8 + col;
}

function rc(cell: number): [number, number] { return [Math.floor(cell / 8), cell % 8]; }

export function isLegalTransportMove(
  transport: TransportState["active"],
  from: number,
  to: number,
): boolean {
  if (from === to || to < 0 || to > 63) return false;
  const [fr, fc] = rc(from);
  const [tr, tc] = rc(to);
  const dr = tr - fr;
  const dc = tc - fc;
  if (transport === "horse") return (Math.abs(dr) === 2 && Math.abs(dc) === 1) || (Math.abs(dr) === 1 && Math.abs(dc) === 2);
  if (transport === "bishop") return Math.abs(dr) === Math.abs(dc) && dr !== 0;
  if (transport === "rook") return (dr === 0) !== (dc === 0);
  return false;
}

export function transportDestinations(transport: TransportState["active"], from: number): number[] {
  const out: number[] = [];
  for (let to = 0; to < 64; to++) if (isLegalTransportMove(transport, from, to)) out.push(to);
  return out;
}

export function canAffordMove(transport: TransportState): boolean {
  return transport.credits >= TRANSPORT_COST[transport.active];
}

export function consumeMove(transport: TransportState): TransportState {
  return { ...transport, credits: Math.max(0, transport.credits - TRANSPORT_COST[transport.active]) };
}

export function addCredits(transport: TransportState, amount: number): TransportState {
  return { ...transport, credits: transport.credits + Math.max(0, amount) };
}

export function sampleEvenly<T>(items: readonly T[], count: number): T[] {
  if (count >= items.length) return [...items];
  if (count <= 0) return [];
  const out: T[] = [];
  const step = items.length / count;
  for (let i = 0; i < count; i++) out.push(items[Math.floor(i * step)]);
  return out;
}

function humanizeTag(tag: string): string {
  return tag.replace(/([a-z])([A-Z])/g, "$1 $2").replace(/[_-]+/g, " ").toLowerCase();
}

function puzzleLabel(solution: string, index: number): string {
  const tags = (solution.split("|")[1] ?? "").split(/\s+/).filter(Boolean);
  if (tags.length === 0) return `Puzzle ${index + 1}`;
  return tags.slice(0, 3).map(humanizeTag).join(" · ");
}

function sparringFor(players: PathPlayer[], level: number): PathPlayer {
  const fallback: PathPlayer = { name: "Sparring Partner", date: "", rating: 800 + level * 200, style: "balanced" };
  if (players.length === 0) return fallback;
  const index = Math.round(((level - 1) / (LEVEL_COUNT - 1)) * (players.length - 1));
  return players[index];
}

function openingTasks(lines: OpeningLine[], level: number, nextId: (kind: string) => string): PathTask[] {
  const tasks: PathTask[] = [];
  const candidates = lines.map((line) => legalLine(INITIAL_FEN, line.moves)).filter((legal) => legal.length >= 2);
  for (const legal of sampleEvenly(candidates, TASK_MIX.openings)) {
    const prefix = legal.slice(0, -1);
    const san = uciLineToSan(INITIAL_FEN, legal);
    tasks.push({ id: nextId("opening"), kind: "opening", level, startFen: INITIAL_FEN, prefix, solution: legal, label: san.slice(-2).join(" "), hint: `Continue the line: ${san.slice(-2).join(" ")}` });
  }
  return tasks;
}

function playTasks(lines: OpeningLine[], level: number, nextId: (kind: string) => string): PathTask[] {
  const tasks: PathTask[] = [];
  const candidates = lines.map((line) => legalLine(INITIAL_FEN, line.moves)).filter((legal) => legal.length >= 4);
  for (const legal of sampleEvenly(candidates, 6)) {
    const san = uciLineToSan(INITIAL_FEN, legal);
    tasks.push({ id: nextId("play"), kind: "play", level, startFen: INITIAL_FEN, prefix: [], solution: legal, label: `Play: ${san.slice(0, 2).join(" ")}`, hint: "Play the opening line." });
  }
  return tasks;
}

function replayTasks(lines: OpeningLine[], level: number, nextId: (kind: string) => string): PathTask[] {
  const tasks: PathTask[] = [];
  const candidates = lines.map((line) => legalLine(INITIAL_FEN, line.moves)).filter((legal) => legal.length >= 3);
  for (const legal of sampleEvenly(candidates, 4)) {
    tasks.push({ id: nextId("replay"), kind: "replay", level, startFen: INITIAL_FEN, prefix: [], solution: legal, label: `Replay line (${legal.length} moves)`, hint: "Replay the moves in order." });
  }
  return tasks;
}

function unscrambleTasks(lines: OpeningLine[], level: number, nextId: (kind: string) => string): PathTask[] {
  const tasks: PathTask[] = [];
  const candidates = lines.map((line) => legalLine(INITIAL_FEN, line.moves)).filter((legal) => legal.length >= 4);
  for (const legal of sampleEvenly(candidates, 4)) {
    const san = uciLineToSan(INITIAL_FEN, legal);
    tasks.push({ id: nextId("unscramble"), kind: "unscramble", level, startFen: INITIAL_FEN, prefix: [], solution: legal, label: "Unscramble moves", prompt: "Put the moves in the right order.", data: [...san].sort() });
  }
  return tasks;
}

function puzzleTasks(text: string, level: number, nextId: (kind: string) => string): PathTask[] {
  const entries = parseFns(text);
  const usable: PathTask[] = [];
  for (const entry of entries) {
    const solution = solutionToUci(entry.fen, entry.solution);
    if (solution.length === 0) continue;
    usable.push({ id: nextId("tamer"), kind: "tamer", level, startFen: entry.fen, prefix: [], solution, label: puzzleLabel(entry.solution, usable.length) });
  }
  return sampleEvenly(usable, TASK_MIX.puzzles);
}

function endingTasks(text: string, level: number, nextId: (kind: string) => string): PathTask[] {
  const entries = parseFns(text).filter((entry) => positionFromFen(entry.fen)[0]);
  const tasks: PathTask[] = [];
  for (const entry of sampleEvenly(entries, TASK_MIX.endings)) {
    const solution = findMateLine(entry.fen);
    tasks.push({ id: nextId("ending"), kind: "ending", level, startFen: entry.fen, prefix: [], solution: solution ?? [], label: entry.label || `Endgame ${tasks.length + 1}`, hint: solution ? `Try ${solution[0]}` : "Look for checks and forcing moves." });
  }
  return tasks;
}

function coordinatesTasks(level: number, nextId: (kind: string) => string): PathTask[] {
  const squares = ["e4","d4","c5","f5","g6","b3","a7","h2","c1","f8"];
  return sampleEvenly(squares, 4).map((sq) => ({ id: nextId("coordinates"), kind: "coordinates" as const, level, startFen: INITIAL_FEN, prefix: [], solution: [sq], label: `Find ${sq.toUpperCase()}`, prompt: `Click square ${sq.toUpperCase()}.`, data: [sq] }));
}
function writingTasks(lines: OpeningLine[], level: number, nextId: (kind: string) => string): PathTask[] {
  const tasks: PathTask[] = [];
  const candidates = lines.map((line) => legalLine(INITIAL_FEN, line.moves)).filter((legal) => legal.length >= 4);
  for (const legal of sampleEvenly(candidates, 4)) {
    const san = uciLineToSan(INITIAL_FEN, legal);
    tasks.push({ id: nextId("writing"), kind: "writing", level, startFen: INITIAL_FEN, prefix: [], solution: legal, label: "Write the moves", prompt: "Replay the line from memory.", data: san });
  }
  return tasks;
}
function lightsTasks(level: number, nextId: (kind: string) => string): PathTask[] {
  const patterns = [["e4","d5","c6","f3"],["a1","h1","a8","h8"],["d4","e4","d5","e5"],["b2","g2","b7","g7"]];
  return sampleEvenly(patterns, 4).map((p, i) => ({ id: nextId("lights"), kind: "lights" as const, level, startFen: INITIAL_FEN, prefix: [], solution: p, label: `Turn on lights ${i+1}`, prompt: "Visit all target squares with a knight.", data: p }));
}
function miniatureTasks(lines: OpeningLine[], level: number, nextId: (kind: string) => string): PathTask[] {
  const tasks: PathTask[] = [];
  const candidates = lines.map((line) => legalLine(INITIAL_FEN, line.moves)).filter((legal) => legal.length >= 6);
  for (const legal of sampleEvenly(candidates, 6)) {
    const san = uciLineToSan(INITIAL_FEN, legal);
    tasks.push({ id: nextId("miniature"), kind: "miniature", level, startFen: INITIAL_FEN, prefix: [], solution: legal, label: `Miniature: ${san[0] ?? ""}`, hint: "Play through the miniature." });
  }
  return tasks;
}

function buildLevelBoard(level: number, tasks: PathTask[]): PathLevel {
  const exits = { white: 4, black: 60 }; // e1, e8
  const cells: CellState[] = Array.from({ length: 64 }, (_, cellId) => ({ cellId, task: null, status: "pending" }));
  // mark exits
  for (const exitCell of [exits.white, exits.black]) {
    cells[exitCell] = { cellId: exitCell, task: { id: `${level}-exit-${exitCell}`, kind: "exit", level, startFen: INITIAL_FEN, prefix: [], solution: [], label: exitCell === exits.white ? "White exit" : "Black exit" }, status: "open" };
  }
  const available = cells.map((c) => c.cellId).filter((id) => id !== exits.white && id !== exits.black);
  // shuffle deterministically by level
  const ordered = [...available].sort((a, b) => ((a * 17 + level * 13) % 64) - ((b * 17 + level * 13) % 64));
  for (let i = 0; i < ordered.length && i < tasks.length; i++) {
    const cellId = ordered[i];
    cells[cellId] = { cellId, task: tasks[i], status: "pending" };
  }
  // open start cell (d1 = 3) and its neighbors for first move
  const start = 3;
  if (cells[start] && cells[start].task) cells[start].status = "open";
  // open a few initial cells so player can move
  for (const id of [1,2,3,5,6,8,9,10,11,12]) { if (cells[id]?.task && cells[id].status === "pending") cells[id].status = "open"; }
  return { number: level, name: LEVEL_NAMES[level - 1], icon: LEVEL_ICONS[level - 1], sparring: { name: "Sparring Partner", date: "", rating: 800 + level * 200, style: "balanced" }, tasks, cells, exits };
}

/** Builds all six levels from already-loaded native file contents. */
export function buildCampaign(source: PathSource): PathCampaign {
  const players = parsePlayers(source.playersJson);
  const openingLines = parseOpeningLines(source.openingsText);
  const levels: PathLevel[] = [];
  for (let number = 1; number <= LEVEL_COUNT; number++) {
    let counter = 0;
    const nextId = (kind: string) => `${number}-${kind}-${counter++}`;
    const levelOpenings = openingLines.filter((line) => line.level === number);
    const tasks = [
      ...openingTasks(levelOpenings, number, nextId),
      ...playTasks(levelOpenings, number, nextId),
      ...replayTasks(levelOpenings, number, nextId),
      ...unscrambleTasks(levelOpenings, number, nextId),
      ...puzzleTasks(source.puzzleTexts[number - 1] ?? "", number, nextId),
      ...endingTasks(source.endingTexts[number - 1] ?? "", number, nextId),
      ...miniatureTasks(levelOpenings, number, nextId),
      ...coordinatesTasks(number, nextId),
      ...writingTasks(levelOpenings, number, nextId),
      ...lightsTasks(number, nextId),
    ];
    const level = buildLevelBoard(number, tasks);
    level.sparring = sparringFor(players, number);
    levels.push(level);
  }
  return { levels };
}

// --------------------------------------------------------------------- loading

const textCache = new Map<string, Promise<string>>();
let campaignCache: Promise<PathCampaign> | null = null;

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

/** Loads and caches the campaign once per session. */
export function loadPathTo2000(): Promise<PathCampaign> {
  if (campaignCache) return campaignCache;
  const levels = Array.from({ length: LEVEL_COUNT }, (_, i) => i + 1);
  const request = Promise.all([
    fetchText(`${DATA_ROOT}/list_level_openings.txt`),
    fetchText(`${DATA_ROOT}/k30_players.json`),
    Promise.all(levels.map((n) => fetchText(`${DATA_ROOT}/puzzles/Puzzles_level_${n}.fns`))),
    Promise.all(levels.map((n) => fetchText(`${DATA_ROOT}/endings/Endings_level_${n}.fns`))),
  ]).then(([openingsText, playersJson, puzzleTexts, endingTexts]) =>
    buildCampaign({ openingsText, playersJson, puzzleTexts, endingTexts }),
  );
  campaignCache = request;
  request.catch(() => { campaignCache = null; });
  return request;
}

// -------------------------------------------------------------------- progress

export function levelCompletion(level: PathLevel, progress: PathProgress): number {
  if (level.tasks.length === 0) return 0;
  const done = level.tasks.filter((task) => progress[task.id]?.done).length;
  return Math.round((done / level.tasks.length) * 100);
}

export function isLevelUnlocked(levels: PathLevel[], progress: PathProgress, levelNumber: number): boolean {
  if (levelNumber <= 1) return true;
  const previous = levels.find((level) => level.number === levelNumber - 1);
  if (!previous) return false;
  return levelCompletion(previous, progress) >= UNLOCK_THRESHOLD;
}

export function recordAttempt(progress: PathProgress, taskId: string, correct: boolean, errors: number): PathProgress {
  const previous = progress[taskId] ?? { done: false, attempts: 0, best: 0 };
  const score = correct ? Math.max(0, 100 - errors * 20) : 0;
  return { ...progress, [taskId]: { done: previous.done || correct, attempts: previous.attempts + 1, best: Math.max(previous.best, score) } };
}

export function nextUnfinishedTask(level: PathLevel, progress: PathProgress): PathTask | null {
  return level.tasks.find((task) => !progress[task.id]?.done) ?? null;
}

export function completionFromProgress(progress: PathProgress, levelNumber: number): number {
  const prefix = `${levelNumber}-`;
  const done = Object.entries(progress).filter(([id, value]) => id.startsWith(prefix) && value.done).length;
  return Math.min(100, Math.round((done / PLANNED_TASKS_PER_LEVEL) * 100));
}

export function campaignCompletion(levels: PathLevel[], progress: PathProgress): number {
  const total = levels.reduce((sum, level) => sum + level.tasks.length, 0);
  if (total === 0) return 0;
  const done = levels.reduce((sum, level) => sum + level.tasks.filter((task) => progress[task.id]?.done).length, 0);
  return Math.round((done / total) * 100);
}

export function taskIcon(task: PathTask): string {
  if (task.kind === "opening" || task.kind === "unscramble") return TASK_ICONS.unscramble;
  if (task.kind === "ending") return TASK_ICONS.ending;
  if (task.kind === "tamer" || task.kind === "puzzle" || task.kind === "lights") return TASK_ICONS.lights;
  if (task.kind === "miniature") return TASK_ICONS.miniature;
  if (task.kind === "play") return TASK_ICONS.play;
  if (task.kind === "replay") return TASK_ICONS.replay;
  if (task.kind === "coordinates") return TASK_ICONS.coordinates;
  if (task.kind === "writing") return TASK_ICONS.writing;
  return TASK_ICONS.puzzle;
}

export function levelTaskCount(level: PathLevel): number { return level.tasks.length; }
