import { useAtomValue, useSetAtom, useStore } from "jotai";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { commands } from "@/bindings";
import { activeTabAtom, currentDetachedEngineAtom } from "@/state/atoms";
import { positionSetupActiveAtom } from "@/state/positionSetup";
import {
  assistedCalcOpenAtom,
  engineTournamentRunAtom,
  explainMovesOpenAtom,
  lastActionAtom,
  pendingGameStartAtom,
} from "@/state/workbench";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type JotaiStore = ReturnType<typeof useStore>;

/** What was open before setup closed it, so leaving setup can put it back. */
type SuspendedState = {
  explainMoves: boolean;
  assistedCalc: boolean;
  detachedEngine: string | null;
};

// Module-level so StrictMode's setup/cleanup cycle and tab remounts cannot kill
// the same engines twice or lose what was open before setup.
const suspendedByTab = new Map<string, SuspendedState>();

function suspendTab(tab: string, store: JotaiStore): boolean {
  if (suspendedByTab.has(tab)) return false;

  suspendedByTab.set(tab, {
    explainMoves: store.get(explainMovesOpenAtom),
    assistedCalc: store.get(assistedCalcOpenAtom),
    detachedEngine: store.get(currentDetachedEngineAtom),
  });

  const pending = store.get(pendingGameStartAtom);
  if (pending && (!pending.tab || pending.tab === tab)) {
    store.set(pendingGameStartAtom, null);
  }

  const tournament = store.get(engineTournamentRunAtom);
  if (tournament?.tabId === tab) {
    store.set(engineTournamentRunAtom, null);
    if (IS_TAURI) void commands.abortGame(tournament.activeGameId).catch(() => {});
  }

  store.set(explainMovesOpenAtom, false);
  store.set(assistedCalcOpenAtom, false);
  store.set(currentDetachedEngineAtom, null);

  if (IS_TAURI) {
    void commands.abortGame(`${tab}-game`).catch(() => {});
    void commands.killEngines(tab).catch(() => {});
  }
  return true;
}

function resumeTab(tab: string, store: JotaiStore): boolean {
  const saved = suspendedByTab.get(tab);
  if (!saved) return false;

  suspendedByTab.delete(tab);
  // The tournament is not resumed: its game was aborted on entry.
  store.set(explainMovesOpenAtom, saved.explainMoves);
  store.set(assistedCalcOpenAtom, saved.assistedCalc);
  store.set(currentDetachedEngineAtom, saved.detachedEngine);
  return true;
}

/**
 * Temporarily suspends engine searches, the backend game loop and
 * engine-driven windows while the active tab is in Position Setup. Settings
 * such as coach/kibitzer toggles are never changed: leaving setup simply
 * releases the gate and the normal listeners resume what is enabled.
 */
export function PositionSetupGuard() {
  const { t } = useTranslation();
  const store = useStore();
  const setStatus = useSetAtom(lastActionAtom);
  const active = useAtomValue(positionSetupActiveAtom);
  const tab = useAtomValue(activeTabAtom);

  const messages = {
    suspend: t("Workbench.PositionSetupSuspended", "Position Setup: engines and game paused"),
    resume: t("Workbench.PositionSetupResumed", "Position Setup closed"),
  };
  // Keep messages out of the effect deps so a language change cannot re-run
  // the suspension and kill the engines a second time.
  const messagesRef = useRef(messages);
  messagesRef.current = messages;

  useEffect(() => {
    if (!tab) return;

    if (!active) {
      if (resumeTab(tab, store)) setStatus(messagesRef.current.resume);
      return;
    }

    if (suspendTab(tab, store)) setStatus(messagesRef.current.suspend);

    return () => {
      if (resumeTab(tab, store)) setStatus(messagesRef.current.resume);
    };
  }, [active, tab, store, setStatus]);

  return null;
}

export default PositionSetupGuard;
