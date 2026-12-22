import { describe, expect, test } from "vitest";
import { visibleEngineIdSet } from "@/state/atoms";
import type { Engine, LocalEngine } from "@/utils/engines";

const engine = (id: string): LocalEngine => ({
  type: "local",
  id,
  name: id,
  version: "",
  path: `/engines/${id}`,
});

describe("visible engine ids", () => {
  test("shows pinned engines plus the engine playing the game", () => {
    const engines: Engine[] = [engine("a"), engine("b"), engine("c")];
    const visible = visibleEngineIdSet(engines, ["b"], new Set(["c"]));
    expect([...visible].sort()).toEqual(["b", "c"]);
  });

  test("shows only the opponent engine when nothing is pinned", () => {
    const engines: Engine[] = [engine("a"), engine("b")];
    expect([...visibleEngineIdSet(engines, [], new Set(["b"]))]).toEqual(["b"]);
  });

  test("falls back to every engine when nothing is pinned and no game runs", () => {
    const engines: Engine[] = [engine("a"), engine("b")];
    expect([...visibleEngineIdSet(engines, [], new Set())].sort()).toEqual(["a", "b"]);
  });

  test("an unknown pinned id does not resurrect every engine", () => {
    const engines: Engine[] = [engine("a")];
    expect([...visibleEngineIdSet(engines, ["deleted"], new Set())]).toEqual([]);
  });
});
