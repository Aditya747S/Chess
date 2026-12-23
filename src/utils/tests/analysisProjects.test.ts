import { afterEach, describe, expect, it, vi } from "vitest";

const { mockCommands } = vi.hoisted(() => ({
  mockCommands: {
    listProjects: vi.fn(),
    createProject: vi.fn(),
    deleteProject: vi.fn(),
    queryPosition: vi.fn(),
    appendEvaluations: vi.fn(),
  },
}));

vi.mock("@/bindings", () => ({ commands: mockCommands }));

const tauriWindow = window as Window & { __TAURI_INTERNALS__?: unknown };
const loadStore = () => import("@/utils/analysisProjects");

afterEach(() => {
  delete tauriWindow.__TAURI_INTERNALS__;
  vi.clearAllMocks();
  vi.resetModules();
});

describe("analysisProjects", () => {
  it("falls back to an empty store outside Tauri", async () => {
    const store = await loadStore();
    expect(await store.listProjects()).toEqual([]);
    expect(await store.queryPosition("project", "position")).toEqual([]);
    expect(await store.appendEvaluations("project", [])).toBeNull();
    await expect(store.deleteProject("project")).resolves.toBeUndefined();
    expect(mockCommands.listProjects).not.toHaveBeenCalled();
  });

  it("delegates to the SQLite commands inside Tauri", async () => {
    tauriWindow.__TAURI_INTERNALS__ = {};
    mockCommands.listProjects.mockResolvedValue({ status: "ok", data: [] });
    const store = await loadStore();
    await store.listProjects();
    expect(mockCommands.listProjects).toHaveBeenCalledOnce();
  });

  it("surfaces command errors", async () => {
    tauriWindow.__TAURI_INTERNALS__ = {};
    mockCommands.createProject.mockResolvedValue({ status: "error", error: "database is locked" });
    const store = await loadStore();
    await expect(store.createProject("New")).rejects.toThrow("database is locked");
  });
});
