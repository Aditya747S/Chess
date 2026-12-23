import { useAtomValue, useSetAtom } from "jotai";
import { useContext, useEffect, useMemo, useRef } from "react";
import { useStore } from "zustand";
import { activeTabAtom, primaryKibitzerFamily, tabEngineSettingsFamily } from "@/state/atoms";
import {
  autoAnalysisActiveFamily,
  autoAnalysisEnabledAtom,
  autoAnalysisSourceFamily,
} from "@/state/autoAnalysis";
import { positionSetupActiveAtom } from "@/state/positionSetup";
import { positionFromFen } from "@/utils/chessops";
import type { EngineSettings } from "@/utils/engines";
import { isKibitzerInstance } from "@/utils/kibitzers";
import { TreeStateContext } from "../common/TreeStateContext";

/** Two or three lines are enough to score the played move against the best. */
const AUTO_MULTIPV = 3;

/**
 * Feeds the notation annotator with the current tree and makes sure the
 * primary kibitzer is searching it. It never starts an engine: the eval
 * listener owns the process and the kibitzer gate in workbench.ts.
 */
function AutoAnalysisController() {
  const store = useContext(TreeStateContext)!;
  const activeTab = useAtomValue(activeTabAtom);
  const enabled = useAtomValue(autoAnalysisEnabledAtom);
  const setupActive = useAtomValue(positionSetupActiveAtom);

  const variant = useStore(store, (state) => state.headers.variant);
  const root = useStore(store, (state) => state.root);
  const currentNode = useStore(store, (state) => state.currentNode());

  const kibitzer = useAtomValue(primaryKibitzerFamily(variant));
  const tab = activeTab ?? "";

  const gameOver = useMemo(() => {
    const [position] = positionFromFen(currentNode.fen, variant);
    return position?.isEnd() ?? false;
  }, [currentNode.fen, variant]);

  const shouldRun = enabled && !setupActive && !gameOver && Boolean(kibitzer) && Boolean(tab);
  const canAnnotate = enabled && !setupActive && Boolean(kibitzer) && Boolean(tab);

  const setSource = useSetAtom(autoAnalysisSourceFamily(tab));
  const setActive = useSetAtom(autoAnalysisActiveFamily(tab));
  useEffect(() => {
    if (!tab) return;
    setSource(
      canAnnotate && kibitzer
        ? {
            engineId: kibitzer.id,
            rootFen: root.fen,
            variant: variant ?? null,
            root,
          }
        : null,
    );
    setActive(shouldRun);
  }, [tab, canAnnotate, shouldRun, kibitzer, root, variant, setSource, setActive]);

  // Closing the board must release the source so the kibitzer gate drops it.
  const cleanup = useRef({ tab, setSource, setActive });
  cleanup.current = { tab, setSource, setActive };
  useEffect(
    () => () => {
      const { tab: lastTab, setSource: setLastSource, setActive: setLastActive } = cleanup.current;
      if (!lastTab) return;
      setLastSource(null);
      setLastActive(false);
    },
    [],
  );

  // Ask the shared kibitzer for a few lines while auto analysis is on. The
  // engine process and its lifecycle stay with the eval listener.
  const settingsAtom = useMemo(
    () =>
      tabEngineSettingsFamily({
        tab,
        engineId: kibitzer?.id ?? "",
        defaultSettings: kibitzer?.type === "local" ? (kibitzer.settings ?? undefined) : undefined,
        defaultGo: kibitzer?.go ?? undefined,
        defaultEnabled: kibitzer ? isKibitzerInstance(kibitzer.id) : false,
      }),
    [tab, kibitzer],
  );
  const settings = useAtomValue(settingsAtom);
  const setSettings = useSetAtom(settingsAtom);
  const latestSettings = useRef<EngineSettings>(settings.settings);
  latestSettings.current = settings.settings;

  useEffect(() => {
    if (!shouldRun) return;
    const previous = latestSettings.current;
    const current = Number(
      previous.find((option) => option.name.toLowerCase() === "multipv")?.value ?? 1,
    );
    if (current < AUTO_MULTIPV) {
      setSettings((state) => ({
        ...state,
        settings: [
          ...previous.filter((option) => option.name.toLowerCase() !== "multipv"),
          { name: "MultiPV", value: String(AUTO_MULTIPV) },
        ],
      }));
    }
    return () => {
      setSettings((state) => {
        // Leave a value the user changed by hand alone.
        const latest = Number(
          state.settings.find((option) => option.name.toLowerCase() === "multipv")?.value ?? 1,
        );
        return latest === AUTO_MULTIPV ? { ...state, settings: previous } : state;
      });
    };
  }, [shouldRun, setSettings]);

  return null;
}

export default AutoAnalysisController;
