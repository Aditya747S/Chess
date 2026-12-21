import { act, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, test } from "vitest";
import { ResizableSplit } from "./ResizableSplit";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let cleanup: (() => void) | undefined;
afterEach(() => {
  cleanup?.();
  localStorage.clear();
});

async function render(node: ReactNode) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => root.render(node));
  cleanup = () => {
    act(() => root.unmount());
    container.remove();
  };
  return container;
}

test("keyboard resizing moves the divider and persists the ratio", async () => {
  const container = await render(
    <ResizableSplit storageKey="test-split">
      <div>left</div>
      <div>right</div>
    </ResizableSplit>,
  );
  const split = container.firstElementChild as HTMLElement;
  const handle = container.querySelector('[role="separator"]') as HTMLElement;
  expect(split.style.getPropertyValue("--split-percent")).toBe("50%");

  await act(async () => {
    handle.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
  });

  expect(split.style.getPropertyValue("--split-percent")).toBe("52%");
  expect(localStorage.getItem("ag-split:test-split")).toBe("52");
});

test("a single child fills the space without a divider", async () => {
  const container = await render(
    <ResizableSplit>
      <div>only</div>
    </ResizableSplit>,
  );
  expect(container.querySelector('[role="separator"]')).toBeNull();
});
