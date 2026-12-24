import { DragDropContext, Draggable, Droppable } from "@hello-pangea/dnd";
import { ActionIcon, Box, Button, Divider, Group, Modal, ScrollArea, Stack, Tabs, Text } from "@mantine/core";
import { useElementSize, useHotkeys } from "@mantine/hooks";
import {
  IconArrowBarToLeft,
  IconArrowBarToRight,
  IconMinus,
  IconPlus,
  IconX,
} from "@tabler/icons-react";
import { getDefaultStore, useAtom, useAtomValue, useSetAtom } from "jotai";
import { startTransition, useCallback, useContext, useEffect, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Mosaic, MosaicWindow, type MosaicBranch, type MosaicNode } from "react-mosaic-component";
import { useStore as useZustandStore } from "zustand";
import { match } from "ts-pattern";
import {
  activeTabAtom,
  currentBoardEditingAtom,
  isCompactLayoutAtom,
  materialDisplayAtom,
  enginesAtom,
  currentPlayersAtom,
  showMaterialAtom,
  showEvalBarAtom,
  showTabBarAtom,
  tabsAtom,
} from "@/state/atoms";
import { createDebouncedSessionStorage } from "@/state/store/debouncedStorage";
import { createTreeStore } from "@/state/store/tree";
import { pendingReportCloseTabsAtom, reportMinimizedFamily, reportOpenFamily, runningReportIdsAtom } from "@/state/report";
import { getMaterialDiff } from "@/utils/chess";
import type { Engine } from "@/utils/engines";
import {
  showClockDockAtom,
  showGameSetupDockAtom,
  showMoveControlsDockAtom,
  showEvalPanelAtom,
  analysisBoardOpenAtom,
  explainMovesOpenAtom,
  fullscreenBoardModeAtom,
  clockStyleAtom,
  pendingCloseTabsAtom,
  reportDockSideAtom,
  workbenchActiveEngineAtom,
} from "@/state/workbench";
import { placeReportBesideBoard } from "@/utils/reportLayout";
import { createTab, genID, type Tab } from "@/utils/tabs";
import { useTabClose } from "@/utils/tabClose";
import type { TreeState } from "@/utils/treeReducer";
import BoardAnalysis from "../boards/BoardAnalysis";
import BoardGame from "../boards/BoardGame";
import GameReport from "../panels/analysis/GameReport";
import GameReportHost from "../panels/analysis/GameReportHost";
import { PositionSetupGuard } from "../boards/PositionSetupGuard";
import ShowMaterial from "../common/ShowMaterial";
import { TreeStateContext, TreeStateProvider } from "../common/TreeStateContext";
import Puzzles from "../puzzles/Puzzles";
import { ClocksDock } from "../workbench/ClocksDock";
import { EvalHistoryChart } from "../workbench/EvalHistoryChart";
import { EvalBarPanel } from "../workbench/EvalBarPanel";
import { AnalysisBoardDock } from "../workbench/AnalysisBoardPanel";
import { GmTrainingPanel } from "../workbench/GmTrainingWindow";
import { CampaignPanel } from "../workbench/CampaignWindow";
import { PathTo2000Panel } from "../workbench/PathTo2000Window";
import { VisionTrainingPanel } from "../workbench/VisionTrainingModal";
import { StsTrainingBody } from "../workbench/StsTrainingModal";
import { Mate15Body } from "../workbench/Mate15Modal";
import { HalfMatePanel, MateCoursePanel } from "../workbench/EndgameTrainingModal";
import { TacticalTrainingBody } from "../workbench/TacticalTrainingModal";
import type { TacticalDrillMode } from "@/utils/tacticalTraining";
import { BoardTab } from "./BoardTab";
import ConfirmChangesModal from "./ConfirmChangesModal";
import NewTabHome from "./NewTabHome";
import { commands } from "@/bindings";

import "react-mosaic-component/react-mosaic-component.css";

import "@/styles/react-mosaic.css";
import { platform } from "@tauri-apps/plugin-os";
import { atomWithStorage } from "jotai/utils";
import classes from "./BoardsPage.module.css";

type ViewId =
  | "left"
  | "explainMoves"
  | "positionSetup"
  | "analysisBoard"
  | "clocks"
  | "topRight"
  | "bottomRight"
  | "material"
  | "evalChart"
  | "evalBarWhite"
  | "evalBarBlack"
  | "report";
const EMPTY_ENGINES: Engine[] = [];

function hasView(node: MosaicNode<ViewId> | null, id: ViewId): boolean {
  if (node === null) return false;
  if (typeof node === "string") return node === id;
  return hasView(node.first, id) || hasView(node.second, id);
}

function filterViews(
  node: MosaicNode<ViewId> | null,
  visible: Set<ViewId>,
): MosaicNode<ViewId> | null {
  if (node === null) return null;
  if (typeof node === "string") return visible.has(node) ? node : null;
  const first = filterViews(node.first, visible);
  const second = filterViews(node.second, visible);
  if (first === null) return second;
  if (second === null) return first;
  return { ...node, first, second };
}

function addBesideBoard(node: MosaicNode<ViewId>, id: ViewId): MosaicNode<ViewId> {
  if (id === "explainMoves" || id === "positionSetup") return addLeftOfBoard(node, id);
  if (id === "analysisBoard") return addAnalysisBoardBeside(node);
  if (id === "evalBarWhite" || id === "evalBarBlack") {
    return addEvalBarBesideBoard(node, id);
  }
  if (node === "left") {
    return { direction: "row", first: node, second: id, splitPercentage: 70 };
  }
  if (typeof node === "string") return node;
  const firstHasBoard = hasView(node.first, "left");
  const secondHasBoard = hasView(node.second, "left");
  if (firstHasBoard && !secondHasBoard) {
    if (node.first === "left") {
      return {
        ...node,
        second: { direction: "column", first: node.second, second: id, splitPercentage: 75 },
      };
    }
    return { ...node, first: addBesideBoard(node.first, id) };
  }
  if (secondHasBoard && !firstHasBoard) {
    if (node.second === "left") {
      return {
        ...node,
        first: { direction: "column", first: node.first, second: id, splitPercentage: 75 },
      };
    }
    return { ...node, second: addBesideBoard(node.second, id) };
  }
  return node;
}

function addLeftOfBoard(node: MosaicNode<ViewId>, id: ViewId): MosaicNode<ViewId> {
  if (node === "left") return { direction: "row", first: id, second: "left", splitPercentage: 30 };
  if (typeof node === "string") return node;
  if (hasView(node.first, "left")) {
    return {
      ...node,
      first:
        node.first === "left"
          ? { direction: "row", first: id, second: "left", splitPercentage: 34 }
          : addLeftOfBoard(node.first, id),
    };
  }
  if (hasView(node.second, "left")) {
    return {
      ...node,
      second:
        node.second === "left"
          ? { direction: "row", first: id, second: "left", splitPercentage: 34 }
          : addLeftOfBoard(node.second, id),
    };
  }
  return node;
}

function addAnalysisBoardBeside(node: MosaicNode<ViewId>): MosaicNode<ViewId> {
  if (node === "left")
    return { direction: "row", first: "left", second: "analysisBoard", splitPercentage: 67 };
  if (typeof node === "string") return node;
  if (hasView(node.first, "left")) return { ...node, first: addAnalysisBoardBeside(node.first) };
  if (hasView(node.second, "left")) return { ...node, second: addAnalysisBoardBeside(node.second) };
  return node;
}

function addEvalBarBesideBoard(node: MosaicNode<ViewId>, id: ViewId): MosaicNode<ViewId> {
  if (node === "left") {
    return { direction: "row", first: node, second: id, splitPercentage: 86 };
  }
  if (typeof node === "string") return node;

  if (
    node.direction === "row" &&
    node.first === "left" &&
    (node.second === "evalBarWhite" || node.second === "evalBarBlack")
  ) {
    return {
      direction: "row",
      first: "left",
      second: {
        direction: "row",
        first: node.second,
        second: id,
        splitPercentage: 50,
      },
      splitPercentage: 74,
    };
  }

  const firstHasBoard = hasView(node.first, "left");
  const secondHasBoard = hasView(node.second, "left");
  if (firstHasBoard && !secondHasBoard)
    return { ...node, first: addEvalBarBesideBoard(node.first, id) };
  if (secondHasBoard && !firstHasBoard)
    return { ...node, second: addEvalBarBesideBoard(node.second, id) };
  return node;
}

function completeVisibleLayout(
  node: MosaicNode<ViewId> | null,
  visiblePanels: ViewId[],
  verticalClock: boolean,
  reportSide: "left" | "right",
): MosaicNode<ViewId> {
  // Preserve the user's dragged/resized clock position if it is already placed in the layout.
  const keepExistingClock =
    verticalClock && hasView(node, "clocks") && visiblePanels.includes("clocks");
  const layoutPanels =
    verticalClock && !keepExistingClock
      ? visiblePanels.filter((id) => id !== "clocks")
      : visiblePanels;
  let layout = filterViews(node, new Set(["left", ...layoutPanels])) ?? "left";
  for (const id of layoutPanels) {
    if (id === "report") continue;
    if (!hasView(layout, id)) layout = addBesideBoard(layout, id);
  }
  if (verticalClock && !keepExistingClock && visiblePanels.includes("clocks")) {
    layout = addNarrowClockBesideBoard(layout);
  }
  if (layoutPanels.includes("report") && !hasView(layout, "report")) {
    layout = placeReportBesideBoard(layout, reportSide, "left", "report");
  }
  return layout;
}

function addNarrowClockBesideBoard(node: MosaicNode<ViewId>): MosaicNode<ViewId> {
  if (node === "left")
    return { direction: "row", first: "left", second: "clocks", splitPercentage: 72 };
  if (typeof node === "string") return node;
  if (hasView(node.first, "left")) return { ...node, first: addNarrowClockBesideBoard(node.first) };
  if (hasView(node.second, "left"))
    return { ...node, second: addNarrowClockBesideBoard(node.second) };
  return node;
}

function DockAction({
  label,
  onClick,
  children,
}: {
  label: string;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <ActionIcon
      className={classes.panelClose}
      size={22}
      variant="subtle"
      aria-label={label}
      title={label}
      onMouseDown={(event) => event.stopPropagation()}
      onClick={(event) => {
        event.stopPropagation();
        onClick();
      }}
    >
      {children}
    </ActionIcon>
  );
}

function DockWindow({
  title,
  path,
  children,
  onClose,
  actions,
  board = false,
  narrow = false,
}: {
  title: string;
  path: MosaicBranch[];
  children: React.ReactNode;
  onClose?: () => void;
  actions?: React.ReactNode;
  board?: boolean;
  narrow?: boolean;
}) {
  return (
    <MosaicWindow<ViewId>
      title={title}
      path={path}
      draggable={!board}
      className={
        board
          ? classes.boardMosaicWindow
          : `${classes.panelMosaicWindow} ${narrow ? classes.evalBarMosaicWindow : ""}`
      }
      renderToolbar={(_props, draggable) => (
        <div
          className={`${draggable ? "draggable" : ""} ${
            board ? classes.boardMosaicToolbar : classes.panelMosaicToolbar
          }`}
        >
          {!board && (
            <>
              <span className={classes.dockTitleText}>{title}</span>
              {actions && <div className={classes.panelActions}>{actions}</div>}
              <ActionIcon
                className={classes.panelClose}
                size={22}
                variant="subtle"
                aria-label={`Hide ${title}`}
                title={`Hide ${title}`}
                onMouseDown={(event) => event.stopPropagation()}
                onClick={(event) => {
                  event.stopPropagation();
                  onClose?.();
                }}
              >
                <IconX size={14} />
              </ActionIcon>
            </>
          )}
        </div>
      )}
    >
      {children}
    </MosaicWindow>
  );
}

function MaterialBalancePanel() {
  const { t } = useTranslation();
  const store = useContext(TreeStateContext)!;
  const currentNode = useZustandStore(store, (state) => state.currentNode());
  const materialDisplay = useAtomValue(materialDisplayAtom);

  if (!currentNode?.fen) {
    return (
      <Text p="sm" size="sm" c="dimmed">
        {t("Boards.NoPosition")}
      </Text>
    );
  }

  const materialDiff = getMaterialDiff(currentNode.fen)?.diff ?? 0;

  return (
    <Stack p="sm" gap="sm" aria-label={t("Board.MaterialBalance")}>
      <Text size="xs" c="dimmed">
        {t("Board.CurrentMaterialBalance")}
      </Text>
      {materialDisplay === "none" ? (
        <Text size="sm" c="dimmed">
          {t("Board.MaterialDisplayDisabled")}
        </Text>
      ) : (
        <Text size="sm" fw={600}>
          {materialDiff === 0
            ? t("Board.MaterialEven")
            : t("Board.MaterialAhead", {
                color: materialDiff > 0 ? t("Common.White") : t("Common.Black"),
                count: Math.abs(materialDiff),
              })}
        </Text>
      )}
      <Group justify="space-between" wrap="nowrap">
        <Text size="sm" fw={600}>
          {t("Common.White")}
        </Text>
        <ShowMaterial fen={currentNode.fen} color="white" mode={materialDisplay} />
      </Group>
      <Divider />
      <Group justify="space-between" wrap="nowrap">
        <Text size="sm" fw={600}>
          {t("Common.Black")}
        </Text>
        <ShowMaterial fen={currentNode.fen} color="black" mode={materialDisplay} />
      </Group>
    </Stack>
  );
}

function EvalHistoryPanel() {
  const treeStore = useContext(TreeStateContext)!;
  const root = useZustandStore(treeStore, (state) => state.root);
  const variant = useZustandStore(treeStore, (state) => state.headers.variant);
  const engines = useAtomValue(enginesAtom) ?? EMPTY_ENGINES;
  return <EvalHistoryChart root={root} engines={engines} variant={variant} />;
}

const treeStorage = createDebouncedSessionStorage<TreeState>();

export default function BoardsPage() {
  const { t } = useTranslation();

  const [tabs, setTabs] = useAtom(tabsAtom);
  const [activeTab, setActiveTab] = useAtom(activeTabAtom);
  const [pendingCloseTabs, setPendingCloseTabs] = useAtom(pendingCloseTabsAtom);
  const [pendingReportCloseTabs, setPendingReportCloseTabs] = useAtom(pendingReportCloseTabsAtom);
  const { closeTab } = useTabClose();
  const pendingTab = tabs.find((tab) => tab.value === pendingCloseTabs[0]);
  const pendingReportTab = tabs.find((tab) => tab.value === pendingReportCloseTabs[0]);

  useEffect(() => {
    if (tabs.length === 0) {
      createTab({
        tab: { name: t("Tab.NewTab"), type: "new" },
        setTabs,
        setActiveTab,
      });
    }
  }, [tabs, setActiveTab, setTabs, t]);

  function selectTab(index: number) {
    setActiveTab(tabs[Math.min(index, tabs.length - 1)].value);
  }

  const renameTab = useCallback(
    (value: string, name: string) => {
      setTabs((prev) =>
        prev.map((tab) => {
          if (tab.value === value) {
            return { ...tab, name };
          }
          return tab;
        }),
      );
    },
    [setTabs],
  );

  const duplicateTab = useCallback(
    (value: string) => {
      const id = genID();
      const tab = tabs.find((tab) => tab.value === value);
      if (sessionStorage.getItem(value)) {
        sessionStorage.setItem(id, sessionStorage.getItem(value) || "");
      }

      if (tab) {
        setTabs((prev) => [
          ...prev,
          {
            name: tab.name,
            value: id,
            type: tab.type,
            gameOrigin: tab.gameOrigin,
          },
        ]);
        startTransition(() => setActiveTab(id));
      }
    },
    [tabs, setTabs, setActiveTab],
  );

  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) return;
    if (platform() !== "macos") return;

    const handler = (e: KeyboardEvent) => {
      if (e.metaKey && e.key.toLowerCase() === "w") {
        e.preventDefault();
        e.stopPropagation();
        if (activeTab) closeTab(activeTab);
      }
    };

    window.addEventListener("keydown", handler, { capture: true });

    return () => window.removeEventListener("keydown", handler, { capture: true });
  }, [activeTab, closeTab]);

  const showTabBar = useAtomValue(showTabBarAtom);

  const handleSetActiveTab = useCallback(
    (v: string) => {
      startTransition(() => setActiveTab(v));
    },
    [setActiveTab],
  );
  useHotkeys([
    ["alt+1", () => selectTab(0)],
    ["ctrl+1", () => selectTab(0)],
    ["alt+2", () => selectTab(1)],
    ["ctrl+2", () => selectTab(1)],
    ["alt+3", () => selectTab(2)],
    ["ctrl+3", () => selectTab(2)],
    ["alt+4", () => selectTab(3)],
    ["ctrl+4", () => selectTab(3)],
    ["alt+5", () => selectTab(4)],
    ["ctrl+5", () => selectTab(4)],
    ["alt+6", () => selectTab(5)],
    ["ctrl+6", () => selectTab(5)],
    ["alt+7", () => selectTab(6)],
    ["ctrl+7", () => selectTab(6)],
    ["alt+8", () => selectTab(7)],
    ["ctrl+8", () => selectTab(7)],
    ["alt+9", () => selectTab(tabs.length - 1)],
    ["ctrl+9", () => selectTab(tabs.length - 1)],
  ]);

  return (
    <>
      <PositionSetupGuard />
      <Tabs
        value={activeTab}
        onChange={(v) => setActiveTab(v)}
        keepMounted={false}
        className={classes.tabsContainer}
      >
        {pendingTab && (
          <ConfirmChangesModal
            opened
            tab={pendingTab}
            getStore={() => {
              const state = treeStorage.getItem(pendingTab.value)?.state;
              return state && createTreeStore(undefined, state);
            }}
            onClose={() => setPendingCloseTabs([])}
            onConfirm={() => {
              const value = pendingTab.value;
              closeTab(value, { force: true });
              setPendingCloseTabs((prev) => prev.filter((item) => item !== value));
            }}
          />
        )}
        {pendingReportTab && !pendingTab && (
          <Modal
            opened
            onClose={() => setPendingReportCloseTabs((prev) => prev.filter((v) => v !== pendingReportTab.value))}
            title="Report in progress"
            withCloseButton={false}
            centered
          >
            <Stack gap="md">
              <Text size="sm">
                A report is still being generated for "{pendingReportTab.name}". Close this tab and stop the report?
              </Text>
              <Group justify="flex-end">
                <Button
                  variant="default"
                  onClick={() =>
                    setPendingReportCloseTabs((prev) => prev.filter((v) => v !== pendingReportTab.value))
                  }
                >
                  {t("Common.Cancel")}
                </Button>
                <Button
                  color="red"
                  onClick={() => {
                    const value = pendingReportTab.value;
                    const reportId = `report_${value}`;
                    void commands.cancelAnalysis(reportId).catch(() => {});
                    getDefaultStore().set(runningReportIdsAtom, (prev) => prev.filter((id) => id !== reportId));
                    setPendingReportCloseTabs((prev) => prev.filter((v) => v !== value));
                    closeTab(value);
                  }}
                >
                  Stop and close
                </Button>
              </Group>
            </Stack>
          </Modal>
        )}
        {/* Open tabs now live in the vertical left rail (and ribbon Tabs menu) so the chessboard keeps 100% vertical height. */}
        {/* oxlint-disable-next-line no-constant-binary-expression */}
        {false && showTabBar && (
          <ScrollArea scrollbarSize={6} className={classes.tabsHeader}>
            <DragDropContext
              onDragEnd={({ destination, source }) =>
                destination?.index !== undefined &&
                setTabs((prev) => {
                  const result = Array.from(prev);
                  const [removed] = result.splice(source.index, 1);
                  result.splice(destination.index, 0, removed);
                  return result;
                })
              }
            >
              <Droppable droppableId="droppable" direction="horizontal">
                {(provided) => (
                  <div
                    ref={provided.innerRef}
                    {...provided.droppableProps}
                    style={{ display: "flex" }}
                  >
                    {tabs.map((tab, i) => (
                      <Draggable key={tab.value} draggableId={tab.value} index={i}>
                        {(provided) => (
                          <div
                            ref={provided.innerRef}
                            {...provided.draggableProps}
                            {...provided.dragHandleProps}
                          >
                            <BoardTab
                              tab={tab}
                              tabType={tab.type}
                              setActiveTab={handleSetActiveTab}
                              closeTab={closeTab}
                              renameTab={renameTab}
                              duplicateTab={duplicateTab}
                              selected={activeTab === tab.value}
                            />
                          </div>
                        )}
                      </Draggable>
                    ))}
                    {provided.placeholder}
                    <ActionIcon
                      variant="default"
                      radius={0}
                      onClick={() =>
                        createTab({
                          tab: {
                            name: t("Tab.NewTab"),
                            type: "new",
                          },
                          setTabs,
                          setActiveTab,
                        })
                      }
                      classNames={{
                        root: classes.newTab,
                      }}
                    >
                      <IconPlus />
                    </ActionIcon>
                    <div className={classes.tabsFiller} />
                  </div>
                )}
              </Droppable>
            </DragDropContext>
          </ScrollArea>
        )}
        {tabs.map((tab) => (
          <Tabs.Panel
            key={tab.value}
            value={tab.value}
            h="100%"
            w="100%"
            pb="sm"
            px="xs"
            bg={
              tab.type === "new"
                ? "light-dark(var(--mantine-color-gray-0), transparent)"
                : undefined
            }
          >
            <TabSwitch tab={tab} />
          </Tabs.Panel>
        ))}
      </Tabs>
    </>
  );
}

interface WindowsState {
  currentNode: MosaicNode<ViewId> | null;
}

const defaultWideNode: MosaicNode<ViewId> = {
  direction: "row",
  first: "left",
  second: {
    direction: "column",
    first: "clocks",
    second: {
      direction: "column",
      first: "topRight",
      second: "bottomRight",
      splitPercentage: 55,
    },
    splitPercentage: 20,
  },
  splitPercentage: 68,
};

const defaultCompactNode: MosaicNode<ViewId> = {
  direction: "column",
  first: "left",
  second: {
    direction: "column",
    first: "clocks",
    second: {
      direction: "column",
      first: "topRight",
      second: "bottomRight",
      splitPercentage: 55,
    },
    splitPercentage: 22,
  },
  splitPercentage: 54,
};

const defaultFullscreenNode: MosaicNode<ViewId> = {
  direction: "row",
  first: "left",
  second: "clocks",
  splitPercentage: 84,
};

const LAYOUT_STORAGE_OPTS = { getOnInit: true } as const;

const windowsStateAtom = atomWithStorage<WindowsState>(
  "wb-windows-state-v5",
  {
    currentNode: defaultWideNode,
  },
  undefined,
  LAYOUT_STORAGE_OPTS,
);

const compactWindowsStateAtom = atomWithStorage<WindowsState>(
  "wb-compact-windows-state-v4",
  {
    currentNode: defaultCompactNode,
  },
  undefined,
  LAYOUT_STORAGE_OPTS,
);

const fullscreenWindowsStateAtom = atomWithStorage<WindowsState>(
  "wb-fullscreen-windows-state-v1",
  {
    currentNode: defaultFullscreenNode,
  },
  undefined,
  LAYOUT_STORAGE_OPTS,
);

function TabSwitch({ tab }: { tab: Tab }) {
  const { t } = useTranslation();
  const { ref: containerRef, width } = useElementSize();
  const setIsCompactLayout = useSetAtom(isCompactLayoutAtom);
  const activeEngine = useAtomValue(workbenchActiveEngineAtom);
  const [showClocks, setShowClocks] = useAtom(showClockDockAtom);
  const [showGameSetup, setShowGameSetup] = useAtom(showGameSetupDockAtom);
  const [showMoveControls, setShowMoveControls] = useAtom(showMoveControlsDockAtom);
  const [showMaterial, setShowMaterial] = useAtom(showMaterialAtom);
  const [showEvalPanel, setShowEvalPanel] = useAtom(showEvalPanelAtom);
  const [showEvalBar, setShowEvalBar] = useAtom(showEvalBarAtom);
  const [showAnalysisBoard, setShowAnalysisBoard] = useAtom(analysisBoardOpenAtom);
  const [showExplainMoves, setShowExplainMoves] = useAtom(explainMovesOpenAtom);
  const [editingMode, setEditingMode] = useAtom(currentBoardEditingAtom);
  const [reportSide, setReportSide] = useAtom(reportDockSideAtom);
  const reportOpen = useAtomValue(reportOpenFamily(tab.value));
  const reportMinimized = useAtomValue(reportMinimizedFamily(tab.value));
  const setReportOpen = useSetAtom(reportOpenFamily(tab.value));
  const setReportMinimized = useSetAtom(reportMinimizedFamily(tab.value));
  const clockStyle = useAtomValue(clockStyleAtom);
  const fullscreenBoardMode = useAtomValue(fullscreenBoardModeAtom);
  const players = useAtomValue(currentPlayersAtom);
  const engines = useAtomValue(enginesAtom) ?? EMPTY_ENGINES;
  const isCompact = width > 0 && width < 850;

  const evalSources = useMemo((): { engine: Engine | null; side: "White" | "Black" }[] => {
    if (tab.type === "play") {
      const playersBySide: { engine: Engine; side: "White" | "Black" }[] = [];
      if (players.white.type === "engine" && players.white.engine) {
        playersBySide.push({ engine: players.white.engine, side: "White" });
      }
      if (players.black.type === "engine" && players.black.engine) {
        playersBySide.push({ engine: players.black.engine, side: "Black" });
      }
      if (playersBySide.length) return playersBySide.slice(0, 2);
    }
    const loaded = engines.filter((engine) => engine.loaded).slice(0, 2);
    if (loaded.length)
      return loaded.map((engine, index) => ({
        engine,
        side: index === 0 ? ("White" as const) : ("Black" as const),
      }));
    return [{ engine: null, side: "White" }];
  }, [engines, players, tab.type]);

  useEffect(() => {
    setIsCompactLayout(isCompact);
  }, [isCompact, setIsCompactLayout]);

  const [windowsState, setWindowsState] = useAtom(windowsStateAtom);
  const [compactWindowsState, setCompactWindowsState] = useAtom(compactWindowsStateAtom);
  const [fullscreenWindowsState, setFullscreenWindowsState] = useAtom(fullscreenWindowsStateAtom);

  const currentLayoutNode = fullscreenBoardMode
    ? (fullscreenWindowsState.currentNode ?? defaultFullscreenNode)
    : isCompact
      ? (compactWindowsState.currentNode ?? defaultCompactNode)
      : (windowsState.currentNode ?? defaultWideNode);
  const visiblePanels = useMemo(() => {
    const panels: ViewId[] = [];
    if (fullscreenBoardMode) {
      // Fullscreen keeps only the board, vertical clock, and optionally open eval bar / Explain Moves
      panels.push("clocks");
      if (showExplainMoves && (tab.type === "analysis" || tab.type === "play")) {
        panels.push("explainMoves");
      }
      if (editingMode && tab.type === "analysis") {
        panels.push("positionSetup");
      }
      if (showEvalBar && tab.type !== "new") {
        panels.push("evalBarWhite");
        if (evalSources.length > 1) panels.push("evalBarBlack");
      }
      return panels;
    }
    if (showAnalysisBoard && (tab.type === "analysis" || tab.type === "play"))
      panels.push("analysisBoard");
    if (showExplainMoves && (tab.type === "analysis" || tab.type === "play"))
      panels.push("explainMoves");
    if (editingMode && tab.type === "analysis") panels.push("positionSetup");
    if (showClocks) panels.push("clocks");
    if (showGameSetup) panels.push("topRight");
    if (showMoveControls) panels.push("bottomRight");
    if (showMaterial) panels.push("material");
    if (showEvalPanel && tab.type !== "new") panels.push("evalChart");
    if (showEvalBar && tab.type !== "new") {
      panels.push("evalBarWhite");
      if (evalSources.length > 1) panels.push("evalBarBlack");
    }
    if ((tab.type === "analysis" || tab.type === "play") && reportOpen && !reportMinimized) {
      panels.push("report");
    }
    return panels;
  }, [
    fullscreenBoardMode,
    showAnalysisBoard,
    showExplainMoves,
    showClocks,
    showGameSetup,
    showMoveControls,
    showMaterial,
    showEvalPanel,
    showEvalBar,
    editingMode,
    evalSources.length,
    tab.type,
    reportOpen,
    reportMinimized,
  ]);
  const visibleLayoutNode = useMemo(
    () =>
      completeVisibleLayout(
        currentLayoutNode,
        visiblePanels,
        fullscreenBoardMode || (clockStyle === "vertical" && showClocks),
        reportSide,
      ),
    [currentLayoutNode, visiblePanels, clockStyle, showClocks, fullscreenBoardMode, reportSide],
  );

  const handleLayoutChange = useCallback(
    (currentNode: MosaicNode<ViewId> | null) => {
      if (fullscreenBoardMode) {
        setFullscreenWindowsState({ currentNode });
      } else if (isCompact) {
        setCompactWindowsState({ currentNode });
      } else {
        setWindowsState({ currentNode });
      }
    },
    [
      fullscreenBoardMode,
      isCompact,
      setCompactWindowsState,
      setFullscreenWindowsState,
      setWindowsState,
    ],
  );

  const closeReport = useCallback(() => {
    setReportMinimized(false);
    setReportOpen(false);
  }, [setReportMinimized, setReportOpen]);

  const minimizeReport = useCallback(() => {
    setReportMinimized(true);
  }, [setReportMinimized]);

  const dockReport = useCallback(
    (side: "left" | "right") => {
      setReportSide(side);
      const allowed = new Set<ViewId>(["left", ...visiblePanels.filter((id) => id !== "report")]);
      const base = filterViews(currentLayoutNode, allowed) ?? "left";
      handleLayoutChange(placeReportBesideBoard(base, side, "left", "report"));
    },
    [currentLayoutNode, handleLayoutChange, setReportSide, visiblePanels],
  );

  const topRightTitle = match(tab.type)
    .with("analysis", () => "Notation + Openings Book")
    .with("play", () => "Game Setup & Notation")
    .with("puzzles", () => "Puzzles")
    .with("gm", () => "Grandmaster Training")
    .with("vision", () => "Board Vision")
    .with("path", () => "Path to 2000")
    .with("campaign", () => "Campaigns")
    .with("sts", () => "STS Training")
    .with("mate15", () => "Mate 15")
    .with("mateCourse", () => "Mate course")
    .with("mateHalf", () => "Mate in 1½")
    .with("tactics", () => "Tactics Training")
    .with("new", () => "Notation")
    .exhaustive();

  const bottomRightTitle = match(tab.type)
    .with("analysis", () => (activeEngine ? `Engine: ${activeEngine}` : "Engine Output"))
    .with("play", () => "Moves & Controls")
    .with("puzzles", () => "Puzzle Controls")
    .with("gm", () => "Grandmaster Training")
    .with("vision", () => "Board Vision")
    .with("path", () => "Path to 2000")
    .with("campaign", () => "Campaigns")
    .with("sts", () => "STS Training")
    .with("mate15", () => "Mate 15")
    .with("mateCourse", () => "Mate course")
    .with("mateHalf", () => "Mate in 1½")
    .with("tactics", () => "Tactics Training")
    .with("new", () => "Engine Output")
    .exhaustive();

  const renderTile = useCallback(
    (id: ViewId, path: MosaicBranch[]) => {
      if (id === "left") {
        return (
          <DockWindow title={t("Workbench.Board")} path={path} board>
            <div id="left" className="boardCanvas" />
          </DockWindow>
        );
      }
      if (id === "clocks") {
        return (
          <DockWindow
            title={t("Workbench.Clocks")}
            path={path}
            narrow={clockStyle === "vertical"}
            onClose={() => setShowClocks(false)}
          >
            <ClocksDock />
          </DockWindow>
        );
      }
      if (id === "explainMoves") {
        return (
          <DockWindow
            title={t("Workbench.ExplainMoves")}
            path={path}
            onClose={() => setShowExplainMoves(false)}
          >
            <div id="explainMoves" className="dockBody" />
          </DockWindow>
        );
      }
      if (id === "positionSetup") {
        return (
          <DockWindow
            title={t("Workbench.PositionSetup")}
            path={path}
            onClose={() => setEditingMode(false)}
          >
            <div id="positionSetup" className="dockBody" />
          </DockWindow>
        );
      }
      if (id === "analysisBoard") {
        return (
          <DockWindow
            title={t("Workbench.AnalysisBoard")}
            path={path}
            onClose={() => setShowAnalysisBoard(false)}
          >
            <AnalysisBoardDock />
          </DockWindow>
        );
      }
      if (id === "report") {
        return (
          <DockWindow
            title={t("Board.Analysis.GameReport")}
            path={path}
            onClose={closeReport}
            actions={
              <>
                <DockAction
                  label={t("Board.Analysis.DockReportLeft")}
                  onClick={() => dockReport("left")}
                >
                  <IconArrowBarToLeft size={14} />
                </DockAction>
                <DockAction
                  label={t("Board.Analysis.DockReportRight")}
                  onClick={() => dockReport("right")}
                >
                  <IconArrowBarToRight size={14} />
                </DockAction>
                <DockAction label={t("Common.Minimize")} onClick={minimizeReport}>
                  <IconMinus size={14} />
                </DockAction>
              </>
            }
          >
            <GameReport />
          </DockWindow>
        );
      }
      if (id === "topRight") {
        return (
          <DockWindow title={topRightTitle} path={path} onClose={() => setShowGameSetup(false)}>
            <div id="topRight" className="dockBody" />
          </DockWindow>
        );
      }
      if (id === "bottomRight") {
        return (
          <DockWindow
            title={bottomRightTitle}
            path={path}
            onClose={() => setShowMoveControls(false)}
          >
            <div id="bottomRight" className="dockBody" />
          </DockWindow>
        );
      }
      if (id === "evalChart") {
        return (
          <DockWindow
            title={t("Workbench.EvaluationChart")}
            path={path}
            onClose={() => setShowEvalPanel(false)}
          >
            <EvalHistoryPanel />
          </DockWindow>
        );
      }
      if (id === "evalBarWhite" || id === "evalBarBlack") {
        const source = evalSources[id === "evalBarWhite" ? 0 : 1];
        if (!source) return null;
        return (
          <DockWindow
            title={t("Board.Eval")}
            path={path}
            narrow
            onClose={() => setShowEvalBar(false)}
          >
            <EvalBarPanel
              engineId={source.engine?.id ?? null}
              engineName={source.engine?.name ?? "No engine"}
              side={source.side}
            />
          </DockWindow>
        );
      }
      return (
        <DockWindow
          title={t("Board.MaterialBalance")}
          path={path}
          onClose={() => setShowMaterial(false)}
        >
          <MaterialBalancePanel />
        </DockWindow>
      );
    },
    [
      topRightTitle,
      bottomRightTitle,
      setShowClocks,
      setShowAnalysisBoard,
      setShowGameSetup,
      setShowMoveControls,
      setShowMaterial,
      setShowEvalPanel,
      evalSources,
      setShowEvalBar,
      closeReport,
      dockReport,
      minimizeReport,
    ],
  );

  return (
    <Box ref={containerRef} w="100%" h="100%">
      {match(tab.type)
        .with("new", () => <NewTabHome id={tab.value} />)
        .with("play", () => (
          <TreeStateProvider id={tab.value}>
            <Mosaic<ViewId>
              renderTile={renderTile}
              value={visibleLayoutNode}
              onChange={handleLayoutChange}
              resize={{ minimumPaneSizePercentage: 0 }}
            />
            <BoardGame />
            <GameReportHost tab={tab.value} />
          </TreeStateProvider>
        ))
        .with("analysis", () => (
          <TreeStateProvider id={tab.value}>
            <Mosaic<ViewId>
              renderTile={renderTile}
              value={visibleLayoutNode}
              onChange={handleLayoutChange}
              resize={{ minimumPaneSizePercentage: 0 }}
            />
            <BoardAnalysis />
            <GameReportHost tab={tab.value} />
          </TreeStateProvider>
        ))
        .with("puzzles", () => (
          <TreeStateProvider id={tab.value}>
            <Mosaic<ViewId>
              renderTile={renderTile}
              value={visibleLayoutNode}
              onChange={handleLayoutChange}
              resize={{ minimumPaneSizePercentage: 0 }}
            />
            <Puzzles id={tab.value} />
          </TreeStateProvider>
        ))
        .with("gm", () => <GmTrainingPanel key={tab.value} tabId={tab.value} />)
        .with("vision", () => <VisionTrainingPanel key={tab.value} />)
        .with("path", () => <PathTo2000Panel key={tab.value} tabId={tab.value} />)
        .with("campaign", () => <CampaignPanel key={tab.value} tabId={tab.value} />)
        .with("sts", () => <StsTrainingBody key={tab.value} />)
        .with("mate15", () => <Mate15Body key={tab.value} />)
        .with("mateCourse", () => {
          let initial: { levelId: string; blockIndex: number } | undefined;
          try {
            const raw = sessionStorage.getItem(`training-tab-config:${tab.value}`);
            const parsed = raw ? JSON.parse(raw) : null;
            if (typeof parsed?.levelId === "string" && typeof parsed?.blockIndex === "number") {
              initial = { levelId: parsed.levelId, blockIndex: parsed.blockIndex };
            }
          } catch {
            // A missing or corrupt config just opens the course browser.
          }
          return <MateCoursePanel key={tab.value} initial={initial} tabbed />;
        })
        .with("mateHalf", () => {
          let initial: { levelIndex: number; positionIndex?: number } | undefined;
          try {
            const raw = sessionStorage.getItem(`training-tab-config:${tab.value}`);
            const parsed = raw ? JSON.parse(raw) : null;
            if (typeof parsed?.levelIndex === "number") {
              initial = {
                levelIndex: parsed.levelIndex,
                positionIndex:
                  typeof parsed.positionIndex === "number" ? parsed.positionIndex : undefined,
              };
            }
          } catch {
            // A missing or corrupt config just opens the level browser.
          }
          return <HalfMatePanel key={tab.value} initial={initial} tabbed />;
        })
        .with("tactics", () => {
          let mode: TacticalDrillMode = "attack";
          try {
            const raw = sessionStorage.getItem(`training-tab-config:${tab.value}`);
            const parsed = raw ? JSON.parse(raw) : null;
            if (parsed?.mode === "defence" || parsed?.mode === "check" || parsed?.mode === "mate") {
              mode = parsed.mode;
            }
          } catch {
            // A missing or corrupt config just starts the default collection.
          }
          return <TacticalTrainingBody key={tab.value} initialMode={mode} />;
        })
        .exhaustive()}
    </Box>
  );
}
