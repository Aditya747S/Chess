import { ActionIcon, Paper, Portal, SegmentedControl, Stack, Tabs } from "@mantine/core";
import { useToggle } from "@mantine/hooks";
import { notifications } from "@mantine/notifications";
import { IconX } from "@tabler/icons-react";
import type { Piece } from "chessops";
import { makeUci, parseUci } from "chessops";
import { INITIAL_FEN } from "chessops/fen";
import { join } from "@tauri-apps/api/path";
import { writeTextFile } from "@tauri-apps/plugin-fs";
import { getDefaultStore, useAtom, useAtomValue, useSetAtom } from "jotai";
import { useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import type { Outcome } from "@/bindings";
import {
  commands,
  type EngineLog,
  events,
  type GameConfig,
  type GameResult,
  type PlayerConfig,
} from "@/bindings";
import type { ChessgroundRef } from "@/chessground/Chessground";
import {
  activeTabAtom,
  currentGameIdAtom,
  currentGameStateAtom,
  currentTabSelectedAtom,
  currentPlayersAtom,
  defaultEngineMatrixAtom,
  enginesAtom,
  flipBoardAfterMoveAtom,
  gameInputColorAtom,
  gameOpeningBookEnabledAtom,
  gameOpeningBookMaxPlyAtom,
  gameOpeningBookPathAtom,
  gamePlayer1SettingsAtom,
  gamePlayer2SettingsAtom,
  tabsAtom,
  tabEngineSettingsFamily,
} from "@/state/atoms";
import {
  calculationContextAtom,
  deepAnalysisTargetAtom,
  engineTournamentRunAtom,
  fullscreenBoardModeAtom,
  gameCommandAtom,
  gameSetupRequestAtom,
  insertPvRequestAtom,
  kibitzerNeededAtom,
  lastActionAtom,
  pendingGameStartAtom,
  showGameSetupDockAtom,
  showMoveControlsDockAtom,
  workbenchLiveClocksAtom,
} from "@/state/workbench";
import { getPGN, getVariationLine } from "@/utils/chess";
import { positionFromFen } from "@/utils/chessops";
import { getNodeAtPath } from "@/utils/treeReducer";
import { speedFromSeconds } from "@/utils/datasetAnalysis";
import { getDefaultEngine } from "@/utils/defaultEngines";
import { useDocumentDir } from "@/utils/directories";
import { saveToFile } from "@/utils/tabs";
import { findCompatibleKibitzers, findDefaultKibitzer } from "@/utils/kibitzers";
import { type LocalEngine, engineSupportsVariant } from "@/utils/engines";
import {
  advanceTournamentRun,
  computeStandings,
  getCurrentTournamentGame,
} from "@/utils/tournament";
import { defaultTree, type GameHeaders } from "@/utils/treeReducer";
import {
  headerName,
  isVariantEngineRequired,
  rulesFromVariant,
  startFenForVariant,
  variantInfo,
  variantKey,
} from "@/utils/variants";
import { unwrap } from "@/utils/unwrap";
import EngineLogsView from "../common/EngineLogsView";
import { LiveStateSync } from "../workbench/LiveStateSync";
import { OpeningTrainingController } from "../workbench/OpeningTrainingController";
import { CoachController } from "../coach/CoachController";
import GameNotation from "../common/GameNotation";
import MoveControls from "../common/MoveControls";
import { TreeStateContext } from "../common/TreeStateContext";
import AnalysisPanel from "../panels/analysis/AnalysisPanel";
import AnnotationPanel from "../panels/annotation/AnnotationPanel";
import DatabasePanel from "../panels/database/DatabasePanel";
import InfoPanel from "../panels/info/InfoPanel";
import { ScoreSheet } from "../workbench/ScoreSheet";
import PrintController from "../workbench/PrintController";
import { DEFAULT_TIME_CONTROL, type OpponentSettings } from "./OpponentForm";
import Board from "./Board";
import { DeepAnalysisLines } from "./BoardAnalysis";
import BoardControls from "./BoardControls";
import EditingCard from "./EditingCard";
import EvalListener from "./EvalListener";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function gameResultToOutcome(result: GameResult): Outcome {
  if (result.type === "whiteWins") return "1-0";
  if (result.type === "blackWins") return "0-1";
  return "1/2-1/2";
}

type BackendMove = { uci: string; clock: number | null };

function mapBackendMoves(moves: { uci: string; clock: bigint | null }[]): BackendMove[] {
  return moves.map((m) => ({
    uci: m.uci,
    clock: m.clock !== null ? Number(m.clock) : null,
  }));
}

async function saveTournamentGame(dirPath: string, fileName: string, pgn: string) {
  await writeTextFile(await join(dirPath, fileName), `${pgn.trim()}\n`);
}

function BoardGame() {
  const { t } = useTranslation();
  const [activeTab] = useAtom(activeTabAtom);
  const documentDir = useDocumentDir();

  const [editingMode, toggleEditingMode] = useToggle();
  const [selectedPiece, setSelectedPiece] = useState<Piece | null>(null);

  const store = useContext(TreeStateContext)!;
  const root = useStore(store, (s) => s.root);
  const position = useStore(store, (s) => s.position);
  const headers = useStore(store, (s) => s.headers);
  const setFen = useStore(store, (s) => s.setFen);
  const setHeaders = useStore(store, (s) => s.setHeaders);
  const setResult = useStore(store, (s) => s.setResult);
  const appendMove = useStore(store, (s) => s.appendMove);
  const resetTree = useStore(store, (s) => s.reset);
  const makeMoves = useStore(store, (s) => s.makeMoves);
  const insertPvRequest = useAtomValue(insertPvRequestAtom);
  const setInsertPvRequest = useSetAtom(insertPvRequestAtom);
  useEffect(() => {
    if (!insertPvRequest) return;
    const basePosition = store.getState().position;
    for (const line of insertPvRequest.lines) {
      if (!line.moves.length) continue;
      store.getState().goToMove(basePosition);
      makeMoves({ payload: line.moves });
      if (line.score) store.getState().setScore(line.score);
      if (line.comment) {
        const current = getNodeAtPath(store.getState().root, store.getState().position)?.comment ?? "";
        const next = current ? `${current}\n${line.comment}` : line.comment;
        store.getState().setComment(next);
      }
    }
    store.getState().goToMove(basePosition);
    setInsertPvRequest(null);
  }, [insertPvRequest, makeMoves, setInsertPvRequest, store]);

  const [tabs, setTabs] = useAtom(tabsAtom);
  const autoFlipBoard = useAtomValue(flipBoardAfterMoveAtom);
  const setCalculationContext = useSetAtom(calculationContextAtom);
  const setDeepAnalysisTarget = useSetAtom(deepAnalysisTargetAtom);
  const deepAnalysisMoves = useStore(
    store,
    useShallow((s) => getVariationLine(s.root, s.position, false, s.headers.variant)),
  );

  useEffect(() => {
    const node = store.getState().currentNode();
    setCalculationContext({ fen: node.fen, variant: headers.variant ?? null });
  }, [headers.variant, position, root, setCalculationContext, store]);

  useEffect(() => {
    const onCopyGame = () => {
      const { root, headers } = store.getState();
      const pgn = getPGN(root, {
        headers,
        comments: true,
        extraMarkups: true,
        glyphs: true,
        variations: true,
      });
      void navigator.clipboard.writeText(pgn).then(() => {
        notifications.show({
          title: t("Notifications.CopiedGameTitle"),
          message: t("Notifications.CopiedGameMessage"),
          color: "teal",
        });
      });
    };
    const onCopyPgn = () => {
      const { currentNode, headers } = store.getState();
      const node = currentNode();
      const posHeaders = [
        headers.event && `[Event "${headers.event}"]`,
        headers.white && `[White "${headers.white}"]`,
        headers.black && `[Black "${headers.black}"]`,
        `[SetUp "1"]`,
        `[FEN "${node.fen}"]`,
      ]
        .filter(Boolean)
        .join("\n");
      const positionPgn = `${posHeaders}\n\n*`;
      void navigator.clipboard.writeText(positionPgn).then(() => {
        notifications.show({
          title: t("Notifications.CopiedPositionTitle"),
          message: t("Notifications.CopiedPositionMessage"),
          color: "teal",
        });
      });
    };
    const onSaveGame = () => {
      const tab = tabs.find((item) => item.value === activeTab);
      void saveToFile({
        dir: documentDir,
        setTabs,
        tab,
        store,
        isUserSave: true,
      });
    };
    window.addEventListener("ag-copy-game", onCopyGame);
    window.addEventListener("ag-copy-pgn", onCopyPgn);
    window.addEventListener("ag-save-game", onSaveGame);
    return () => {
      window.removeEventListener("ag-copy-game", onCopyGame);
      window.removeEventListener("ag-copy-pgn", onCopyPgn);
      window.removeEventListener("ag-save-game", onSaveGame);
    };
  }, [activeTab, documentDir, setTabs, store, tabs]);

  const boardRef = useRef(null);
  const cgRef = useRef<ChessgroundRef>(null);
  const [gameState, setGameState] = useAtom(currentGameStateAtom);
  const [players, setPlayers] = useAtom(currentPlayersAtom);
  const [currentTabSelected, setCurrentTabSelected] = useAtom(currentTabSelectedAtom);
  const activeSideTab = ["notation", "scoresheet", "database", "annotate", "info"].includes(
    currentTabSelected,
  )
    ? currentTabSelected
    : "notation";

  const whiteTimeRef = useRef<number | null>(null);
  const blackTimeRef = useRef<number | null>(null);
  const turnRef = useRef<"white" | "black">("white");
  const setLiveClocks = useSetAtom(workbenchLiveClocksAtom);
  const [gameId, setGameId] = useAtom(currentGameIdAtom);

  const [logsOpened, toggleLogsOpened] = useToggle();
  const [logsColor, setLogsColor] = useState<"white" | "black">("white");
  const [engineLogs, setEngineLogs] = useState<EngineLog[]>([]);
  const openingBookPath = useAtomValue(gameOpeningBookPathAtom);
  const openingBookEnabled = useAtomValue(gameOpeningBookEnabledAtom);
  const openingBookMaxPly = useAtomValue(gameOpeningBookMaxPlyAtom);
  const [pendingGameStart, setPendingGameStart] = useAtom(pendingGameStartAtom);
  const [tournamentRun, setTournamentRun] = useAtom(engineTournamentRunAtom);
  const engines = useAtomValue(enginesAtom);
  const kibitzersNeeded = useAtomValue(kibitzerNeededAtom);
  const fullscreenBoardMode = useAtomValue(fullscreenBoardModeAtom);
  const showGameSetupDock = useAtomValue(showGameSetupDockAtom);
  const showMoveControlsDock = useAtomValue(showMoveControlsDockAtom);
  const [gameCommand, setGameCommand] = useAtom(gameCommandAtom);
  const setGameSetupRequest = useSetAtom(gameSetupRequestAtom);
  const setLastAction = useSetAtom(lastActionAtom);
  const handledPendingRef = useRef<number | null>(null);
  const handledTournamentGameRef = useRef<string | null>(null);
  const autoStartedTabRef = useRef<string | null>(null);
  const savedWhite = useAtomValue(gamePlayer1SettingsAtom);
  const savedBlack = useAtomValue(gamePlayer2SettingsAtom);
  const inputColor = useAtomValue(gameInputColorAtom);

  const hasEngine = players.white.type === "engine" || players.black.type === "engine";

  const isPlayerVsEngine =
    (players.white.type === "human" && players.black.type === "engine") ||
    (players.black.type === "human" && players.white.type === "engine");

  const isHumanVsHuman = players.white.type === "human" && players.black.type === "human";

  const fetchEngineLogs = useCallback(async () => {
    if (!gameId || !hasEngine) return;
    let color = logsColor;
    if (players.white.type === "human" && players.black.type === "engine") {
      color = "black";
    } else if (players.black.type === "human" && players.white.type === "engine") {
      color = "white";
    }
    const result = await commands.getGameEngineLogs(gameId, color);
    if (result.status === "ok") {
      setEngineLogs(result.data);
    }
  }, [gameId, logsColor, hasEngine, players.white.type, players.black.type]);

  useEffect(() => {
    if (logsOpened) {
      fetchEngineLogs();
    }
  }, [logsOpened, fetchEngineLogs]);

  const syncTreeWithMoves = useCallback(
    (backendMoves: BackendMove[]) => {
      const treeMoves: string[] = [];
      let node = root;
      while (node.children.length > 0) {
        node = node.children[0];
        if (node.move) {
          treeMoves.push(makeUci(node.move));
        }
      }

      let needsReset = false;
      for (let i = 0; i < treeMoves.length; i++) {
        if (i >= backendMoves.length || treeMoves[i] !== backendMoves[i].uci) {
          needsReset = true;
          break;
        }
      }

      if (needsReset) {
        setFen(root.fen);
        for (const move of backendMoves) {
          const parsed = parseUci(move.uci);
          if (parsed) {
            appendMove({
              payload: parsed,
              clock: move.clock !== null ? Number(move.clock) : undefined,
            });
          }
        }
        return true;
      }

      if (backendMoves.length > treeMoves.length) {
        for (let i = treeMoves.length; i < backendMoves.length; i++) {
          const move = backendMoves[i];
          const parsed = parseUci(move.uci);
          if (parsed) {
            appendMove({
              payload: parsed,
              clock: move.clock !== null ? Number(move.clock) : undefined,
            });
          }
        }
        return true;
      }

      return false;
    },
    [root, setFen, appendMove],
  );

  function changeToAnalysisMode() {
    setTabs((prev) =>
      prev.map((tab) => (tab.value === activeTab ? { ...tab, type: "analysis" } : tab)),
    );
  }

  const [pos] = useMemo(() => {
    let node = root;
    while (node.children.length > 0) {
      node = node.children[0];
    }
    return positionFromFen(node.fen, headers.variant);
  }, [root, headers.variant]);

  turnRef.current = pos?.turn ?? "white";

  const updateClocks = useCallback(
    (whiteTime: number | null, blackTime: number | null, isPlaying = true) => {
      whiteTimeRef.current = whiteTime;
      blackTimeRef.current = blackTime;
      setLiveClocks({
        whiteTime: whiteTime !== null ? whiteTime / 1000 : null,
        blackTime: blackTime !== null ? blackTime / 1000 : null,
        turn: turnRef.current,
        isPlaying,
      });
    },
    [setLiveClocks],
  );

  const getClock = useCallback(
    (turn: "white" | "black") =>
      (turn === "white" ? whiteTimeRef.current : blackTimeRef.current) ?? undefined,
    [],
  );

  useEffect(() => {
    if (gameState !== "playing" || !isHumanVsHuman || !autoFlipBoard || !pos) return;

    const { headers, setHeaders } = store.getState();
    if (headers.orientation !== pos.turn) {
      setHeaders({ ...headers, orientation: pos.turn });
    }
  }, [gameState, isHumanVsHuman, autoFlipBoard, pos, headers.orientation, store]);

  function toPlayerConfig(settings: OpponentSettings, variant?: string): PlayerConfig {
    if (settings.type === "human") {
      return {
        type: "human",
        name: settings.name ?? "Player",
      };
    }
    const baseOptions = (settings.engineSettings ?? settings.engine?.settings ?? [])
      .filter((s) => s.name !== "MultiPV")
      .map((s) => ({
        name: s.name,
        value: s.value?.toString() ?? "",
      }));
    const rules = rulesFromVariant(variant);
    const options = [
      ...baseOptions.filter((o) => o.name.toLowerCase() !== "uci_variant"),
      ...(rules === "chess" ? [] : [{ name: "UCI_Variant", value: rules }]),
    ];
    return {
      type: "engine",
      name: settings.engine?.name ?? t("Common.Engine"),
      id: settings.engine?.id ?? "",
      path: settings.engine?.path ?? "",
      options,
      go: settings.timeControl ? null : settings.go,
    };
  }

  function getTreeMoves(): string[] {
    const moves: string[] = [];
    let node = root;
    while (node.children.length > 0) {
      node = node.children[0];
      if (node.move) {
        moves.push(makeUci(node.move));
      }
    }
    return moves;
  }

  function displayName(settings: OpponentSettings, fallback: string) {
    if (settings.type === "human") return settings.name?.trim() || fallback;
    return settings.engine?.name || t("Common.Engine");
  }

  function buildGameHeaders(
    playerSettings: { white: OpponentSettings; black: OpponentSettings },
    boardOrientation: "white" | "black",
    whiteName: string,
    blackName: string,
  ): Partial<GameHeaders> {
    const now = new Date();
    const dateStr = now.toISOString().slice(0, 10).replace(/-/g, ".");
    const timeStr = now.toISOString().slice(11, 19);

    const whiteIsEngine = playerSettings.white.type === "engine";
    const blackIsEngine = playerSettings.black.type === "engine";
    let eventStr = "Casual Game";
    if (whiteIsEngine && blackIsEngine) {
      eventStr = "Engine Match";
    } else if (whiteIsEngine || blackIsEngine) {
      eventStr = "Player vs Engine";
    } else {
      eventStr = "Player Match";
    }

    const formatTimeControl = (settings: OpponentSettings): string => {
      if (!settings.timeControl) return "-";
      const seconds = settings.timeControl.seconds / 1000;
      const increment = (settings.timeControl.increment ?? 0) / 1000;
      return increment ? `${seconds}+${increment}` : `${seconds}`;
    };

    const whiteTimeControl = formatTimeControl(playerSettings.white);
    const blackTimeControl = formatTimeControl(playerSettings.black);
    const sameTimeControl = whiteTimeControl === blackTimeControl;

    const newHeaders: Partial<GameHeaders> = {
      white: whiteName,
      black: blackName,
      event: eventStr,
      site: "Chess",
      date: dateStr,
      time: timeStr,
      time_control: undefined,
      white_time_control: undefined,
      black_time_control: undefined,
      orientation: boardOrientation,
    };

    if (sameTimeControl) {
      if (whiteTimeControl !== "-") {
        newHeaders.time_control = whiteTimeControl;
      }
    } else {
      newHeaders.white_time_control = whiteTimeControl;
      newHeaders.black_time_control = blackTimeControl;
    }

    if (playerSettings.white.type === "engine") {
      newHeaders.white_elo = playerSettings.white.engine?.elo ?? undefined;
    }

    if (playerSettings.black.type === "engine") {
      newHeaders.black_elo = playerSettings.black.engine?.elo ?? undefined;
    }

    return newHeaders;
  }

  async function startGame(
    playerSettings: { white: OpponentSettings; black: OpponentSettings },
    options: { gameId?: string; initialFen?: string; variant?: string } = {},
  ) {
    setGameId(null);
    updateClocks(null, null, false);

    const jotaiStore = getDefaultStore();
    const startTree = store.getState();
    const startHeaders = startTree.headers;
    const activeVariant = options.variant ?? startHeaders.variant;
    // A variant game must not start from the standard position when the PGN or
    // tab has no explicit variant FEN (Racing Kings/Horde have their own start).
    const startFen =
      options.initialFen ??
      (startTree.root.fen === INITIAL_FEN &&
      activeVariant &&
      variantKey(activeVariant) !== "chess960"
        ? startFenForVariant(activeVariant)
        : startTree.root.fen);
    if (startFen !== startTree.root.fen) {
      // Keep the board/tree on the same position the game will actually start from.
      const tree = defaultTree(startFen, activeVariant ?? undefined);
      tree.headers = { ...startHeaders, fen: startFen, variant: activeVariant };
      store.getState().setState(tree);
    }

    const boardOrientation =
      playerSettings.black.type === "human" && playerSettings.white.type === "engine"
        ? "black"
        : "white";

    const startLocal = () => {
      const whiteName = displayName(playerSettings.white, t("Common.White"));
      const blackName = displayName(playerSettings.black, t("Common.Black"));
      setGameState("playing");
      updateClocks(null, null, true);
      setHeaders({
        ...startHeaders,
        ...buildGameHeaders(playerSettings, boardOrientation, whiteName, blackName),
        fen: startFen,
        variant: activeVariant,
      });
      setTabs((prev) =>
        prev.map((tab) =>
          tab.value === activeTab ? { ...tab, name: `${whiteName} vs. ${blackName}` } : tab,
        ),
      );
    };

    // If the chosen engine can't play this variant, swap in the variant's default engine.
    const defaultEngines = jotaiStore.get(defaultEngineMatrixAtom);
    const resolveEngine = (player: OpponentSettings): OpponentSettings => {
      if (player.type !== "engine" || engineSupportsVariant(player.engine, activeVariant)) {
        return player;
      }
      const timeControl = player.timeControl ?? DEFAULT_TIME_CONTROL;
      const speed = speedFromSeconds(
        timeControl.seconds / 1000,
        (timeControl.increment ?? 0) / 1000,
      );
      const defaultId = getDefaultEngine(defaultEngines, variantKey(activeVariant), speed);
      const fallback = (engines ?? []).find(
        (item): item is LocalEngine =>
          item.type === "local" &&
          item.id === defaultId &&
          engineSupportsVariant(item, activeVariant),
      );
      return fallback
        ? { ...player, engine: fallback, engineSettings: fallback.settings ?? undefined }
        : player;
    };
    playerSettings = {
      white: resolveEngine(playerSettings.white),
      black: resolveEngine(playerSettings.black),
    };

    // A player marked as an engine but with nothing selected would spawn an
    // empty path in the backend, surfacing as a raw "os error 2".
    const openEngineSetup = (message: string) => {
      notifications.show({ title: t("Notifications.ChooseEngine"), message, color: "orange" });
      setGameSetupRequest({ id: Date.now(), preset: null, variant: variantKey(activeVariant) });
    };
    const enginePlayers = [playerSettings.white, playerSettings.black].filter(
      (player): player is Extract<OpponentSettings, { type: "engine" }> =>
        player.type === "engine",
    );
    if (enginePlayers.some((player) => !player.engine?.path)) {
      openEngineSetup(t("Notifications.NoEngineSelected"));
      return;
    }
    if (IS_TAURI) {
      for (const player of enginePlayers) {
        const path = player.engine?.path ?? "";
        // Bare command names resolve through PATH, so only check real file paths.
        if (!path.includes("/") && !path.includes("\\")) continue;
        const exists = await commands
          .fileExists(path)
          .then((result) => result.status === "ok" && result.data)
          .catch(() => true);
        if (!exists) {
          openEngineSetup(t("Notifications.EngineFileMissing", { path }));
          return;
        }
      }
    }

    setPlayers(playerSettings);

    // Keep the engines you play against active in the analysis panel so the eval bar tracks the game.
    const playedEngines = [playerSettings.white, playerSettings.black].flatMap((player) =>
      player.type === "engine" && player.engine ? [player.engine] : [],
    );
    if (playedEngines.length > 0 && activeTab) {
      const playedIds = new Set(playedEngines.map((engine) => engine.id));
      const currentEngines = engines ?? [];
      const fallbackKibitzer =
        kibitzersNeeded &&
        findCompatibleKibitzers(currentEngines, playedIds, activeVariant).length === 0
          ? findDefaultKibitzer(currentEngines, playedIds, activeVariant ?? null, defaultEngines)
          : null;

      jotaiStore.set(enginesAtom, async (prev) => {
        const list = await prev;
        const missing = playedEngines.filter((engine) => !list.some((e) => e.id === engine.id));
        return [...list, ...missing].map((engine) => {
          if (playedIds.has(engine.id)) return { ...engine, loaded: true };
          if (fallbackKibitzer && engine.id === fallbackKibitzer.id) {
            return { ...engine, loaded: true };
          }
          return engine;
        });
      });

      const enabledEngines = fallbackKibitzer
        ? [...playedEngines, fallbackKibitzer]
        : playedEngines;
      for (const engine of enabledEngines) {
        jotaiStore.set(
          tabEngineSettingsFamily({
            tab: activeTab,
            engineId: engine.id,
            defaultSettings: engine.settings ?? [],
            defaultGo: engine.go ?? undefined,
          }),
          (prev) => ({ ...prev, enabled: true }),
        );
      }
    }

    const canUseBackendVariant = enginePlayers.every(
      (p) => p.type === "engine" && engineSupportsVariant(p.engine, activeVariant),
    );

    // Browser preview has no backend engine.
    if (!IS_TAURI) {
      startLocal();
      return;
    }

    if (isVariantEngineRequired(activeVariant) && !canUseBackendVariant) {
      notifications.show({
        title: t("Notifications.ChooseEngineVariant"),
        message: t("Notifications.ChooseEngineVariantMessage", {
          variant: variantInfo(activeVariant).label,
        }),
        color: "orange",
      });
      setGameSetupRequest({ id: Date.now(), preset: null, variant: variantKey(activeVariant) });
      return;
    }

    const newGameId = options.gameId ?? `${activeTab}-game`;
    const initialMoves = options.initialFen ? [] : getTreeMoves();

    const config: GameConfig = {
      white: toPlayerConfig(playerSettings.white, activeVariant ?? undefined),
      black: toPlayerConfig(playerSettings.black, activeVariant ?? undefined),
      whiteTimeControl: playerSettings.white.timeControl
        ? {
            initialTime: playerSettings.white.timeControl.seconds,
            increment: playerSettings.white.timeControl.increment ?? 0,
          }
        : null,
      blackTimeControl: playerSettings.black.timeControl
        ? {
            initialTime: playerSettings.black.timeControl.seconds,
            increment: playerSettings.black.timeControl.increment ?? 0,
          }
        : null,
      initialFen: startFen === INITIAL_FEN ? null : startFen,
      initialMoves,
      variant: activeVariant ?? null,
      openingBook:
        openingBookEnabled && openingBookPath
          ? { path: openingBookPath, maxPly: Math.max(1, openingBookMaxPly) }
          : null,
      tab: activeTab ?? null,
    } as GameConfig;

    setGameId(newGameId);
    try {
      const result = await commands.startGame(newGameId, config);
      const state = unwrap(result);

      updateClocks(
        state.whiteTime !== null ? Number(state.whiteTime) : null,
        state.blackTime !== null ? Number(state.blackTime) : null,
        true,
      );

      setGameState("playing");

      setFen(state.initialFen);
      for (const move of mapBackendMoves(state.moves)) {
        const parsed = parseUci(move.uci);
        if (parsed) {
          appendMove({
            payload: parsed,
            clock: move.clock ?? undefined,
          });
        }
      }

      setHeaders({
        ...startHeaders,
        ...buildGameHeaders(playerSettings, boardOrientation, state.whitePlayer, state.blackPlayer),
        fen: state.initialFen,
        variant: activeVariant,
      });

      setTabs((prev) =>
        prev.map((tab) =>
          tab.value === activeTab
            ? { ...tab, name: `${state.whitePlayer} vs. ${state.blackPlayer}` }
            : tab,
        ),
      );
    } catch (err) {
      if (tournamentRun?.tabId === activeTab && tournamentRun.activeGameId === newGameId) {
        setTournamentRun(null);
        setGameId(null);
        setGameState("settingUp");
        setLastAction(
          `Tournament stopped: could not start engine game (${err instanceof Error ? err.message : String(err)})`,
        );
        return;
      }
      console.warn("Game backend unavailable; continuing in local play mode:", err);
      setGameId(null);
      startLocal();
    }
  }

  const advanceTournament = useCallback(
    (result: GameResult) => {
      if (
        !tournamentRun ||
        tournamentRun.completed ||
        tournamentRun.tabId !== activeTab ||
        tournamentRun.activeGameId !== gameId ||
        !gameId ||
        handledTournamentGameRef.current === gameId
      ) {
        return;
      }

      handledTournamentGameRef.current = gameId;
      const finishedPairing = tournamentRun.pairings[tournamentRun.pairingIndex];
      if (tournamentRun.dirPath && finishedPairing) {
        const { root, headers } = store.getState();
        const pgn = getPGN(root, {
          headers: {
            ...headers,
            event: "Engine Tournament",
            round: String(finishedPairing.round),
            white: finishedPairing.white,
            black: finishedPairing.black,
            result: gameResultToOutcome(result),
            other: {
              ...headers.other,
              Board: String(finishedPairing.board),
              TournamentFormat: tournamentRun.plan.format,
              TournamentGame: String(tournamentRun.completedGames.length + 1),
              ...(tournamentRun.isTiebreak ? { Tiebreak: "1" } : {}),
            },
          },
          comments: true,
          extraMarkups: true,
          glyphs: true,
          variations: false,
        });
        const safeName = (name: string) => name.replace(/[^a-zA-Z0-9._-]+/g, "_");
        const fileName = `${String(tournamentRun.completedGames.length + 1).padStart(3, "0")}-r${finishedPairing.round}b${finishedPairing.board}-${safeName(finishedPairing.white)}-vs-${safeName(finishedPairing.black)}${tournamentRun.isTiebreak ? "-armageddon" : ""}.pgn`;
        void saveTournamentGame(tournamentRun.dirPath, fileName, pgn).catch((err) => {
          notifications.show({
            title: t("Notifications.TournamentSaveFailed"),
            message: err instanceof Error ? err.message : String(err),
            color: "red",
          });
        });
      }
      const nextRun = advanceTournamentRun(tournamentRun, result);
      setTournamentRun(nextRun);
      if (nextRun.completed) {
        const standings = computeStandings(nextRun.plan.engines, nextRun.completedGames, nextRun.plan.points, { tieBreaks: nextRun.plan.tieBreaks, byePoints: nextRun.plan.byePoints });
        setLastAction(
          nextRun.winner
            ? `Tournament complete · ${nextRun.winner} wins`
            : `Tournament complete · ${standings.map((standing) => `${standing.engine} ${standing.points}`).join(" · ")}`,
        );
        return;
      }

      const nextGame = getCurrentTournamentGame(nextRun);
      if (!nextGame) {
        setTournamentRun(null);
        setLastAction("Tournament stopped: the next scheduled game could not be found.");
        return;
      }

      const localEngines = (engines ?? []).filter(
        (engine): engine is LocalEngine => engine.type === "local",
      );
      const humans = new Set(nextRun.plan.humanPlayers ?? []);
      const missingEngine = [nextGame.pairing.white, nextGame.pairing.black].find(
        (name) => !humans.has(name) && !localEngines.some((engine) => engine.name === name),
      );
      if (missingEngine) {
        setTournamentRun(null);
        setLastAction(`Tournament stopped: engine ${missingEngine} is no longer available.`);
        return;
      }

      const nextGameId = `${nextRun.tabId}-tournament-${nextRun.completedGames.length + 1}`;
      const activeRun = { ...nextRun, activeGameId: nextGameId };
      const makePlayer = (name: string, minutes: number): OpponentSettings => {
        const timeControl = {
          seconds: minutes * 60_000,
          increment: nextGame.rule.increment * 1_000,
        };
        if (humans.has(name)) {
          return { type: "human", name, timeControl, timeUnit: "m", incrementUnit: "s" };
        }
        const engine = localEngines.find((item) => item.name === name)!;
        return {
          type: "engine",
          engine,
          go: { t: "Time", c: minutes * 60_000 },
          timeControl,
          timeUnit: "m",
          incrementUnit: "s",
        };
      };

      setTournamentRun(activeRun);
      store
        .getState()
        .setState(
          defaultTree(
            nextGame.initialFen,
            nextGame.rule.variant === "standard"
              ? undefined
              : headerName(variantInfo(nextGame.rule.variant)),
          ),
        );
      setGameState("settingUp");
      setGameId(null);
      updateClocks(null, null, false);
      setPendingGameStart({
        id: Date.now() + Math.random(),
        tab: activeRun.tabId,
        gameId: nextGameId,
        initialFen: nextGame.initialFen,
        variant:
          nextGame.rule.variant === "standard"
            ? undefined
            : headerName(variantInfo(nextGame.rule.variant)),
        players: {
          white: makePlayer(nextGame.pairing.white, nextGame.rule.whiteMinutes),
          black: makePlayer(nextGame.pairing.black, nextGame.rule.blackMinutes),
        },
      });
      setLastAction(
        `Tournament · Round ${nextGame.pairing.round}, game ${nextGame.gameNumber}${nextGame.isTiebreak ? " · tiebreak" : ""}`,
      );
    },
    [
      activeTab,
      engines,
      gameId,
      setGameId,
      setGameState,
      setLastAction,
      setPendingGameStart,
      setTournamentRun,
      updateClocks,
      store,
      tournamentRun,
    ],
  );

  useEffect(() => {
    if (!pendingGameStart) return;
    if (pendingGameStart.tab && pendingGameStart.tab !== activeTab) return;
    if (handledPendingRef.current === pendingGameStart.id) return;
    handledPendingRef.current = pendingGameStart.id;
    autoStartedTabRef.current = activeTab;
    const { players: setupPlayers, gameId: nextGameId, initialFen, variant } = pendingGameStart;
    if (initialFen) {
      store.getState().setState(defaultTree(initialFen, variant));
    }
    setPendingGameStart(null);
    void startGame(setupPlayers, { gameId: nextGameId, initialFen, variant });
  }, [pendingGameStart, setPendingGameStart, activeTab]);

  // Setup now lives in the ribbon: a play tab opens ready to move with saved players.
  useEffect(() => {
    if (gameState !== "settingUp" || pendingGameStart) return;
    if (autoStartedTabRef.current === activeTab) return;
    autoStartedTabRef.current = activeTab;
    const isPlayer1White = inputColor !== "black";
    void startGame({
      white: isPlayer1White ? savedWhite : savedBlack,
      black: isPlayer1White ? savedBlack : savedWhite,
    });
  }, [gameState, pendingGameStart, activeTab, inputColor, savedWhite, savedBlack]);

  const handleHumanMove = useCallback(
    async (uci: string) => {
      if (!gameId || gameState !== "playing") return;
      try {
        await commands.makeGameMove(gameId, uci);
      } catch (err) {
        console.error("Failed to make move:", err);
      }
    },
    [gameId, gameState],
  );

  const pendingMovesRef = useRef<{ uci: string; clock: number | null }[] | null>(null);
  const pendingTimesRef = useRef<{
    white: number | null;
    black: number | null;
  } | null>(null);
  const throttleTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const THROTTLE_MS = 150;

  const syncTreeWithMovesRef = useRef(syncTreeWithMoves);
  syncTreeWithMovesRef.current = syncTreeWithMoves;

  const applyPendingUpdates = useCallback(() => {
    if (pendingMovesRef.current) {
      syncTreeWithMovesRef.current(pendingMovesRef.current);
      pendingMovesRef.current = null;
    }
    if (pendingTimesRef.current) {
      updateClocks(pendingTimesRef.current.white, pendingTimesRef.current.black, true);
      pendingTimesRef.current = null;
    }
    throttleTimerRef.current = null;

    setTimeout(() => {
      cgRef.current?.playPremove();
    }, 0);
  }, [updateClocks]);

  const scheduleUpdate = useCallback(() => {
    if (!throttleTimerRef.current) {
      throttleTimerRef.current = setTimeout(applyPendingUpdates, THROTTLE_MS);
    }
  }, [applyPendingUpdates]);

  const onTakeBack = useCallback(async () => {
    if (!gameId || gameState !== "playing") return;
    await commands.takeBackGameMove(gameId, null);
  }, [gameId, gameState]);

  useEffect(() => {
    if (gameState !== "playing" || !gameId) return;

    const currentGameId = gameId;

    const unlistenMove = events.gameMoveEvent.listen(({ payload }) => {
      if (payload.gameId !== currentGameId) return;

      pendingMovesRef.current = mapBackendMoves(payload.moves);
      pendingTimesRef.current = {
        white: payload.whiteTime !== null ? Number(payload.whiteTime) : null,
        black: payload.blackTime !== null ? Number(payload.blackTime) : null,
      };
      scheduleUpdate();
    });

    const unlistenClock = events.clockUpdateEvent.listen(({ payload }) => {
      if (payload.gameId !== currentGameId) return;
      updateClocks(
        payload.whiteTime !== null ? Number(payload.whiteTime) : null,
        payload.blackTime !== null ? Number(payload.blackTime) : null,
        true,
      );
    });

    const unlistenGameOver = events.gameOverEvent.listen(({ payload }) => {
      if (payload.gameId !== currentGameId) return;

      if (throttleTimerRef.current) {
        clearTimeout(throttleTimerRef.current);
        throttleTimerRef.current = null;
      }
      pendingMovesRef.current = null;
      pendingTimesRef.current = null;

      syncTreeWithMovesRef.current(mapBackendMoves(payload.moves));

      setGameState("gameOver");
      setResult(gameResultToOutcome(payload.result));
      advanceTournament(payload.result);
    });

    return () => {
      if (throttleTimerRef.current) {
        clearTimeout(throttleTimerRef.current);
        throttleTimerRef.current = null;
      }
      unlistenMove.then((f) => f());
      unlistenClock.then((f) => f());
      unlistenGameOver.then((f) => f());
    };
  }, [advanceTournament, gameId, gameState, scheduleUpdate, setGameState, setResult, updateClocks]);

  useEffect(() => {
    if (gameState === "playing" && gameId) {
      commands.getGameState(gameId).then((result) => {
        if (result.status === "ok") {
          const state = result.data;

          syncTreeWithMovesRef.current(mapBackendMoves(state.moves));

          updateClocks(
            state.whiteTime !== null ? Number(state.whiteTime) : null,
            state.blackTime !== null ? Number(state.blackTime) : null,
            state.status === "playing",
          );

          if (state.status !== "playing") {
            setGameState("gameOver");
            if (typeof state.status === "object" && "finished" in state.status) {
              setResult(gameResultToOutcome(state.status.finished.result));
              advanceTournament(state.status.finished.result);
            }
          }
        }
      });
    }
  }, [advanceTournament, gameId, gameState, setGameState, setResult, updateClocks]);

  const movable = useMemo(() => {
    if (players.white.type === "human" && players.black.type === "human") {
      return "turn";
    }
    if (players.white.type === "human") {
      return "white";
    }
    if (players.black.type === "human") {
      return "black";
    }
    return "none";
  }, [players]);

  const onePlayerIsEngine = players.white.type !== players.black.type;
  const isEngineVsEngine = players.white.type === "engine" && players.black.type === "engine";

  function getResignationLosingColor(): "white" | "black" {
    if (isPlayerVsEngine) {
      return players.white.type === "human" ? "white" : "black";
    }
    return pos?.turn === "white" ? "white" : "black";
  }

  async function handleAbort() {
    if (!gameId) return;
    await commands.abortGame(gameId);
    if (tournamentRun?.tabId === activeTab) {
      setTournamentRun(null);
      setLastAction("Tournament stopped");
    }
    setGameState("gameOver");
    setResult("*");
  }

  async function handleResign() {
    if (!gameId) return;
    const losingColor = getResignationLosingColor();
    await commands.resignGame(gameId, losingColor);
  }

  async function handleNewGame() {
    if (tournamentRun?.tabId === activeTab) {
      setTournamentRun(null);
    }
    setGameId(null);
    setGameState("settingUp");
    updateClocks(null, null, false);
    resetTree();
  }

  useEffect(() => {
    if (!gameCommand) return;
    const command = gameCommand.command;
    setGameCommand(null);
    if (command === "analyze") {
      changeToAnalysisMode();
    } else if (command === "offer-draw" && gameState === "playing" && gameId) {
      void commands.offerDraw(gameId).then((response) => {
        if (response.status === "ok") setLastAction("Draw offer sent to engine");
        else setLastAction(`Draw offer failed: ${response.error}`);
      });
    } else if (command === "logs") {
      toggleLogsOpened();
    } else if (command === "new-game") {
      void handleNewGame();
    } else if (command === "resign" && gameState === "playing" && gameId) {
      if (isEngineVsEngine) void handleAbort();
      else void handleResign();
    }
  }, [gameCommand, setGameCommand]);

  const canEditPosition = gameState !== "playing";
  const effectiveEditing = editingMode && canEditPosition;

  useEffect(() => {
    setDeepAnalysisTarget({
      fen: root.fen,
      moves: deepAnalysisMoves,
      variant: headers.variant,
    });
  }, [root.fen, deepAnalysisMoves, headers.variant, setDeepAnalysisTarget]);

  return (
    <>
      <PrintController />
      <EvalListener />
      <LiveStateSync manageClocks={false} />
      <OpeningTrainingController />
      <CoachController />
      <Portal target="#left" style={{ height: "100%" }}>
        <Board
          editingMode={effectiveEditing}
          viewOnly={false}
          disableVariations
          boardRef={boardRef}
          movable={gameState === "playing" ? movable : "turn"}
          getClock={gameState === "playing" ? getClock : undefined}
          onMove={handleHumanMove}
          selectedPiece={selectedPiece}
          cgRef={cgRef}
          enablePremoves={isPlayerVsEngine && gameState === "playing"}
        />
      </Portal>
      {!fullscreenBoardMode && showGameSetupDock && (
      <Portal target="#topRight" style={{ height: "100%", overflow: "hidden" }}>
        <Paper style={{ height: "100%", border: 0, borderRadius: 0 }}>
          {logsOpened ? (
            <EngineLogsView
              logs={engineLogs}
              onRefresh={fetchEngineLogs}
              additionalControls={
                <>
                  {isEngineVsEngine ? (
                    <SegmentedControl
                      value={logsColor}
                      onChange={(value) => setLogsColor(value as "white" | "black")}
                      data={[
                        { value: "white", label: t("Common.White") },
                        { value: "black", label: t("Common.Black") },
                      ]}
                    />
                  ) : (
                    <div />
                  )}
                  <ActionIcon flex={0} onClick={() => toggleLogsOpened()}>
                    <IconX size="1.2rem" />
                  </ActionIcon>
                </>
              }
            />
          ) : effectiveEditing ? (
            <EditingCard
              boardRef={boardRef}
              setEditingMode={toggleEditingMode}
              selectedPiece={selectedPiece}
              setSelectedPiece={setSelectedPiece}
            />
          ) : (
            <Tabs
              w="100%"
              h="100%"
              value={activeSideTab}
              onChange={(v) => setCurrentTabSelected(v || "notation")}
              keepMounted={false}
              activateTabWithKeyboard={false}
              style={{ display: "flex", flexDirection: "column", minHeight: 0 }}
              styles={{
                tabLabel: { flex: 0, whiteSpace: "nowrap" },
                tab: {
                  display: "flex",
                  justifyContent: "center",
                  gap: "0.2rem",
                  fontSize: "15px",
                  paddingInline: "10px",
                },
              }}
            >
              <Tabs.List>
                <Tabs.Tab value="notation">{t("Board.Tabs.Notation")}</Tabs.Tab>
                <Tabs.Tab value="scoresheet">{t("Board.Tabs.ScoreSheet")}</Tabs.Tab>
                <Tabs.Tab value="database">{t("Workbench.OpeningsBook")}</Tabs.Tab>
                <Tabs.Tab value="annotate">{t("Board.Tabs.Annotate")}</Tabs.Tab>
                <Tabs.Tab value="info">{t("Board.Tabs.Info")}</Tabs.Tab>
              </Tabs.List>
              <Tabs.Panel
                value="notation"
                flex={1}
                style={{
                  display: "flex",
                  flexDirection: "column",
                  overflow: "hidden",
                  minHeight: 0,
                  minWidth: 0,
                }}
              >
                <Stack h="100%" gap={0} style={{ minHeight: 0 }}>
                  <GameNotation
                    topBar
                    controls={
                      <BoardControls
                        editingMode={effectiveEditing}
                        toggleEditingMode={toggleEditingMode}
                        dirty={false}
                        canTakeBack={onePlayerIsEngine && gameState === "playing"}
                        onTakeBack={onTakeBack}
                        disableVariations
                        allowEditing={canEditPosition}
                      />
                    }
                  />
                  <DeepAnalysisLines />
                  <div
                    style={{
                      padding: "5px 8px",
                      borderTop: "1px solid var(--ui-border-subtle)",
                    }}
                  >
                    <MoveControls />
                  </div>
                </Stack>
              </Tabs.Panel>
              <Tabs.Panel
                value="scoresheet"
                flex={1}
                style={{
                  display: "flex",
                  flexDirection: "column",
                  overflow: "hidden",
                  minHeight: 0,
                  minWidth: 0,
                }}
              >
                <ScoreSheet />
              </Tabs.Panel>
              <Tabs.Panel
                value="database"
                flex={1}
                style={{
                  display: "flex",
                  flexDirection: "column",
                  overflow: "hidden",
                  minHeight: 0,
                  minWidth: 0,
                }}
              >
                <DatabasePanel />
              </Tabs.Panel>
              <Tabs.Panel
                value="annotate"
                flex={1}
                style={{
                  display: "flex",
                  flexDirection: "column",
                  overflow: "hidden",
                  minHeight: 0,
                  minWidth: 0,
                }}
              >
                <AnnotationPanel />
              </Tabs.Panel>
              <Tabs.Panel
                value="info"
                flex={1}
                style={{
                  display: "flex",
                  flexDirection: "column",
                  overflow: "hidden",
                  minHeight: 0,
                  minWidth: 0,
                }}
              >
                <InfoPanel />
              </Tabs.Panel>
            </Tabs>
          )}
        </Paper>
      </Portal>
      )}
      {!fullscreenBoardMode && showMoveControlsDock && (
      <Portal target="#bottomRight" style={{ height: "100%" }}>
        <Paper style={{ height: "100%", border: 0, borderRadius: 0 }}>
          <AnalysisPanel />
        </Paper>
      </Portal>
      )}
    </>
  );
}

export default BoardGame;
