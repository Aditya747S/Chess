#!/usr/bin/env node
// Guardrail: bundled runtime assets that cannot be regenerated at build time
// must be present in the checkout before packaging.
import { existsSync, readdirSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const failures = [];

function requirePath(rel, { dir = false } = {}) {
  const path = join(root, rel);
  if (!existsSync(path)) {
    failures.push(`missing ${rel}`);
    return;
  }
  const stats = statSync(path);
  if (dir && !stats.isDirectory()) failures.push(`${rel} is not a directory`);
  if (!dir && (!stats.isFile() || stats.size === 0)) failures.push(`${rel} is missing or empty`);
}

function requireNonEmptyDir(rel) {
  requirePath(rel, { dir: true });
  const path = join(root, rel);
  if (existsSync(path) && statSync(path).isDirectory() && readdirSync(path).length === 0) {
    failures.push(`${rel} is empty`);
  }
}

for (const file of [
  "public/logo.png",
  "public/board/aero-blue.svg",
  "public/pieces/merida.css",
  "public/repertoires/manifest.json",
  "public/training/gm-manifest.json",
  "public/training/library-tactics.json",
  "public/training/endings0.ini",
  "sound/standard/Move.mp3",
  "src-tauri/data/engine-catalog.json",
  "src-tauri/data/opening_book.sqlite",
  "src-tauri/resources/openings/opening-training-book.pgn",
  "src-tauri/resources/vision/chessq-lite-v4.safetensors",
  "src-tauri/resources/vision/LICENSE-ChessQ",
  "src-tauri/resources/gaviota/kpk.gtb.cp4",
  "src-tauri/icons/icon.png",
  "src-tauri/icons/icon.icns",
  "src-tauri/icons/icon.ico",
  "src-tauri/icons/32x32.png",
  "src-tauri/icons/64x64.png",
  "src-tauri/icons/128x128.png",
  "src-tauri/icons/128x128@2x.png",
  "src-tauri/icons/StoreLogo.png",
  "src-tauri/icons/Square44x44Logo.png",
  "src-tauri/icons/Square150x150Logo.png",
]) {
  requirePath(file);
}
for (const dir of ["public/pieces", "public/pieces-3d", "public/board", "public/board-3d", "public/board-textures", "public/ribbon-icons", "public/training/library", "src-tauri/resources/engines", "src-tauri/resources/gaviota", "sound"]) {
  requireNonEmptyDir(dir);
}

const fontCandidates = ["public/fonts", "src-tauri/resources/fonts", "native/assets/fonts"];
const fontDirs = fontCandidates.filter((rel) => existsSync(join(root, rel)));
if (fontDirs.length > 0) console.log(`fonts available for packaging: ${fontDirs.join(", ")}`);
else console.log("no bundled font files present; app uses system font fallback");

if (failures.length > 0) {
  console.error(`asset check failed (${failures.length}):`);
  for (const failure of failures) console.error(`  - ${failure}`);
  process.exit(1);
}
console.log("asset check passed");
