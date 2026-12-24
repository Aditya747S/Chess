import { Paper, Portal, Stack, Tabs, Text } from "@mantine/core";
import { useHotkeys } from "@mantine/hooks";
import { notifications } from "@mantine/notifications";
import { useDocumentDir } from "@/utils/directories";
import { writeTextFile } from "@tauri-apps/plugin-fs";
import type { Piece } from "chessops";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { useCallback, useContext, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import {
  allEnabledAtom,
  autoSaveAtom,
  currentAnalysisTabAtom,
  currentBoardEditingAtom,
  currentPracticeTabAtom,
  currentReportModalOpenAtom,
  currentTabAtom,
  currentTabSelectedAtom,
  currentThreatAtom,
  enableAllAtom,
  practiceStateAtom,
  showArrowsAtom,
  tabsAtom,
} from "@/state/atoms";
import { keyMapAtom } from "@/state/keybinds";
import { defaultPGN, getPGN, getVariationLine } from "@/utils/chess";
import { getNodeAtPath } from "@/utils/treeReducer";
import {
  calculationContextAtom,
  coachShapeOverrideAtom,
  deepAnalysisLinesAtom,
  deepAnalysisTargetAtom,
  fullscreenBoardModeAtom,
  insertPvRequestAtom,
  showGameSetupDockAtom,
  showMoveControlsDockAtom,
} from "@/state/workbench";
import { getTabFile, saveToFile } from "@/utils/tabs";
import DetachedEval from "../common/DetachedEval";
import GameNotation from "../common/GameNotation";
import MoveControls from "../common/MoveControls";
import { TreeStateContext } from "../common/TreeStateContext";
import AnalysisPanel from "../panels/analysis/AnalysisPanel";
import AnnotationPanel from "../panels/annotation/AnnotationPanel";
import DatabasePanel from "../panels/database/DatabasePanel";
import { SqliteOpeningBook } from "../panels/database/SqliteOpeningBook";
import InfoPanel from "../panels/info/InfoPanel";
import PracticePanel from "../panels/practice/PracticePanel";
import { LiveStateSync } from "../workbench/LiveStateSync";
import { ScoreSheet } from "../workbench/ScoreSheet";
import Board from "./Board";
import BoardControls from "./BoardControls";
import EditingCard from "./EditingCard";
import EvalListener from "./EvalListener";
import AutoAnalysisController from "./AutoAnalysisController";
import { CoachController } from "../coach/CoachController";
import PrintController from "../workbench/PrintController";

function BoardAnalysis() {
  const { t } = useTranslation();

  const [editingMode, setEditingMode] = useAtom(currentBoardEditingAtom);
  const fullscreenBoardMode = useAtomValue(fullscreenBoardModeAtom);
  const showGameSetupDock = useAtomValue(showGameSetupDockAtom);
  const showMoveControlsDock = useAtomValue(showMoveControlsDockAtom);
  const toggleEditingMode = useCallback(
    (value?: boolean) => {
      setEditingMode((current) => value ?? !current);
    },
    [setEditingMode],
  );
  const [selectedPiece, setSelectedPiece] = useState<Piece | null>(null);
  const [currentTab, setCurrentTab] = useAtom(currentTabAtom);
  const setTabs = useSetAtom(tabsAtom);

  const tabFile = getTabFile(currentTab);
  const hasPersistentOrigin = currentTab?.gameOrigin.kind !== "none";
  const autoSave = useAtomValue(autoSaveAtom);
  const documentDir = useDocumentDir();
  const boardRef = useRef(null);

  const store = useContext(TreeStateContext)!;
  const analysisRoot = useStore(store, (s) => s.root);
  const analysisVariant = useStore(store, (s) => s.headers.variant);
  const currentNodeFen = useStore(store, (s) => s.currentNode().fen);
  const setCalculationContext = useSetAtom(calculationContextAtom);
  const setDeepAnalysisTarget = useSetAtom(deepAnalysisTargetAtom);

  useEffect(() => {
    setCalculationContext({ fen: currentNodeFen, variant: analysisVariant ?? null });
  }, [currentNodeFen, analysisVariant, setCalculationContext]);
  const analysisMoves = useStore(
    store,
    useShallow((s) => getVariationLine(s.root, s.position, false, s.headers.variant)),
  );
  useEffect(() => {
    setDeepAnalysisTarget({
      fen: analysisRoot.fen,
      moves: analysisMoves,
      variant: analysisVariant ?? null,
    });
  }, [analysisRoot.fen, analysisMoves, analysisVariant, setDeepAnalysisTarget]);
  const insertPvRequest = useAtomValue(insertPvRequestAtom);
  const setInsertPvRequest = useSetAtom(insertPvRequestAtom);
  const makeMoves = useStore(store, (s) => s.makeMoves);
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

  const dirty = useStore(store, (s) => s.dirty);

  const reset = useStore(store, (s) => s.reset);
  const clearShapes = useStore(store, (s) => s.clearShapes);
  const setAnnotation = useStore(store, (s) => s.setAnnotation);
  const setCoachShapes = useSetAtom(coachShapeOverrideAtom);
  const setThreat = useSetAtom(currentThreatAtom);
  const setShowArrows = useSetAtom(showArrowsAtom);

  const clearBoardMarks = useCallback(() => {
    clearShapes();
    setCoachShapes([]);
    setThreat(false);
    setShowArrows(false);
  }, [clearShapes, setCoachShapes, setThreat, setShowArrows]);

  const saveFile = useCallback(async () => {
    saveToFile({
      dir: documentDir,
      setTabs,
      tab: currentTab,
      store,
    });
  }, [setTabs, currentTab, documentDir, store]);
  const userSaveFile = useCallback(async () => {
    saveToFile({
      dir: documentDir,
      setTabs,
      tab: currentTab,
      store,
      isUserSave: true,
    });
  }, [setTabs, currentTab, documentDir, store]);
  useEffect(() => {
    if (hasPersistentOrigin && autoSave && dirty) {
      saveFile();
    }
  }, [hasPersistentOrigin, saveFile, autoSave, dirty]);

  const addGame = useCallback(() => {
    if (!tabFile) return;
    setCurrentTab((prev) => {
      if (prev.gameOrigin.kind !== "file" && prev.gameOrigin.kind !== "temp_file") {
        return prev;
      }
      return {
        ...prev,
        gameOrigin: {
          ...prev.gameOrigin,
          gameNumber: prev.gameOrigin.file.numGames,
          file: {
            ...prev.gameOrigin.file,
            numGames: prev.gameOrigin.file.numGames + 1,
          },
        },
      };
    });
    reset();
    writeTextFile(tabFile.path, `\n\n${defaultPGN()}\n\n`, {
      append: true,
    });
  }, [setCurrentTab, reset, tabFile]);

  const [, enable] = useAtom(enableAllAtom);
  const allEnabled = useAtomValue(allEnabledAtom);

  const keyMap = useAtomValue(keyMapAtom);

  const [, setAnalysisTab] = useAtom(currentAnalysisTabAtom);
  const [currentTabSelected, setCurrentTabSelected] = useAtom(currentTabSelectedAtom);
  const [, setReportModalOpen] = useAtom(currentReportModalOpenAtom);
  const practiceTabSelected = useAtomValue(currentPracticeTabAtom);
  const isRepertoire = tabFile?.metadata.type === "repertoire";
  const practicing = currentTabSelected === "practice" && practiceTabSelected === "train";
  const practiceState = useAtomValue(practiceStateAtom);
  const isPracticeRating = practicing && practiceState.phase === "correct";

  const setPracticePath = useStore(store, (s) => s.setPracticePath);
  useEffect(() => {
    if (!practicing) {
      setPracticePath(null);
    }
  }, [practicing, setPracticePath]);

  const selectMiddleTab = useCallback(
    (tab: string) => {
      setCurrentTabSelected(tab);
    },
    [setCurrentTabSelected],
  );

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
      void userSaveFile();
    };
    window.addEventListener("ag-copy-game", onCopyGame);
    window.addEventListener("ag-copy-pgn", onCopyPgn);
    window.addEventListener("ag-save-game", onSaveGame);
    return () => {
      window.removeEventListener("ag-copy-game", onCopyGame);
      window.removeEventListener("ag-copy-pgn", onCopyPgn);
      window.removeEventListener("ag-save-game", onSaveGame);
    };
  }, [store, userSaveFile]);

  useHotkeys([
    [keyMap.SAVE_FILE.keys, () => userSaveFile()],
    [keyMap.CLEAR_SHAPES.keys, () => clearBoardMarks()],
  ]);
  useHotkeys([
    [keyMap.ANNOTATION_BRILLIANT.keys, () => !isPracticeRating && setAnnotation("!!")],
    [keyMap.ANNOTATION_GOOD.keys, () => !isPracticeRating && setAnnotation("!")],
    [keyMap.ANNOTATION_INTERESTING.keys, () => !isPracticeRating && setAnnotation("!?")],
    [keyMap.ANNOTATION_DUBIOUS.keys, () => !isPracticeRating && setAnnotation("?!")],
    [keyMap.ANNOTATION_MISTAKE.keys, () => !isPracticeRating && setAnnotation("?")],
    [keyMap.ANNOTATION_BLUNDER.keys, () => !isPracticeRating && setAnnotation("??")],
    [
      keyMap.PRACTICE_TAB.keys,
      () => {
        if (isRepertoire) selectMiddleTab("practice");
      },
    ],
    [
      keyMap.GENERATE_REPORT.keys,
      (e) => {
        setAnalysisTab("report");
        setReportModalOpen(true);
        e.preventDefault();
      },
    ],
    [keyMap.ANALYSIS_TAB.keys, () => setAnalysisTab("engines")],
    [keyMap.DATABASE_TAB.keys, () => selectMiddleTab("database")],
    [keyMap.ANNOTATE_TAB.keys, () => selectMiddleTab("annotate")],
    [keyMap.INFO_TAB.keys, () => selectMiddleTab("info")],
    [
      keyMap.TOGGLE_ALL_ENGINES.keys,
      (e) => {
        enable(!allEnabled);
        e.preventDefault();
      },
    ],
  ]);

  // Middle dock tabs: Notation | Score sheet | Openings Book | Annotate | Info | (Practice)
  const validMiddleTabs = new Set([
    "notation",
    "scoresheet",
    "book",
    "database",
    "annotate",
    "info",
    ...(isRepertoire ? ["practice"] : []),
  ]);
  const activeMiddleTab = validMiddleTabs.has(currentTabSelected) ? currentTabSelected : "notation";

  const notationPanel = (
    <Stack h="100%" gap={0}>
      <DetachedEval />
      <GameNotation
        topBar
        showBranchChoices={!practicing}
        controls={
          <BoardControls
            editingMode={editingMode}
            toggleEditingMode={toggleEditingMode}
            dirty={dirty}
            saveFile={userSaveFile}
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
  );

  return (
    <>
      <EvalListener />
      <AutoAnalysisController />
      <PrintController />
      <CoachController />
      <LiveStateSync />
      <Portal target="#left" style={{ height: "100%" }}>
        <Board
          practicing={practicing}
          editingMode={editingMode}
          boardRef={boardRef}
          selectedPiece={selectedPiece}
        />
      </Portal>
      {editingMode && (
        <Portal target="#positionSetup" style={{ height: "100%" }}>
          <EditingCard
            boardRef={boardRef}
            setEditingMode={toggleEditingMode}
            selectedPiece={selectedPiece}
            setSelectedPiece={setSelectedPiece}
          />
        </Portal>
      )}
      {!fullscreenBoardMode && showGameSetupDock && (
        <Portal target="#topRight" style={{ height: "100%" }}>
          <Paper
            style={{
              height: "100%",
              minHeight: 0,
              border: 0,
              borderRadius: 0,
            }}
            pos="relative"
          >
            <Tabs
              w="100%"
              h="100%"
              value={activeMiddleTab}
              onChange={(v) => setCurrentTabSelected(v || "notation")}
              keepMounted={false}
              activateTabWithKeyboard={false}
              style={{
                display: "flex",
                flexDirection: "column",
                minHeight: 0,
              }}
              styles={{
                tabLabel: {
                  flex: 0,
                  whiteSpace: "nowrap",
                },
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
                <Tabs.Tab value="book">{t("Training.OpeningBook")}</Tabs.Tab>
                <Tabs.Tab value="database">{t("Board.Tabs.Database")}</Tabs.Tab>
                <Tabs.Tab value="annotate">{t("Board.Tabs.Annotate")}</Tabs.Tab>
                <Tabs.Tab value="info">{t("Board.Tabs.Info")}</Tabs.Tab>
                {isRepertoire && <Tabs.Tab value="practice">{t("Board.Tabs.Practice")}</Tabs.Tab>}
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
                {notationPanel}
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
                value="book"
                flex={1}
                style={{
                  display: "flex",
                  flexDirection: "column",
                  overflow: "hidden",
                  minHeight: 0,
                  minWidth: 0,
                }}
              >
                <SqliteOpeningBook />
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
                <InfoPanel addGame={addGame} />
              </Tabs.Panel>
              {isRepertoire && (
                <Tabs.Panel
                  value="practice"
                  flex={1}
                  style={{
                    display: "flex",
                    flexDirection: "column",
                    overflow: "hidden",
                    minHeight: 0,
                    minWidth: 0,
                  }}
                >
                  <PracticePanel />
                </Tabs.Panel>
              )}
            </Tabs>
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

export function DeepAnalysisLines() {
  const { t } = useTranslation();
  const groups = useAtomValue(deepAnalysisLinesAtom);
  const store = useContext(TreeStateContext)!;
  const makeMoves = useStore(store, (s) => s.makeMoves);
  if (groups.every((group) => group.lines.length === 0)) return null;
  return (
    <div
      style={{
        padding: "5px 8px",
        borderTop: "1px solid var(--ui-border-subtle)",
        maxHeight: 180,
        overflowY: "auto",
      }}
    >
      <Text size="xs" fw={600} mb={4}>
        {t("DeepAnalysis.Title")}
      </Text>
      {groups.map((group) => (
        <div key={group.engine}>
          <Text size="xs" c="dimmed">
            {group.engine}
          </Text>
          {group.lines.map((line, index) => (
            <button
              key={`${line.text}-${index}`}
              type="button"
              title={t("DeepAnalysis.InsertLine")}
              onClick={() => makeMoves({ payload: line.moves })}
              style={{
                display: "block",
                width: "100%",
                padding: "2px 4px",
                border: 0,
                borderRadius: 4,
                background: "none",
                color: "var(--ui-ink-muted)",
                fontSize: "0.72rem",
                fontFamily: "inherit",
                textAlign: "left",
                cursor: "pointer",
              }}
            >
              {line.text}
            </button>
          ))}
        </div>
      ))}
    </div>
  );
}

export default BoardAnalysis;
