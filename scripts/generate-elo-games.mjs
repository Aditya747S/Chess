/**
 * Converts Lucas Chess' Elo game databases into per-band JSON files.
 *
 * The SQLite databases (resources/elo/*.db) hold one real game per row:
 * LEVEL is the 100-Elo band, WHITE the human side, CABS the PGN headers and
 * MOVS the compressed move list. The app only needs the moves and the few
 * headers it shows, split by band so one band loads at a time.
 *
 * Every game is replayed with chessops before it is written, so a record the
 * app cannot play legally is never shipped.
 */

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { parseUci } from "chessops";
import { Chess } from "chessops/chess";
import { INITIAL_FEN, parseFen } from "chessops/fen";

const SOURCE_DIR = "resources/elo";
const OUTPUT_DIR = "public/training/elo";

const FLAVOURS = [
  { id: "fide", file: "FideElo.db" },
  { id: "fics", file: "FicsElo.db" },
  { id: "lichess", file: "LichessElo.db" },
];

const SQUARE_BASE = 58;
const FILES = "abcdefgh";
const PROMOTION_ROLES = { 2: "q", 3: "r", 4: "b", 5: "n" };

function squareName(index) {
  return `${FILES[index % 8]}${Math.floor(index / 8) + 1}`;
}

/** Same compressed principal variation the .xgm reader decodes. */
function decodeXpv(xpv) {
  const moves = [];
  let i = 0;
  while (i < xpv.length) {
    const from = xpv.charCodeAt(i);
    const to = xpv.charCodeAt(i + 1);
    if (from < SQUARE_BASE || from > SQUARE_BASE + 63) return null;
    if (to < SQUARE_BASE || to > SQUARE_BASE + 63) return null;
    let move = squareName(from - SQUARE_BASE) + squareName(to - SQUARE_BASE);
    i += 2;
    const promotion = xpv[i];
    if (promotion && promotion < ":") {
      const role = PROMOTION_ROLES[promotion];
      if (!role) return null;
      move += role;
      i += 1;
    }
    moves.push(move);
  }
  return moves.length > 0 ? moves : null;
}

function parseTags(cabs) {
  const tags = {};
  for (const line of cabs.split("\n")) {
    const separator = line.indexOf("=");
    if (separator > 0) tags[line.slice(0, separator)] = line.slice(separator + 1);
  }
  return tags;
}

/** True when every move is legal from the game's starting position. */
function isPlayable(fen, moves) {
  const setup = parseFen(fen).unwrap();
  const pos = Chess.fromSetup(setup).unwrap();
  for (const uci of moves) {
    const move = parseUci(uci);
    if (!move || !pos.isLegal(move)) return false;
    pos.play(move);
  }
  return true;
}

function toNumber(value) {
  const parsed = Number.parseInt(value ?? "", 10);
  return Number.isFinite(parsed) ? parsed : null;
}

mkdirSync(OUTPUT_DIR, { recursive: true });

for (const flavour of FLAVOURS) {
  const db = new DatabaseSync(join(SOURCE_DIR, flavour.file));
  const rows = db.prepare("SELECT LEVEL, WHITE, CABS, MOVS FROM data").all();
  db.close();

  const byLevel = new Map();
  let kept = 0;
  let badMoves = 0;
  let illegal = 0;

  for (const row of rows) {
    const moves = decodeXpv(row.MOVS ?? "");
    if (!moves) {
      badMoves++;
      continue;
    }
    const tags = parseTags(row.CABS ?? "");
    const fen = tags.FEN ?? INITIAL_FEN;
    if (!isPlayable(fen, moves)) {
      illegal++;
      continue;
    }
    const record = {
      m: moves.join(" "),
      w: tags.White ?? "",
      b: tags.Black ?? "",
      we: toNumber(tags.WhiteElo),
      be: toNumber(tags.BlackElo),
      r: tags.Result ?? "*",
      o: tags.Opening ?? "",
      s: row.WHITE ? "white" : "black",
      ...(tags.FEN ? { f: fen } : {}),
    };
    const level = Number(row.LEVEL);
    if (!byLevel.has(level)) byLevel.set(level, []);
    byLevel.get(level).push(record);
    kept++;
  }

  const flavourDir = join(OUTPUT_DIR, flavour.id);
  mkdirSync(flavourDir, { recursive: true });
  const index = [];
  for (const level of [...byLevel.keys()].sort((a, b) => a - b)) {
    const games = byLevel.get(level);
    writeFileSync(join(flavourDir, `${level}.json`), JSON.stringify(games));
    index.push({ level, count: games.length });
  }
  writeFileSync(join(flavourDir, "index.json"), JSON.stringify({ levels: index }));

  console.log(
    `${flavour.id}: ${kept} games kept, ${badMoves} undecodable, ${illegal} illegal, ${index.length} bands`,
  );
}
