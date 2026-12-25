import { act, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { createStore, Provider } from "jotai";
import { afterEach, expect, test, vi } from "vitest";
import type { BestMoves, BestMovesPayload } from "@/bindings";
import { ExplainMovesModal } from "@/components/panels/analysis/ExplainMovesModal";
import { activeTabAtom, engineMovesFamily } from "@/state/atoms";
import { explainMovesEngineIdAtom, explainMovesOpenAtom } from "@/state/workbench";
import { positionFromFen } from "@/utils/chessops";
import { describeMove, listAllLegalMoves } from "@/utils/coach";
import { headerName, VARIANTS } from "@/utils/variants";

const { engine, engine2, getBestMovesMock, bestMovesListeners } = vi.hoisted(() => ({
  engine: {
    type: "local",
    id: "engine-1",
    name: "Test Engine",
    version: "1.0",
    path: "/tmp/engine",
    loaded: true,
    settings: [],
  },
  engine2: {
    type: "local",
    id: "engine-2",
    name: "Second Engine",
    version: "1.0",
    path: "/tmp/engine2",
    loaded: true,
    settings: [],
  },
  getBestMovesMock: vi.fn(),
  bestMovesListeners: [] as ((event: { payload: BestMovesPayload }) => void)[],
}));
getBestMovesMock.mockResolvedValue(null);

const { stopEngineMock, killEngineMock } = vi.hoisted(() => ({
  stopEngineMock: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  killEngineMock: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@/bindings", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/bindings")>();
  return {
    ...actual,
    commands: { ...actual.commands, stopEngine: stopEngineMock },
    events: {
      ...actual.events,
      bestMovesPayload: {
        listen: async (handler: (event: { payload: BestMovesPayload }) => void) => {
          bestMovesListeners.push(handler);
          return () => {
            const index = bestMovesListeners.indexOf(handler);
            if (index >= 0) bestMovesListeners.splice(index, 1);
          };
        },
      },
    },
  };
});

vi.mock("@/utils/engines", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/utils/engines")>();
  return { ...actual, getBestMoves: getBestMovesMock, killEngine: killEngineMock };
});

vi.mock("@/state/atoms", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/state/atoms")>();
  const { atom } = await import("jotai");
  return { ...actual, enginesAtom: atom([engine, engine2]) };
});

vi.mock("@mantine/core", () => {
  const Container = ({ children }: { children?: ReactNode }) => <div>{children}</div>;
  type SelectItem = string | { value: string; label: string };
  const Select = ({
    data = [],
    value,
    onChange,
  }: {
    data?: SelectItem[];
    value?: string | null;
    onChange?: (value: string) => void;
  }) => (
    <select value={value ?? ""} onChange={(event) => onChange?.(event.currentTarget.value)}>
      {data.map((item) => {
        const option = typeof item === "string" ? { value: item, label: item } : item;
        return (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        );
      })}
    </select>
  );
  const NumberInput = ({
    value,
    onChange,
    min,
    max,
  }: {
    value?: number | string;
    onChange?: (value: number) => void;
    min?: number;
    max?: number;
  }) => (
    <input
      type="number"
      value={value}
      min={min}
      max={max}
      onChange={(event) => onChange?.(Number(event.target.value))}
    />
  );
  return { Portal: Container, ScrollArea: Container, Select, NumberInput };
});

const line = (uci: string, san: string, cp: number, depth = 12): BestMoves => ({
  nodes: 1000,
  depth,
  score: { value: { type: "cp", value: cp }, wdl: null },
  uciMoves: [uci],
  sanMoves: [san],
  multipv: 1,
  nps: 1000,
});

const container = document.createElement("div");
document.body.append(container);
let root = createRoot(container);

afterEach(async () => {
  act(() => root.unmount());
  await flush();
  container.innerHTML = "";
  root = createRoot(container);
  localStorage.removeItem("wb-explain-moves-engine");
  getBestMovesMock.mockClear();
  stopEngineMock.mockClear();
  killEngineMock.mockClear();
  bestMovesListeners.length = 0;
});

function emitBestMoves(payload: BestMovesPayload) {
  for (const listener of [...bestMovesListeners]) listener({ payload });
}

const START_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const AFTER_E4_FEN = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";

async function flush() {
  await act(async () => {});
}

async function render(
  fen: string,
  engineKey: string,
  lines: BestMoves[],
  variant = "standard",
  open = true,
) {
  const store = createStore();
  store.set(activeTabAtom, "tab-1");
  store.set(explainMovesOpenAtom, open);
  store.set(engineMovesFamily({ tab: "tab-1", engine: engine.id }), new Map([[engineKey, lines]]));
  act(() =>
    root.render(
      <Provider store={store}>
        <ExplainMovesModal fen={fen} engineKey={engineKey} variant={variant} />
      </Provider>,
    ),
  );
  await flush();
  return store;
}

function close(store: ReturnType<typeof createStore>) {
  act(() => store.set(explainMovesOpenAtom, false));
}

test("shows live engine lines from white's point of view when white is to move", async () => {
  await render(START_FEN, `${START_FEN}:`, [line("e2e4", "e4", 30)]);
  expect(container.textContent).toContain("e4");
  expect(container.textContent).toContain("+0.30");
});

test("flips scores for black after white moves", async () => {
  await render(AFTER_E4_FEN, `${AFTER_E4_FEN}:e2e4`, [line("e7e5", "e5", 30)]);
  expect(container.textContent).toContain("e5");
  expect(container.textContent).toContain("-0.30");
});

test("renders a crazyhouse drop line", async () => {
  const fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR[Q] w KQkq - 0 1";
  await render(fen, `${fen}:`, [line("Q@d4", "Q@d4", 0)], "crazyhouse");
  expect(container.textContent).toContain("Q@d4");
});

test("drives the selected engine at the legal-move maximum and kills it on close when it was idle", async () => {
  const store = await render(START_FEN, `${START_FEN}:`, [], "standard", false);

  act(() => store.set(explainMovesOpenAtom, true));
  await flush();
  // 20 legal moves from the start position.
  expect(getBestMovesMock).toHaveBeenLastCalledWith(
    engine,
    "tab-1",
    { t: "Time", c: 2000 },
    {
      fen: START_FEN,
      moves: [],
      extraOptions: [
        { name: "Threads", value: "1" },
        { name: "Hash", value: "64" },
        { name: "MultiPV", value: "20" },
      ],
    },
  );

  killEngineMock.mockClear();
  close(store);
  await flush();
  expect(killEngineMock).toHaveBeenCalledWith(engine, "tab-1");
});

test("closing kills an idle engine instead of leaving a process running", async () => {
  const store = await render(START_FEN, `${START_FEN}:`, [], "standard", true);
  await flush();
  killEngineMock.mockClear();

  close(store);
  await flush();
  expect(killEngineMock).toHaveBeenCalledWith(engine, "tab-1");
  // No dummy search is used to apply options before the kill.
  expect(getBestMovesMock).not.toHaveBeenCalledWith(
    engine,
    "tab-1",
    { t: "Time", c: 50 },
    expect.anything(),
  );
});

test("switching engine kills the previously selected engine when it was idle", async () => {
  const store = await render(START_FEN, `${START_FEN}:`, [], "standard", true);
  await flush();
  killEngineMock.mockClear();

  act(() => store.set(explainMovesEngineIdAtom, engine2.id));
  await flush();
  expect(killEngineMock).toHaveBeenCalledWith(engine, "tab-1");
});

test("closing the panel stops the explanation search on every engine it drove", async () => {
  const store = await render(START_FEN, `${START_FEN}:`, [], "standard", true);
  await flush();
  stopEngineMock.mockClear();

  close(store);
  await flush();
  expect(stopEngineMock).toHaveBeenCalledWith(engine.id, "tab-1");
});

test("reopening keeps driving every active engine at full MultiPV", async () => {
  const store = await render(START_FEN, `${START_FEN}:`, [], "standard", true);
  await flush();
  expect(getBestMovesMock).toHaveBeenLastCalledWith(
    engine,
    "tab-1",
    { t: "Time", c: 2000 },
    {
      fen: START_FEN,
      moves: [],
      extraOptions: [
        { name: "Threads", value: "1" },
        { name: "Hash", value: "64" },
        { name: "MultiPV", value: "20" },
      ],
    },
  );

  close(store);
  await flush();
  getBestMovesMock.mockClear();

  act(() => store.set(explainMovesOpenAtom, true));
  await flush();
  expect(getBestMovesMock).toHaveBeenCalledWith(
    engine,
    "tab-1",
    { t: "Time", c: 2000 },
    {
      fen: START_FEN,
      moves: [],
      extraOptions: [
        { name: "Threads", value: "1" },
        { name: "Hash", value: "64" },
        { name: "MultiPV", value: "20" },
      ],
    },
  );
});

test("explains the selected move and restores the live explain search", async () => {
  await render(START_FEN, `${START_FEN}:`, [line("e2e4", "e4", 30)]);
  const moveSelect = container.querySelectorAll("select")[1] as HTMLSelectElement;
  const a3 = [...moveSelect.options].find((option) => option.textContent === "a3");
  expect(a3).toBeTruthy();
  getBestMovesMock.mockClear();

  act(() => {
    moveSelect.value = a3!.value;
    moveSelect.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await flush();

  expect(getBestMovesMock).toHaveBeenCalledWith(
    engine,
    "tab-1",
    { t: "Time", c: 2000 },
    expect.objectContaining({
      fen: START_FEN,
      moves: ["a2a3"],
    }),
  );

  emitBestMoves({
    engine: engine.id,
    tab: "tab-1",
    fen: START_FEN,
    moves: ["a2a3"],
    progress: 100,
    bestLines: [line("e7e5", "e5", -150)],
  });
  await flush();
  await flush();

  expect(container.textContent).toContain("a3");
  expect(container.textContent).toContain("-1.50");
  expect(container.textContent).toContain("Moves pawn to a3");
  expect(container.textContent).toContain("e5");
  expect(getBestMovesMock).toHaveBeenLastCalledWith(
    engine,
    "tab-1",
    { t: "Time", c: 2000 },
    expect.objectContaining({
      fen: START_FEN,
      moves: [],
      extraOptions: expect.arrayContaining([{ name: "MultiPV", value: "20" }]),
    }),
  );
});

test("every variant's legal moves can be described", () => {
  for (const info of VARIANTS) {
    const variant = headerName(info);
    const [pos] = positionFromFen(info.startFen(), variant);
    expect(pos, variant).not.toBeNull();
    const moves = listAllLegalMoves(pos!, variant);
    expect(moves.length, variant).toBeGreaterThan(0);
    for (const move of moves) {
      const desc = describeMove(pos!, move);
      expect(desc.uci, `${variant} ${JSON.stringify(move)}`).toBeTruthy();
      expect(desc.from, variant).toBeTruthy();
      expect(desc.to, variant).toBeTruthy();
    }
  }
});

test("chess960 castling matches the engine's king-to-rook uci while standard keeps king-to-target", () => {
  const fen = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";
  const ucisFor = (variant: string) => {
    const [pos] = positionFromFen(fen, variant);
    return listAllLegalMoves(pos!, variant).map((move) => describeMove(pos!, move).uci);
  };
  expect(ucisFor("Chess960")).toContain("e1h1");
  expect(ucisFor("Chess960")).toContain("e1a1");
  expect(ucisFor("Standard")).toContain("e1g1");
  expect(ucisFor("Standard")).toContain("e1c1");
});

test("every variant stays describable through a short game", () => {
  for (const info of VARIANTS) {
    const variant = headerName(info);
    const [initial] = positionFromFen(info.startFen(), variant);
    expect(initial, variant).not.toBeNull();
    const pos = initial!;
    for (let ply = 0; ply < 10 && !pos.isEnd(); ply++) {
      const moves = listAllLegalMoves(pos, variant);
      expect(moves.length, `${variant} ply ${ply}`).toBeGreaterThan(0);
      for (const move of moves) {
        const desc = describeMove(pos, move);
        expect(desc.uci, `${variant} ply ${ply}`).toBeTruthy();
      }
      pos.play(moves[0]);
    }
  }
});
