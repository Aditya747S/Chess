import { createStore } from "jotai";
import { describe, expect, test } from "vitest";
import {
  activeTabAtom,
  coachAtom,
  currentGameStateAtom,
  currentPlayersAtom,
  currentThreatAtom,
  playingEngineIdsAtom,
  tabsAtom,
} from "@/state/atoms";
import { assistedCalcOpenAtom, competitionModeAtom, engineTournamentRunAtom, kibitzerNeededAtom } from "@/state/workbench";
import type { Tab } from "@/utils/tabs";
import type { LocalEngine } from "@/utils/engines";
import {
  asKibitzerInstance,
  findCompatibleKibitzers,
  findDefaultKibitzer,
  findKibitzerEngines,
} from "@/utils/kibitzers";

const engine = (id: string, variantSupport = false): LocalEngine => ({
  type: "local",
  id,
  name: id,
  version: "1",
  path: `/engines/${id}`,
  settings: variantSupport ? [{ name: "UCI_Variant", value: "chess" }] : [],
});

const matrix = { standard: { blitz: "sf", long: "sf" }, antichess: { blitz: "fairy" } };

describe("findDefaultKibitzer", () => {
  test("picks the variant's default engine when it is available", () => {
    const engines = [engine("sf"), engine("fairy", true)];
    expect(findDefaultKibitzer(engines, new Set(), "Antichess", matrix)?.id).toBe("fairy");
  });

  test("skips the engine that is playing the game", () => {
    const engines = [engine("sf")];
    expect(findDefaultKibitzer(engines, new Set(["sf"]), "Standard", matrix)).toBeNull();
  });

  test("skips engines that cannot handle the variant", () => {
    const engines = [engine("sf")];
    expect(findDefaultKibitzer(engines, new Set(), "Antichess", matrix)).toBeNull();
  });

  test("only counts loaded, non-playing, variant-capable kibitzers", () => {
    const engines = [
      { ...engine("sf"), loaded: true },
      { ...engine("fairy", true), loaded: true },
      { ...engine("offline", true), loaded: false },
    ];
    expect(findCompatibleKibitzers(engines, new Set(), "Antichess").map((e) => e.id)).toEqual([
      "fairy",
    ]);
    expect(findCompatibleKibitzers(engines, new Set(["fairy"]), "Antichess")).toEqual([]);
    expect(findCompatibleKibitzers(engines, new Set(), "Standard").map((e) => e.id)).toEqual([
      "sf",
      "fairy",
    ]);
  });

  test("starts at most one separate kibitzer process", () => {
    const engines = [
      { ...engine("sf"), loaded: true },
      { ...engine("fairy", true), loaded: true },
    ];
    expect(findKibitzerEngines(engines, new Set(), "Standard").map((item) => item.id)).toEqual([
      "sf",
    ]);
  });

  test("prefers the configured default kibitzer over another loaded engine", () => {
    const engines = [
      { ...engine("sf"), loaded: true },
      { ...engine("fairy", true), loaded: true },
    ];
    expect(
      findKibitzerEngines(engines, new Set(), "Standard", {
        standard: { long: "fairy" },
      }).map((item) => item.id),
    ).toEqual(["fairy"]);
  });

  test("reuses the playing binary as a separate kibitzer process", () => {
    const engines = [{ ...engine("sf"), loaded: true }];
    const [kibitzer] = findKibitzerEngines(engines, new Set(["sf"]), "Standard");
    expect(kibitzer.id).toBe("sf::kibitzer");
    expect(kibitzer.type).toBe("local");
    if (kibitzer.type === "local") expect(kibitzer.path).toBe("/engines/sf");
  });

  test("falls back to the variant's default engine when none is loaded", () => {
    const [kibitzer] = findKibitzerEngines([engine("sf")], new Set(), "Standard", matrix);
    expect(kibitzer.id).toBe("sf::kibitzer");
    expect(kibitzer.loaded).toBe(true);
  });

  test("synthetic kibitzers are treated as loaded so board arrows include them", () => {
    const synthetic = asKibitzerInstance(engine("sf"));
    expect(synthetic.loaded).toBe(true);
  });
});

describe("playingEngineIdsAtom", () => {
  const setup = (gameState: "playing" | "gameOver", tabType: Tab["type"]) => {
    const store = createStore();
    store.set(tabsAtom, [{ value: "t1", name: "Tab", type: tabType, gameOrigin: { kind: "none" } }]);
    store.set(activeTabAtom, "t1");
    store.set(currentGameStateAtom, gameState);
    store.set(currentPlayersAtom, {
      white: { type: "engine", name: "sf", engine: engine("sf") },
      black: { type: "human", name: "player" },
    } as never);
    return store;
  };

  test("excludes the playing engine only while a game is running", () => {
    expect([...setup("playing", "play").get(playingEngineIdsAtom)]).toEqual(["sf"]);
    expect([...setup("gameOver", "play").get(playingEngineIdsAtom)]).toEqual([]);
    expect([...setup("playing", "analysis").get(playingEngineIdsAtom)]).toEqual([]);
  });

  test("shows competition chrome for live matches and tournaments", () => {
    const store = setup("playing", "play");
    store.set(currentPlayersAtom, {
      white: { type: "engine", name: "sf", engine: engine("sf") },
      black: { type: "engine", name: "fairy", engine: engine("fairy", true) },
    } as never);
    expect(store.get(competitionModeAtom)).toBe("match");

    store.set(currentGameStateAtom, "gameOver");
    expect(store.get(competitionModeAtom)).toBeNull();

    store.set(engineTournamentRunAtom, { completed: false } as never);
    expect(store.get(competitionModeAtom)).toBe("tournament");
    store.set(engineTournamentRunAtom, { completed: true } as never);
    expect(store.get(competitionModeAtom)).toBeNull();
  });
});

describe("kibitzerNeededAtom", () => {
  const playStore = () => {
    const store = createStore();
    store.set(tabsAtom, [
      { value: "t1", name: "Play", type: "play", gameOrigin: { kind: "none" } },
    ]);
    store.set(activeTabAtom, "t1");
    store.set(currentGameStateAtom, "playing");
    return store;
  };

  test("stays off until an engine-backed coach feature is on", () => {
    const store = playStore();
    expect(store.get(kibitzerNeededAtom)).toBe(false);
    store.set(coachAtom, (prev) => ({ ...prev, dynamicHints: true }));
    expect(store.get(kibitzerNeededAtom)).toBe(true);
  });

  test("never starts a kibitzer outside a live play game", () => {
    const store = createStore();
    store.set(tabsAtom, [
      { value: "t1", name: "Analysis", type: "analysis", gameOrigin: { kind: "none" } },
    ]);
    store.set(activeTabAtom, "t1");
    store.set(coachAtom, (prev) => ({ ...prev, enabled: true }));
    store.set(currentThreatAtom, true);
    store.set(assistedCalcOpenAtom, true);
    expect(store.get(kibitzerNeededAtom)).toBe(false);

    const play = playStore();
    play.set(coachAtom, (prev) => ({ ...prev, enabled: true }));
    play.set(currentGameStateAtom, "gameOver");
    expect(play.get(kibitzerNeededAtom)).toBe(false);
  });

  test("threat view and assisted calculation request a kibitzer", () => {
    const store = playStore();
    store.set(currentThreatAtom, true);
    expect(store.get(kibitzerNeededAtom)).toBe(true);
    store.set(currentThreatAtom, false);
    store.set(assistedCalcOpenAtom, true);
    expect(store.get(kibitzerNeededAtom)).toBe(true);
  });
});
