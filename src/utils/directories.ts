import { appDataDir, documentDir, homeDir, resolve } from "@tauri-apps/api/path";
import { exists, mkdir } from "@tauri-apps/plugin-fs";
import useSWRImmutable from "swr/immutable";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function getStoredDirectory(key: string): string | null {
    const stored = localStorage.getItem(key);
    if (!stored) return null;

    try {
        const parsed = JSON.parse(stored);
        return typeof parsed === "string" && parsed.length > 0 ? parsed : null;
    } catch {
        return null;
    }
}

async function ensureDirectory(path: string): Promise<string> {
    if (!IS_TAURI) return path;
    try {
        if (!(await exists(path))) {
            await mkdir(path, { recursive: true });
        }
    } catch (err) {
        throw new Error(`Could not create folder ${path}: ${String(err)}`);
    }
    return path;
}

export async function getDatabasesDir(): Promise<string> {
    const customDir = getStoredDirectory("databases-dir");
    if (customDir) {
        return ensureDirectory(customDir);
    }
    if (!IS_TAURI) return "/browser/db";

    return ensureDirectory(await resolve(await appDataDir(), "db"));
}

export async function getDocumentDir(): Promise<string> {
    const customDir = getStoredDirectory("document-dir");
    if (customDir) {
        return ensureDirectory(customDir);
    }
    if (!IS_TAURI) return "/browser/documents";

    try {
        return ensureDirectory(await resolve(await documentDir(), "Chess"));
    } catch {
        return ensureDirectory(await resolve(await homeDir(), "Chess"));
    }
}

export async function getEnginesDir(): Promise<string> {
    const customDir = getStoredDirectory("engines-dir");
    if (customDir) {
        return ensureDirectory(customDir);
    }
    if (!IS_TAURI) return "/browser/engines";

    return ensureDirectory(await resolve(await appDataDir(), "engines"));
}

export async function getOpeningsDir(): Promise<string> {
    if (!IS_TAURI) return "/browser/openings";

    return ensureDirectory(await resolve(await appDataDir(), "openings"));
}

export async function getPuzzlesDir(): Promise<string> {
    const customDir = getStoredDirectory("puzzles-dir");
    if (customDir) {
        return ensureDirectory(customDir);
    }
    if (!IS_TAURI) return "/browser/puzzles";

    return ensureDirectory(await resolve(await appDataDir(), "puzzles"));
}

/** Route-independent hook safe to call from persistent board chrome on any route. */
export function useDocumentDir(): string {
    const { data } = useSWRImmutable("wb-document-dir", getDocumentDir);
    return data ?? "";
}
