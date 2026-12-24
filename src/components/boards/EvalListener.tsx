import { parseUci } from "chessops";
import { INITIAL_FEN, makeFen } from "chessops/fen";
import equal from "fast-deep-equal";
import { useAtom, useAtomValue } from "jotai";
import { startTransition, useContext, useEffect, useMemo, useRef } from "react";
import { match } from "ts-pattern";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { type EngineOptions, events, type GoMode } from "@/bindings";
import {
  activeTabAtom,
  currentTabAtom,
  currentThreatAtom,
  engineMovesFamily,
  engineProgressFamily,
  enginesAtom,
  firstEngineWithLinesFamily,
  kibitzerEnginesFamily,
  playingEngineIdsAtom,
  tabEngineSettingsFamily,
  visibleEngineIdsAtom,
} from "@/state/atoms";
import { explainEngineOwnerAtom, kibitzerNeededAtom } from "@/state/workbench";
import { positionSetupActiveAtom } from "@/state/positionSetup";
import { getVariationLine } from "@/utils/chess";
import { getBestMoves as chessdbGetBestMoves } from "@/utils/chessdb/api";
import { positionFromFen, swapMove } from "@/utils/chessops";
import {
  type Engine,
  type LocalEngine,
  engineSupportsVariant,
  getBestMoves as localGetBestMoves,
  killEngine,
  stopEngine,
} from "@/utils/engines";
import { getBestMoves as lichessGetBestMoves } from "@/utils/lichess/api";
import { isKibitzerInstance } from "@/utils/kibitzers";
import { useThrottledEffect } from "@/utils/misc";
import { rulesFromVariant } from "@/utils/variants";
import { TreeStateContext } from "../common/TreeStateContext";

function EvalListener() {
  const [engines] = useAtom(enginesAtom);
  const activeTab = useAtomValue(activeTabAtom);
  const explainEngineOwner = useAtomValue(explainEngineOwnerAtom);
  const threat = useAtomValue(currentThreatAtom);
  const store = useContext(TreeStateContext)!;
  const fen = useStore(store, (s) => s.root.fen);
  const variant = useStore(store, (s) => s.headers.variant);
  const variantRules = rulesFromVariant(variant);
  const isVariantPosition = variantRules !== "chess";

  const moves = useStore(
    store,
    useShallow((s) => getVariationLine(s.root, s.position, false, s.headers.variant)),
  );

  const { isGameOver, isCheck, finalFen } = useMemo(() => {
    const [pos] = positionFromFen(fen, variant);
    if (pos) {
      for (const uci of moves) {
        const move = parseUci(uci);
        if (!move) {
          console.log("Invalid move", uci);
          break;
        }
        pos.play(move);
      }
    }
    return {
      isGameOver: pos?.isEnd() ?? false,
      isCheck: pos?.isCheck() ?? false,
      finalFen: pos ? makeFen(pos.toSetup()) : null,
    };
  }, [fen, variant, moves]);

  const effectiveThreat = (threat as boolean) && !isCheck;

  const { searchingFen, searchingMoves } = useMemo(
    () =>
      match(effectiveThreat)
        .with(true, () => ({
          searchingFen: swapMove(finalFen || INITIAL_FEN),
          searchingMoves: [],
        }))
        .with(false, () => ({
          searchingFen: fen,
          searchingMoves: moves,
        }))
        .exhaustive(),
    [fen, moves, effectiveThreat, finalFen],
  );

  const firstEngineWithLines = useAtomValue(
    firstEngineWithLinesFamily({
      fen: searchingFen,
      gameMoves: searchingMoves,
      variant,
    }),
  );

  const kibitzersNeeded = useAtomValue(kibitzerNeededAtom);
  const kibitzerEngines = useAtomValue(kibitzerEnginesFamily(variant));
  const visibleEngineIds = useAtomValue(visibleEngineIdsAtom);
  const analysisEngines = useMemo(() => {
    const byId = new Map<string, Engine>();
    for (const engine of engines ?? []) {
      if (engine.loaded && visibleEngineIds.has(engine.id)) byId.set(engine.id, engine);
    }
    // A kibitzer may be a second process of an engine that is also playing.
    if (kibitzersNeeded) {
      for (const engine of kibitzerEngines) byId.set(engine.id, engine);
    }
    // Explain Moves may drive a loaded engine that is not pinned or visible.
    if (explainEngineOwner?.tab === activeTab) {
      for (const engine of engines ?? []) {
        if (explainEngineOwner.engines.includes(engine.id)) byId.set(engine.id, engine);
      }
    }
    return [...byId.values()];
  }, [engines, kibitzerEngines, kibitzersNeeded, visibleEngineIds, explainEngineOwner, activeTab]);

  const kibitzerIds = useMemo(
    () => new Set(kibitzersNeeded ? kibitzerEngines.map((engine) => engine.id) : []),
    [kibitzersNeeded, kibitzerEngines],
  );

  return analysisEngines.map((e) => (
    <EngineListener
      key={e.id}
      engine={e}
      isKibitzer={kibitzerIds.has(e.id)}
      firstEngineWithLines={firstEngineWithLines}
      isGameOver={isGameOver}
      finalFen={finalFen || ""}
      searchingFen={searchingFen}
      searchingMoves={searchingMoves}
      fen={fen}
      moves={moves}
      threat={effectiveThreat}
      isCheck={isCheck}
      isAntichess={isVariantPosition}
      variant={variant}
    />
  ));
}

function EngineListener({
  engine,
  isKibitzer,
  firstEngineWithLines,
  isGameOver,
  isCheck,
  finalFen,
  searchingFen,
  searchingMoves,
  fen,
  moves,
  threat,
  isAntichess,
  variant,
}: {
  engine: Engine;
  isKibitzer: boolean;
  firstEngineWithLines: string | null;
  isGameOver: boolean;
  isCheck: boolean;
  finalFen: string;
  searchingFen: string;
  searchingMoves: string[];
  fen: string;
  moves: string[];
  threat: boolean;
  isAntichess: boolean;
  variant?: string | null;
}) {
  const store = useContext(TreeStateContext)!;
  const setScore = useStore(store, (s) => s.setScore);
  const activeTab = useAtomValue(activeTabAtom);
  const currentTab = useAtomValue(currentTabAtom);
  const explainEngineOwner = useAtomValue(explainEngineOwnerAtom);
  const isExplainOwned =
    explainEngineOwner?.tab === activeTab && explainEngineOwner.engines.includes(engine.id);
  const variantRules = rulesFromVariant(variant);

  const [, setProgress] = useAtom(engineProgressFamily({ engine: engine.id, tab: activeTab! }));

  const [, setEngineVariation] = useAtom(engineMovesFamily({ engine: engine.id, tab: activeTab! }));
  // A kibitzer process is always on; it is not one of the user's tab engines.
  const kibitzerProcess = isKibitzerInstance(engine.id);
  const [settings] = useAtom(
    tabEngineSettingsFamily({
      engineId: engine.id,
      defaultSettings: engine.settings ?? undefined,
      defaultGo: engine.go ?? undefined,
      defaultEnabled: false,
      tab: activeTab!,
    }),
  );
  const enabled = settings.enabled;
  const kibitzersNeeded = useAtomValue(kibitzerNeededAtom);
  const positionSetupActive = useAtomValue(positionSetupActiveAtom);
  const playingIds = useAtomValue(playingEngineIdsAtom);
  const isPlayingEngine = playingIds.has(engine.id);
  const isActive =
    !positionSetupActive && (enabled || isPlayingEngine || isExplainOwned || isKibitzer);

  // Cleanup effects read the latest committed values: a stale closure must not
  // kill an engine another feature still needs.
  const live = useRef({
    enabled,
    isExplainOwned,
    isKibitzerNeeded: kibitzersNeeded,
    isPlayingEngine,
    isKibitzerProcess: kibitzerProcess,
    isKibitzerBorrowed: isKibitzer && !kibitzerProcess,
    activeTab,
  });
  live.current = {
    enabled,
    isExplainOwned,
    isKibitzerNeeded: kibitzersNeeded,
    isPlayingEngine,
    isKibitzerProcess: kibitzerProcess,
    isKibitzerBorrowed: isKibitzer && !kibitzerProcess,
    activeTab,
  };

  // Leaving the board (tab switch, route change, unmount) releases kibitzer
  // processes owned by this listener. Infinite analysis (enabled analysis
  // engines) keeps running in the background; Explain Moves and playing engines
  // are also left alone.
  useEffect(() => {
    if (engine.type !== "local" || !activeTab) return;
    const localEngine = engine as LocalEngine;
    const tab = activeTab;
    const startedAsKibitzer = isKibitzer;
    const startedAsKibitzerProcess = kibitzerProcess;
    const startedEnabled = enabled;
    const startedExplainOwned = isExplainOwned;
    const startedIsPlayingEngine = isPlayingEngine;
    const startedTabType = currentTab?.type;
    return () => {
      const state = live.current;
      const tabChanged = state.activeTab !== tab;
      // On a tab switch judge the hidden tab by what it was doing when it
      // started, not by the destination tab's settings.
      const wasKibitzerProcess = tabChanged ? startedAsKibitzerProcess : state.isKibitzerProcess;
      const wasKibitzer = tabChanged
        ? startedAsKibitzer
        : state.isKibitzerProcess || state.isKibitzerBorrowed;
      const wasEnabled = tabChanged ? startedEnabled : state.enabled;
      const wasExplainOwned = tabChanged ? startedExplainOwned : state.isExplainOwned;
      const wasPlayingEngine = tabChanged ? startedIsPlayingEngine : state.isPlayingEngine;
      // Any non-playing engine started in a play tab is that game's kibitzer.
      const wasPlayKibitzer = startedTabType === "play" && !wasPlayingEngine;
      if (!wasKibitzerProcess && !wasKibitzer && !(tabChanged && wasPlayKibitzer)) return;
      // Explain Moves restarts and restores the process itself.
      if (wasExplainOwned) return;
      // A playing game may still need its bestmove: stop, never kill.
      if (wasPlayingEngine) {
        void stopEngine(localEngine, tab).catch(() => {});
        return;
      }
      // Kibitzers watch only their current tab: release them on tab switch.
      if (wasKibitzerProcess || tabChanged) {
        void stopEngine(localEngine, tab)
          .catch(() => {})
          .then(() => killEngine(localEngine, tab))
          .catch(() => {});
        return;
      }
      // A kibitzer that is also an enabled analysis engine keeps running while
      // its feature stays on in the same tab.
      if (wasEnabled) return;
      if (state.isKibitzerNeeded) return;
      void stopEngine(localEngine, tab)
        .catch(() => {})
        .then(() => killEngine(localEngine, tab))
        .catch(() => {});
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [engine.id, engine.type, activeTab]);

  useEffect(() => {
    if (!isActive) return;
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) return;
    const unlisten = events.bestMovesPayload.listen(({ payload }) => {
      const ev = payload.bestLines;
      if (
        payload.engine === engine.id &&
        payload.tab === activeTab &&
        payload.fen === searchingFen &&
        equal(payload.moves, searchingMoves) &&
        (enabled || isPlayingEngine || isExplainOwned || isKibitzer) &&
        !isGameOver
      ) {
        startTransition(() => {
          setProgress(payload.progress);
          if (ev.length === 0) {
            return;
          }
          setEngineVariation((prev) => {
            const newMap = new Map(prev);
            newMap.set(`${searchingFen}:${searchingMoves.join(",")}`, ev);
            if (!threat && finalFen && !isCheck) {
              newMap.delete(`${swapMove(finalFen)}:`);
            }
            return newMap;
          });
          const shouldSetScore =
            firstEngineWithLines === engine.id || firstEngineWithLines === null;
          if (shouldSetScore) {
            setScore(ev[0].score);
          }
        });
      }
    });
    return () => {
      unlisten.then((f) => f());
    };
  }, [
    activeTab,
    setScore,
    enabled,
    isPlayingEngine,
    isExplainOwned,
    isKibitzer,
    isGameOver,
    isCheck,
    searchingFen,
    JSON.stringify(searchingMoves),
    engine.id,
    setEngineVariation,
    firstEngineWithLines,
    threat,
    fen,
    JSON.stringify(moves),
    finalFen,
  ]);

  const getBestMoves = useMemo(
    () =>
      match(engine.type)
        .with(
          "local",
          () => (fen: string, goMode: GoMode, options: EngineOptions) =>
            localGetBestMoves(engine as LocalEngine, fen, goMode, options),
        )
        .with("chessdb", () => chessdbGetBestMoves)
        .with("lichess", () => lichessGetBestMoves)
        .exhaustive(),
    [engine.type, engine],
  );

  useThrottledEffect(
    () => {
      // Position Setup is a scratchboard: the setup guard already aborted the
      // game and killed this tab's engines, and nothing may restart them until
      // the user leaves setup and picks a mode again.
      if (positionSetupActive) {
        if (engine.type === "local") {
          if (isPlayingEngine) {
            stopEngine(engine, activeTab!);
          } else {
            killEngine(engine, activeTab!);
          }
        }
        return;
      }
      // The Explain Moves panel owns this process while open: it restarts the
      // search with its own MultiPV settings and restores them on close, so two
      // drivers would keep cancelling each other.
      if (isExplainOwned) {
        return;
      }
      // The playing engine is driven by the game loop, but analysis still asks for
      // the process: get_best_moves refuses during the engine's own search and takes
      // it over while the game is merely pondering on the opponent's turn.
      if (enabled || isPlayingEngine || isKibitzer) {
        if (isAntichess && !engineSupportsVariant(engine, variant)) {
          if (engine.type === "local") {
            stopEngine(engine, activeTab!);
          }
          return;
        }
        if (isGameOver) {
          if (engine.type === "local") {
            stopEngine(engine, activeTab!);
          }
        } else {
          const baseOptions =
            settings.settings?.map((s) => ({
              name: s.name,
              value: s.value?.toString() || "",
            })) ?? [];
          const options = [
            ...baseOptions.filter((o) => o.name.toLowerCase() !== "uci_variant"),
            ...(isAntichess ? [{ name: "UCI_Variant", value: variantRules }] : []),
          ];
          getBestMoves(activeTab!, settings.go, {
            moves: searchingMoves,
            fen: searchingFen,
            extraOptions: options,
          }).then((moves) => {
            if (moves) {
              const [progress, bestMoves] = moves;
              setEngineVariation((prev) => {
                const newMap = new Map(prev);
                newMap.set(`${searchingFen}:${searchingMoves.join(",")}`, bestMoves);
                return newMap;
              });
              setProgress(progress);
            }
          });
        }
      } else {
        if (engine.type === "local") {
          // A playing game may still need its bestmove; anything else is idle.
          if (isPlayingEngine) {
            stopEngine(engine, activeTab!);
          } else {
            killEngine(engine, activeTab!);
          }
        }
      }
    },
    50,
    [
      enabled,
      isPlayingEngine,
      isKibitzer,
      JSON.stringify(settings.settings),
      settings.go,
      searchingFen,
      JSON.stringify(searchingMoves),
      isGameOver,
      isAntichess,
      variant,
      activeTab,
      getBestMoves,
      setEngineVariation,
      engine,
      isExplainOwned,
      positionSetupActive,
    ],
  );
  return null;
}

export default EvalListener;
