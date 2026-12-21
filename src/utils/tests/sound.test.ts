import { afterEach, beforeEach, expect, test, vi } from "vitest";

const fetchMock = vi.fn(async () => ({
    ok: true,
    arrayBuffer: async () => new ArrayBuffer(8),
}));

let decoded = 0;
let played = 0;

class FakeAudioContext {
    state = "running";
    destination = {};
    decodeAudioData = async () => {
        decoded++;
        return {} as AudioBuffer;
    };
    createBufferSource() {
        return {
            buffer: null as AudioBuffer | null,
            connect: vi.fn(),
            start: () => {
                played++;
            },
        };
    }
    createGain() {
        return { gain: { value: 1 }, connect: vi.fn() };
    }
    resume = vi.fn();
}

vi.mock("@tauri-apps/api/core", async (importOriginal) => ({
    ...(await importOriginal<typeof import("@tauri-apps/api/core")>()),
    convertFileSrc: (path: string) => `asset://${path}`,
}));
vi.mock("@tauri-apps/api/path", async (importOriginal) => ({
    ...(await importOriginal<typeof import("@tauri-apps/api/path")>()),
    resolveResource: async (path: string) => `/resources/${path}`,
}));
vi.mock("@tauri-apps/plugin-os", () => ({ platform: () => "macos" }));

beforeEach(() => {
    vi.resetModules();
    decoded = 0;
    played = 0;
    fetchMock.mockClear();
    vi.stubGlobal("AudioContext", FakeAudioContext);
    vi.stubGlobal("fetch", fetchMock);
});

afterEach(() => {
    vi.unstubAllGlobals();
});

test("each sound is fetched and decoded once and reused on later moves", async () => {
    const { playSound, preloadSounds } = await import("@/utils/sound");

    preloadSounds();
    await vi.waitFor(() => expect(decoded).toBe(3));

    // A second preload (another board opening) comes from the decoded cache.
    preloadSounds();
    await Promise.resolve();
    expect(fetchMock).toHaveBeenCalledTimes(3);

    playSound(false, false);
    await vi.waitFor(() => expect(played).toBe(1));
    expect(fetchMock).toHaveBeenCalledTimes(3);
});
