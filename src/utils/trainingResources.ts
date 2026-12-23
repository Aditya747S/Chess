import { appDataDir, resolve } from "@tauri-apps/api/path";
import { exists, mkdir } from "@tauri-apps/plugin-fs";

// The official resource server is the only place these URLs live.
export const RESOURCE_DOWNLOADS_URL = "https://lucaschess.pythonanywhere.com/downloads";
export const GM_LIST_URL = "https://lucaschess.pythonanywhere.com/static/gm_mw/_listaGM.txt";
export const GM_ARCHIVE_BASE_URL = "https://lucaschess.pythonanywhere.com/static/gm_mw";

/** Server folder that holds the GM archives; mirrored locally to keep filenames intact. */
export const GM_SUBDIR = "gm_mw";
export const GM_LIST_FILE = "_listaGM.txt";
/** Generated from public/training/gm by scripts/generate-training-manifest.mjs. */
export const GM_MANIFEST_URL = "/training/gm-manifest.json";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface GmEntry {
  gm: string;
  name: string;
  fileSize: number;
  games: number;
  sex: string;
  birthYear: number | null;
}

/** Parses `gm|fullname|filesize|games|wm|birthyear`, skipping malformed lines. */
export function parseGmList(text: string): GmEntry[] {
  const entries: GmEntry[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line) continue;

    const [gm, name, size, games, sex, year] = line.split("|").map((part) => part.trim());
    const fileSize = Number(size);
    const gameCount = Number(games);
    if (
      !gm ||
      !name ||
      !size ||
      !games ||
      !Number.isFinite(fileSize) ||
      fileSize <= 0 ||
      !Number.isFinite(gameCount) ||
      gameCount < 0
    ) {
      continue;
    }

    const birthYear = Number.parseInt(year ?? "", 10);
    entries.push({
      gm,
      name,
      fileSize,
      games: gameCount,
      sex: sex ?? "",
      birthYear: Number.isFinite(birthYear) ? birthYear : null,
    });
  }
  return entries;
}

function isGmEntry(value: unknown): value is GmEntry {
  if (!value || typeof value !== "object") return false;
  const entry = value as Record<string, unknown>;
  return (
    typeof entry.gm === "string" &&
    entry.gm.length > 0 &&
    typeof entry.name === "string" &&
    typeof entry.fileSize === "number" &&
    typeof entry.games === "number" &&
    typeof entry.sex === "string" &&
    (entry.birthYear === null || typeof entry.birthYear === "number")
  );
}

/** Parses the bundled-GM manifest, dropping entries with the wrong shape. */
export function parseGmManifest(data: unknown): GmEntry[] {
  if (!data || typeof data !== "object") return [];
  const gms = (data as { gms?: unknown }).gms;
  return Array.isArray(gms) ? gms.filter(isGmEntry) : [];
}

export function gmArchiveUrl(gm: string): string {
  return `${GM_ARCHIVE_BASE_URL}/${encodeURIComponent(gm)}.zip`;
}

/** The archive contains a single collection file named after the player. */
export function gmXgmFileName(gm: string): string {
  return `${gm}.xgm`;
}

/** A GM is installed when its extracted collection file matches the listed size. */
export function isGmInstalled(
  expectedSize: number,
  actualSize: number | null | undefined,
): boolean {
  return actualSize != null && actualSize === expectedSize;
}

/**
 * Native formats accepted from the resource server. They are stored as-is;
 * the labels are display text only and never trigger a conversion.
 */
export const TRAINING_RESOURCE_FORMATS: Record<string, string> = {
  ".xgm": "Game collection",
  ".fns": "Games file",
  ".dkv": "Opening book",
  ".mfn": "Move list",
  ".vis": "Visualization data",
  ".bm": "Book moves",
  ".ini": "Settings file",
  ".bin": "Binary data",
  ".pgn": "PGN games",
  ".zip": "ZIP archive",
};

export const TRAINING_RESOURCE_EXTENSIONS = Object.keys(TRAINING_RESOURCE_FORMATS);

export function getResourceExtension(fileName: string): string | null {
  const dot = fileName.lastIndexOf(".");
  if (dot < 0) return null;
  return fileName.slice(dot).toLowerCase();
}

export function getResourceFormatLabel(fileName: string): string | null {
  const extension = getResourceExtension(fileName);
  return extension ? (TRAINING_RESOURCE_FORMATS[extension] ?? null) : null;
}

export function isSupportedTrainingResource(fileName: string): boolean {
  return getResourceFormatLabel(fileName) !== null;
}

/** App-owned data folder, mirrored from the server's subfolders. */
export async function getTrainingResourcesDir(...subdirs: string[]): Promise<string> {
  if (!IS_TAURI) {
    return ["/browser/training-resources", ...subdirs].join("/");
  }

  const dir = await resolve(await appDataDir(), "training-resources", ...subdirs);
  if (!(await exists(dir))) {
    await mkdir(dir, { recursive: true });
  }
  return dir;
}
