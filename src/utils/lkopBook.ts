/**
 * Reader for Lucas Chess' `openings.lkop` opening book.
 *
 * Each line is `name|a1h8 moves|pgn|eco|basic|fenm2|children|parent|line fenm2`.
 * The moves are coordinate notation from the initial position, so the file is
 * converted into ordinary Polyglot entries: the opening explorer then reads it
 * with the same code as the `.bin` books, and a move's weight is how many lines
 * play it.
 */

import { Chess, parseUci } from "chessops";
import { encodePolyglotMove, polyglotKey, type PolyglotEntry } from "./polyglot";

export const LKOP_BOOK_ID = "lucas-openings";
export const LKOP_BOOK_PATH = "/training/library/Openings/openings.lkop";

/** Converts `openings.lkop` text into Polyglot entries. */
export function parseLkop(text: string): PolyglotEntry[] {
  const start = Chess.default();
  const merged = new Map<string, PolyglotEntry>();

  for (const line of text.split(/\r?\n/)) {
    const moves = line.split("|")[1]?.trim().split(/\s+/).filter(Boolean);
    if (!moves?.length) continue;

    const pos = start.clone();
    for (const uci of moves) {
      const move = parseUci(uci);
      if (!move || !pos.isLegal(move)) break;

      const key = polyglotKey(pos);
      const raw = encodePolyglotMove(pos, move);
      const id = `${key}:${raw}`;
      const entry = merged.get(id);
      if (entry) entry.weight += 1;
      else merged.set(id, { key, move: raw, weight: 1, learn: 0 });

      pos.play(move);
    }
  }

  return [...merged.values()];
}

/** Fetches and parses the bundled `.lkop` book. */
export async function loadLkopBook(url: string): Promise<PolyglotEntry[]> {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`Failed to load ${url}: ${response.status}`);
  return parseLkop(await response.text());
}
