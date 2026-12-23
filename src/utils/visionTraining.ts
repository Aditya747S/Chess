/**
 * Pure logic for the Board Vision drills: square picking, knight BFS,
 * move-target lists, glance questions and typed-move validation.
 * The UI lives in components/workbench/VisionTrainingModal.
 */
import { Chess, type Color, makeUci, type Move, parseSquare, parseUci, type Role } from "chessops";
import { makeFen } from "chessops/fen";
import { makeSan, parseSan } from "chessops/san";
import { positionFromFen } from "@/utils/chessops";
import { normalizeFen } from "@/utils/trainingFormats";
import {
  describeMove,
  getAttackCount,
  getThreatenedSquares,
  listAllLegalMoves,
} from "@/utils/coach";

export const FILES = ["a", "b", "c", "d", "e", "f", "g", "h"] as const;
export const ALL_SQUARES = FILES.flatMap((file) =>
  [1, 2, 3, 4, 5, 6, 7, 8].map((rank) => `${file}${rank}`),
);
export const EMPTY_BOARD_FEN = "8/8/8/8/8/8/8/8 w - - 0 1";
export const COORDINATE_ROUND_SECONDS = 30;

export type VisionDrillId =
  | "coordinates"
  | "findMoves"
  | "knight"
  | "glance"
  | "between"
  | "memory"
  | "recall";

function pick<T>(items: readonly T[], rng: () => number): T {
  return items[Math.floor(rng() * items.length)];
}

function shuffle<T>(items: readonly T[], rng: () => number): T[] {
  const out = [...items];
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(rng() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

export function formatClock(totalSeconds: number, countUp = false): string {
  const seconds = Math.max(0, Math.floor(totalSeconds));
  const minutes = Math.floor(seconds / 60);
  const rest = seconds % 60;
  const clock = `${minutes}:${String(rest).padStart(2, "0")}`;
  return countUp ? `+${clock}` : clock;
}

// ---------------------------------------------------------------- coordinates

export function randomSquare(rng: () => number): string {
  return pick(ALL_SQUARES, rng);
}

/** a1 is dark, and colours alternate on every file and rank step. */
export function squareColor(square: string): "light" | "dark" {
  const file = square.charCodeAt(0) - 97;
  const rank = square.charCodeAt(1) - 49;
  return (file + rank) % 2 === 0 ? "dark" : "light";
}

// ---------------------------------------------------------------------- knight

const KNIGHT_OFFSETS = [
  [1, 2],
  [2, 1],
  [2, -1],
  [1, -2],
  [-1, -2],
  [-2, -1],
  [-2, 1],
  [-1, 2],
] as const;

export function knightMoves(square: string): string[] {
  const file = square.charCodeAt(0) - 97;
  const rank = square.charCodeAt(1) - 49;
  return KNIGHT_OFFSETS.map(([df, dr]) => [file + df, rank + dr] as const)
    .filter(([f, r]) => f >= 0 && f <= 7 && r >= 0 && r <= 7)
    .map(([f, r]) => `${FILES[f]}${r + 1}`);
}

/** Shortest path from `from` to `to`, inclusive; empty when impossible. */
export function knightPath(from: string, to: string): string[] {
  if (from === to) return [from];
  const previous = new Map<string, string>();
  const queue = [from];
  const seen = new Set([from]);
  while (queue.length > 0) {
    const current = queue.shift()!;
    for (const next of knightMoves(current)) {
      if (seen.has(next)) continue;
      seen.add(next);
      previous.set(next, current);
      if (next === to) {
        const path = [to];
        let step = to;
        while (step !== from) {
          step = previous.get(step)!;
          path.unshift(step);
        }
        return path;
      }
      queue.push(next);
    }
  }
  return [];
}

export function knightDistance(from: string, to: string): number {
  const path = knightPath(from, to);
  return path.length === 0 ? Infinity : path.length - 1;
}

/** Next square on a shortest knight route, for the hint arrow. */
export function knightHint(from: string, to: string): string | null {
  const path = knightPath(from, to);
  return path.length > 1 ? path[1] : null;
}

export interface KnightRound {
  start: string;
  targets: string[];
}

export function makeKnightRound(rng: () => number, targetCount = 3): KnightRound {
  const start = randomSquare(rng);
  const targets: string[] = [];
  let square = start;
  while (targets.length < targetCount) {
    const far = ALL_SQUARES.filter((sq) => sq !== square && knightDistance(square, sq) >= 2);
    const target = pick(far.length > 0 ? far : ALL_SQUARES.filter((sq) => sq !== square), rng);
    targets.push(target);
    square = target;
  }
  return { start, targets };
}

export function knightRoundMinimum(round: KnightRound): number {
  let total = 0;
  let square = round.start;
  for (const target of round.targets) {
    total += knightDistance(square, target);
    square = target;
  }
  return total;
}

/** Builds a placement FEN from square → piece letter, e.g. { e4: "N" }. */
export function fenFromPieces(pieces: Record<string, string>): string {
  const ranks: string[] = [];
  for (let rank = 8; rank >= 1; rank--) {
    let out = "";
    let empty = 0;
    for (const file of FILES) {
      const piece = pieces[`${file}${rank}`];
      if (!piece) {
        empty += 1;
        continue;
      }
      if (empty > 0) {
        out += String(empty);
        empty = 0;
      }
      out += piece;
    }
    if (empty > 0) out += String(empty);
    ranks.push(out || "8");
  }
  return `${ranks.join("/")} w - - 0 1`;
}

/** Placement only: square → piece letter, as used by the memory drill. */
export function piecesFromFen(fen: string): Record<string, string> {
  const pieces: Record<string, string> = {};
  const ranks = (fen.trim().split(/\s+/)[0] ?? "").split("/");
  if (ranks.length !== 8) return pieces;
  ranks.forEach((row, index) => {
    const rank = 8 - index;
    let file = 0;
    for (const ch of row) {
      if (/[1-8]/.test(ch)) file += Number(ch);
      else if (/[rnbqkpRNBQKP]/.test(ch)) {
        if (file < 8) pieces[`${FILES[file]}${rank}`] = ch;
        file += 1;
      }
    }
  });
  return pieces;
}

export interface PlacementCheck {
  correct: string[];
  wrong: string[];
}

/** Compares a rebuilt placement with the target FEN; missing and extra squares are wrong. */
export function checkPlacement(targetFen: string, placed: Record<string, string>): PlacementCheck {
  const target = piecesFromFen(targetFen);
  const correct: string[] = [];
  const wrong: string[] = [];
  for (const square of new Set([...Object.keys(target), ...Object.keys(placed)])) {
    if (target[square] && target[square] === placed[square]) correct.push(square);
    else wrong.push(square);
  }
  return { correct, wrong };
}

/** A few seconds to take the position in, longer for busier boards. */
export function memoryDisplaySeconds(pieceCount: number): number {
  return Math.min(10, Math.max(3, Math.round(2 + pieceCount * 0.3)));
}

// ------------------------------------------------------------------ find moves

export interface MoveTarget {
  key: string;
  san: string;
  from: string;
  to: string;
}

export const FIND_MOVES_POSITIONS = [
  "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
  "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  "6k1/5ppp/8/8/8/8/5PPP/6K1 w - - 0 1",
  "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
];

export function pickFindMovesPosition(rng: () => number): string {
  return pick(FIND_MOVES_POSITIONS, rng);
}

/** Every legal move as a stable from-to key plus its SAN, for the drill. */
export function listMoveTargets(fen: string): MoveTarget[] {
  const [pos] = positionFromFen(fen);
  if (!pos) return [];
  const seen = new Set<string>();
  const targets: MoveTarget[] = [];
  for (const move of listAllLegalMoves(pos)) {
    const desc = describeMove(pos, move);
    const key = desc.from === desc.to ? desc.uci : `${desc.from}${desc.to}`;
    if (seen.has(key)) continue;
    seen.add(key);
    targets.push({ key, san: desc.san, from: desc.from, to: desc.to });
  }
  return targets;
}

export function remainingTargets(targets: MoveTarget[], found: Iterable<string>): MoveTarget[] {
  const done = new Set(found);
  return targets.filter((target) => !done.has(target.key));
}

export function sideToMove(fen: string): Color {
  return fen.trim().split(/\s+/)[1] === "b" ? "black" : "white";
}

// -------------------------------------------------------------- board at a glance

export type GlanceQuestion =
  | { kind: "color"; square: string; answer: "light" | "dark" }
  | { kind: "attacked"; square: string; by: Color; answer: boolean }
  | { kind: "defended"; square: string; role: Role; answer: boolean };

export const GLANCE_POSITIONS = [
  "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
  "6k1/5ppp/8/8/8/8/5PPP/6K1 w - - 0 1",
  "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
];

export function pickGlancePosition(rng: () => number): string {
  return pick(GLANCE_POSITIONS, rng);
}

export function countPieces(fen: string): number {
  const placement = fen.trim().split(/\s+/)[0] ?? "";
  return [...placement].filter((ch) => /[a-zA-Z]/.test(ch)).length;
}

/** More pieces need a little longer to take in, clamped so the drill stays brisk. */
export function glanceDisplaySeconds(pieceCount: number): number {
  return Math.min(8, Math.max(2, Math.round(2 + pieceCount * 0.15)));
}

export function buildGlanceQuestions(fen: string, rng: () => number, count = 4): GlanceQuestion[] {
  const [pos] = positionFromFen(fen);
  if (!pos) return [];
  const threatened = getThreatenedSquares(fen);
  const questions: GlanceQuestion[] = [];

  for (const square of shuffle(ALL_SQUARES, rng)) {
    if (questions.length >= count) break;
    const sq = parseSquare(square);
    const piece = sq === undefined ? undefined : pos.board.get(sq);
    const kinds: GlanceQuestion["kind"][] = ["color", "attacked"];
    if (piece && piece.role !== "king") kinds.push("defended");
    const kind = pick(kinds, rng);

    if (kind === "color") {
      questions.push({ kind, square, answer: squareColor(square) });
    } else if (kind === "attacked") {
      const by: Color = rng() < 0.5 ? "white" : "black";
      const answer = sq !== undefined && getAttackCount(fen, sq, by) > 0;
      questions.push({ kind, square, by, answer });
    } else if (piece && sq !== undefined) {
      const info = threatened.find((item) => item.square === square);
      const defenders = info ? info.defenders : getAttackCount(fen, sq, piece.color);
      questions.push({ kind, square, role: piece.role, answer: defenders > 0 });
    }
  }
  return questions;
}

export function glanceAnswerIsCorrect(question: GlanceQuestion, answer: string | boolean): boolean {
  if (question.kind === "color") return answer === question.answer;
  return Boolean(answer) === question.answer;
}

// ---------------------------------------------------------- moves between positions

export const BETWEEN_START_FEN =
  "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4";

export interface MoveSequencePuzzle {
  startFen: string;
  targetFen: string;
  solution: string[];
}

/** Plays a random legal line so the target is always reachable from the start. */
export function makeMoveSequence(
  startFen: string,
  rng: () => number,
  plies = 3,
): MoveSequencePuzzle | null {
  const [pos] = positionFromFen(startFen);
  if (!pos) return null;
  const current = pos.clone();
  const solution: string[] = [];
  for (let i = 0; i < plies; i++) {
    const moves = listAllLegalMoves(current);
    if (moves.length === 0) break;
    const move = pick(moves, rng);
    solution.push(makeUci(move));
    current.play(move);
  }
  if (solution.length === 0) return null;
  return { startFen, targetFen: makeFen(current.toSetup()), solution };
}

export interface AppliedMove {
  fen: string;
  san: string;
  uci: string;
}

/** Accepts SAN ("Nf3"), UCI ("g1f3") or spaced/dashed squares ("g1 f3"). */
export function applyMoveInput(fen: string, input: string): AppliedMove | null {
  const [pos] = positionFromFen(fen);
  const text = input.trim();
  if (!pos || !text) return null;

  let move: Move | null = parseSan(pos, text) ?? null;
  if (!move) {
    const compact = text.replace(/[\s-]+/g, "");
    const parsed = parseUci(compact);
    if (parsed && pos.isLegal(parsed)) move = parsed;
    // A promotion typed without its piece letter defaults to a queen.
    if (!move && /^[a-h][1-8][a-h][1-8]$/.test(compact)) {
      const withQueen = parseUci(`${compact}q`);
      if (withQueen && pos.isLegal(withQueen)) move = withQueen;
    }
  }
  if (!move || !pos.isLegal(move)) return null;

  const san = makeSan(pos, move);
  const uci = makeUci(move);
  pos.play(move);
  return { fen: makeFen(pos.toSetup()), san, uci };
}

/** Placement + side to move: counters and en-passant bookkeeping do not matter. */
export function samePosition(a: string, b: string): boolean {
  const key = (fen: string) => fen.trim().split(/\s+/).slice(0, 2).join(" ");
  return key(a) === key(b);
}

// ------------------------------------------------------------ bundled collections

export interface GlancePositionEntry {
  label: string;
  fens: string[];
}

export interface GameRecord {
  headers: Record<string, string>;
  moves: string[];
}

export interface GameWindow {
  startFen: string;
  targetFen: string;
  moves: string[];
}

const UCI_TOKEN = /^[a-h][1-8][a-h][1-8][qrbn]?$/;

/** Cheap structural FEN check: eight ranks that each add up to eight squares. */
export function isFenLike(fen: string): boolean {
  const placement = fen.trim().split(/\s+/)[0];
  if (!placement) return false;
  const ranks = placement.split("/");
  if (ranks.length !== 8) return false;
  return ranks.every((rank) => {
    let total = 0;
    for (const ch of rank) {
      if (/[1-8]/.test(ch)) total += Number(ch);
      else if (/[rnbqkpRNBQKP]/.test(ch)) total += 1;
      else return false;
    }
    return total === 8;
  });
}

function readQuoted(text: string, start: number): { value: string; end: number } | null {
  const quote = text[start];
  if (quote !== "'" && quote !== '"') return null;
  let value = "";
  let i = start + 1;
  while (i < text.length) {
    const ch = text[i];
    if (ch === "\\" && i + 1 < text.length) {
      value += text[i + 1];
      i += 2;
      continue;
    }
    if (ch === quote) return { value, end: i + 1 };
    value += ch;
    i += 1;
  }
  return null;
}

/** Reads the Python-style nested FEN lists from the .dkv collection. */
export function parseFindAllMovesDkv(text: string): string[][] {
  const levels: string[][] = [];
  let i = 0;
  const skip = () => {
    while (i < text.length && /\s/.test(text[i])) i += 1;
  };

  skip();
  if (text[i] !== "[") return levels;
  i += 1;

  while (i < text.length) {
    skip();
    if (text[i] === "]") break;
    if (text[i] === ",") {
      i += 1;
      continue;
    }
    if (text[i] !== "[") {
      i += 1;
      continue;
    }
    i += 1;
    const level: string[] = [];
    while (i < text.length) {
      skip();
      if (text[i] === "]") {
        i += 1;
        break;
      }
      if (text[i] === ",") {
        i += 1;
        continue;
      }
      const entry = readQuoted(text, i);
      if (!entry) {
        i += 1;
        continue;
      }
      i = entry.end;
      const fen = entry.value.trim();
      if (isFenLike(fen)) level.push(normalizeFen(fen));
    }
    if (level.length > 0) levels.push(level);
  }
  return levels;
}

/** Reads `label|fen|fen|...` lines from the .vis collection. */
export function parseBoardAtAGlanceVis(text: string): GlancePositionEntry[] {
  const entries: GlancePositionEntry[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#") || line.startsWith(";") || line.startsWith("//")) continue;
    const [labelPart, ...fenParts] = line.split("|");
    const label = labelPart.trim();
    const fens = fenParts
      .map((part) => part.trim())
      .filter((part) => isFenLike(part))
      .map((part) => normalizeFen(part));
    if (label && fens.length > 0) entries.push({ label, fens });
  }
  return entries;
}

/** Reads `Header name value|...||uci moves||number` records from the .mfn collection. */
export function parseGamesMfn(text: string): GameRecord[] {
  const games: GameRecord[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line) continue;
    const parts = line.split("||");
    if (parts.length < 2) continue;

    const headers: Record<string, string> = {};
    for (const field of parts[0].split("|")) {
      const trimmed = field.trim();
      const space = trimmed.indexOf(" ");
      if (space <= 0) continue;
      headers[trimmed.slice(0, space)] = trimmed.slice(space + 1).trim();
    }

    const moves = parts[1].trim().split(/\s+/).filter(Boolean);
    if (Object.keys(headers).length === 0 || moves.length === 0) continue;
    if (!moves.every((move) => UCI_TOKEN.test(move))) continue;
    games.push({ headers, moves });
  }
  return games;
}

/** Replays `plies` moves from a random point in the game, in UCI. */
export function pickGameWindow(
  game: Pick<GameRecord, "moves">,
  rng: () => number,
  plies = 10,
): GameWindow | null {
  const { moves } = game;
  if (moves.length < plies) return null;
  const start = Math.floor(rng() * (moves.length - plies + 1));
  const pos = Chess.default();
  for (let i = 0; i < start; i++) {
    const move = parseUci(moves[i]);
    if (!move || !pos.isLegal(move)) return null;
    pos.play(move);
  }
  const startFen = makeFen(pos.toSetup());
  const windowMoves: string[] = [];
  for (let i = start; i < start + plies; i++) {
    const move = parseUci(moves[i]);
    if (!move || !pos.isLegal(move)) return null;
    windowMoves.push(moves[i]);
    pos.play(move);
  }
  return { startFen, targetFen: makeFen(pos.toSetup()), moves: windowMoves };
}

export interface RecallStep {
  /** Position before the move. */
  fen: string;
  san: string;
  uci: string;
  fenAfter: string;
}

/** A game's first plies as positions with their SAN, for the write-down-moves drill. */
export function buildMoveRecallLine(game: Pick<GameRecord, "moves">, plies = 12): RecallStep[] {
  const pos = Chess.default();
  const steps: RecallStep[] = [];
  for (const uci of game.moves.slice(0, plies)) {
    const move = parseUci(uci);
    if (!move || !pos.isLegal(move)) break;
    const fen = makeFen(pos.toSetup());
    const san = makeSan(pos, move);
    pos.play(move);
    steps.push({ fen, san, uci, fenAfter: makeFen(pos.toSetup()) });
  }
  return steps;
}

// ------------------------------------------------------------------ best scores

export type BestScores = Partial<Record<VisionDrillId, number>>;

/** Higher is better (points found). */
export function updateBestScore(best: BestScores, drill: VisionDrillId, value: number): BestScores {
  return value > (best[drill] ?? 0) ? { ...best, [drill]: value } : best;
}

/** Lower is better (seconds to solve). */
export function updateBestTime(
  best: BestScores,
  drill: VisionDrillId,
  seconds: number,
): BestScores {
  const current = best[drill];
  return current === undefined || seconds < current ? { ...best, [drill]: seconds } : best;
}
