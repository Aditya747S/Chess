#!/usr/bin/env node
// Stages the complete runtime payload into dist/ for every native package
// format. Layout matches native/crates/app/src/resources.rs and
// gpui_app/assets.rs resource probing (files next to the executable).
import {
  chmodSync,
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");

function parseArgs(argv) {
  const args = {};
  for (let i = 0; i < argv.length; i += 1) {
    const key = argv[i];
    if (!key.startsWith("--")) throw new Error(`unexpected argument: ${key}`);
    const value = argv[i + 1];
    if (value === undefined || value.startsWith("--")) {
      args[key.slice(2)] = true;
    } else {
      args[key.slice(2)] = value;
      i += 1;
    }
  }
  return args;
}

const args = parseArgs(process.argv.slice(2));
const platform = args.platform;
if (!["linux", "windows", "darwin"].includes(platform)) {
  throw new Error("--platform must be linux, windows or darwin");
}
const dest = resolve(root, args.dest ?? "dist");
const binaryName = args["binary-name"] ?? (platform === "windows" ? "chess.exe" : "chess");

function requirePath(rel, { dir = false } = {}) {
  const path = join(root, rel);
  if (!existsSync(path)) throw new Error(`missing required resource: ${rel}`);
  const stats = statSync(path);
  if (dir && !stats.isDirectory()) throw new Error(`${rel} is not a directory`);
  if (!dir && (!stats.isFile() || stats.size === 0)) throw new Error(`${rel} is missing or empty`);
  return path;
}

function copyRequiredDir(rel, targetName = rel) {
  const source = requirePath(rel, { dir: true });
  const target = join(dest, targetName);
  rmSync(target, { recursive: true, force: true });
  cpSync(source, target, { recursive: true });
}

mkdirSync(dest, { recursive: true });

if (args.binary) {
  const binary = requirePath(resolve(root, args.binary).slice(root.length + 1));
  cpSync(binary, join(dest, binaryName));
  if (platform !== "windows") chmodSync(join(dest, binaryName), 0o755);
}

copyRequiredDir("sound");
copyRequiredDir("public");
copyRequiredDir("src-tauri/resources/openings", "openings");
const openingSqlite = requirePath("src-tauri/data/opening_book.sqlite");
cpSync(openingSqlite, join(dest, "openings", "opening_book.sqlite"));
copyRequiredDir("src-tauri/resources/gaviota", "gaviota");
copyRequiredDir("src-tauri/resources/vision", "vision");

// Icons for runtime window/bundle lookups (icon.png is probed first).
const iconsSource = requirePath("src-tauri/icons", { dir: true });
const iconsTarget = join(dest, "icons");
mkdirSync(iconsTarget, { recursive: true });
for (const name of [
  "icon.png",
  "32x32.png",
  "64x64.png",
  "128x128.png",
  "128x128@2x.png",
  "icon.icns",
  "icon.ico",
  "StoreLogo.png",
  "Square30x30Logo.png",
  "Square44x44Logo.png",
  "Square71x71Logo.png",
  "Square89x89Logo.png",
  "Square107x107Logo.png",
  "Square142x142Logo.png",
  "Square150x150Logo.png",
  "Square284x284Logo.png",
  "Square310x310Logo.png",
]) {
  const path = join(iconsSource, name);
  if (existsSync(path)) cpSync(path, join(iconsTarget, name));
}

// Optional bundled font binaries; otherwise gpui_ui falls back to system fonts.
const fontsTarget = join(dest, "fonts");
for (const rel of ["public/fonts", "src-tauri/resources/fonts", "native/assets/fonts"]) {
  const source = join(root, rel);
  if (existsSync(source) && statSync(source).isDirectory() && readdirSync(source).length > 0) {
    mkdirSync(fontsTarget, { recursive: true });
    cpSync(source, fontsTarget, { recursive: true });
  }
}

// Flatten engines/<platform>/ staged by scripts/stage-engines.mjs + workflow
// steps and add the catalog next to the binaries.
const enginesDir = join(dest, "engines");
const stagedEngines = join(enginesDir, platform);
if (!existsSync(stagedEngines)) {
  throw new Error(`missing staged engines: ${stagedEngines}`);
}
for (const entry of readdirSync(stagedEngines)) {
  const source = join(stagedEngines, entry);
  const target = join(enginesDir, entry);
  rmSync(target, { recursive: true, force: true });
  cpSync(source, target, { recursive: true });
}
rmSync(stagedEngines, { recursive: true, force: true });
const catalogPath = requirePath("src-tauri/data/engine-catalog.json");
cpSync(catalogPath, join(enginesDir, "catalog.json"));

const catalog = JSON.parse(readFileSync(catalogPath, "utf8"));
for (const id of ["lc0-cpu", "lc0-gpu", "stockfish", "fairy-stockfish", "reckless"]) {
  const entry = catalog.engines.find((engine) => engine.id === id);
  const platformInfo = entry?.platforms?.[platform];
  if (!platformInfo) throw new Error(`engine catalog has no ${platform} entry for ${id}`);
  const binary = join(enginesDir, platformInfo.dir, platformInfo.binary);
  if (!existsSync(binary) || statSync(binary).size === 0) {
    throw new Error(`missing staged engine binary: ${platformInfo.dir}/${platformInfo.binary}`);
  }
  if (platform !== "windows") chmodSync(binary, 0o755);
}

const aixSource = requirePath("aixchess.duckdb_extension");
cpSync(aixSource, join(dest, "aixchess.duckdb_extension"));

for (const optionalDir of [args["runtime-dir"], args["release-dir"]]) {
  if (!optionalDir) continue;
  const source = resolve(root, optionalDir);
  if (!existsSync(source)) continue;
  for (const entry of readdirSync(source)) {
    if (entry.toLowerCase().endsWith(".dll")) {
      cpSync(join(source, entry), join(dest, entry));
    }
  }
}

for (const rel of [
  binaryName,
  "aixchess.duckdb_extension",
  "sound/standard/Move.mp3",
  "public/logo.png",
  "public/repertoires/manifest.json",
  "public/training/gm-manifest.json",
  "public/ribbon-icons",
  "openings/opening-training-book.pgn",
  "openings/opening_book.sqlite",
  "vision/chessq-lite-v4.safetensors",
  "gaviota/kpk.gtb.cp4",
  "engines/catalog.json",
  "icons/icon.png",
]) {
  const path = join(dest, rel);
  if (!existsSync(path) || (statSync(path).isFile() && statSync(path).size === 0)) {
    throw new Error(`staged payload is missing ${rel}`);
  }
}

const ribbon = join(dest, "public", "ribbon-icons");
if (readdirSync(ribbon).length === 0) {
  throw new Error("staged payload has no public/ribbon-icons assets");
}

console.log(`staged ${platform} runtime payload into ${dest}`);
