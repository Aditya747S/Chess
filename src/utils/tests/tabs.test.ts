import { beforeEach, expect, test, vi } from "vitest";
import { createTreeStore } from "@/state/store/tree";
import { defaultTree } from "@/utils/treeReducer";

const { mockWriteDbGame, mockMutate, mockSaveDialog, mockAbortGame, mockKillEngines } = vi.hoisted(() => {
    (globalThis as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    return {
        mockWriteDbGame: vi.fn(),
        mockMutate: vi.fn(),
        mockSaveDialog: vi.fn(),
        mockAbortGame: vi.fn(),
        mockKillEngines: vi.fn(),
    };
});

vi.mock("@tauri-apps/api/path", () => ({
    resolve: vi.fn(),
    tempDir: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
    save: mockSaveDialog,
}));

vi.mock("@tauri-apps/plugin-fs", async (importOriginal) => {
    const actual = await importOriginal<typeof import("@tauri-apps/plugin-fs")>();
    return {
        ...actual,
        copyFile: vi.fn(),
    };
});

vi.mock("@/bindings", () => ({
    commands: {
        writeDbGame: mockWriteDbGame,
        abortGame: mockAbortGame,
        killEngines: mockKillEngines,
    },
}));

vi.mock("swr", () => ({
    mutate: mockMutate,
}));

import { releaseTab, saveToFile, type Tab } from "@/utils/tabs";

beforeEach(() => {
    vi.clearAllMocks();
    mockWriteDbGame.mockResolvedValue({ status: "ok", data: null });
    mockMutate.mockResolvedValue([]);
    mockAbortGame.mockResolvedValue({ status: "ok", data: null });
    mockKillEngines.mockResolvedValue({ status: "ok", data: null });
});

test("saveToFile writes database game and invalidates SWR database caches", async () => {
    const store = createTreeStore();
    store.setState({
        ...defaultTree(),
        dirty: true,
    });

    const tab: Tab = {
        name: "Test Game",
        value: "tab-1",
        type: "analysis",
        gameOrigin: {
            kind: "database",
            database: "/tmp/games.db3",
            gameId: 42,
        },
    };

    const result = await saveToFile({
        dir: "/tmp",
        tab,
        setTabs: vi.fn(),
        store,
    });

    expect(result).toBe(true);
    expect(mockSaveDialog).not.toHaveBeenCalled();
    expect(mockWriteDbGame).toHaveBeenCalledTimes(1);
    expect(mockWriteDbGame).toHaveBeenCalledWith("/tmp/games.db3", 42, expect.any(String));
    expect(store.getState().dirty).toBe(false);

    expect(mockMutate).toHaveBeenCalledTimes(1);
    const [matcher, data, options] = mockMutate.mock.calls[0];
    expect(typeof matcher).toBe("function");
    expect(data).toBeUndefined();
    expect(options).toEqual({ revalidate: true });

    expect(matcher("databases")).toBe(true);
    expect(matcher(["games", "/tmp/games.db3", {}])).toBe(true);
    expect(matcher(["position-games", "/tmp/games.db3"])).toBe(true);
    expect(matcher(["tournament-games", "/tmp/games.db3"])).toBe(true);
    expect(matcher(["players", "/tmp/games.db3"])).toBe(true);
    expect(matcher(["tournaments", "/tmp/games.db3"])).toBe(true);
    expect(matcher(["player-game-info", "/tmp/games.db3"])).toBe(true);

    expect(matcher("engines")).toBe(false);
    expect(matcher(["file-directory", "/tmp"])).toBe(false);
});

test("releaseTab aborts the game before killing the tab's engines", async () => {
    const order: string[] = [];
    let finishAbort: (() => void) | undefined;
    mockAbortGame.mockImplementation(
        () =>
            new Promise((resolve) => {
                finishAbort = () => {
                    order.push("abort");
                    resolve({ status: "ok", data: null });
                };
            }),
    );
    mockKillEngines.mockImplementation(async () => {
        order.push("kill");
        return { status: "ok", data: null };
    });

    releaseTab("tab-1");
    await Promise.resolve();
    expect(mockAbortGame).toHaveBeenCalledWith("tab-1-game");
    expect(mockKillEngines).not.toHaveBeenCalled();

    finishAbort!();
    await vi.waitFor(() => expect(mockKillEngines).toHaveBeenCalledWith("tab-1"));
    expect(order).toEqual(["abort", "kill"]);
});
