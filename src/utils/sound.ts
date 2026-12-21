import { convertFileSrc } from "@tauri-apps/api/core";
import { resolveResource } from "@tauri-apps/api/path";
import { platform } from "@tauri-apps/plugin-os";
import { getDefaultStore } from "jotai";
import { commands } from "@/bindings/generated";
import { soundCollectionAtom, soundVolumeAtom } from "@/state/atoms";

const POOL_SIZE = 5;
const audioPool = Array.from({ length: POOL_SIZE }, () => new Audio());
let poolIndex = 0;

let soundServerPort: number | null = null;
const soundUrlCache = new Map<string, string>();
// Decoded sounds, kept so a move plays from memory instead of decoding the mp3 again.
const bufferCache = new Map<string, Promise<AudioBuffer>>();
let audioContext: AudioContext | null = null;

function isLinux(): boolean {
    try {
        return platform() === "linux";
    } catch {
        return false;
    }
}

let lastTime = 0;

async function getSoundServerPort(): Promise<number> {
    if (soundServerPort !== null) {
        return soundServerPort;
    }
    const result = await commands.getSoundServerPort();
    if (result.status === "ok") {
        soundServerPort = result.data;
        return soundServerPort;
    }
    throw new Error("Failed to get sound server port");
}

function getAudioContext(): AudioContext | null {
    if (audioContext) return audioContext;
    if (typeof window === "undefined") return null;
    const Ctor =
        window.AudioContext ??
        (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!Ctor) return null;
    try {
        audioContext = new Ctor();
    } catch {
        return null;
    }
    return audioContext;
}

async function getSoundUrl(collection: string, type: string): Promise<string | null> {
    const cacheKey = `${collection}/${type}`;
    const cached = soundUrlCache.get(cacheKey);
    if (cached) return cached;

    try {
        let url: string;
        if (isLinux()) {
            url = `http://127.0.0.1:${await getSoundServerPort()}/${collection}/${type}.mp3`;
        } else {
            url = convertFileSrc(await resolveResource(`sound/${collection}/${type}.mp3`));
        }
        soundUrlCache.set(cacheKey, url);
        return url;
    } catch {
        // Tauri APIs are unavailable (e.g., in tests).
        return null;
    }
}

function loadBuffer(ctx: AudioContext, url: string): Promise<AudioBuffer> {
    let pending = bufferCache.get(url);
    if (!pending) {
        pending = fetch(url)
            .then((response) => {
                if (!response.ok) throw new Error(`HTTP ${response.status}`);
                return response.arrayBuffer();
            })
            .then((data) => ctx.decodeAudioData(data));
        bufferCache.set(url, pending);
        // A failed load is retried next time instead of staying cached forever.
        pending.catch(() => bufferCache.delete(url));
    }
    return pending;
}

function playWithElement(url: string, volume: number) {
    const player = audioPool[poolIndex];
    poolIndex = (poolIndex + 1) % POOL_SIZE;
    player.src = url;
    player.volume = volume;
    player.play().catch((e) => console.error("Audio playback error:", e));
}

async function play(collection: string, type: string, volume: number) {
    const url = await getSoundUrl(collection, type);
    if (!url) return;

    const ctx = getAudioContext();
    if (!ctx) {
        playWithElement(url, volume);
        return;
    }

    try {
        const buffer = await loadBuffer(ctx, url);
        const source = ctx.createBufferSource();
        source.buffer = buffer;
        const gain = ctx.createGain();
        gain.gain.value = volume;
        source.connect(gain);
        gain.connect(ctx.destination);
        source.start();
    } catch {
        // Web Audio unavailable for this URL (e.g., CORS); the element still plays it.
        playWithElement(url, volume);
    }
}

/** Loads the current sound set into memory so the first move is not late. */
export function preloadSounds() {
    const ctx = getAudioContext();
    if (!ctx) return;
    const collection = getDefaultStore().get(soundCollectionAtom);
    for (const type of ["Move", "Capture", "Check"]) {
        void getSoundUrl(collection, type).then((url) => {
            if (url) void loadBuffer(ctx, url).catch(() => {});
        });
    }
}

export function playSound(capture: boolean, check: boolean) {
    // only play at most 1 sound every 75ms
    const now = Date.now();
    if (now - lastTime < 75) {
        return;
    }
    lastTime = now;

    const store = getDefaultStore();
    const collection = store.get(soundCollectionAtom);
    const volume = store.get(soundVolumeAtom);

    let type = "Move";
    if (capture) {
        type = "Capture";
    }
    if (collection !== "standard" && check) {
        type = "Check";
    }

    // Resume inside the user gesture; the fetch/decode below happens after it.
    const ctx = getAudioContext();
    if (ctx?.state === "suspended") {
        void ctx.resume().catch(() => {});
    }

    void play(collection, type, volume);
}
