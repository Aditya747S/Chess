/**
 * Bundled Polyglot opening books shipped in `public/training/library/Openings`.
 *
 * Every book is fetched on demand and parsed once; later lookups reuse the
 * parsed entries. The pure helpers below turn a book into the moves available
 * in one position, ready for the opening explorer.
 */

import type { Chess, NormalMove } from "chessops";
import { makeSan } from "chessops/san";
import { LKOP_BOOK_ID, LKOP_BOOK_PATH, loadLkopBook } from "./lkopBook";
import { decodePolyglotMove, polyglotKey, readPolyglotBook, type PolyglotEntry } from "./polyglot";

export const POLYGLOT_BOOK_ROOT = "/training/library/Openings";

export interface BundledBook {
  id: string;
  label: string;
  /** Public URL of the `.bin` file. */
  path: string;
}

function bundled(folder: string, names: string[]): BundledBook[] {
  return names.map((name) => ({
    id: `${folder.toLowerCase()}/${name.toLowerCase()}`,
    label: `${name} (${folder})`,
    path: `${POLYGLOT_BOOK_ROOT}/${folder}/${name}.bin`,
  }));
}

export const BUNDLED_BOOKS: BundledBook[] = [
  { id: "gmopenings", label: "GM openings", path: `${POLYGLOT_BOOK_ROOT}/GMopenings.bin` },
  { id: "fics15", label: "FICS 2015", path: `${POLYGLOT_BOOK_ROOT}/fics15.bin` },
  { id: "irina", label: "Irina", path: `${POLYGLOT_BOOK_ROOT}/irina.bin` },
  ...bundled("Extras", [
    "Ag2000",
    "Ch2100",
    "Ch2250",
    "Da1550",
    "Ga1900",
    "Ia2660",
    "Jack1918",
    "Javi6351",
    "Kk2440",
    "Mo2180",
    "Ob2600",
    "Pc1800",
    "Pe1600",
    "Pj1450",
    "Qs1450",
    "Ro1600",
    "Tca",
    "We1700",
    "Zv2300",
    "axel1950",
    "ceme1920",
    "clon2180",
  ]),
  ...bundled("Players", [
    "alekhine",
    "anand",
    "botvinnik",
    "capablanca",
    "carlsen",
    "euwe",
    "fischer",
    "karpov",
    "kasparov",
    "kramnik",
    "lasker",
    "petrosian",
    "smyslov",
    "spassky",
    "steinitz",
    "tal",
  ]),
  // Lucas' text book is converted to Polyglot entries on load (see lkopBook).
  { id: LKOP_BOOK_ID, label: "Lucas openings", path: LKOP_BOOK_PATH },
];

export const DEFAULT_BUNDLED_BOOK_ID = "gmopenings";

export function bundledBookById(id: string): BundledBook | undefined {
  return BUNDLED_BOOKS.find((book) => book.id === id);
}

const cache = new Map<string, Promise<PolyglotEntry[]>>();

/** Fetch and parse a bundled book, caching the result per book id. */
export function loadBundledBook(id: string): Promise<PolyglotEntry[]> {
  const cached = cache.get(id);
  if (cached) return cached;
  const book = bundledBookById(id);
  if (!book) return Promise.reject(new Error(`Unknown bundled book: ${id}`));
  const promise =
    id === LKOP_BOOK_ID
      ? loadLkopBook(book.path)
      : fetch(book.path)
          .then((response) => {
            if (!response.ok) throw new Error(`Failed to load ${book.path}: ${response.status}`);
            return response.arrayBuffer();
          })
          .then((buffer) => readPolyglotBook(buffer));
  cache.set(id, promise);
  // A failed fetch is not cached, so selecting the book again retries.
  promise.catch(() => cache.delete(id));
  return promise;
}

export interface BookMove {
  move: NormalMove;
  san: string;
  weight: number;
  /** Share of the position's total book weight, 0-100. */
  percent: number;
}

/**
 * The moves a book has for `pos`, merged by move and sorted by weight.
 * Entries for other positions and illegal moves are ignored.
 */
export function bookMovesForPosition(pos: Chess, entries: PolyglotEntry[]): BookMove[] {
  const key = polyglotKey(pos);
  const merged = new Map<string, { move: NormalMove; san: string; weight: number }>();

  for (const entry of entries) {
    if (entry.key !== key) continue;
    const move = decodePolyglotMove(pos, entry.move);
    if (!move || !pos.isLegal(move)) continue;
    const id = `${move.from}:${move.to}:${move.promotion ?? ""}`;
    const current = merged.get(id);
    if (current) {
      current.weight += entry.weight;
    } else {
      merged.set(id, { move, san: makeSan(pos, move), weight: entry.weight });
    }
  }

  const total = [...merged.values()].reduce((sum, move) => sum + move.weight, 0);
  return [...merged.values()]
    .map((move) => ({
      ...move,
      percent: total > 0 ? (move.weight / total) * 100 : 0,
    }))
    .sort((a, b) => b.weight - a.weight || a.san.localeCompare(b.san));
}
