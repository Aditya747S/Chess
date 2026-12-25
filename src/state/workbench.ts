import type { DrawShape } from "@lichess-org/chessground/draw";
import { atom } from "jotai";
import { atomWithStorage } from "jotai/utils";
import {
  coachAtom,
  currentGameStateAtom,
  currentPlayersAtom,
  currentTabAtom,
  currentThreatAtom,
} from "@/state/atoms";
import type { OpponentSettings } from "@/components/boards/OpponentForm";
import { positionSetupActiveAtom } from "@/state/positionSetup";
import type { TournamentRun } from "@/utils/tournament";
import type { VariantKey } from "@/utils/variants";

export type ClockStyle = "digital" | "dual-digital" | "vertical" | "minimal";

export const CLOCK_STYLES: { value: ClockStyle; label: string }[] = [
  { value: "digital", label: "Digital" },
  { value: "dual-digital", label: "Digital (Main + Move)" },
  { value: "vertical", label: "Vertical" },
  { value: "minimal", label: "Minimal" },
];

const STORAGE_OPTS = { getOnInit: true } as const;

/** Layout & chrome visibility */
export const ribbonCollapsedAtom = atomWithStorage<boolean>(
  "wb-ribbon-collapsed",
  false,
  undefined,
  STORAGE_OPTS,
);
export const showStatusBarAtom = atomWithStorage<boolean>(
  "wb-show-statusbar",
  true,
  undefined,
  STORAGE_OPTS,
);
export const showClockDockAtom = atomWithStorage<boolean>(
  "wb-show-clocks",
  true,
  undefined,
  STORAGE_OPTS,
);
export const clockStyleAtom = atomWithStorage<ClockStyle>(
  "wb-clock-style",
  "digital",
  undefined,
  STORAGE_OPTS,
);
export const showGameSetupDockAtom = atomWithStorage<boolean>(
  "wb-show-game-setup-dock",
  true,
  undefined,
  STORAGE_OPTS,
);
export const showMoveControlsDockAtom = atomWithStorage<boolean>(
  "wb-show-move-controls-dock",
  true,
  undefined,
  STORAGE_OPTS,
);
export const showEvalPanelAtom = atomWithStorage<boolean>(
  "wb-show-eval-panel",
  false,
  undefined,
  STORAGE_OPTS,
);
/** Preferred side of the board when the game-report dock has to be placed again. */
export const reportDockSideAtom = atomWithStorage<"left" | "right">(
  "wb-report-dock-side",
  "right",
  undefined,
  STORAGE_OPTS,
);

/** Live telemetry shown in the status bar and clocks dock */
export const lastActionAtom = atom<string>("Ready");
/** Tabs waiting for the unsaved-changes confirmation before they close. */
export const pendingCloseTabsAtom = atom<string[]>([]);
/** Position the Deep Analysis window was opened on, synced by the active board. */
export const deepAnalysisTargetAtom = atom<{
  fen: string;
  moves: string[];
  variant?: string | null;
} | null>(null);
/** One-shot request from Deep Analysis to insert a PV into the active analysis tree. */
export type InsertPvLine = {
  moves: string[];
  score?: import("@/bindings").Score;
  comment?: string;
};

export const insertPvRequestAtom = atom<{ id: number; lines: InsertPvLine[] } | null>(null);
/** Latest Deep Analysis continuations, shown in the notation panel. */
export const deepAnalysisLinesAtom = atom<
  { engine: string; lines: { text: string; moves: string[] }[] }[]
>([]);
/** Minimized floating cards, in registration order, so they stack instead of overlapping. */
export const minimizedCardsAtom = atom<string[]>([]);
export const workbenchOpeningAtom = atom<string>("");
export const workbenchTimeControlAtom = atom<string>("");
export const workbenchScoreAtom = atom<string>("");
export const workbenchActiveEngineAtom = atom<string>("");
/** Live clocks mirrored from the active board for the right-hand clock strip. */
export const workbenchLiveClocksAtom = atom<{
  whiteTime: number | null;
  blackTime: number | null;
  turn: "white" | "black";
  isPlaying: boolean;
}>({ whiteTime: null, blackTime: null, turn: "white", isPlaying: false });
/** One-shot request from the ribbon setup dialog to start a game in a freshly opened play tab. */
export const pendingGameStartAtom = atom<{
  id: number;
  tab?: string;
  gameId?: string;
  initialFen?: string;
  variant?: string;
  players: { white: OpponentSettings; black: OpponentSettings };
} | null>(null);
export const engineTournamentRunAtom = atom<TournamentRun | null>(null);

/** Dedicated competition chrome while an engine tournament or match is live. */
export const competitionModeAtom = atom<"tournament" | "match" | null>((get) => {
  const run = get(engineTournamentRunAtom);
  if (run) return run.completed ? null : "tournament";
  const tab = get(currentTabAtom);
  if (!tab || tab.type !== "play") return null;
  if (get(currentGameStateAtom) === "gameOver") return null;
  const players = get(currentPlayersAtom);
  return players.white.type === "engine" && players.black.type === "engine" ? "match" : null;
});
/** One-shot request from the board to open the Game Setup dialog. */
export const gameSetupRequestAtom = atom<{
  id: number;
  preset: "blitz" | "long" | null;
  variant?: VariantKey;
} | null>(null);
export const gameCommandAtom = atom<{
  id: number;
  command: "resign" | "offer-draw" | "analyze" | "logs" | "new-game" | "stop";
} | null>(null);

/**
 * Engine processes currently driven by the Explain Moves panel. Analysis leaves
 * those processes alone so the two don't keep restarting each other's search.
 */
export const explainEngineOwnerAtom = atom<{ tab: string; engines: string[] } | null>(null);
/** Engine Explain Moves drives; null falls back to the first active engine. */
export const explainMovesEngineIdAtom = atomWithStorage<string | null>(
  "wb-explain-moves-engine",
  null,
  undefined,
  STORAGE_OPTS,
);

/** Active Opening Training ("Learn moves") session */
export const openingTrainingSessionAtom = atom<{
  tabId: string;
  name: string;
  eco: string;
  pgn: string;
  sans: string[];
  learnMoves: boolean;
  changeSides: boolean;
  userSide: "white" | "black";
  step: number;
  hintVisible: boolean;
  ignored: boolean;
  completed: boolean;
  wrongMove: string | null;
  revealedMove: string | null;
  /** Book used for book-driven modes; null/undefined = the whole bundled book. */
  bookId?: string | null;
  /** Opponent reply policy; undefined keeps the main-line behavior. */
  opponentMode?: "line" | "uniform" | "proportional" | "top";
  /** The player must always play the most popular book move. */
  strictTopMove?: boolean;
  /** First N plies are replayed automatically before training starts. */
  mandatoryPlies?: number;
} | null>(null);

/** Coach overlay shapes & UI state */
export const coachShapeOverrideAtom = atom<DrawShape[]>([]);
export const coachMessageAtom = atom<string | null>(null);
/** Session-only: a panel restored open at launch must not auto-start an engine. */
export const explainMovesOpenAtom = atom<boolean>(false);
export const calculationContextAtom = atom<{ fen: string; variant: string | null }>({
  fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  variant: null,
});

/** Session-only: a panel restored open at launch must not auto-start an engine. */
export const assistedCalcOpenAtom = atom<boolean>(false);

/** Kibitzer processes only run for a live game in a play tab. Analysis,
 * repertoire and other tabs must never spawn one. */
export const kibitzerNeededAtom = atom((get) => {
  const tab = get(currentTabAtom);
  if (!tab || tab.type !== "play" || get(currentGameStateAtom) !== "playing") return false;
  // Position Setup is a scratchboard: no coach/kibitzer search until the
  // user leaves it and picks a mode again.
  if (get(positionSetupActiveAtom)) return false;
  const coach = get(coachAtom);
  return Boolean(
    coach.enabled ||
    coach.dynamicHints ||
    coach.showThreat ||
    coach.showThreatenedSquares ||
    coach.showSpy ||
    coach.showPlans ||
    get(currentThreatAtom) ||
    get(assistedCalcOpenAtom)
  );
});
export const analysisBoardOpenAtom = atomWithStorage<boolean>(
  "wb-analysis-board-open",
  false,
  undefined,
  STORAGE_OPTS,
);
export const deepAnalysisOpenAtom = atom<boolean>(false);
export const datasetAnalysisOpenAtom = atom<boolean>(false);
// Running state and quit requests let the app's close guard surface the
// analysis' own cancel-confirmation before the process is killed.
export const deepAnalysisRunningAtom = atom<boolean>(false);
export const datasetAnalysisRunningAtom = atom<boolean>(false);
export const deepAnalysisQuitRequestAtom = atom<number>(0);
export const datasetAnalysisQuitRequestAtom = atom<number>(0);
export const fullscreenBoardModeAtom = atom<boolean>(false);
export const savedClockStyleBeforeFullscreenAtom = atom<ClockStyle | null>(null);
export const coachAlertAtom = atom<{
  severity: "inaccuracy" | "mistake" | "blunder";
  playedSan: string;
  bestSan: string | null;
  cpLoss: number;
  message: string;
} | null>(null);
