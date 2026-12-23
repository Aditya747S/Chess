import { createStore } from "jotai";
import { describe, expect, test } from "vitest";
import { activeTabAtom, boardEditingFamily, tabsAtom } from "@/state/atoms";
import { positionSetupActiveAtom } from "./positionSetup";

describe("positionSetupActiveAtom", () => {
  test("follows the active tab's editing state", () => {
    const store = createStore();
    store.set(tabsAtom, [
      { name: "t", value: "tab-1", type: "analysis", gameOrigin: { kind: "none" } },
    ]);
    store.set(activeTabAtom, "tab-1");

    expect(store.get(positionSetupActiveAtom)).toBe(false);
    store.set(boardEditingFamily("tab-1"), true);
    expect(store.get(positionSetupActiveAtom)).toBe(true);
    store.set(boardEditingFamily("tab-1"), false);
    expect(store.get(positionSetupActiveAtom)).toBe(false);
  });
});
