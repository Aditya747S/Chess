import { act, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { createStore, Provider } from "jotai";
import { afterEach, expect, test, vi } from "vitest";
import type { BestMoves } from "@/bindings";
import { ExplainMovesModal } from "@/components/panels/analysis/ExplainMovesModal";
import { activeTabAtom, engineMovesFamily } from "@/state/atoms";
import { explainMovesOpenAtom } from "@/state/workbench";
import { positionFromFen } from "@/utils/chessops";
import { describeMove, listAllLegalMoves } from "@/utils/coach";
import { headerName, VARIANTS } from "@/utils/variants";

const { engine, getBestMovesMock } = vi.hoisted(() => ({
  engine: {
    type: "local",
    id: "engine-1",
    name: "Test Engine",
    version: "1.0",
    path: "/tmp/engine",
    loaded: true,
    settings: [],
  },
  getBestMovesMock: vi.fn(),
}));
getBestMovesMock.mockResolvedValue(null);

vi.mock("@/utils/engines", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/utils/engines")>();
  return { ...actual, getBestMoves: getBestMovesMock };
});

vi.mock("@/state/atoms", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/state/atoms")>();
  const { atom } = await import("jotai");
  return { ...actual, enginesAtom: atom([engine]) };
});

vi.mock("@mantine/core", () => {
  const Container = ({ children }: { children?: ReactNode }) => <div>{children}</div>;
  return { Portal: Container, ScrollArea: Container };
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

afterEach(() => {
  act(() => root.unmount());
  container.innerHTML = "";
  root = createRoot(container);
  getBestMovesMock.mockClear();
});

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

test("restarts the shared search with MultiPV at the legal-move maximum and restores it", async () => {
  const store = await render(START_FEN, `${START_FEN}:`, [], "standard", false);

  act(() => store.set(explainMovesOpenAtom, true));
  await flush();
  // 20 legal moves from the start position.
  expect(getBestMovesMock).toHaveBeenLastCalledWith(
    engine,
    "tab-1",
    { t: "Infinite" },
    {
      fen: START_FEN,
      moves: [],
      extraOptions: [{ name: "MultiPV", value: "20" }],
    },
  );

  close(store);
  await flush();
  expect(getBestMovesMock).toHaveBeenLastCalledWith(
    engine,
    "tab-1",
    { t: "Infinite" },
    { fen: START_FEN, moves: [], extraOptions: [{ name: "MultiPV", value: "1" }] },
  );
});

test("reopening keeps driving every active engine at full MultiPV", async () => {
  const store = await render(START_FEN, `${START_FEN}:`, [], "standard", true);
  await flush();
  expect(getBestMovesMock).toHaveBeenLastCalledWith(
    engine,
    "tab-1",
    { t: "Infinite" },
    {
      fen: START_FEN,
      moves: [],
      extraOptions: [{ name: "MultiPV", value: "20" }],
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
    { t: "Infinite" },
    {
      fen: START_FEN,
      moves: [],
      extraOptions: [{ name: "MultiPV", value: "20" }],
    },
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
