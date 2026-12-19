import type { DrawShape } from "@lichess-org/chessground/draw";
import { atom } from "jotai";
import { atomWithStorage } from "jotai/utils";
import type { OpponentSettings } from "@/components/boards/OpponentForm";
import type { TournamentRun } from "@/utils/tournament";

export type ClockStyle = "digital" | "dual-digital" | "vertical" | "minimal";

export const CLOCK_STYLES: { value: ClockStyle; label: string }[] = [
    { value: "digital", label: "Digital" },
    { value: "dual-digital", label: "Digital (Main + Move)" },
    { value: "vertical", label: "Vertical" },
    { value: "minimal", label: "Minimal" },
];

/** Layout & chrome visibility */
export const ribbonCollapsedAtom = atomWithStorage<boolean>("wb-ribbon-collapsed", false);
export const showStatusBarAtom = atomWithStorage<boolean>("wb-show-statusbar", true);
export const showClockDockAtom = atomWithStorage<boolean>("wb-show-clocks", true);
export const clockStyleAtom = atomWithStorage<ClockStyle>("wb-clock-style", "digital");
export const showGameSetupDockAtom = atomWithStorage<boolean>("wb-show-game-setup-dock", true);
export const showMoveControlsDockAtom = atomWithStorage<boolean>(
    "wb-show-move-controls-dock",
    true,
);
export const showEvalPanelAtom = atomWithStorage<boolean>("wb-show-eval-panel", false);

/** Live telemetry shown in the status bar and clocks dock */
export const lastActionAtom = atom<string>("Ready");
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
export const gameCommandAtom = atom<{
    id: number;
    command: "resign" | "offer-draw" | "analyze" | "logs" | "new-game";
} | null>(null);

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
} | null>(null);

/** Coach overlay shapes & UI state */
export const coachShapeOverrideAtom = atom<DrawShape[]>([]);
export const coachMessageAtom = atom<string | null>(null);
export const explainMovesOpenAtom = atom<boolean>(false);
export const assistedCalcOpenAtom = atom<boolean>(false);
export const analysisBoardOpenAtom = atom<boolean>(false);
export const deepAnalysisOpenAtom = atom<boolean>(false);
export const datasetAnalysisOpenAtom = atom<boolean>(false);
export const fullscreenBoardModeAtom = atom<boolean>(false);
export const savedClockStyleBeforeFullscreenAtom = atom<ClockStyle | null>(null);
export const coachAlertAtom = atom<{
    severity: "inaccuracy" | "mistake" | "blunder";
    playedSan: string;
    bestSan: string | null;
    cpLoss: number;
    message: string;
} | null>(null);
