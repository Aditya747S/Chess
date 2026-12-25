import { fetch } from "@tauri-apps/plugin-http";
import type { Platform } from "@tauri-apps/plugin-os";
import useSWR from "swr";
import { z } from "zod";
import { type BestMoves, commands, type EngineOptions, type GoMode } from "@/bindings";
import { variantInfo } from "./variants";
import { unwrap } from "./unwrap";

export const requiredEngineSettings = ["MultiPV", "Threads", "Hash", "UCI_Variant"];

export const FAIRY_STOCKFISH_VERSION = "14.0.1";

const FAIRY_STOCKFISH_RELEASE =
    "https://github.com/fairy-stockfish/Fairy-Stockfish/releases/download/fairy_sf_14_0_1_xq";

// komodochess.com removed these binaries, so the catalog's install buttons 404.
const UNAVAILABLE_ENGINE_LINKS = new Set([
    "https://komodochess.com/pub/dragon.zip",
    "https://komodochess.com/pub/komodo-14.zip",
]);

export function engineSupportsVariants(engine: Engine | null | undefined): boolean {
    if (!engine || engine.type !== "local") return false;
    return (engine.settings ?? []).some((s) => s.name.toLowerCase() === "uci_variant");
}

export const engineSupportsAntichess = engineSupportsVariants;

/** Standard/960 work with any UCI engine; other variants need Fairy-Stockfish. */
export function engineSupportsVariant(
    engine: Engine | null | undefined,
    variantName?: string | null,
): boolean {
    if (variantInfo(variantName).engine === "any") return Boolean(engine);
    return engineSupportsVariants(engine);
}

/**
 * Official Fairy-Stockfish build for desktop analysis of variants such as
 * Giveaway/Antichess. Returns null on platforms without a published binary.
 */
export function getFairyStockfishDownload(
    os: Platform | undefined,
    bmi2: boolean,
    cpuArch?: string,
): LocalEngine | null {
    const isMac = os === "macos";
    const isArm = cpuArch === "aarch64" || cpuArch === "arm64";
    if (os !== "linux" && os !== "windows" && !isMac) return null;
    // The 14.0.1 largeboard release publishes x86_64 builds; use the generic
    // x86_64 build on macOS/arm64 too (runs under Rosetta) when no native one exists.
    const archSuffix = isMac && isArm ? "" : bmi2 ? "-bmi2" : "";
    const fileName = `fairy-stockfish-largeboard_x86-64${archSuffix}${os === "windows" ? ".exe" : ""}`;
    return {
        id: "fairy-stockfish-download",
        name: "Fairy-Stockfish",
        version: FAIRY_STOCKFISH_VERSION,
        elo: 3300,
        downloadSize: os === "windows" ? 24_401_920 : bmi2 ? 25_001_768 : 25_060_208,
        downloadLink: `${FAIRY_STOCKFISH_RELEASE}/${fileName}`,
        path: fileName,
        type: "local",
        loaded: false,
    };
}

const goModeSchema: z.ZodSchema<GoMode> = z.union([
    z.object({
        t: z.literal("Depth"),
        c: z.number(),
    }),
    z.object({
        t: z.literal("Time"),
        c: z.number(),
    }),
    z.object({
        t: z.literal("Nodes"),
        c: z.number(),
    }),
    z.object({
        t: z.literal("Infinite"),
    }),
]);

const engineSettingsSchema = z.array(
    z.object({
        name: z.string(),
        value: z.string().or(z.number()).or(z.boolean()).nullable(),
    }),
);

export type EngineSettings = z.infer<typeof engineSettingsSchema>;

const localEngineSchema = z.object({
    type: z.literal("local"),
    id: z.string().default(() => crypto.randomUUID()),
    name: z.string(),
    version: z.string(),
    path: z.string(),
    image: z.string().nullish(),
    elo: z.number().nullish(),
    downloadSize: z.number().nullish(),
    downloadLink: z.string().nullish(),
    loaded: z.boolean().nullish(),
    go: goModeSchema.nullish(),
    enabled: z.boolean().nullish(),
    settings: engineSettingsSchema.nullish(),
});

export type LocalEngine = z.output<typeof localEngineSchema>;

const remoteEngineSchema = z.object({
    type: z.enum(["chessdb", "lichess"]),
    id: z.string().default(() => crypto.randomUUID()),
    name: z.string(),
    url: z.string(),
    image: z.string().nullish(),
    loaded: z.boolean().nullish(),
    enabled: z.boolean().nullish(),
    go: goModeSchema.nullish(),
    settings: engineSettingsSchema.nullish(),
});

export type RemoteEngine = z.output<typeof remoteEngineSchema>;

export const engineSchema = z.union([localEngineSchema, remoteEngineSchema]);
export type Engine = z.output<typeof engineSchema>;

export function stopEngine(engine: LocalEngine, tab: string): Promise<void> {
    return commands.stopEngine(engine.id, tab).then((r) => {
        unwrap(r);
    });
}

export function killEngine(engine: LocalEngine, tab: string): Promise<void> {
    return commands.killEngine(engine.id, tab).then((r) => {
        unwrap(r);
    });
}

export function getBestMoves(
    engine: LocalEngine,
    tab: string,
    goMode: GoMode,
    options: EngineOptions,
): Promise<[number, BestMoves[]] | null> {
    return commands
        .getBestMoves(engine.id, engine.path, tab, goMode, options)
        .then((r) => unwrap(r));
}

export function useDefaultEngines(os: Platform | undefined, opened: boolean) {
    const { data, error, isLoading } = useSWR(opened ? os : null, async (os: Platform) => {
        const bmi2: boolean = await commands.isBmi2Compatible().catch(() => false);
        let cpuArch: string | undefined;
        try {
            const { arch } = await import("@tauri-apps/plugin-os");
            cpuArch = await arch();
        } catch {
            // non-tauri / older runtime
        }
        const isArm = cpuArch === "aarch64" || cpuArch === "arm64";
        const fairy = getFairyStockfishDownload(os, isArm ? false : bmi2, cpuArch);
        const withFairy = (list: LocalEngine[]) =>
            fairy && !list.some((e) => e.name.toLowerCase().includes("fairy"))
                ? [...list, fairy]
                : list;
        try {
            const data = await fetch(`https://www.encroissant.org/engines?os=${os}&bmi2=${isArm ? false : bmi2}`, {
                method: "GET",
            });
            if (!data.ok) {
                return withFairy([]);
            }
            const list = (
                (await data.json()).filter(
                    (e: { os: Platform; bmi2: boolean; downloadLink?: string; arch?: string }) => {
                        if (e.os !== os) return false;
                        if (e.arch && cpuArch && e.arch !== cpuArch) return false;
                        if (!isArm && e.bmi2 !== bmi2) return false;
                        return !(e.downloadLink && UNAVAILABLE_ENGINE_LINKS.has(e.downloadLink));
                    },
                ) as LocalEngine[]
            ).map((e) => ({
                ...e,
                type: "local" as const,
                id: typeof e.id === "string" && e.id ? e.id : crypto.randomUUID(),
            }));
            return withFairy(list);
        } catch {
            return withFairy([]);
        }
    });
    return {
        defaultEngines: data as LocalEngine[] | undefined,
        error,
        isLoading,
    };
}
