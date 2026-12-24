/**
 * Reader for `.xgm` grandmaster game collections.
 *
 * Each line is `xpv|event|opponent|date|opening|result|color`, where `xpv` is
 * the compressed principal variation: two characters per move (from/to square
 * as `index + 58`) and an optional `2`-`5` character for queen/rook/bishop/
 * knight promotion.
 */

const SQUARE_BASE = 58;
const FILES = "abcdefgh";
const PROMOTION_ROLES: Record<string, string> = {
  "2": "q",
  "3": "r",
  "4": "b",
  "5": "n",
};

export type GmSide = "white" | "black";

export interface GmGame {
  /** Compressed principal variation exactly as stored. */
  xpv: string;
  event: string;
  opponent: string;
  date: string;
  opening: string;
  result: string;
  /** Raw colour field, usually `W` or `B`. */
  color: string;
  /** Coordinate moves (`e2e4`, `e7e8q`). Empty only when decoding failed. */
  moves: string[];
}

function squareName(index: number): string {
  return `${FILES[index % 8]}${Math.floor(index / 8) + 1}`;
}

/**
 * Expands a compressed principal variation into coordinate moves.
 * Returns null when the line cannot be decoded.
 */
export function decodeXpv(xpv: string): string[] | null {
  const moves: string[] = [];
  let i = 0;
  while (i < xpv.length) {
    const from = xpv.charCodeAt(i);
    if (from < SQUARE_BASE || from > SQUARE_BASE + 63) return null;
    if (i + 1 >= xpv.length) return null;
    const to = xpv.charCodeAt(i + 1);
    if (to < SQUARE_BASE || to > SQUARE_BASE + 63) return null;

    let move = squareName(from - SQUARE_BASE) + squareName(to - SQUARE_BASE);
    i += 2;

    const promotion = xpv[i];
    if (promotion && promotion < ":") {
      const role = PROMOTION_ROLES[promotion];
      if (!role) return null;
      move += role;
      i++;
    }
    moves.push(move);
  }
  return moves;
}

/** Parses one collection line, or returns null when it is malformed. */
export function parseXgmLine(line: string): GmGame | null {
  const trimmed = line.trim();
  if (!trimmed) return null;

  const parts = trimmed.split("|");
  if (parts.length !== 7) return null;

  const [xpv, event, opponent, date, opening, result, color] = parts;
  const moves = decodeXpv(xpv);
  if (!moves || moves.length === 0) return null;

  return { xpv, event, opponent, date, opening, result, color, moves };
}

/** Parses a whole collection, skipping lines that cannot be decoded. */
export function parseXgm(text: string): GmGame[] {
  const games: GmGame[] = [];
  for (const line of text.split(/\r?\n/)) {
    const game = parseXgmLine(line);
    if (game) games.push(game);
  }
  return games;
}

/** Collection files are stored with a capitalised first letter. */
export function gmCollectionFileName(gm: string): string {
  return `${gm.charAt(0).toUpperCase()}${gm.slice(1)}.xgm`;
}

/** Frontend asset URL for a bundled collection. */
export function gmAssetUrl(fileName: string): string {
  return `/training/gm/${encodeURIComponent(fileName)}`;
}

export interface GmCollection {
  gm: string;
  name: string;
}

/**
 * Merges downloaded and bundled collections. Names are matched
 * case-insensitively and a downloaded collection wins over a bundled one.
 */
export function mergeGmCollections<T extends GmCollection>(downloaded: T[], bundled: T[]): T[] {
  const merged = new Map<string, T>();
  for (const entry of bundled) merged.set(entry.gm.trim().toLowerCase(), entry);
  for (const entry of downloaded) merged.set(entry.gm.trim().toLowerCase(), entry);
  return [...merged.values()].sort((a, b) => a.name.localeCompare(b.name));
}

/** Loads every game of one grandmaster through an injected text reader. */
export async function loadGmGames(
  gm: string,
  readText: (fileName: string) => Promise<string | null | undefined>,
): Promise<GmGame[]> {
  const text = await readText(gmCollectionFileName(gm));
  return text ? parseXgm(text) : [];
}

/** Games where the grandmaster had the given colour. */
export function filterGamesBySide(games: GmGame[], side: GmSide): GmGame[] {
  const marker = side === "white" ? "W" : "B";
  return games.filter((game) => game.color.toUpperCase().includes(marker));
}

/** Games whose move sequence starts with the played moves. */
export function gamesMatchingMoves(games: GmGame[], moves: string[]): GmGame[] {
  return games.filter((game) => moves.every((move, ply) => game.moves[ply] === move));
}

export interface MoveFrequency {
  move: string;
  count: number;
  total: number;
}

/** Next-move counts at a ply, most common first. */
export function moveFrequency(games: GmGame[], ply: number): MoveFrequency[] {
  const counts = new Map<string, number>();
  let total = 0;
  for (const game of games) {
    const move = game.moves[ply];
    if (!move) continue;
    counts.set(move, (counts.get(move) ?? 0) + 1);
    total++;
  }
  return [...counts.entries()]
    .map(([move, count]) => ({ move, count, total }))
    .sort((a, b) => b.count - a.count || a.move.localeCompare(b.move));
}

/** The grandmaster's most common reply at a ply, if any game reaches it. */
export function mostCommonMove(games: GmGame[], ply: number): string | null {
  return moveFrequency(games, ply)[0]?.move ?? null;
}

/** A random GM move at a ply, weighted by how often it appears in the games. */
export function randomMove(
  games: GmGame[],
  ply: number,
  rng: () => number = Math.random,
): string | null {
  const options = games.map((game) => game.moves[ply]).filter((move): move is string => Boolean(move));
  if (options.length === 0) return null;
  return options[Math.min(options.length - 1, Math.floor(rng() * options.length))];
}
