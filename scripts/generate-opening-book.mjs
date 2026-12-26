#!/usr/bin/env node

// Converts the opening-training dataset (JSON) into the PGN opening book the
// Rust game backend can load (src-tauri/src/game.rs `select_random_pgn_entry`).

import { mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = dirname(fileURLToPath(import.meta.url));
const repoRoot = dirname(scriptDir);
const sourcePath = join(repoRoot, "native/crates/trainer/data/openingTraining.json");
const outputPath = join(repoRoot, "src-tauri/resources/openings/opening-training-book.pgn");

const entries = JSON.parse(await readFile(sourcePath, "utf8"));

const tag = (name, value) => `[${name} "${String(value).replace(/["\\]/g, "\\$&")}"]`;

const games = entries.map((entry, index) =>
  [
    tag("Event", "Opening Training Book"),
    tag("Site", "Chess"),
    tag("Game", index + 1),
    tag("ECO", entry.eco ?? ""),
    tag("Opening", entry.displayName ?? entry.family ?? ""),
    tag("Result", "*"),
    "",
    `${entry.pgn} *`,
    "",
  ].join("\n"),
);

await mkdir(dirname(outputPath), { recursive: true });
await writeFile(outputPath, games.join("\n"));
console.log(`Wrote ${entries.length} openings to ${outputPath}`);
