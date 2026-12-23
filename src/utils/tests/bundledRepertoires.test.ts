// Vitest runs in Node, but the project does not install @types/node.
// @ts-ignore
import { readFileSync, readdirSync } from "node:fs";
// @ts-ignore
import { join } from "node:path";
import { type Game, parsePgn, type PgnNodeData } from "chessops/pgn";
import { describe, expect, test } from "vitest";
import type { Token } from "@/bindings";
import { innerParsePGN } from "../chess";
import { treeIteratorMainLine } from "../treeReducer";

// @ts-ignore - process exists at test time
const REPERTOIRE_DIR = join(process.cwd(), "public", "repertoires");

const EXPECTED_FIRST_MOVES: Record<string, string[]> = {
  "white-e4.pgn": ["e4"],
  "black-vs-e4.pgn": ["e4", "e5"],
  "black-vs-d4.pgn": ["d4"],
  "white-d4.pgn": ["d4"],
};

// Feed a chessops-parsed game through the app's own PGN importer without
// requiring Tauri's lexer process.
function importMainline(game: Game<PgnNodeData>) {
  const tokens: Token[] = [];
  for (const move of game.moves.mainline()) {
    tokens.push({ type: "San", value: move.san });
    for (const comment of move.comments ?? []) {
      tokens.push({ type: "Comment", value: comment });
    }
  }
  return innerParsePGN(tokens, game.headers.get("FEN"));
}

function readRepertoire(file: string): Game<PgnNodeData>[] {
  return parsePgn(readFileSync(join(REPERTOIRE_DIR, file), "utf8"));
}

interface ManifestEntry {
  name: string;
  file: string;
  description?: string;
}

describe("bundled repertoires", () => {
  const manifest: ManifestEntry[] = JSON.parse(
    readFileSync(join(REPERTOIRE_DIR, "manifest.json"), "utf8"),
  );

  test("the manifest lists every shipped PGN", () => {
    const shipped = readdirSync(REPERTOIRE_DIR)
      .filter((file: string) => file.endsWith(".pgn"))
      .sort();
    expect(manifest.map((entry) => entry.file).sort()).toEqual(shipped);
    for (const entry of manifest) {
      expect(entry.name.length).toBeGreaterThan(0);
    }
  });

  test.each(manifest)("$file has valid headers and legal moves", ({ file }) => {
    const games = readRepertoire(file);
    expect(games.length).toBeGreaterThanOrEqual(3);

    let comments = 0;
    for (const game of games) {
      for (const header of ["Event", "Site", "Date", "Round", "White", "Black", "Result"]) {
        expect(game.headers.get(header)).toBeTruthy();
      }
      expect(game.headers.get("Result")).toBe("*");

      const mainline = [...game.moves.mainline()];
      const { root } = importMainline(game);
      const imported = [...treeIteratorMainLine(root)].slice(1);

      // innerParsePGN silently drops illegal SAN, so equal lengths prove every
      // move was accepted.
      expect(imported.map(({ node }) => node.san)).toEqual(mainline.map((move) => move.san));

      const prefix = EXPECTED_FIRST_MOVES[file] ?? [];
      expect(mainline.slice(0, prefix.length).map((move) => move.san)).toEqual(prefix);

      comments += mainline.reduce((count, move) => count + (move.comments?.length ?? 0), 0);
    }
    expect(comments).toBeGreaterThan(0);
  });
});
