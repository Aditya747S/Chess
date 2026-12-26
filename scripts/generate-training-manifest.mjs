/**
 * Prepares the Lucas training data that ships under public/training.
 *
 * 1. library-tactics.json: one entry per .fns collection under
 *    library/{Trainings,Tactics}; the tactics trainer loads a file on demand.
 * 2. Syncs library/GM/*.xgm into gm/ (the folder the GM trainer reads) and
 *    appends any missing player to gm/_listaGM.txt.
 * 3. gm-manifest.json: every .xgm actually present in gm/, so the app discovers
 *    bundled collections without HEAD-probing each file.
 *
 * Each step is skipped when its source folder is absent, so a checkout without
 * the training data still builds.
 */

import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { join, relative, sep } from "node:path";

const TRAINING_DIR = "public/training";
const LIBRARY_DIR = join(TRAINING_DIR, "library");
const ROOTS = ["Trainings", "Tactics"];
const LIBRARY_OUTPUT = join(TRAINING_DIR, "library-tactics.json");

const GM_DIR = join(TRAINING_DIR, "gm");
const GM_SOURCE_DIR = join(LIBRARY_DIR, "GM");
const GM_LIST_FILE = join(GM_DIR, "_listaGM.txt");
const GM_OUTPUT = join(TRAINING_DIR, "gm-manifest.json");

function walk(dir) {
  const out = [];
  for (const name of readdirSync(dir).sort()) {
    const path = join(dir, name);
    const stats = statSync(path);
    if (stats.isDirectory()) out.push(...walk(path));
    else if (name.toLowerCase().endsWith(".fns")) out.push(path);
  }
  return out;
}

function indexLibrary() {
  if (!existsSync(LIBRARY_DIR)) {
    console.log(`[training] ${LIBRARY_DIR} not found; skipping the tactics index.`);
    return;
  }

  const files = [];
  for (const root of ROOTS) {
    const base = join(LIBRARY_DIR, root);
    if (!existsSync(base)) continue;
    for (const path of walk(base)) {
      const parts = relative(LIBRARY_DIR, path).split(sep);
      const group = parts.length > 2 ? parts[1] : root;
      const name = parts[parts.length - 1].replace(/\.fns$/i, "");
      files.push({
        path: parts.join("/"),
        group,
        label: parts.length > 2 ? `${group} · ${name}` : name,
      });
    }
  }

  // Route collections live outside library/{Trainings,Tactics} but are plain
  // .fns files the tactics trainer can play. PathTo2000 is skipped because the
  // path trainer already ships the same files under path-to-2000/.
  const routeRoot = join(LIBRARY_DIR, "IntFiles", "Routes", "Transsiberian");
  if (existsSync(routeRoot)) {
    for (const path of walk(routeRoot)) {
      const parts = relative(LIBRARY_DIR, path).split(sep);
      const level = parts[3] ?? "Transsiberian";
      const name = parts[parts.length - 1].replace(/\.fns$/i, "");
      files.push({ path: parts.join("/"), group: "Transsiberian", label: `${level} · ${name}` });
    }
  }

  mkdirSync(TRAINING_DIR, { recursive: true });
  writeFileSync(LIBRARY_OUTPUT, JSON.stringify({ version: 1, files }));
  console.log(`[training] Indexed ${files.length} collections into ${LIBRARY_OUTPUT}`);
}

/** Copies collections added under library/GM into the folder the GM trainer reads. */
function syncGmCollections() {
  if (!existsSync(GM_SOURCE_DIR) || !existsSync(GM_DIR)) return;

  for (const name of readdirSync(GM_SOURCE_DIR)) {
    if (!name.toLowerCase().endsWith(".xgm")) continue;
    const source = join(GM_SOURCE_DIR, name);
    const target = join(GM_DIR, name);
    if (existsSync(target) && readFileSync(target).equals(readFileSync(source))) {
      continue;
    }
    copyFileSync(source, target);
    console.log(`[training] Synced ${name} into ${GM_DIR}`);
  }
}

/** `gm|fullname|filesize|games|sex|birthyear`, mirroring parseGmList in the app. */
function parseGmListLine(line) {
  const [gm, name, size, games, sex, year] = line.split("|").map((part) => part.trim());
  const fileSize = Number(size);
  const gameCount = Number(games);
  if (!gm || !name || !Number.isFinite(fileSize) || fileSize <= 0 || !Number.isFinite(gameCount)) {
    return null;
  }
  const birthYear = Number.parseInt(year ?? "", 10);
  return {
    gm,
    name,
    fileSize,
    games: gameCount,
    sex: sex ?? "",
    birthYear: Number.isFinite(birthYear) ? birthYear : null,
  };
}

function readGmList() {
  const entries = new Map();
  if (!existsSync(GM_LIST_FILE)) return entries;
  for (const line of readFileSync(GM_LIST_FILE, "utf8").split(/\r?\n/)) {
    const gm = line.split("|")[0]?.trim();
    if (gm) entries.set(gm.toLowerCase(), line);
  }
  return entries;
}

/** Rough game count for players missing from the list: one game per 7-field line. */
function countGames(path) {
  // shortcut: only checks the field count, not that each move decodes.
  return readFileSync(path, "utf8")
    .split(/\r?\n/)
    .filter((line) => line.split("|").length === 7).length;
}

/** Ensures every shipped collection has a _listaGM.txt entry. */
function ensureGmListEntries(entries) {
  if (!existsSync(GM_DIR)) return entries;
  const missing = [];
  for (const name of readdirSync(GM_DIR)) {
    if (!name.toLowerCase().endsWith(".xgm")) continue;
    const gm = name.slice(0, -4);
    if (entries.has(gm.toLowerCase())) continue;
    const path = join(GM_DIR, name);
    const line = `${gm}|${gm}|${statSync(path).size}|${countGames(path)}||`;
    entries.set(gm.toLowerCase(), line);
    missing.push(line);
  }
  if (missing.length === 0) return entries;

  const current = existsSync(GM_LIST_FILE) ? readFileSync(GM_LIST_FILE, "utf8") : "";
  const separator = current && !current.endsWith("\n") ? "\n" : "";
  writeFileSync(GM_LIST_FILE, `${current}${separator}${missing.join("\n")}\n`);
  console.log(`[training] Added ${missing.length} player(s) to ${GM_LIST_FILE}`);
  return entries;
}

function writeGmManifest(entries) {
  if (!existsSync(GM_DIR)) {
    console.log(`[training] ${GM_DIR} not found; skipping the GM manifest.`);
    return;
  }

  const files = readdirSync(GM_DIR)
    .filter((name) => name.toLowerCase().endsWith(".xgm"))
    .sort();
  const gms = files.map((file) => {
    const gm = file.slice(0, -4);
    const path = join(GM_DIR, file);
    const meta = parseGmListLine(entries.get(gm.toLowerCase()) ?? "");
    return {
      gm,
      name: meta?.name ?? gm,
      fileSize: statSync(path).size,
      games: meta?.games ?? countGames(path),
      sex: meta?.sex ?? "",
      birthYear: meta?.birthYear ?? null,
    };
  });

  writeFileSync(GM_OUTPUT, `${JSON.stringify({ version: 1, gms }, null, 2)}\n`);
  console.log(`[training] Wrote ${gms.length} bundled GM collections to ${GM_OUTPUT}`);

  // Every collection synced from library/GM must be discoverable in gm/.
  const shipped = new Set(gms.map((entry) => entry.gm.toLowerCase()));
  for (const name of existsSync(GM_SOURCE_DIR) ? readdirSync(GM_SOURCE_DIR) : []) {
    if (name.toLowerCase().endsWith(".xgm") && !shipped.has(name.slice(0, -4).toLowerCase())) {
      throw new Error(`${name} is in ${GM_SOURCE_DIR} but missing from ${GM_OUTPUT}`);
    }
  }
}

indexLibrary();
syncGmCollections();
writeGmManifest(ensureGmListEntries(readGmList()));
