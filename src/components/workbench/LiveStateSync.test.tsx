import { getDefaultStore } from "jotai";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, test } from "vitest";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { workbenchLiveClocksAtom } from "@/state/workbench";
import { createTreeStore } from "@/state/store/tree";
import { LiveStateSync } from "./LiveStateSync";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let cleanup: (() => void) | undefined;
afterEach(() => cleanup?.());

async function renderSync(
  store: ReturnType<typeof createTreeStore>,
  props: React.ComponentProps<typeof LiveStateSync> = {},
) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => {
    root.render(
      <TreeStateContext.Provider value={store}>
        <LiveStateSync {...props} />
      </TreeStateContext.Provider>,
    );
    await new Promise((resolve) => setTimeout(resolve, 50));
  });
  cleanup = () => {
    act(() => root.unmount());
    container.remove();
  };
}

test("analysis game clocks come from move annotations", async () => {
  const store = createTreeStore();
  store.getState().makeMove({ payload: "e4", clock: 598_200 });
  store.getState().makeMove({ payload: "e5", clock: 598_500 });
  store.getState().setHeaders({ ...store.getState().headers, time_control: "600+2" });

  await renderSync(store);

  expect(getDefaultStore().get(workbenchLiveClocksAtom)).toEqual({
    whiteTime: 598.2,
    blackTime: 598.5,
    turn: "white",
    isPlaying: false,
  });
});

test("live clock owner is not overwritten by analysis fallback", async () => {
  const store = createTreeStore();
  store.getState().makeMove({ payload: "e4", clock: 598_200 });
  const liveClocks = {
    whiteTime: 590.1,
    blackTime: 598.5,
    turn: "white" as const,
    isPlaying: true,
  };
  getDefaultStore().set(workbenchLiveClocksAtom, liveClocks);

  await renderSync(store, { manageClocks: false });

  expect(getDefaultStore().get(workbenchLiveClocksAtom)).toEqual(liveClocks);
});
