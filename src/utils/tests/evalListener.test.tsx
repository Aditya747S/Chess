import { act } from "react";
import { createRoot } from "react-dom/client";
import { createStore, Provider } from "jotai";
import { afterEach, expect, test, vi } from "vitest";
import EvalListener from "@/components/boards/EvalListener";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { activeTabAtom, coachAtom, enginesAtom, tabsAtom } from "@/state/atoms";
import { createTreeStore } from "@/state/store/tree";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const { engine, getBestMovesMock, stopEngineMock } = vi.hoisted(() => ({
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
}));
getBestMovesMock.mockResolvedValue(null);

vi.mock("@/bindings", () => ({
  commands: {},
  events: { bestMovesPayload: { listen: vi.fn().mockResolvedValue(() => {}) } },
}));

vi.mock("@/utils/engines", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/utils/engines")>();
  return { ...actual, getBestMoves: getBestMovesMock, stopEngine: stopEngineMock };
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
});

const START_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

async function renderWithCoach(enabled: boolean) {
  const store = createStore();
  store.set(tabsAtom, [
    { value: "tab-1", name: "Tab", type: "analysis", gameOrigin: { kind: "none" } },
  ]);
  store.set(activeTabAtom, "tab-1");
  store.set(enginesAtom, [engine]);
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
}

test("drives a loaded kibitzer engine even when it is paused in the analysis panel", async () => {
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
