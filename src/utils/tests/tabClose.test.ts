import { afterEach, describe, expect, it } from "vitest";
import { type Tab } from "@/utils/tabs";
import { tabHasUnsavedChanges } from "@/utils/tabClose";

function makeTab(overrides: Partial<Tab> = {}): Tab {
  return {
    name: "Analysis",
    value: "tab-1",
    type: "analysis",
    gameOrigin: { kind: "database", database: "db", gameId: 1 },
    ...overrides,
  };
}

afterEach(() => sessionStorage.clear());

describe("tabHasUnsavedChanges", () => {
  it("ignores missing tabs, play tabs and tabs with no game origin", () => {
    expect(tabHasUnsavedChanges(undefined)).toBe(false);
    expect(tabHasUnsavedChanges(makeTab({ type: "play" }))).toBe(false);
    expect(tabHasUnsavedChanges(makeTab({ gameOrigin: { kind: "none" } }))).toBe(false);
  });

  it("reads the dirty flag stored for the tab", () => {
    const tab = makeTab();
    expect(tabHasUnsavedChanges(tab)).toBe(false);
    sessionStorage.setItem(tab.value, JSON.stringify({ version: 0, state: { dirty: true } }));
    expect(tabHasUnsavedChanges(tab)).toBe(true);
  });
});
