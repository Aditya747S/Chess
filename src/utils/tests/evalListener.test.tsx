import { act } from "react";
import { createRoot } from "react-dom/client";
import { createStore, Provider } from "jotai";
import { afterEach, expect, test, vi } from "vitest";
import EvalListener from "@/components/boards/EvalListener";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import {
  activeTabAtom,
  coachAtom,
  currentGameStateAtom,
  enginesAtom,
  tabEngineSettingsFamily,
  tabsAtom,
} from "@/state/atoms";
import { explainEngineOwnerAtom, kibitzerNeededAtom } from "@/state/workbench";
import { createTreeStore } from "@/state/store/tree";
import type { Tab } from "@/utils/tabs";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const { engine, getBestMovesMock, stopEngineMock, killEngineMock } = vi.hoisted(() => ({
  engine: {
    type: "local" as const,
    id: "engine-1",
    name: "Test Engine",
    version: "1.0",
    path: "/tmp/engine",
    loaded: true,
    settings: [],
  },
  getBestMovesMock: vi.fn(),
  stopEngineMock: vi.fn(),
  killEngineMock: vi.fn(),
}));
getBestMovesMock.mockResolvedValue(null);
stopEngineMock.mockResolvedValue(undefined);
killEngineMock.mockResolvedValue(undefined);

vi.mock("@/bindings", () => ({
  commands: {},
  events: { bestMovesPayload: { listen: vi.fn().mockResolvedValue(() => {}) } },
}));

vi.mock("@/utils/engines", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/utils/engines")>();
  return {
    ...actual,
    getBestMoves: getBestMovesMock,
    stopEngine: stopEngineMock,
    killEngine: killEngineMock,
  };
});

vi.mock("@/utils/chessdb/api", () => ({ getBestMoves: vi.fn() }));
vi.mock("@/utils/lichess/api", () => ({ getBestMoves: vi.fn() }));
vi.mock("@tauri-apps/api/path", () => ({
  resolve: vi.fn(async (...parts: string[]) => parts.join("/")),
  appDataDir: vi.fn(async () => "/tmp/appdata"),
}));
vi.mock("@tauri-apps/plugin-fs", () => ({
  BaseDirectory: { AppData: 1 },
  exists: vi.fn(async () => true),
  mkdir: vi.fn(async () => {}),
  readTextFile: vi.fn(async () => null),
  writeTextFile: vi.fn(async () => {}),
  remove: vi.fn(async () => {}),
}));

const container = document.createElement("div");
document.body.append(container);
let root = createRoot(container);

afterEach(() => {
  act(() => root.unmount());
  container.innerHTML = "";
  root = createRoot(container);
  localStorage.clear();
  sessionStorage.clear();
  getBestMovesMock.mockClear();
  stopEngineMock.mockClear();
  killEngineMock.mockClear();
});

const START_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

async function renderWithCoach(
  enabled: boolean,
  {
    analysisEnabled = false,
    tabType = "play",
    gameState = "playing",
    savedKibitzer = false,
  }: {
    analysisEnabled?: boolean;
    tabType?: Tab["type"];
    gameState?: "settingUp" | "playing" | "gameOver";
    savedKibitzer?: boolean;
  } = {},
): Promise<ReturnType<typeof createStore>> {
  const store = createStore();
  const activeEngine = savedKibitzer
    ? { ...engine, id: `${engine.id}::kibitzer`, loaded: true }
    : engine;
  store.set(tabsAtom, [
    { value: "tab-1", name: "Tab", type: tabType, gameOrigin: { kind: "none" } },
    { value: "tab-2", name: "Other", type: tabType, gameOrigin: { kind: "none" } },
  ]);
  store.set(activeTabAtom, "tab-1");
  store.set(currentGameStateAtom, gameState);
  store.set(enginesAtom, [activeEngine]);
  if (analysisEnabled) {
    store.set(
      tabEngineSettingsFamily({
        tab: "tab-1",
        engineId: activeEngine.id,
        defaultSettings: [],
        defaultGo: { t: "Infinite" },
      }),
      { enabled: true, settings: [], go: { t: "Infinite" }, synced: true },
    );
  }
  if (enabled) {
    store.set(coachAtom, (prev) => ({ ...prev, showSpy: true }));
  }
  const treeStore = createTreeStore();
  act(() =>
    root.render(
      <Provider store={store}>
        <TreeStateContext.Provider value={treeStore}>
          <EvalListener />
        </TreeStateContext.Provider>
      </Provider>,
    ),
  );
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 100));
  });
  // The async engine storage load can settle after the first render and clear
  // the atom; restore it so the listener stays mounted for the test.
  await act(async () => {
    store.set(enginesAtom, [activeEngine]);
    await new Promise((resolve) => setTimeout(resolve, 50));
  });
  return store;
}

test("drives a loaded kibitzer engine during a live play game even when it is paused in the analysis panel", async () => {
  await renderWithCoach(true);
  expect(getBestMovesMock).toHaveBeenCalledWith(
    engine,
    "tab-1",
    { t: "Infinite" },
    expect.objectContaining({ fen: START_FEN, moves: [] }),
  );
});

test("does not start a paused engine when no coach feature needs a kibitzer", async () => {
  await renderWithCoach(false);
  expect(getBestMovesMock).not.toHaveBeenCalled();
});

test("never starts a kibitzer engine in an analysis tab, even with coach features on", async () => {
  await renderWithCoach(true, { tabType: "analysis", gameState: "settingUp" });
  expect(getBestMovesMock).not.toHaveBeenCalled();
});

test("runs one process per manually enabled analysis engine and no kibitzer copies", async () => {
  await renderWithCoach(true, { tabType: "analysis", gameState: "settingUp", analysisEnabled: true });
  expect(getBestMovesMock).toHaveBeenCalledTimes(1);
  expect(getBestMovesMock).toHaveBeenCalledWith(
    engine,
    "tab-1",
    { t: "Infinite" },
    expect.objectContaining({ fen: START_FEN }),
  );
});

test("does not auto-start a saved kibitzer instance on an analysis tab", async () => {
  await renderWithCoach(false, {
    tabType: "analysis",
    gameState: "settingUp",
    savedKibitzer: true,
  });
  expect(getBestMovesMock).not.toHaveBeenCalled();
});

test("kills the kibitzer engine when the coach feature turns off", async () => {
  const store = await renderWithCoach(true);
  // The async engine storage load can settle after the initial render and clear
  // the atom; restore the engine so the listener stays mounted for the toggle.
  await act(async () => {
    store.set(enginesAtom, [engine]);
    await new Promise((resolve) => setTimeout(resolve, 50));
  });
  killEngineMock.mockClear();
  await act(async () => {
    store.set(coachAtom, (prev) => ({ ...prev, showSpy: false }));
  });
  expect(store.get(kibitzerNeededAtom)).toBe(false);
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 100));
  });
  expect(killEngineMock).toHaveBeenCalledWith(engine, "tab-1");
});

test("does not kill an engine Explain Moves owns", async () => {
  const store = await renderWithCoach(false);
  act(() => store.set(explainEngineOwnerAtom, { tab: "tab-1", engines: [engine.id] }));
  act(() => store.set(coachAtom, (prev) => ({ ...prev, showSpy: true })));
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 100));
  });
  killEngineMock.mockClear();
  act(() => store.set(coachAtom, (prev) => ({ ...prev, showSpy: false })));
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 100));
  });
  expect(killEngineMock).not.toHaveBeenCalled();
});

test("tab switch stops and kills the hidden tab's kibitzer", async () => {
  const store = await renderWithCoach(true);
  stopEngineMock.mockClear();
  killEngineMock.mockClear();
  await act(async () => {
    store.set(activeTabAtom, "tab-2");
    await new Promise((resolve) => setTimeout(resolve, 100));
  });
  expect(stopEngineMock).toHaveBeenCalledWith(engine, "tab-1");
  expect(killEngineMock).toHaveBeenCalledWith(engine, "tab-1");
  const stopOrder = stopEngineMock.mock.invocationCallOrder[0];
  const killOrder = killEngineMock.mock.invocationCallOrder[0];
  expect(stopOrder).toBeLessThan(killOrder);
});

test("tab switch kills a kibitzer engine even if it was enabled in the play tab", async () => {
  const store = await renderWithCoach(true, { analysisEnabled: true });
  stopEngineMock.mockClear();
  killEngineMock.mockClear();
  await act(async () => {
    store.set(activeTabAtom, "tab-2");
    await new Promise((resolve) => setTimeout(resolve, 100));
  });
  expect(stopEngineMock).toHaveBeenCalledWith(engine, "tab-1");
  expect(killEngineMock).toHaveBeenCalledWith(engine, "tab-1");
});

test("tab switch leaves an enabled analysis engine running in the background", async () => {
  const store = await renderWithCoach(false, {
    analysisEnabled: true,
    tabType: "analysis",
    gameState: "settingUp",
  });
  expect(getBestMovesMock).toHaveBeenCalledWith(
    engine,
    "tab-1",
    { t: "Infinite" },
    expect.objectContaining({ fen: START_FEN }),
  );
  stopEngineMock.mockClear();
  killEngineMock.mockClear();
  await act(async () => {
    store.set(activeTabAtom, "tab-2");
    await new Promise((resolve) => setTimeout(resolve, 100));
  });
  expect(stopEngineMock).not.toHaveBeenCalledWith(engine, "tab-1");
  expect(killEngineMock).not.toHaveBeenCalledWith(engine, "tab-1");
});
