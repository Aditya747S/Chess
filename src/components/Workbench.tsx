import { ActionIcon, Menu, Tooltip, UnstyledButton, useMantineColorScheme } from "@mantine/core";
import { notifications } from "@mantine/notifications";
import {
  IconAlertTriangle,
  IconArrowLeft,
  IconArrowsExchange,
  IconBolt,
  IconCalculator,
  IconBook,
  IconBulb,
  IconChartBar,
  IconChess,
  IconChevronDown,
  IconChevronLeft,
  IconChevronRight,
  IconChevronsLeft,
  IconChevronsRight,
  IconClipboard,
  IconClock,
  IconCopy,
  IconCpu,
  IconCube,
  IconDatabase,
  IconDeviceFloppy,
  IconEraser,
  IconEye,
  IconFilePlus,
  IconFileText,
  IconFiles,
  IconFolderOpen,
  IconGauge,
  IconHelpCircle,
  IconInfoCircle,
  IconLayoutSidebar,
  IconMaximize,
  IconMinimize,
  IconMinus,
  IconNotes,
  IconPlayerPause,
  IconPlayerPlay,
  IconPuzzle,
  IconPrinter,
  IconSettings,
  IconScale,
  IconShield,
  IconSword,
  IconTargetArrow,
  IconTrophy,
  IconTypography,
  IconUser,
  IconX,
  IconZoomCheck,
  type Icon,
} from "@tabler/icons-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { exit } from "@tauri-apps/plugin-process";
import { useNavigate, useRouterState } from "@tanstack/react-router";
import { useAtom, useAtomValue, useSetAtom, useStore as useJotaiStore } from "jotai";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import {
  activeTabAtom,
  allEnabledAtom,
  autoPromoteAtom,
  boardEditingFamily,
  coachAtom,
  currentAnalysisTabAtom,
  currentEvalOpenAtom,
  currentTabSelectedAtom,
  currentThreatAtom,
  enableAllAtom,
  enginesAtom,
  flipBoardAfterMoveAtom,
  fontSizeAtom,
  is3dAtom,
  showEvalBarAtom,
  showMaterialAtom,
  soundVolumeAtom,
  tabsAtom,
} from "@/state/atoms";
import { keyMapAtom } from "@/state/keybinds";
import {
  analysisBoardOpenAtom,
  calculationContextAtom,
  clockStyleAtom,
  datasetAnalysisOpenAtom,
  deepAnalysisOpenAtom,
  fullscreenBoardModeAtom,
  savedClockStyleBeforeFullscreenAtom,
  assistedCalcOpenAtom,
  explainMovesOpenAtom,
  engineTournamentRunAtom,
  gameCommandAtom,
  gameSetupRequestAtom,
  lastActionAtom,
  openingTrainingSessionAtom,
  pendingGameStartAtom,
  ribbonCollapsedAtom,
  showClockDockAtom,
  showGameSetupDockAtom,
  showMoveControlsDockAtom,
  showEvalPanelAtom,
  showStatusBarAtom,
  workbenchOpeningAtom,
  workbenchScoreAtom,
  workbenchTimeControlAtom,
} from "@/state/workbench";
import { commands } from "@/bindings";
import BoardsPage from "@/components/tabs/BoardsPage";
import { dispatchHotkey } from "@/utils/hotkeys";
import { createTab, genID } from "@/utils/tabs";
import { defaultTree } from "@/utils/treeReducer";
import { headerName, type VariantKey, variantInfo, VARIANTS } from "@/utils/variants";
import {
  createTournamentRun,
  getCurrentTournamentGame,
  type TournamentPlan,
} from "@/utils/tournament";
import classes from "./Workbench.module.css";
import type { OpponentSettings } from "./boards/OpponentForm";
import { type TabTargetRequest, TabTargetPrompt } from "./common/TabTargetPrompt";
import { BoardSquareGalleryButton, PieceGalleryButton } from "./workbench/BoardGalleries";
import { dispatchCoachAction, dispatchInsertNullMove } from "./coach/CoachController";
import { ClockStyleGalleryButton } from "./workbench/ClockStyleGallery";
import {
  AccentColorPickerButton,
  AccentColorSync,
  BoardBgPickerButton,
  BoardColorsPickerButton,
  BoardTexturePickerButton,
} from "./workbench/ColorPickers";
import { CoordinatesMenuButton } from "./workbench/CoordinatesMenu";
import { CalculationTrainingWindow } from "./workbench/CalculationTrainingWindow";
import { CustomTimeModal } from "./workbench/CustomTimeModal";
import { RatedGameWindow } from "./workbench/RatedGameWindow";
import { DatasetAnalysisModal } from "./workbench/DatasetAnalysisModal";
import { EndgameTrainingModal } from "./workbench/EndgameTrainingModal";
import { EngineEventModal, type EngineEventMode } from "./workbench/EngineEventModal";
import { GameSetupModal } from "./workbench/GameSetupModal";
import { OpeningTrainingModal, type OpeningTrainingEntry } from "./workbench/OpeningTrainingModal";
import { TacticalTrainingModal } from "./workbench/TacticalTrainingModal";
import { TestSuiteModal } from "./workbench/TestSuiteModal";
import { ThemeBlitzModal } from "./workbench/ThemeBlitzModal";
import { TrainingLevelsModal, type TrainingLevelMode } from "./workbench/TrainingLevelsModal";
import type { TacticalDrillMode } from "@/utils/tacticalTraining";
import {
  FiBlitzGame,
  FiClipboard,
  FiCube3D,
  FiDatabase,
  FiEngineChip,
  FiFlipBoard,
  FiGameSetup,
  FiHintBulb,
  FiInfiniteAnalysis,
  FiLevels,
  FiLongGame,
  FiNewGame,
  FiOpenFolder,
  FiOpeningsBook,
  FiPlayCircle,
  FiSaveAero,
  FiTrophy,
  FiUndoMove,
} from "./workbench/RibbonIcons";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type RibbonBigIconComponent = React.ComponentType<{ size?: number }>;

type RibbonMenuItem = {
  label: string;
  icon?: Icon;
  onClick: () => void;
  disabled?: boolean;
};

type RibbonItem = {
  label: string;
  icon: Icon;
  customIcon?: RibbonBigIconComponent;
  onClick: () => void;
  disabled?: boolean;
  active?: boolean;
  iconColor?: string;
  iconBg?: string;
  dropdown?: RibbonMenuItem[];
};

type RibbonCheckItem = {
  label: string;
  checked: boolean;
  onToggle: () => void;
  disabled?: boolean;
};

type RibbonGroup = {
  label: string;
  items: RibbonItem[];
  small?: RibbonItem[];
  checks?: RibbonCheckItem[];
  custom?: ReactNode;
};

type RibbonTab = {
  id: string;
  label: string;
  groups: RibbonGroup[];
};

function TitleBarButton({
  label,
  icon: IconComponent,
  onClick,
}: {
  label: string;
  icon: React.ComponentType<{ size?: number }>;
  onClick: () => void;
}) {
  return (
    <Tooltip label={label} openDelay={350} position="bottom">
      <ActionIcon
        className={classes.quickButton}
        aria-label={label}
        onClick={onClick}
        variant="subtle"
        size={28}
      >
        <IconComponent size={19} />
      </ActionIcon>
    </Tooltip>
  );
}

function WindowButtons() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!IS_TAURI) return;
    let unlisten: (() => void) | undefined;
    const win = getCurrentWindow();
    const sync = () => {
      win
        .isMaximized()
        .then(setMaximized)
        .catch(() => {});
    };
    sync();
    win
      .onResized(sync)
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => unlisten?.();
  }, []);

  const act = (action: "minimize" | "toggleMaximize" | "close") => {
    if (!IS_TAURI) return;
    const win = getCurrentWindow();
    if (action === "minimize") void win.minimize();
    if (action === "toggleMaximize") void win.toggleMaximize();
    if (action === "close") void win.close();
  };

  return (
    <div className={classes.windowButtons}>
      <button
        type="button"
        className={classes.windowButton}
        aria-label="Minimize"
        title="Minimize"
        onClick={() => act("minimize")}
      >
        <svg viewBox="0 0 12 12" aria-hidden="true">
          <path d="M2 8.5h8" />
        </svg>
      </button>
      <button
        type="button"
        className={classes.windowButton}
        aria-label={maximized ? "Restore" : "Maximize"}
        title={maximized ? "Restore" : "Maximize"}
        onClick={() => act("toggleMaximize")}
      >
        {maximized ? (
          <svg viewBox="0 0 12 12" aria-hidden="true">
            <path d="M3.5 4.5h4.5v4.5h-4.5zM4.5 3.5h4v4" fill="none" />
          </svg>
        ) : (
          <svg viewBox="0 0 12 12" aria-hidden="true">
            <path d="M2.5 2.5h7v7h-7z" fill="none" />
          </svg>
        )}
      </button>
      <button
        type="button"
        className={`${classes.windowButton} ${classes.closeButton}`}
        aria-label="Close"
        title="Close"
        onClick={() => act("close")}
      >
        <svg viewBox="0 0 12 12" aria-hidden="true">
          <path d="M2.5 2.5l7 7M9.5 2.5l-7 7" />
        </svg>
      </button>
    </div>
  );
}

function TitleBar({
  onAbout,
  onNewAnalysis,
  onNewGame,
  onOpenFile,
}: {
  onAbout: () => void;
  onNewAnalysis: () => void;
  onNewGame: () => void;
  onOpenFile: () => void;
}) {
  const navigate = useNavigate();
  const [ribbonCollapsed, setRibbonCollapsed] = useAtom(ribbonCollapsedAtom);
  const [showStatusBar, setShowStatusBar] = useAtom(showStatusBarAtom);

  return (
    <header className={classes.titleBar} data-tauri-drag-region>
      <div className={classes.orbArea}>
        <Menu position="bottom-start" width={220} shadow="md" offset={4}>
          <Menu.Target>
            <UnstyledButton className={classes.orbButton} aria-label="Chess menu">
              <img src="/logo.png" alt="" draggable={false} />
            </UnstyledButton>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Label>Chess</Menu.Label>
            <Menu.Item leftSection={<IconFilePlus size={15} />} onClick={onNewAnalysis}>
              New Analysis
            </Menu.Item>
            <Menu.Item leftSection={<IconChess size={15} />} onClick={onNewGame}>
              New Game
            </Menu.Item>
            <Menu.Item leftSection={<IconFolderOpen size={15} />} onClick={onOpenFile}>
              Open PGN...
            </Menu.Item>
            <Menu.Item
              leftSection={<IconDeviceFloppy size={15} />}
              onClick={() => window.dispatchEvent(new CustomEvent("ag-save-game"))}
            >
              Save Game
            </Menu.Item>
            <Menu.Sub>
              <Menu.Sub.Target>
                <Menu.Sub.Item leftSection={<IconPrinter size={15} />}>
                  Print / Save as PDF
                </Menu.Sub.Item>
              </Menu.Sub.Target>
              <Menu.Sub.Dropdown>
                <Menu.Label>Print</Menu.Label>
                <Menu.Item
                  leftSection={<IconFileText size={15} />}
                  onClick={() =>
                    window.dispatchEvent(new CustomEvent("ag-print", { detail: "game" }))
                  }
                >
                  Print Game
                </Menu.Item>
                <Menu.Item
                  leftSection={<IconChess size={15} />}
                  onClick={() =>
                    window.dispatchEvent(new CustomEvent("ag-print", { detail: "diagram" }))
                  }
                >
                  Print Diagram
                </Menu.Item>
                <Menu.Item
                  leftSection={<IconChartBar size={15} />}
                  onClick={() =>
                    window.dispatchEvent(new CustomEvent("ag-print", { detail: "evaluation" }))
                  }
                >
                  Evaluation Profile
                </Menu.Item>
                <Menu.Item
                  leftSection={<IconNotes size={15} />}
                  onClick={() =>
                    window.dispatchEvent(new CustomEvent("ag-print", { detail: "scoresheet" }))
                  }
                >
                  Print Scoresheet
                </Menu.Item>
              </Menu.Sub.Dropdown>
            </Menu.Sub>
            <Menu.Divider />
            <Menu.Item
              leftSection={<IconSettings size={15} />}
              onClick={() => navigate({ to: "/settings" })}
            >
              Options & Settings
            </Menu.Item>
            <Menu.Item leftSection={<IconInfoCircle size={15} />} onClick={onAbout}>
              About Chess
            </Menu.Item>
            <Menu.Divider />
            <Menu.Item
              leftSection={<IconX size={15} />}
              disabled={!IS_TAURI}
              onClick={() => {
                if (IS_TAURI) void exit(0);
              }}
            >
              Exit
            </Menu.Item>
          </Menu.Dropdown>
        </Menu>
        <div className={classes.quickAccess} data-tauri-drag-region>
          <TitleBarButton
            label="Save (Ctrl+S)"
            icon={FiSaveAero}
            onClick={() => dispatchHotkey("ctrl+s")}
          />
          <TitleBarButton label="Open PGN (Ctrl+O)" icon={FiOpenFolder} onClick={onOpenFile} />
          <TitleBarButton
            label="Previous move"
            icon={FiUndoMove}
            onClick={() => dispatchHotkey("ArrowLeft")}
          />
          <TitleBarButton
            label="Flip board (F)"
            icon={FiFlipBoard}
            onClick={() => dispatchHotkey("f")}
          />
          <Menu position="bottom-start" width={205} shadow="md" offset={2}>
            <Menu.Target>
              <ActionIcon
                className={classes.quickButton}
                aria-label="Customize Quick Access Toolbar"
                title="Customize Quick Access Toolbar"
                variant="subtle"
                size={20}
              >
                <IconChevronDown size={11} />
              </ActionIcon>
            </Menu.Target>
            <Menu.Dropdown>
              <Menu.Label>Customize Toolbar</Menu.Label>
              <Menu.Item onClick={() => setRibbonCollapsed((v) => !v)}>
                {ribbonCollapsed ? "  " : "✓ "}Minimize the Ribbon (Ctrl+F1)
              </Menu.Item>
              <Menu.Item onClick={() => setShowStatusBar((v) => !v)}>
                {showStatusBar ? "✓ " : "  "}Show Status Bar
              </Menu.Item>
            </Menu.Dropdown>
          </Menu>
        </div>
      </div>

      <div className={classes.titleCenter} data-tauri-drag-region>
        <span className={classes.appTitle}>Chess</span>
        <span className={classes.appSubtitle}>Chess Workbench</span>
      </div>

      <WindowButtons />
    </header>
  );
}

function RibbonTool({ item }: { item: RibbonItem }) {
  const IconComponent = item.icon;
  const CustomIcon = item.customIcon;

  if (item.dropdown && item.dropdown.length > 0) {
    return (
      <div className={classes.ribbonSplit} data-active={item.active || undefined}>
        <button
          type="button"
          className={classes.ribbonSplitTop}
          disabled={item.disabled}
          onClick={item.onClick}
          title={item.label}
        >
          <span
            className={classes.ribbonBigIcon}
            data-flat={!CustomIcon || undefined}
            style={
              !CustomIcon
                ? ({ "--icon-accent": item.iconColor ?? "#1d5d96" } as React.CSSProperties)
                : undefined
            }
          >
            {CustomIcon ? <CustomIcon size={32} /> : <IconComponent size={24} stroke={1.75} />}
          </span>
        </button>
        <div className={classes.ribbonSplitDivider} aria-hidden="true" />
        <Menu position="bottom-start" width={205} shadow="md" offset={2}>
          <Menu.Target>
            <button
              type="button"
              className={classes.ribbonSplitBottom}
              disabled={item.disabled}
              title={`More ${item.label} options`}
            >
              <span
                className={classes.ribbonBigLabel}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  gap: 2,
                }}
              >
                {item.label}
                <IconChevronDown size={10} />
              </span>
            </button>
          </Menu.Target>
          <Menu.Dropdown>
            {item.dropdown.map((sub) => {
              const SubIcon = sub.icon;
              return (
                <Menu.Item
                  key={sub.label}
                  leftSection={SubIcon ? <SubIcon size={15} /> : undefined}
                  disabled={sub.disabled}
                  onClick={sub.onClick}
                >
                  {sub.label}
                </Menu.Item>
              );
            })}
          </Menu.Dropdown>
        </Menu>
      </div>
    );
  }

  return (
    <button
      type="button"
      className={classes.ribbonBig}
      data-active={item.active || undefined}
      disabled={item.disabled}
      onClick={item.onClick}
      title={item.label}
    >
      <span
        className={classes.ribbonBigIcon}
        data-flat={!CustomIcon || undefined}
        style={
          !CustomIcon
            ? ({ "--icon-accent": item.iconColor ?? "#1d5d96" } as React.CSSProperties)
            : undefined
        }
      >
        {CustomIcon ? <CustomIcon size={36} /> : <IconComponent size={26} stroke={1.75} />}
      </span>
      <span className={classes.ribbonBigLabel}>{item.label}</span>
    </button>
  );
}

function RibbonListItem({ item }: { item: RibbonItem }) {
  const IconComponent = item.icon;
  return (
    <button
      type="button"
      className={classes.ribbonSmall}
      data-active={item.active || undefined}
      disabled={item.disabled}
      onClick={item.onClick}
      title={item.label}
    >
      <span
        className={classes.ribbonSmallIcon}
        style={{ "--icon-accent": item.iconColor ?? "#1d5d96" } as React.CSSProperties}
      >
        <IconComponent size={16} stroke={1.85} />
      </span>
      <span>{item.label}</span>
    </button>
  );
}

function RibbonCheck({ item }: { item: RibbonCheckItem }) {
  return (
    <button
      type="button"
      className={classes.ribbonCheck}
      disabled={item.disabled}
      onClick={item.onToggle}
      title={item.label}
    >
      <span className={classes.ribbonCheckBox} data-checked={item.checked || undefined}>
        {item.checked ? "✓" : ""}
      </span>
      <span>{item.label}</span>
    </button>
  );
}

function RibbonGroupView({ group }: { group: RibbonGroup }) {
  return (
    <div className={classes.ribbonGroup}>
      <div className={classes.ribbonGroupBody}>
        {group.custom}
        {group.items.map((item) => (
          <RibbonTool key={item.label} item={item} />
        ))}
        {group.small && group.small.length > 0 && (
          <div className={classes.ribbonSmallList}>
            {group.small.map((item) => (
              <RibbonListItem key={item.label} item={item} />
            ))}
          </div>
        )}
        {group.checks && group.checks.length > 0 && (
          <div className={classes.ribbonCheckGrid}>
            {group.checks.map((item) => (
              <RibbonCheck key={item.label} item={item} />
            ))}
          </div>
        )}
      </div>
      <div className={classes.ribbonGroupLabel}>{group.label}</div>
    </div>
  );
}

function Ribbon({
  onOpenFile,
  onAbout,
  onToggleFullscreen,
  onNewAnalysis,
  onInfiniteAnalysis,
  onNewGame,
  onOpenGameSetup,
  onOpenCustomTime,
  onOpenOpeningTraining,
  onOpenEndgameTraining,
  onOpenTacticalTraining,
  onOpenThemeBlitz,
  onOpenTrainingLevels,
  onOpenCalculationTraining,
  onOpenRatedGame,
  onOpenEngineEvent,
  onOpenTestSuite,
  activeTimeMode,
}: {
  onOpenFile: () => void;
  onAbout: () => void;
  onToggleFullscreen: () => void;
  onNewAnalysis: () => void;
  onInfiniteAnalysis: () => void;
  onNewGame: () => void;
  onOpenGameSetup: (preset?: "blitz" | "long" | null) => void;
  onOpenCustomTime: () => void;
  onOpenOpeningTraining: () => void;
  onOpenEndgameTraining: () => void;
  onOpenTacticalTraining: (mode: TacticalDrillMode) => void;
  onOpenThemeBlitz: () => void;
  onOpenTrainingLevels: (mode: TrainingLevelMode) => void;
  onOpenCalculationTraining: () => void;
  onOpenRatedGame: () => void;
  onOpenEngineEvent: (mode: EngineEventMode) => void;
  onOpenTestSuite: () => void;
  activeTimeMode: "analysis" | "blitz" | "long" | "custom";
}) {
  const navigate = useNavigate();
  const { colorScheme, setColorScheme } = useMantineColorScheme();
  const [activeTab, setActiveTab] = useState("home");
  const [collapsed, setCollapsed] = useAtom(ribbonCollapsedAtom);
  const [openTabs, setOpenTabs] = useAtom(tabsAtom);
  const [activeTabId, setActiveTabId] = useAtom(activeTabAtom);
  const setGameCommand = useSetAtom(gameCommandAtom);
  const jotaiStore = useJotaiStore();
  const [showStatusBar, setShowStatusBar] = useAtom(showStatusBarAtom);
  const [flipBoardAfterMove, setFlipBoardAfterMove] = useAtom(flipBoardAfterMoveAtom);
  const [showClockDock, setShowClockDock] = useAtom(showClockDockAtom);
  const [showGameSetupDock, setShowGameSetupDock] = useAtom(showGameSetupDockAtom);
  const [showMoveControlsDock, setShowMoveControlsDock] = useAtom(showMoveControlsDockAtom);
  const [showEvalPanel, setShowEvalPanel] = useAtom(showEvalPanelAtom);
  const [showEvalBar, setShowEvalBar] = useAtom(showEvalBarAtom);
  const [evalOpen, setEvalOpen] = useAtom(currentEvalOpenAtom);
  const [threat, setThreat] = useAtom(currentThreatAtom);
  const [coachSettings, setCoachSettings] = useAtom(coachAtom);
  const [explainMovesOpen, setExplainMovesOpen] = useAtom(explainMovesOpenAtom);
  const [assistedCalcOpen, setAssistedCalcOpen] = useAtom(assistedCalcOpenAtom);
  const [analysisBoardOpen, setAnalysisBoardOpen] = useAtom(analysisBoardOpenAtom);
  const setDeepAnalysisOpen = useSetAtom(deepAnalysisOpenAtom);
  const setDatasetAnalysisOpen = useSetAtom(datasetAnalysisOpenAtom);
  const [tabTarget, setTabTarget] = useState<TabTargetRequest | null>(null);
  const [is3d, setIs3d] = useAtom(is3dAtom);
  const [showMaterial, setShowMaterial] = useAtom(showMaterialAtom);
  const [autoPromote, setAutoPromote] = useAtom(autoPromoteAtom);
  const [soundVolume, setSoundVolume] = useAtom(soundVolumeAtom);
  const setFontSize = useSetAtom(fontSizeAtom);
  const setLastAction = useSetAtom(lastActionAtom);
  const keyMap = useAtomValue(keyMapAtom);

  const report = useCallback(
    (label: string, fn: () => void) => () => {
      setLastAction(`Done - ${label}`);
      fn();
    },
    [setLastAction],
  );

  const hotspot = useCallback(
    (combo: string, label?: string) => () => {
      if (label) setLastAction(`Done - ${label}`);
      dispatchHotkey(combo);
    },
    [setLastAction],
  );

  const setCurrentTabSelected = useSetAtom(currentTabSelectedAtom);
  const setCurrentAnalysisTab = useSetAtom(currentAnalysisTabAtom);
  const engines = useAtomValue(enginesAtom) ?? [];
  const allEnabled = useAtomValue(allEnabledAtom);
  const enableAll = useSetAtom(enableAllAtom);
  const hasLoadedEngines = engines.some((e) => e.loaded);

  const toggleEnginesDirectly = useCallback(() => {
    if (!hasLoadedEngines) {
      notifications.show({
        title: "No engine loaded",
        message: "Open Engine Manager to add or enable a local UCI engine.",
        color: "orange",
      });
      setLastAction("No engine loaded");
      return;
    }
    enableAll(!allEnabled);
    setLastAction(!allEnabled ? "Engines started" : "Engines stopped");
  }, [allEnabled, enableAll, hasLoadedEngines, setLastAction]);

  // Opens the analysis tab a feature needs, asking first when one would have to
  // be created. Reuses the current or an existing analysis tab otherwise.
  const openAnalysisTarget = useCallback(
    (title: string, question: string, onReady: (tabId: string) => void) => {
      const current = openTabs.find((t) => t.value === activeTabId);
      if (current && current.type === "analysis") {
        onReady(current.value);
        return;
      }
      const existingAnalysis = openTabs.find((t) => t.type === "analysis");
      if (existingAnalysis) {
        setActiveTabId(existingAnalysis.value);
        queueMicrotask(() => onReady(existingAnalysis.value));
        return;
      }
      setTabTarget({
        title,
        question,
        onCurrentTab: async () => {
          if (activeTabId) {
            setOpenTabs((prev) =>
              prev.map((tab) =>
                tab.value === activeTabId
                  ? {
                      ...tab,
                      type: "analysis",
                      name: tab.type === "new" ? "Analysis" : tab.name,
                    }
                  : tab,
              ),
            );
            onReady(activeTabId);
          } else {
            const tabId = await createTab({
              tab: { name: "Analysis", type: "analysis" },
              setTabs: setOpenTabs,
              setActiveTab: setActiveTabId,
            });
            onReady(tabId);
          }
        },
        onNewTab: async () => {
          const tabId = await createTab({
            tab: { name: "Analysis", type: "analysis" },
            setTabs: setOpenTabs,
            setActiveTab: setActiveTabId,
          });
          onReady(tabId);
        },
      });
    },
    [activeTabId, openTabs, setActiveTabId, setOpenTabs],
  );

  const openAnalysisPanel = useCallback(() => {
    setShowMoveControlsDock(true);
    openAnalysisTarget("Analysis Tab", "Where would you like to open the Analysis tab?", () => {
      setCurrentAnalysisTab("engines");
      navigate({ to: "/" });
      setLastAction("Done - Analysis Tab");
    });
  }, [navigate, openAnalysisTarget, setCurrentAnalysisTab, setLastAction, setShowMoveControlsDock]);

  const openDockTab = useCallback(
    (tabValue: "database" | "info" | "annotate" | "notation", label: string) => () => {
      setShowGameSetupDock(true);
      openAnalysisTarget(label, `Where would you like to open ${label}?`, () => {
        setCurrentTabSelected(tabValue);
        navigate({ to: "/" });
        setLastAction(`Done - ${label}`);
      });
    },
    [navigate, openAnalysisTarget, setCurrentTabSelected, setLastAction, setShowGameSetupDock],
  );

  const requestPositionSetup = useCallback(() => {
    setTabTarget({
      title: "Position Setup",
      question: "Where would you like to set up the position?",
      onCurrentTab: async () => {
        setShowGameSetupDock(true);
        if (activeTabId) {
          jotaiStore.set(boardEditingFamily(activeTabId), true);
        } else {
          const tabId = await createTab({
            tab: { name: "Position Setup", type: "analysis" },
            setTabs: setOpenTabs,
            setActiveTab: setActiveTabId,
          });
          jotaiStore.set(boardEditingFamily(tabId), true);
        }
        navigate({ to: "/" });
        setLastAction("Position Setup (current tab)");
      },
      onNewTab: async () => {
        setShowGameSetupDock(true);
        const tabId = await createTab({
          tab: { name: "Position Setup", type: "analysis" },
          setTabs: setOpenTabs,
          setActiveTab: setActiveTabId,
        });
        jotaiStore.set(boardEditingFamily(tabId), true);
        navigate({ to: "/" });
        setLastAction("Position Setup (new tab)");
      },
    });
  }, [
    activeTabId,
    jotaiStore,
    navigate,
    setLastAction,
    setOpenTabs,
    setActiveTabId,
    setShowGameSetupDock,
  ]);

  const requestNewAnalysis = useCallback(() => {
    setTabTarget({
      title: "New Analysis",
      question: "Where would you like to open New Analysis?",
      onCurrentTab: () => {
        setShowGameSetupDock(true);
        if (activeTabId) {
          setOpenTabs((prev) =>
            prev.map((tab) =>
              tab.value === activeTabId ? { ...tab, name: "Analysis", type: "analysis" } : tab,
            ),
          );
          jotaiStore.set(boardEditingFamily(activeTabId), false);
          navigate({ to: "/" });
          setLastAction("New Analysis (current tab)");
        } else {
          onNewAnalysis();
          setLastAction("New Analysis");
        }
      },
      onNewTab: () => {
        setShowGameSetupDock(true);
        onNewAnalysis();
        setLastAction("New Analysis (new tab)");
      },
    });
  }, [
    activeTabId,
    jotaiStore,
    navigate,
    onNewAnalysis,
    setLastAction,
    setOpenTabs,
    setShowGameSetupDock,
  ]);

  const isPlayTab = openTabs.find((item) => item.value === activeTabId)?.type === "play";
  const sendGameCommand = useCallback(
    (command: "resign" | "offer-draw" | "analyze" | "logs" | "new-game", label: string) => () => {
      setGameCommand({ id: Date.now() + Math.random(), command });
      setLastAction(label);
    },
    [setGameCommand, setLastAction],
  );

  const toggleEval = useCallback(() => {
    setEvalOpen((open) => !open);
    setLastAction(evalOpen ? "Eval bar hidden" : "Eval bar shown");
  }, [evalOpen, setEvalOpen, setLastAction]);

  const handleCloseTab = useCallback(
    (value: string) => {
      const remaining = openTabs.filter((item) => item.value !== value);
      if (IS_TAURI) {
        void commands.killEngines(value).catch(() => {});
        void commands.abortGame(`${value}-game`).catch(() => {});
      }
      sessionStorage.removeItem(value);
      if (remaining.length === 0) {
        setOpenTabs([]);
        setActiveTabId(null);
        void createTab({
          tab: { name: "Analysis", type: "analysis" },
          setTabs: setOpenTabs,
          setActiveTab: setActiveTabId,
        });
        setLastAction("Closed tab");
        return;
      }
      setOpenTabs(remaining);
      if (value === activeTabId) {
        const idx = openTabs.findIndex((item) => item.value === value);
        const fallback = remaining[Math.max(0, idx - 1)] ?? remaining[0];
        setActiveTabId(fallback.value);
      }
      setLastAction("Closed tab");
    },
    [activeTabId, openTabs, setActiveTabId, setLastAction, setOpenTabs],
  );

  const handleCloseOtherTabs = useCallback(() => {
    if (!activeTabId || openTabs.length <= 1) return;
    for (const item of openTabs) {
      if (item.value === activeTabId) continue;
      if (IS_TAURI) {
        void commands.killEngines(item.value).catch(() => {});
        void commands.abortGame(`${item.value}-game`).catch(() => {});
      }
      sessionStorage.removeItem(item.value);
    }
    setOpenTabs((prev) => prev.filter((item) => item.value === activeTabId));
    setLastAction("Closed other tabs");
  }, [activeTabId, openTabs, setLastAction, setOpenTabs]);

  // Ctrl+F1 toggles ribbon collapse
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key === "F1") {
        e.preventDefault();
        setCollapsed((v) => !v);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setCollapsed]);

  const dispatchStub = useCallback(
    (label: string) => () => {
      setLastAction(`${label} (coming later)`);
    },
    [setLastAction],
  );

  const soundEnabled = soundVolume > 0;

  const tabs: RibbonTab[] = [
    {
      id: "home",
      label: "Home",
      groups: [
        {
          label: "Clipboard",
          items: [
            {
              label: "Copy PGN",
              icon: IconClipboard,
              customIcon: FiClipboard,
              onClick: () => {
                window.dispatchEvent(new CustomEvent("ag-copy-pgn"));
                setLastAction("Done - Copy PGN");
              },
            },
          ],
          small: [
            {
              label: "Copy Game",
              icon: IconCopy,
              iconColor: "#336699",
              onClick: () => {
                window.dispatchEvent(new CustomEvent("ag-copy-game"));
                setLastAction("Done - Copy Game (entire game to clipboard)");
              },
            },
            {
              label: "Save Game",
              icon: IconDeviceFloppy,
              iconColor: "#1d5d96",
              onClick: () => {
                window.dispatchEvent(new CustomEvent("ag-save-game"));
                setLastAction("Done - Save Game");
              },
            },
            {
              label: "Open PGN",
              icon: IconFolderOpen,
              iconColor: "#b57c16",
              onClick: report("Open PGN", onOpenFile),
            },
          ],
        },
        {
          label: "Game",
          items: [
            {
              label: "New Game",
              icon: IconChess,
              customIcon: FiNewGame,
              onClick: report("New Game", onNewGame),
              dropdown: [
                {
                  label: "New Game",
                  icon: IconChess,
                  onClick: report("New Game", onNewGame),
                },
                {
                  label: "Game Setup…",
                  icon: IconSettings,
                  onClick: report("Game Setup", () => onOpenGameSetup(null)),
                },
                ...VARIANTS.filter((variant) => variant.key !== "standard").map((variant) => ({
                  label: variant.label,
                  icon: IconChess,
                  onClick: async () => {
                    const fen = variant.startFen();
                    const id = genID();
                    sessionStorage.setItem(
                      id,
                      JSON.stringify({
                        version: 0,
                        state: defaultTree(fen, headerName(variant)),
                      }),
                    );
                    await createTab({
                      id,
                      tab: { name: variant.label, type: "play" },
                      setTabs: setOpenTabs,
                      setActiveTab: setActiveTabId,
                    });
                    navigate({ to: "/" });
                    setLastAction(`New ${variant.label} game`);
                  },
                })),
              ],
            },
            {
              label: "Position Setup",
              icon: IconTargetArrow,
              customIcon: FiGameSetup,
              onClick: requestPositionSetup,
            },
            {
              label: "Cancel Move",
              icon: IconArrowLeft,
              customIcon: FiUndoMove,
              onClick: hotspot(keyMap.PREVIOUS_MOVE.keys, "Previous Move"),
            },
            {
              label: "Flip Board",
              icon: IconArrowsExchange,
              customIcon: FiFlipBoard,
              onClick: hotspot(keyMap.SWAP_ORIENTATION.keys, "Flip Board"),
            },
          ],
          small: [
            {
              label: "First Move",
              icon: IconChevronsLeft,
              onClick: hotspot(keyMap.GO_TO_START.keys, "First Move"),
            },
            {
              label: "Next Move",
              icon: IconChevronRight,
              onClick: hotspot(keyMap.NEXT_MOVE.keys, "Next Move"),
            },
            {
              label: "Last Move",
              icon: IconChevronsRight,
              onClick: hotspot(keyMap.GO_TO_END.keys, "Last Move"),
            },
          ],
        },
        {
          label: "Game Control",
          items: [],
          small: [
            {
              label: "Resign",
              icon: IconShield,
              iconColor: "#8b3440",
              disabled: !isPlayTab,
              onClick: sendGameCommand("resign", "Resign"),
            },
            {
              label: "Offer Draw",
              icon: IconScale,
              iconColor: "#1d5d96",
              disabled: !isPlayTab,
              onClick: sendGameCommand("offer-draw", "Draw offer sent to engine"),
            },
            {
              label: "Engine Logs",
              icon: IconFileText,
              iconColor: "#2e4d6b",
              disabled: !isPlayTab,
              onClick: sendGameCommand("logs", "Engine Logs"),
            },
          ],
        },
        {
          label: "Time Control",
          items: [
            {
              label: "Infinite Analysis",
              icon: IconZoomCheck,
              customIcon: FiInfiniteAnalysis,
              active: activeTimeMode === "analysis",
              onClick: report("Infinite Analysis", onInfiniteAnalysis),
            },
            {
              label: "Blitz Game",
              icon: IconBolt,
              customIcon: FiBlitzGame,
              active: activeTimeMode === "blitz",
              onClick: report("Blitz Setup", () => onOpenGameSetup("blitz")),
            },
            {
              label: "Long Game",
              icon: IconClock,
              customIcon: FiLongGame,
              active: activeTimeMode === "long",
              onClick: report("Long Game Setup", () => onOpenGameSetup("long")),
            },
            {
              label: "Custom Time",
              icon: IconGauge,
              customIcon: FiLevels,
              active: activeTimeMode === "custom",
              onClick: report("Custom Time Control", onOpenCustomTime),
            },
          ],
        },
      ],
    },
    {
      id: "insert",
      label: "Insert",
      groups: [
        {
          label: "Moves",
          items: [
            {
              label: "First",
              icon: IconChevronsLeft,
              onClick: hotspot(keyMap.GO_TO_START.keys, "First Move"),
            },
            {
              label: "Back",
              icon: IconChevronLeft,
              onClick: hotspot(keyMap.PREVIOUS_MOVE.keys, "Previous Move"),
            },
            {
              label: "Forward",
              icon: IconChevronRight,
              onClick: hotspot(keyMap.NEXT_MOVE.keys, "Next Move"),
            },
            {
              label: "Last",
              icon: IconChevronsRight,
              onClick: hotspot(keyMap.GO_TO_END.keys, "Last Move"),
            },
          ],
        },
        {
          label: "Annotations",
          items: [
            {
              label: "Annotate Move",
              icon: IconNotes,
              iconColor: "#1e5b96",
              onClick: hotspot(keyMap.ANNOTATE_TAB.keys, "Annotate"),
            },
            {
              label: "Clear Shapes",
              icon: IconEraser,
              iconColor: "#8c4610",
              onClick: hotspot(keyMap.CLEAR_SHAPES.keys, "Clear Shapes"),
            },
            {
              label: "Insert Null Move",
              icon: IconPlayerPause,
              iconColor: "#475569",
              onClick: () => dispatchInsertNullMove(),
            },
          ],
          small: [
            {
              label: "Brilliant (!!)",
              icon: IconBulb,
              iconColor: "#0e8a8a",
              onClick: hotspot(keyMap.ANNOTATION_BRILLIANT.keys, "Mark !!"),
            },
            {
              label: "Good (!)",
              icon: IconTargetArrow,
              iconColor: "#1f7a38",
              onClick: hotspot(keyMap.ANNOTATION_GOOD.keys, "Mark !"),
            },
            {
              label: "Mistake (?) / ??",
              icon: IconAlertTriangle,
              iconColor: "#c85b12",
              onClick: hotspot(keyMap.ANNOTATION_MISTAKE.keys, "Mark ?"),
            },
          ],
        },
        {
          label: "Library & Tabs",
          items: [
            {
              label: "New Analysis",
              icon: IconZoomCheck,
              customIcon: FiInfiniteAnalysis,
              onClick: requestNewAnalysis,
            },
            {
              label: "Open PGN",
              icon: IconFolderOpen,
              customIcon: FiOpenFolder,
              onClick: report("Open PGN", onOpenFile),
            },
          ],
          small: [
            {
              label: "Game Info",
              icon: IconInfoCircle,
              onClick: openDockTab("info", "Game Info"),
            },
            {
              label: "Puzzle Collections",
              icon: IconPuzzle,
              iconColor: "#6f3c96",
              onClick: report("Files Browser", () => navigate({ to: "/files" })),
            },
          ],
        },
      ],
    },
    {
      id: "board",
      label: "Board",
      groups: [
        {
          label: "Board",
          items: [
            {
              label: "Flip Board",
              icon: IconArrowsExchange,
              customIcon: FiFlipBoard,
              onClick: hotspot(keyMap.SWAP_ORIENTATION.keys, "Flip Board"),
            },
          ],
          custom: (
            <CoordinatesMenuButton
              className={classes.ribbonBig}
              iconClassName={classes.ribbonBigIcon}
              labelClassName={classes.ribbonBigLabel}
              onSelect={(msg) => setLastAction(`Done - ${msg}`)}
            />
          ),
          checks: [
            {
              label: "Board Sounds",
              checked: soundEnabled,
              onToggle: () => {
                setSoundVolume(soundEnabled ? 0 : 0.8);
                setLastAction(soundEnabled ? "Board sounds muted" : "Board sounds enabled");
              },
            },
            {
              label: "Always promote to Q",
              checked: autoPromote,
              onToggle: () => setAutoPromote((v) => !v),
            },
          ],
        },
        {
          label: "Board Design",
          items: [],
          custom: (
            <>
              <BoardSquareGalleryButton
                className={classes.ribbonBig}
                iconClassName={classes.ribbonBigIcon}
                labelClassName={classes.ribbonBigLabel}
                onSelect={(msg) => setLastAction(`Done - ${msg}`)}
              />
              <BoardColorsPickerButton
                className={classes.ribbonBig}
                iconClassName={classes.ribbonBigIcon}
                labelClassName={classes.ribbonBigLabel}
                onSelect={(msg) => setLastAction(`Done - ${msg}`)}
              />
              <BoardTexturePickerButton
                className={classes.ribbonBig}
                iconClassName={classes.ribbonBigIcon}
                labelClassName={classes.ribbonBigLabel}
                onSelect={(msg) => setLastAction(`Done - ${msg}`)}
              />
              <BoardBgPickerButton
                className={classes.ribbonBig}
                iconClassName={classes.ribbonBigIcon}
                labelClassName={classes.ribbonBigLabel}
                onSelect={(msg) => setLastAction(`Done - ${msg}`)}
              />
              <PieceGalleryButton
                className={classes.ribbonBig}
                iconClassName={classes.ribbonBigIcon}
                labelClassName={classes.ribbonBigLabel}
                onSelect={(msg) => setLastAction(`Done - ${msg}`)}
              />
            </>
          ),
        },
        {
          label: "View",
          items: [
            {
              label: is3d ? "2D Board" : "3D Board",
              icon: IconCube,
              customIcon: FiCube3D,
              active: is3d,
              onClick: () => {
                setIs3d((v) => !v);
                setLastAction(!is3d ? "Switched to 3D board" : "Switched to 2D board");
              },
            },
            {
              label: showEvalBar ? "Hide Eval Bar" : "Show Eval Bar",
              icon: IconChartBar,
              iconColor: "#1d68ad",
              active: showEvalBar,
              onClick: () => setShowEvalBar((v) => !v),
            },
            {
              label: "Clear Marks",
              icon: IconEraser,
              iconColor: "#8c4610",
              onClick: hotspot(keyMap.CLEAR_SHAPES.keys, "Clear Shapes"),
            },
          ],
        },
      ],
    },
    {
      id: "training",
      label: "Training",
      groups: [
        {
          label: "Training Levels",
          items: [
            {
              label: "Rated Game",
              icon: IconChess,
              customIcon: FiNewGame,
              onClick: report("Rated Game", onOpenRatedGame),
            },
            {
              label: "Sparring",
              icon: IconTrophy,
              customIcon: FiTrophy,
              onClick: report("Sparring", () => onOpenTrainingLevels("sparring")),
            },
          ],
          small: [
            {
              label: "Friend mode",
              icon: IconTargetArrow,
              iconColor: "#26733b",
              onClick: report("Friend Mode", () => onOpenTrainingLevels("friend")),
            },
            {
              label: "Handicap and Fun",
              icon: IconPuzzle,
              iconColor: "#7e3c9c",
              onClick: report("Handicap and Fun", () => onOpenTrainingLevels("handicap")),
            },
            {
              label: "Handicap Position",
              icon: IconTargetArrow,
              iconColor: "#7e3c9c",
              onClick: report("Handicap Position", () => onOpenTrainingLevels("handicap")),
            },
          ],
        },
        {
          label: "Calculation Training",
          items: [
            {
              label: "Calculation Training",
              icon: IconCalculator,
              iconColor: "#4a6178",
              onClick: report("Calculation Training", onOpenCalculationTraining),
            },
          ],
        },
        {
          label: "Games",
          items: [],
          small: [
            {
              label: "Theme Blitz",
              icon: IconBolt,
              iconColor: "#b86b00",
              onClick: report("Theme Blitz", onOpenThemeBlitz),
            },
            {
              label: "Opening Training",
              icon: IconBook,
              iconColor: "#b52828",
              onClick: report("Opening Training", onOpenOpeningTraining),
            },
            {
              label: "Endgame Training",
              icon: IconTrophy,
              iconColor: "#205a8f",
              onClick: report("Endgame Training", onOpenEndgameTraining),
            },
          ],
        },
        {
          label: "Positions",
          items: [],
          small: [
            {
              label: "Attack Training",
              icon: IconSword,
              iconColor: "#b52828",
              onClick: report("Attack Training", () => onOpenTacticalTraining("attack")),
            },
            {
              label: "Defence Training",
              icon: IconShield,
              iconColor: "#1f5da0",
              onClick: report("Defence Training", () => onOpenTacticalTraining("defence")),
            },
            {
              label: "Check Training",
              icon: IconAlertTriangle,
              iconColor: "#b87a00",
              onClick: report("Check Training", () => onOpenTacticalTraining("check")),
            },
          ],
        },
        {
          label: "Hints",
          items: [],
          checks: [
            {
              label: "Dynamic Hints",
              checked: coachSettings.dynamicHints,
              onToggle: () => {
                setCoachSettings((prev) => ({ ...prev, dynamicHints: !prev.dynamicHints }));
                setLastAction(
                  coachSettings.dynamicHints ? "Dynamic hints off" : "Dynamic hints on",
                );
              },
            },
            {
              label: "Spy",
              checked: coachSettings.showSpy,
              onToggle: () => {
                setCoachSettings((prev) => ({ ...prev, showSpy: !prev.showSpy }));
                setLastAction(coachSettings.showSpy ? "Spy overlay off" : "Spy overlay on");
              },
            },
            {
              label: "Opening Hints",
              checked: coachSettings.openingHints,
              onToggle: () => {
                setCoachSettings((prev) => ({ ...prev, openingHints: !prev.openingHints }));
                setLastAction(
                  coachSettings.openingHints ? "Opening hints off" : "Opening hints on",
                );
              },
            },
            {
              label: "Explain All Moves",
              checked: explainMovesOpen,
              onToggle: () => setExplainMovesOpen((v) => !v),
            },
            {
              label: "Threatened Squares",
              checked: coachSettings.showThreatenedSquares,
              onToggle: () => {
                setCoachSettings((prev) => ({
                  ...prev,
                  showThreatenedSquares: !prev.showThreatenedSquares,
                }));
                setLastAction(
                  coachSettings.showThreatenedSquares
                    ? "Threatened squares hidden"
                    : "Threatened squares shown",
                );
              },
            },
            {
              label: "Show Plans",
              checked: coachSettings.showPlans,
              onToggle: () => {
                setCoachSettings((prev) => ({ ...prev, showPlans: !prev.showPlans }));
                setLastAction(coachSettings.showPlans ? "Plans overlay off" : "Plans overlay on");
              },
            },
          ],
        },
      ],
    },
    {
      id: "coach",
      label: "Coach",
      groups: [
        {
          label: "Guidance",
          items: [
            {
              label: "Hint",
              icon: IconBulb,
              customIcon: FiHintBulb,
              onClick: () => dispatchCoachAction("hint"),
            },
            {
              label: "Suggestion",
              icon: IconHelpCircle,
              iconColor: "#c03232",
              onClick: () => dispatchCoachAction("suggestion"),
            },
            {
              label: "Explain Moves",
              icon: IconInfoCircle,
              iconColor: "#1d68b0",
              active: explainMovesOpen,
              onClick: () => setExplainMovesOpen((v) => !v),
            },
            {
              label: "Assisted Calculation",
              icon: IconTargetArrow,
              iconColor: "#15803d",
              active: assistedCalcOpen,
              onClick: () => setAssistedCalcOpen(true),
            },
          ],
        },
        {
          label: "Awareness",
          items: [
            {
              label: threat ? "Hide Threat" : "Threat",
              icon: IconAlertTriangle,
              iconColor: "#c82828",
              active: threat,
              onClick: () => {
                setThreat((v) => !v);
                setLastAction(!threat ? "Threat view on" : "Threat view off");
              },
            },
          ],
          checks: [
            {
              label: "Coach Is Watching",
              checked: coachSettings.enabled,
              onToggle: () => {
                setCoachSettings((prev) => ({ ...prev, enabled: !prev.enabled }));
                setLastAction(
                  coachSettings.enabled ? "Coach Is Watching off" : "Coach Is Watching on",
                );
              },
            },
          ],
        },
        {
          label: "Repertoire",
          items: [
            {
              label: "Practice",
              icon: IconBook,
              customIcon: FiOpeningsBook,
              onClick: () => {
                const current = openTabs.find((t) => t.value === activeTabId);
                if (current?.type === "analysis" && current.gameOrigin.kind === "file") {
                  setShowGameSetupDock(true);
                  setCurrentTabSelected("practice");
                  navigate({ to: "/" });
                  setLastAction("Done - Practice");
                } else {
                  notifications.show({
                    title: "Open a repertoire first",
                    message:
                      "Open a repertoire PGN from Repertoires to start spaced-repetition Practice.",
                    color: "blue",
                  });
                  navigate({ to: "/files" });
                  setLastAction("Opened Repertoires for Practice");
                }
              },
            },
            {
              label: "Repertoires",
              icon: IconFiles,
              iconColor: "#2c7a7b",
              onClick: report("Files & Repertoires", () => navigate({ to: "/files" })),
            },
          ],
        },
      ],
    },
    {
      id: "analysis",
      label: "Analysis",
      groups: [
        {
          label: "Openings Book",
          items: [
            {
              label: "Openings Book",
              icon: IconBook,
              customIcon: FiOpeningsBook,
              onClick: openDockTab("database", "Openings Book"),
            },
          ],
          small: [
            {
              label: "Database Manager",
              icon: IconDatabase,
              iconColor: "#8c2626",
              onClick: report("Databases", () => navigate({ to: "/databases" })),
            },
            {
              label: "Opening Training",
              icon: IconTargetArrow,
              iconColor: "#1d5d96",
              onClick: report("Opening Training", onOpenOpeningTraining),
            },
          ],
        },
        {
          label: "Analysis",
          items: [
            {
              label: "Deep Analysis",
              icon: IconChartBar,
              onClick: () => setDeepAnalysisOpen(true),
            },
            {
              label: "Analyze Dataset",
              icon: IconDatabase,
              onClick: () => setDatasetAnalysisOpen(true),
            },
            {
              label: "Full Analysis",
              icon: IconFileText,
              customIcon: FiPlayCircle,
              onClick: hotspot(keyMap.GENERATE_REPORT.keys, "Generate Report"),
            },
            {
              label: "Explain Moves",
              icon: IconBulb,
              customIcon: FiHintBulb,
              active: explainMovesOpen,
              onClick: () => setExplainMovesOpen((v) => !v),
            },
          ],
          small: [
            {
              label: "Start / Stop Engine",
              icon: IconPlayerPlay,
              iconColor: "#217a36",
              active: hasLoadedEngines && allEnabled,
              onClick: toggleEnginesDirectly,
            },
            {
              label: "Threat Check",
              icon: IconAlertTriangle,
              iconColor: "#c02b2b",
              active: threat,
              onClick: () => {
                setThreat((v) => !v);
                setLastAction(!threat ? "Threat check enabled" : "Threat check off");
              },
            },
            {
              label: "Toggle Engine Arrows",
              icon: IconEye,
              iconColor: "#1d64aa",
              active: evalOpen,
              onClick: toggleEval,
            },
          ],
        },
        {
          label: "Output",
          items: [],
          small: [
            {
              label: "Copy PGN",
              icon: IconCopy,
              onClick: () => {
                window.dispatchEvent(new CustomEvent("ag-copy-pgn"));
                setLastAction("Done - Copy PGN");
              },
            },
            {
              label: "Save PGN",
              icon: IconDeviceFloppy,
              onClick: () => {
                window.dispatchEvent(new CustomEvent("ag-save-game"));
                setLastAction("Done - Save PGN");
              },
            },
            {
              label: "Manage Engines",
              icon: IconCpu,
              onClick: report("Engines", () => navigate({ to: "/engines" })),
            },
          ],
        },
      ],
    },
    {
      id: "engine",
      label: "Engine",
      groups: [
        {
          label: "Engines",
          items: [
            {
              label: "Engine Manager",
              icon: IconCpu,
              customIcon: FiEngineChip,
              onClick: report("Engines", () => navigate({ to: "/engines" })),
            },
            {
              label: "Go / Stop",
              icon: IconPlayerPause,
              customIcon: FiPlayCircle,
              active: hasLoadedEngines && allEnabled,
              onClick: toggleEnginesDirectly,
            },
          ],
        },
        {
          label: "Matches & Events",
          items: [
            {
              label: "Engine Match",
              icon: IconSword,
              iconColor: "#8c3024",
              onClick: report("Engine Match", () => onOpenEngineEvent("match")),
            },
            {
              label: "Tournament",
              icon: IconTrophy,
              customIcon: FiTrophy,
              onClick: report("Engine Tournament", () => onOpenEngineEvent("tournament")),
            },
          ],
        },
        {
          label: "Live Analysis",
          items: [],
          small: [
            {
              label: "Analysis Tab",
              icon: IconChartBar,
              onClick: openAnalysisPanel,
            },
            {
              label: "Toggle Engine Arrows",
              icon: IconEye,
              active: evalOpen,
              onClick: toggleEval,
            },
            {
              label: "EPD Test Suite",
              icon: IconGauge,
              onClick: report("EPD Test Suite", onOpenTestSuite),
            },
          ],
        },
      ],
    },
    {
      id: "library",
      label: "Library",
      groups: [
        {
          label: "Files",
          items: [
            {
              label: "Files Browser",
              icon: IconFiles,
              customIcon: FiOpenFolder,
              onClick: report("Files Browser", () => navigate({ to: "/files" })),
            },
            {
              label: "Open PGN",
              icon: IconFolderOpen,
              customIcon: FiClipboard,
              onClick: report("Open PGN", onOpenFile),
            },
          ],
          small: [
            {
              label: "New Analysis",
              icon: IconZoomCheck,
              onClick: requestNewAnalysis,
            },
            {
              label: "Puzzle Collections",
              icon: IconPuzzle,
              onClick: report("Files Browser", () => navigate({ to: "/files" })),
            },
          ],
        },
        {
          label: "Databases",
          items: [
            {
              label: "Databases",
              icon: IconDatabase,
              customIcon: FiDatabase,
              onClick: report("Databases", () => navigate({ to: "/databases" })),
            },
          ],
          small: [
            {
              label: "Board Workspace",
              icon: IconChess,
              onClick: () => navigate({ to: "/" }),
            },
            {
              label: "Edit Game Data",
              icon: IconInfoCircle,
              onClick: openDockTab("info", "Game Info"),
            },
            {
              label: "Save Game",
              icon: IconDeviceFloppy,
              onClick: () => {
                window.dispatchEvent(new CustomEvent("ag-save-game"));
                setLastAction("Done - Save Game");
              },
            },
          ],
        },
      ],
    },
    {
      id: "users",
      label: "Users",
      groups: [
        {
          label: "Accounts",
          items: [
            {
              label: "User Accounts",
              icon: IconUser,
              iconColor: "#1d5d96",
              onClick: report("User Accounts", () => navigate({ to: "/accounts" })),
            },
          ],
          small: [
            {
              label: "Board Workspace",
              icon: IconChess,
              onClick: () => navigate({ to: "/" }),
            },
            {
              label: "Files Browser",
              icon: IconFiles,
              onClick: report("Files Browser", () => navigate({ to: "/files" })),
            },
            {
              label: "Databases",
              icon: IconDatabase,
              onClick: report("Databases", () => navigate({ to: "/databases" })),
            },
          ],
        },
        {
          label: "Preferences",
          items: [
            {
              label: "Settings",
              icon: IconSettings,
              iconColor: "#2e4d6b",
              onClick: report("Settings", () => navigate({ to: "/settings" })),
            },
            {
              label: "About",
              icon: IconInfoCircle,
              iconColor: "#1b5e9c",
              onClick: onAbout,
            },
          ],
          small: [
            {
              label: colorScheme === "dark" ? "Switch to Light Theme" : "Switch to Dark Theme",
              icon: IconEye,
              onClick: () => {
                const next = colorScheme === "dark" ? "light" : "dark";
                setColorScheme(next);
                setLastAction(`Theme: ${next === "dark" ? "Dark Theme" : "Light Theme"}`);
              },
            },
            {
              label: "Engine Manager",
              icon: IconCpu,
              onClick: report("Engines", () => navigate({ to: "/engines" })),
            },
            {
              label: "Full Screen",
              icon: IconMaximize,
              onClick: report("Full Screen", onToggleFullscreen),
            },
          ],
        },
      ],
    },
    {
      id: "view",
      label: "View",
      groups: [
        {
          label: "Panes",
          items: [],
          checks: [
            {
              label: "Clocks",
              checked: showClockDock,
              onToggle: () => setShowClockDock((v) => !v),
            },
            {
              label: "Game Setup & Notation",
              checked: showGameSetupDock,
              onToggle: () => setShowGameSetupDock((v) => !v),
            },
            {
              label: "Moves & Controls",
              checked: showMoveControlsDock,
              onToggle: () => setShowMoveControlsDock((v) => !v),
            },
            {
              label: "Material Balance",
              checked: showMaterial,
              onToggle: () => setShowMaterial((v) => !v),
            },
            {
              label: "Evaluation Chart",
              checked: showEvalPanel,
              onToggle: () => setShowEvalPanel((v) => !v),
            },
            {
              label: showEvalBar ? "Hide Eval Bar" : "Show Eval Bar",
              checked: showEvalBar,
              onToggle: () => setShowEvalBar((v) => !v),
            },
            {
              label: "Auto Flip Board (Player vs Player)",
              checked: flipBoardAfterMove,
              onToggle: () => setFlipBoardAfterMove((v) => !v),
            },
            {
              label: "Status Bar",
              checked: showStatusBar,
              onToggle: () => setShowStatusBar((v) => !v),
            },
            {
              label: "Analysis Board",
              checked: analysisBoardOpen,
              onToggle: () => setAnalysisBoardOpen((v) => !v),
            },
          ],
        },
        {
          label: "Default Layout",
          items: [
            {
              label: "Standard Layout",
              icon: IconLayoutSidebar,
              iconColor: "#1b5e9c",
              onClick: () => {
                setShowClockDock(true);
                setShowGameSetupDock(true);
                setShowMoveControlsDock(true);
                setShowStatusBar(true);
                setLastAction("Restored standard layout");
              },
            },
            {
              label: "Restore Font Size",
              icon: IconTypography,
              iconColor: "#2c7a7b",
              onClick: () => {
                setFontSize(100);
                setLastAction("Font size reset to 100%");
              },
            },
            {
              label: "Full Screen",
              icon: IconMaximize,
              iconColor: "#224d78",
              onClick: report("Full Screen", onToggleFullscreen),
            },
          ],
        },
        {
          label: "Style",
          items: [
            {
              label: colorScheme === "dark" ? "Light Theme" : "Dark Theme",
              icon: IconEye,
              onClick: () => {
                const next = colorScheme === "dark" ? "light" : "dark";
                setColorScheme(next);
                setLastAction(`Theme: ${next === "dark" ? "Dark Theme" : "Light Theme"}`);
              },
            },
          ],
          custom: (
            <>
              <AccentColorPickerButton
                className={classes.ribbonBig}
                iconClassName={classes.ribbonBigIcon}
                labelClassName={classes.ribbonBigLabel}
                onSelect={(msg) => setLastAction(`Done - ${msg}`)}
              />
              <ClockStyleGalleryButton
                className={classes.ribbonBig}
                iconClassName={classes.ribbonBigIcon}
                labelClassName={classes.ribbonBigLabel}
                onSelect={(msg) => setLastAction(`Done - ${msg}`)}
              />
            </>
          ),
        },
      ],
    },
  ];

  const selected = tabs.find((tab) => tab.id === activeTab) ?? tabs[0];

  return (
    <section className={classes.ribbon} aria-label="Ribbon">
      <TabTargetPrompt request={tabTarget} onClose={() => setTabTarget(null)} />
      <AccentColorSync />
      <div className={classes.ribbonTabs}>
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            className={classes.ribbonTab}
            data-active={tab.id === selected.id || undefined}
            onClick={() => {
              if (tab.id === selected.id && collapsed) setCollapsed(false);
              else setActiveTab(tab.id);
            }}
            onDoubleClick={() => setCollapsed((v) => !v)}
          >
            {tab.label}
          </button>
        ))}
        <div className={classes.ribbonTabsSpacer} />
        <Menu position="bottom-end" width={250} offset={4} closeOnItemClick={false}>
          <Menu.Target>
            <button type="button" className={classes.ribbonStyleBtn} title="Open tabs">
              Tabs ({openTabs.length}) <IconChevronDown size={11} />
            </button>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Label>Open Tabs ({openTabs.length})</Menu.Label>
            {openTabs.map((tab) => {
              const isActive = tab.value === activeTabId;
              return (
                <div key={tab.value} className={classes.tabRow}>
                  <button
                    type="button"
                    className={`${classes.tabRowBtn} ${isActive ? classes.tabRowBtnActive : ""}`}
                    onClick={() => {
                      setActiveTabId(tab.value);
                      navigate({ to: "/" });
                    }}
                  >
                    <IconChess size={13} style={{ flex: "none", opacity: isActive ? 1 : 0.7 }} />
                    <span style={{ overflow: "hidden", textOverflow: "ellipsis" }}>{tab.name}</span>
                  </button>
                  <button
                    type="button"
                    className={classes.tabRowClose}
                    aria-label={`Close ${tab.name}`}
                    title={`Close ${tab.name}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      handleCloseTab(tab.value);
                    }}
                  >
                    <IconX size={13} stroke={2} />
                  </button>
                </div>
              );
            })}
            <Menu.Divider />
            <Menu.Item
              closeMenuOnClick
              leftSection={<IconFilePlus size={14} />}
              onClick={requestNewAnalysis}
            >
              New Analysis Tab
            </Menu.Item>
            <Menu.Item
              closeMenuOnClick
              leftSection={<IconChess size={14} />}
              onClick={report("New Game", onNewGame)}
            >
              New Game Tab
            </Menu.Item>
            <Menu.Divider />
            <Menu.Item
              closeMenuOnClick
              leftSection={<IconX size={14} />}
              disabled={!activeTabId}
              onClick={() => activeTabId && handleCloseTab(activeTabId)}
            >
              Close Active Tab
            </Menu.Item>
            <Menu.Item
              closeMenuOnClick
              leftSection={<IconX size={14} />}
              disabled={openTabs.length <= 1}
              onClick={handleCloseOtherTabs}
            >
              Close Other Tabs
            </Menu.Item>
          </Menu.Dropdown>
        </Menu>
        <Menu position="bottom-end" width={190} shadow="md" offset={2}>
          <Menu.Target>
            <button type="button" className={classes.ribbonStyleBtn}>
              Style <IconChevronDown size={11} />
            </button>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Label>Workbench Style</Menu.Label>
            <Menu.Item onClick={() => setColorScheme("light")}>
              {colorScheme === "light" ? "✓ " : "  "}Light Theme
            </Menu.Item>
            <Menu.Item onClick={() => setColorScheme("dark")}>
              {colorScheme === "dark" ? "✓ " : "  "}Dark Theme
            </Menu.Item>
            <Menu.Divider />
            <Menu.Item onClick={() => setCollapsed((v) => !v)}>
              {collapsed ? "  " : "✓ "}Show Ribbon (Ctrl+F1)
            </Menu.Item>
            <Menu.Item onClick={() => setShowStatusBar((v) => !v)}>
              {showStatusBar ? "✓ " : "  "}Status Bar
            </Menu.Item>
          </Menu.Dropdown>
        </Menu>
        <button
          type="button"
          className={classes.ribbonHelpBtn}
          title="About Chess"
          aria-label="About Chess"
          onClick={onAbout}
        >
          ?
        </button>
        <button
          type="button"
          className={classes.ribbonCollapse}
          title={collapsed ? "Expand ribbon (Ctrl+F1)" : "Collapse ribbon (Ctrl+F1)"}
          aria-label={collapsed ? "Expand ribbon" : "Collapse ribbon"}
          onClick={() => setCollapsed((v) => !v)}
        >
          <svg viewBox="0 0 12 12" aria-hidden="true">
            <path d={collapsed ? "M2 4l4 4 4-4" : "M2 8l4-4 4 4"} />
          </svg>
        </button>
      </div>
      {!collapsed && (
        <div className={classes.ribbonPanel} role="tabpanel" aria-label={selected.label}>
          {selected.groups.map((group) => (
            <RibbonGroupView key={group.label} group={group} />
          ))}
        </div>
      )}
    </section>
  );
}

function StatusBar() {
  const navigate = useNavigate();
  const [tabs, setTabs] = useAtom(tabsAtom);
  const [activeId, setActiveTabId] = useAtom(activeTabAtom);
  const [tournamentRun, setTournamentRun] = useAtom(engineTournamentRunAtom);
  const setLastAction = useSetAtom(lastActionAtom);
  const engines = useAtomValue(enginesAtom);
  const lastAction = useAtomValue(lastActionAtom);
  const opening = useAtomValue(workbenchOpeningAtom);
  const timeControl = useAtomValue(workbenchTimeControlAtom);
  const score = useAtomValue(workbenchScoreAtom);
  const loaded = engines?.filter((engine) => engine.loaded).length ?? 0;

  function closeTab(value: string) {
    const remaining = tabs.filter((tab) => tab.value !== value);
    if (tournamentRun?.tabId === value) {
      if (IS_TAURI) void commands.abortGame(tournamentRun.activeGameId);
      setTournamentRun(null);
    }
    if (IS_TAURI) {
      void commands.killEngines(value).catch(() => {});
      void commands.abortGame(`${value}-game`).catch(() => {});
    }
    sessionStorage.removeItem(value);

    if (remaining.length === 0) {
      setTabs([]);
      setActiveTabId(null);
      void createTab({
        tab: { name: "Analysis", type: "analysis" },
        setTabs,
        setActiveTab: setActiveTabId,
      });
    } else {
      setTabs(remaining);
      if (value === activeId) {
        const index = tabs.findIndex((tab) => tab.value === value);
        const fallback = remaining[Math.max(0, index - 1)] ?? remaining[0];
        setActiveTabId(fallback.value);
      }
    }
    setLastAction("Closed tab");
  }

  return (
    <footer className={classes.statusBar}>
      <div className={classes.statusItem}>{opening || lastAction}</div>
      {opening && lastAction !== "Ready" && <div className={classes.statusItem}>{lastAction}</div>}
      <div className={classes.statusTabs} role="tablist" aria-label="Open tabs">
        {tabs.map((tab) => {
          const isActive = tab.value === activeId;
          return (
            <div
              key={tab.value}
              className={`${classes.statusTab} ${isActive ? classes.statusTabActive : ""}`}
            >
              <button
                type="button"
                role="tab"
                aria-selected={isActive}
                title={tab.name}
                className={classes.statusTabButton}
                onClick={() => {
                  setActiveTabId(tab.value);
                  navigate({ to: "/" });
                }}
              >
                {tab.name}
              </button>
              <button
                type="button"
                className={classes.statusTabClose}
                aria-label={`Close ${tab.name}`}
                title={`Close ${tab.name}`}
                onClick={() => closeTab(tab.value)}
              >
                <IconX size={12} stroke={2} />
              </button>
            </div>
          );
        })}
      </div>
      <div className={classes.statusSpacer} />
      {score && <div className={classes.statusItem}>Eval: {score}</div>}
      <div className={classes.statusItem}>{timeControl || "Free Analysis"}</div>
      <div className={classes.statusItem}>
        {loaded > 0 ? `${loaded} engine${loaded === 1 ? "" : "s"} loaded` : "Engines idle"}
      </div>
      <div className={`${classes.statusItem} ${classes.statusBrand}`}>Chess</div>
    </footer>
  );
}

function Workbench({
  children,
  showTitleBar,
  onOpenFile,
  onAbout,
  onToggleFullscreen: _onToggleFullscreen,
}: {
  children: ReactNode;
  showTitleBar: boolean;
  onOpenFile: () => void;
  onAbout: () => void;
  onToggleFullscreen: () => void;
}) {
  const navigate = useNavigate();
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const isBoardRoute = pathname === "/";
  const [fullscreenBoardMode, setFullscreenBoardMode] = useAtom(fullscreenBoardModeAtom);
  const [savedClockStyle, setSavedClockStyle] = useAtom(savedClockStyleBeforeFullscreenAtom);
  const [clockStyle, setClockStyle] = useAtom(clockStyleAtom);

  const enterFullscreenBoard = useCallback(() => {
    setSavedClockStyle((prev) => prev ?? clockStyle);
    setClockStyle("vertical");
    setFullscreenBoardMode(true);
    navigate({ to: "/" });
    if (IS_TAURI) {
      try {
        void getCurrentWindow()
          .setFullscreen(true)
          .catch(() => {});
      } catch {
        // ignore if compositor rejects fullscreen
      }
      return;
    }
    try {
      if (typeof document !== "undefined" && !document.fullscreenElement) {
        void document.documentElement.requestFullscreen?.().catch(() => {});
      }
    } catch {
      // ignore if fullscreen API is unavailable
    }
  }, [clockStyle, navigate, setClockStyle, setFullscreenBoardMode, setSavedClockStyle]);

  const exitFullscreenBoard = useCallback(() => {
    setFullscreenBoardMode(false);
    setClockStyle((current) => savedClockStyle ?? current);
    setSavedClockStyle(null);
    if (IS_TAURI) {
      try {
        void getCurrentWindow()
          .setFullscreen(false)
          .catch(() => {});
      } catch {
        // ignore if compositor rejects exiting fullscreen
      }
      return;
    }
    try {
      if (typeof document !== "undefined" && document.fullscreenElement) {
        void document.exitFullscreen?.().catch(() => {});
      }
    } catch {
      // ignore if browser fullscreen wasn't active
    }
  }, [savedClockStyle, setClockStyle, setFullscreenBoardMode, setSavedClockStyle]);

  const toggleFullscreenBoard = useCallback(() => {
    if (fullscreenBoardMode) exitFullscreenBoard();
    else enterFullscreenBoard();
  }, [enterFullscreenBoard, exitFullscreenBoard, fullscreenBoardMode]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "F11") {
        event.preventDefault();
        toggleFullscreenBoard();
      } else if (event.key === "Escape" && fullscreenBoardMode) {
        event.preventDefault();
        exitFullscreenBoard();
      }
    };
    const onFsChange = () => {
      if (!IS_TAURI && fullscreenBoardMode && !document.fullscreenElement) {
        setFullscreenBoardMode(false);
        setClockStyle((current) => savedClockStyle ?? current);
        setSavedClockStyle(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    if (!IS_TAURI) {
      document.addEventListener("fullscreenchange", onFsChange);
    }
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      if (!IS_TAURI) {
        document.removeEventListener("fullscreenchange", onFsChange);
      }
    };
  }, [
    exitFullscreenBoard,
    fullscreenBoardMode,
    savedClockStyle,
    setClockStyle,
    setFullscreenBoardMode,
    setSavedClockStyle,
    toggleFullscreenBoard,
  ]);
  const [tabs, setTabs] = useAtom(tabsAtom);
  const [activeTabId, setActiveTabId] = useAtom(activeTabAtom);
  const setActiveTab = setActiveTabId;
  const setEnableAll = useSetAtom(enableAllAtom);
  const showStatusBar = useAtomValue(showStatusBarAtom);
  const [minimizedPath, setMinimizedPath] = useState<string | null>(null);
  const [isPopupMaximized, setIsPopupMaximized] = useState(false);
  const isPopupMinimized = !isBoardRoute && minimizedPath === pathname;

  const newTab = useCallback(
    async (type: "analysis" | "play", name: string) => {
      await createTab({ tab: { name, type }, setTabs, setActiveTab });
      navigate({ to: "/" });
    },
    [navigate, setActiveTab, setTabs],
  );

  const [setupOpen, setSetupOpen] = useState(false);
  const [setupPreset, setSetupPreset] = useState<"blitz" | "long" | null>(null);
  const [setupVariant, setSetupVariant] = useState<VariantKey | undefined>();
  const [customTimeOpen, setCustomTimeOpen] = useState(false);
  const [openingTrainingOpen, setOpeningTrainingOpen] = useState(false);
  const [calcTrainingOpen, setCalcTrainingOpen] = useState(false);
  const calculationContext = useAtomValue(calculationContextAtom);
  const [ratedGameOpen, setRatedGameOpen] = useState(false);
  const [endgameTrainingOpen, setEndgameTrainingOpen] = useState(false);
  const [tacticalOpen, setTacticalOpen] = useState(false);
  const [tacticalMode, setTacticalMode] = useState<TacticalDrillMode>("attack");
  const [themeBlitzOpen, setThemeBlitzOpen] = useState(false);
  const [levelsOpen, setLevelsOpen] = useState(false);
  const [levelsMode, setLevelsMode] = useState<TrainingLevelMode>("sparring");
  const [engineEventOpen, setEngineEventOpen] = useState(false);
  const [engineEventMode, setEngineEventMode] = useState<EngineEventMode>("match");
  const [testSuiteOpen, setTestSuiteOpen] = useState(false);
  const [openingTrainingSession, setOpeningTrainingSession] = useAtom(openingTrainingSessionAtom);
  const setStatusAction = useSetAtom(lastActionAtom);
  const setTournamentRun = useSetAtom(engineTournamentRunAtom);
  const tournamentEngines = useAtomValue(enginesAtom);
  const [selectedTimeMode, setSelectedTimeMode] = useState<
    "analysis" | "blitz" | "long" | "custom"
  >("analysis");
  const setPendingGameStart = useSetAtom(pendingGameStartAtom);
  const startTournament = useCallback(
    (plan: TournamentPlan, filePath: string | null = null) => {
      const tabId = crypto.randomUUID();
      const gameId = `${tabId}-tournament-1`;
      const run = createTournamentRun(plan, tabId, gameId, crypto.randomUUID(), filePath);
      const firstGame = getCurrentTournamentGame(run);
      if (!firstGame) {
        throw new Error("The tournament schedule has no playable first game.");
      }

      const whiteEngine = tournamentEngines?.find(
        (engine) => engine.type === "local" && engine.name === firstGame.pairing.white,
      );
      const blackEngine = tournamentEngines?.find(
        (engine) => engine.type === "local" && engine.name === firstGame.pairing.black,
      );
      if (
        !whiteEngine ||
        !blackEngine ||
        whiteEngine.type !== "local" ||
        blackEngine.type !== "local"
      ) {
        throw new Error("A selected tournament engine is no longer available.");
      }

      const makePlayer = (engine: typeof whiteEngine, minutes: number) => ({
        type: "engine" as const,
        engine,
        go: { t: "Time" as const, c: minutes * 60_000 },
        timeControl: {
          seconds: minutes * 60_000,
          increment: firstGame.rule.increment * 1_000,
        },
        timeUnit: "m" as const,
        incrementUnit: "s" as const,
      });

      const players = {
        white: makePlayer(whiteEngine, firstGame.rule.whiteMinutes),
        black: makePlayer(blackEngine, firstGame.rule.blackMinutes),
      };
      setTournamentRun(run);
      setPendingGameStart({
        id: Date.now() + Math.random(),
        tab: tabId,
        gameId,
        initialFen: firstGame.initialFen,
        variant: firstGame.rule.variant === "chess960" ? "Chess960" : undefined,
        players,
      });
      setEngineEventOpen(false);
      setStatusAction(`Started tournament · Round ${firstGame.pairing.round}`);
      void (async () => {
        await createTab({
          id: tabId,
          tab: { name: "Engine Tournament", type: "play" },
          setTabs,
          setActiveTab,
        });
        navigate({ to: "/" });
      })();
    },
    [
      navigate,
      setActiveTab,
      setPendingGameStart,
      setStatusAction,
      setTabs,
      setTournamentRun,
      tournamentEngines,
    ],
  );

  const currentTabType = tabs.find((t) => t.value === activeTabId)?.type;
  const activeTimeMode: "analysis" | "blitz" | "long" | "custom" =
    currentTabType === "play"
      ? selectedTimeMode === "analysis"
        ? "blitz"
        : selectedTimeMode
      : "analysis";

  const onNewAnalysis = useCallback(() => {
    setSelectedTimeMode("analysis");
    void newTab("analysis", "Analysis");
  }, [newTab]);
  const onInfiniteAnalysis = useCallback(() => {
    const current = tabs.find((t) => t.value === activeTabId);
    setSelectedTimeMode("analysis");
    if (!current) {
      void newTab("analysis", "Analysis");
      return;
    }
    if (current.type === "play" && IS_TAURI) {
      void commands.abortGame(`${current.value}-game`);
    }
    if (current.type !== "analysis") {
      setTabs((prev) =>
        prev.map((tab) =>
          tab.value === current.value
            ? {
                ...tab,
                type: "analysis",
                name: current.type === "new" ? "Analysis" : tab.name,
              }
            : tab,
        ),
      );
    }
    navigate({ to: "/" });
    // Enable loaded engines on the next tick so BoardAnalysis is mounted if switching modes.
    setTimeout(() => setEnableAll(true), 0);
  }, [activeTabId, navigate, newTab, setEnableAll, setTabs, tabs]);
  // Only standard games are remembered: "New Game" means a standard game.
  const [lastStandardGame, setLastStandardGame] = useState<{
    players: { white: OpponentSettings; black: OpponentSettings };
    mode: "blitz" | "long" | "custom";
  } | null>(null);
  const openGameSetup = useCallback(
    (preset: "blitz" | "long" | null = null, variant?: VariantKey) => {
      setSetupPreset(preset);
      setSetupVariant(variant);
      setSetupOpen(true);
    },
    [],
  );
  const closeGameSetup = useCallback(() => {
    setSetupOpen(false);
    setSetupPreset(null);
    setSetupVariant(undefined);
  }, []);
  const [gameSetupRequest, setGameSetupRequest] = useAtom(gameSetupRequestAtom);
  useEffect(() => {
    if (!gameSetupRequest) return;
    setGameSetupRequest(null);
    openGameSetup(gameSetupRequest.preset, gameSetupRequest.variant);
  }, [gameSetupRequest, openGameSetup, setGameSetupRequest]);
  const startGameWithPlayers = useCallback(
    (
      players: { white: OpponentSettings; black: OpponentSettings },
      mode: "blitz" | "long" | "custom",
      variant: VariantKey = "standard",
    ) => {
      if (variant === "standard") {
        setLastStandardGame({ players, mode });
      }
      const info = variantInfo(variant);
      const variantStartFen = variant === "standard" ? undefined : info.startFen();
      // Reserve the new tab id so only that play tab consumes the setup, never an old one.
      const tabId = crypto.randomUUID();
      setSelectedTimeMode(mode);
      setPendingGameStart({
        id: Date.now(),
        tab: tabId,
        players,
        initialFen: variantStartFen,
        variant: variant === "standard" ? undefined : headerName(info),
      });
      closeGameSetup();
      setCustomTimeOpen(false);
      void (async () => {
        await createTab({
          id: tabId,
          tab: { name: variant === "standard" ? "New Game" : info.label, type: "play" },
          setTabs,
          setActiveTab,
        });
        navigate({ to: "/" });
      })();
    },
    [closeGameSetup, navigate, setActiveTab, setPendingGameStart, setTabs],
  );
  const onGameSetupStart = useCallback(
    (players: { white: OpponentSettings; black: OpponentSettings }, variant: VariantKey) => {
      startGameWithPlayers(
        players,
        setupPreset === "long" ? "long" : setupPreset === "blitz" ? "blitz" : "custom",
        variant,
      );
    },
    [setupPreset, startGameWithPlayers],
  );
  const onCustomTimeStart = useCallback(
    (players: { white: OpponentSettings; black: OpponentSettings }) => {
      startGameWithPlayers(players, "custom");
    },
    [startGameWithPlayers],
  );
  const onNewGame = useCallback(() => {
    if (lastStandardGame) {
      startGameWithPlayers(lastStandardGame.players, lastStandardGame.mode);
      return;
    }
    void newTab("play", "New Game");
  }, [lastStandardGame, newTab, startGameWithPlayers]);

  const PAGE_TABS: { path: string; label: string }[] = [
    { path: "/accounts", label: "Accounts" },
    { path: "/databases", label: "Databases" },
    { path: "/files", label: "Files" },
    { path: "/engines", label: "Engines" },
    { path: "/settings", label: "Settings" },
  ];
  const activePageTitle = PAGE_TABS.find((p) => pathname.startsWith(p.path))?.label ?? "Panel";

  useEffect(() => {
    if (isBoardRoute) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      const target = e.target as HTMLElement | null;
      if (
        target?.closest(
          "input, textarea, select, [contenteditable='true'], .mantine-Modal-content, .mantine-Menu-dropdown, .mantine-Popover-dropdown",
        )
      ) {
        return;
      }
      navigate({ to: "/" });
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isBoardRoute, navigate]);

  return (
    <div className={classes.workbench}>
      {showTitleBar && !fullscreenBoardMode && (
        <TitleBar
          onAbout={onAbout}
          onNewAnalysis={onNewAnalysis}
          onNewGame={onNewGame}
          onOpenFile={onOpenFile}
        />
      )}
      {!fullscreenBoardMode && (
        <Ribbon
          onOpenFile={onOpenFile}
          onAbout={onAbout}
          onToggleFullscreen={toggleFullscreenBoard}
          onNewAnalysis={onNewAnalysis}
          onInfiniteAnalysis={onInfiniteAnalysis}
          onNewGame={onNewGame}
          onOpenGameSetup={openGameSetup}
          onOpenCustomTime={() => setCustomTimeOpen(true)}
          onOpenOpeningTraining={() => setOpeningTrainingOpen(true)}
          onOpenEndgameTraining={() => setEndgameTrainingOpen(true)}
          onOpenTacticalTraining={(mode) => {
            setTacticalMode(mode);
            setTacticalOpen(true);
          }}
          onOpenThemeBlitz={() => setThemeBlitzOpen(true)}
          onOpenTrainingLevels={(mode) => {
            setLevelsMode(mode);
            setLevelsOpen(true);
          }}
          onOpenCalculationTraining={() => setCalcTrainingOpen(true)}
          onOpenRatedGame={() => setRatedGameOpen(true)}
          onOpenEngineEvent={(mode) => {
            setEngineEventMode(mode);
            setEngineEventOpen(true);
          }}
          onOpenTestSuite={() => setTestSuiteOpen(true)}
          activeTimeMode={activeTimeMode}
        />
      )}
      {!fullscreenBoardMode &&
        openingTrainingSession &&
        openingTrainingSession.tabId === activeTabId && (
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 10,
              padding: "5px 12px",
              background: "var(--ui-accent-soft)",
              borderBottom: "1px solid var(--ui-accent-border)",
              color: "var(--ui-accent-ink)",
              fontSize: 12,
            }}
          >
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                minWidth: 0,
                flexWrap: "wrap",
              }}
            >
              <strong>Opening Training:</strong>
              <span style={{ fontWeight: 600 }}>{openingTrainingSession.name}</span>
              <span
                style={{
                  padding: "1px 6px",
                  borderRadius: 4,
                  border: "1px solid var(--ui-accent-border)",
                  fontFamily: "var(--ui-mono)",
                  fontSize: 11,
                }}
              >
                {openingTrainingSession.eco}
              </span>
              <span style={{ opacity: 0.85 }}>
                ({openingTrainingSession.userSide === "black" ? "Black" : "White"}
                {openingTrainingSession.learnMoves
                  ? ` • ${Math.min(openingTrainingSession.step, openingTrainingSession.sans.length)}/${openingTrainingSession.sans.length}`
                  : ""}
                {openingTrainingSession.changeSides ? " • Auto-switch" : ""})
              </span>
              {openingTrainingSession.revealedMove && (
                <span
                  style={{
                    fontFamily: "var(--ui-mono)",
                    padding: "1px 7px",
                    borderRadius: 4,
                    background: "var(--ui-accent)",
                    color: "#ffffff",
                    fontWeight: 700,
                  }}
                >
                  Next: {openingTrainingSession.revealedMove}
                </span>
              )}
              {openingTrainingSession.hintVisible && (
                <span
                  style={{
                    fontFamily: "var(--ui-mono)",
                    padding: "1px 6px",
                    borderRadius: 4,
                    background: "var(--ui-surface)",
                    border: "1px solid var(--ui-border)",
                    color: "var(--ui-ink)",
                  }}
                >
                  Line: {openingTrainingSession.pgn}
                </span>
              )}
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: 6, flex: "none" }}>
              <button
                type="button"
                onClick={() =>
                  setOpeningTrainingSession((prev) =>
                    prev ? { ...prev, hintVisible: !prev.hintVisible } : null,
                  )
                }
                style={{
                  padding: "2px 8px",
                  borderRadius: 4,
                  border: "1px solid var(--ui-accent-border)",
                  background: "var(--ui-surface)",
                  color: "var(--ui-accent-ink)",
                  fontSize: 11,
                  fontWeight: 600,
                  cursor: "pointer",
                }}
              >
                {openingTrainingSession.hintVisible ? "Hide Line" : "Show Line"}
              </button>
              <button
                type="button"
                aria-label="Turn off Opening Training"
                title="Turn off Opening Training"
                onClick={() => setOpeningTrainingSession(null)}
                style={{
                  padding: "2px 8px",
                  borderRadius: 4,
                  border: "1px solid var(--ui-accent-border)",
                  background: "var(--ui-surface)",
                  color: "var(--ui-accent-ink)",
                  fontSize: 11,
                  fontWeight: 600,
                  cursor: "pointer",
                }}
              >
                Switch Off
              </button>
            </div>
          </div>
        )}
      <div className={classes.workspace} data-page-open={!isBoardRoute || undefined}>
        {/* The board workspace stays mounted across routes so play state and engines survive page navigation. */}
        <div className={classes.boardPane}>
          <BoardsPage />
        </div>
        {!isBoardRoute && (
          <>
            {!isPopupMinimized && <div className={classes.pageBackdrop} aria-hidden="true" />}
            <main
              className={classes.pagePane}
              aria-label={activePageTitle}
              data-minimized={isPopupMinimized || undefined}
              data-maximized={isPopupMaximized || undefined}
            >
              <header className={classes.pagePaneHeader}>
                <nav className={classes.pagePaneNav} aria-label="Panel switcher">
                  {PAGE_TABS.map((item) => (
                    <button
                      key={item.path}
                      type="button"
                      className={classes.pagePaneNavBtn}
                      data-active={pathname.startsWith(item.path) || undefined}
                      onClick={() => navigate({ to: item.path })}
                    >
                      {item.label}
                    </button>
                  ))}
                </nav>
                <span className={classes.pagePaneSpacer} />
                <div className={classes.pageWindowControls}>
                  <button
                    type="button"
                    className={classes.pageWinBtn}
                    title="Minimize window"
                    aria-label="Minimize window"
                    onClick={() => setMinimizedPath(pathname)}
                  >
                    <IconMinus size={14} />
                  </button>
                  <button
                    type="button"
                    className={classes.pageWinBtn}
                    title={isPopupMaximized ? "Restore size" : "Maximize window"}
                    aria-label={isPopupMaximized ? "Restore size" : "Maximize window"}
                    onClick={() => setIsPopupMaximized((v) => !v)}
                  >
                    {isPopupMaximized ? <IconMinimize size={14} /> : <IconMaximize size={14} />}
                  </button>
                  <button
                    type="button"
                    className={`${classes.pageWinBtn} ${classes.pageWinClose}`}
                    title="Close window (Esc)"
                    aria-label="Close window"
                    onClick={() => navigate({ to: "/" })}
                  >
                    <IconX size={15} />
                  </button>
                </div>
              </header>
              <div className={classes.pagePaneBody}>{children}</div>
            </main>
            {isPopupMinimized && (
              <div className={classes.pageMinimizedBar} role="status" aria-live="polite">
                <button
                  type="button"
                  className={classes.pageMinimizedRestore}
                  title={`Restore ${activePageTitle}`}
                  onClick={() => setMinimizedPath(null)}
                >
                  <IconMaximize size={13} />
                  <span>{activePageTitle}</span>
                </button>
                <button
                  type="button"
                  className={classes.pageMinimizedClose}
                  title={`Close ${activePageTitle}`}
                  aria-label={`Close ${activePageTitle}`}
                  onClick={() => navigate({ to: "/" })}
                >
                  <IconX size={13} />
                </button>
              </div>
            )}
          </>
        )}
      </div>
      {showStatusBar && !fullscreenBoardMode && <StatusBar />}
      <GameSetupModal
        opened={setupOpen}
        preset={setupPreset}
        initialVariant={setupVariant}
        onClose={closeGameSetup}
        onStart={onGameSetupStart}
      />
      <CustomTimeModal
        opened={customTimeOpen}
        onClose={() => setCustomTimeOpen(false)}
        onStart={onCustomTimeStart}
      />
      <OpeningTrainingModal
        opened={openingTrainingOpen}
        onClose={() => setOpeningTrainingOpen(false)}
        onStart={async ({
          entry,
          learnMoves,
          changeSides,
          sans,
        }: {
          entry: OpeningTrainingEntry;
          learnMoves: boolean;
          changeSides: boolean;
          detailed: boolean;
          sans: string[];
        }) => {
          const id = genID();
          const orientation = changeSides ? "black" : "white";
          const tree = defaultTree();
          tree.headers = {
            ...tree.headers,
            event: learnMoves ? "Opening Training (Learn Moves)" : "Opening Training",
            eco: entry.eco,
            orientation,
          };
          if (learnMoves) {
            sessionStorage.setItem(id, JSON.stringify({ version: 0, state: tree }));
            await createTab({
              id,
              tab: { name: `Train: ${entry.displayName}`, type: "play" },
              setTabs,
              setActiveTab,
            });
            setOpeningTrainingSession({
              tabId: id,
              name: entry.displayName,
              eco: entry.eco,
              pgn: entry.pgn,
              sans,
              learnMoves: true,
              changeSides,
              userSide: orientation,
              step: 0,
              hintVisible: false,
              ignored: false,
              completed: false,
              wrongMove: null,
              revealedMove: null,
            });
            setStatusAction(
              `Opening Training (Learn moves): ${entry.displayName} (${changeSides ? "Black" : "White"})`,
            );
          } else {
            await createTab({
              id,
              tab: { name: entry.displayName, type: "play" },
              pgn: entry.pgn,
              headers: tree.headers,
              setTabs,
              setActiveTab,
            });
            setOpeningTrainingSession({
              tabId: id,
              name: entry.displayName,
              eco: entry.eco,
              pgn: entry.pgn,
              sans,
              learnMoves: false,
              changeSides,
              userSide: orientation,
              step: sans.length,
              hintVisible: false,
              ignored: false,
              completed: false,
              wrongMove: null,
              revealedMove: null,
            });
            setStatusAction(
              `Opening Training: ${entry.displayName} (${changeSides ? "Black" : "White"})`,
            );
          }
          navigate({ to: "/" });
        }}
      />
      <EndgameTrainingModal
        opened={endgameTrainingOpen}
        onClose={() => setEndgameTrainingOpen(false)}
        onStart={async (entry, changeSides) => {
          const id = genID();
          const tree = defaultTree(entry.fen);
          tree.headers = {
            ...tree.headers,
            event: `Endgame Training: ${entry.title}`,
            orientation: changeSides ? "black" : "white",
          };
          sessionStorage.setItem(id, JSON.stringify({ version: 0, state: tree }));
          await createTab({
            id,
            tab: { name: entry.title, type: "play" },
            setTabs,
            setActiveTab,
          });
          setStatusAction(`Endgame Training: ${entry.title}`);
          navigate({ to: "/" });
        }}
      />
      <TacticalTrainingModal
        opened={tacticalOpen}
        initialMode={tacticalMode}
        onClose={() => setTacticalOpen(false)}
      />
      <ThemeBlitzModal
        opened={themeBlitzOpen}
        onClose={() => setThemeBlitzOpen(false)}
        onStart={async ({ name, pgn, minutes, increment, side }) => {
          const id = genID();
          const tree = defaultTree();
          tree.headers = {
            ...tree.headers,
            event: `Theme Blitz: ${name}`,
            time_control: `${minutes * 60}+${increment}`,
            orientation: side,
          };
          await createTab({
            id,
            tab: { name: `Blitz: ${name}`, type: "play" },
            pgn,
            headers: tree.headers,
            setTabs,
            setActiveTab,
          });
          setStatusAction(`Theme Blitz: ${name} (${minutes}+${increment})`);
          navigate({ to: "/" });
        }}
      />
      <TrainingLevelsModal
        opened={levelsOpen}
        initialMode={levelsMode}
        onClose={() => setLevelsOpen(false)}
        onStart={async ({ label, oddsFen, side, opponentType, engine, depth, elo }) => {
          const id = genID();
          const tree = defaultTree(oddsFen);
          const resolvedSide: "white" | "black" =
            side === "random" ? (Math.random() < 0.5 ? "white" : "black") : side;
          const isHumanOpponent = opponentType === "human";
          tree.headers = {
            ...tree.headers,
            event: label,
            white:
              resolvedSide === "white"
                ? isHumanOpponent
                  ? "White"
                  : "You"
                : isHumanOpponent
                  ? "White"
                  : (engine?.name ?? "Engine"),
            black:
              resolvedSide === "black"
                ? isHumanOpponent
                  ? "Black"
                  : "You"
                : isHumanOpponent
                  ? "Black"
                  : (engine?.name ?? "Engine"),
            orientation: resolvedSide,
          };
          sessionStorage.setItem(id, JSON.stringify({ version: 0, state: tree }));
          await createTab({
            id,
            tab: { name: label, type: "play" },
            setTabs,
            setActiveTab,
          });
          if (isHumanOpponent) {
            setPendingGameStart({
              id: Date.now() + Math.random(),
              tab: id,
              initialFen: oddsFen,
              players: {
                white: { type: "human", name: "White" },
                black: { type: "human", name: "Black" },
              },
            });
          } else if (engine) {
            const baseOptions = engine.settings ? [...engine.settings] : [];
            const hasLimitStrength = baseOptions.some((o) => o.name === "UCI_LimitStrength");
            const hasElo = baseOptions.some((o) => o.name === "UCI_Elo");
            const engineSettings = baseOptions.map((o) => {
              if (o.name === "UCI_LimitStrength") return { ...o, value: true };
              if (o.name === "UCI_Elo") return { ...o, value: elo };
              return o;
            });
            if (!hasLimitStrength) {
              engineSettings.push({ name: "UCI_LimitStrength", value: true });
            }
            if (!hasElo) {
              engineSettings.push({ name: "UCI_Elo", value: elo });
            }
            const humanPlayer = {
              type: "human" as const,
              name: "You",
            };
            const enginePlayer = {
              type: "engine" as const,
              engine,
              go: { t: "Depth" as const, c: depth },
              engineSettings,
            };
            setPendingGameStart({
              id: Date.now() + Math.random(),
              tab: id,
              initialFen: oddsFen,
              players:
                resolvedSide === "white"
                  ? { white: humanPlayer, black: enginePlayer }
                  : { white: enginePlayer, black: humanPlayer },
            });
          }
          setStatusAction(
            isHumanOpponent
              ? `Started ${label}`
              : engine
                ? `Started ${label} vs ${engine.name} as ${resolvedSide}`
                : `Started ${label}`,
          );
          navigate({ to: "/" });
        }}
      />
      <EngineEventModal
        opened={engineEventOpen}
        initialMode={engineEventMode}
        onClose={() => setEngineEventOpen(false)}
        onStartMatch={async ({ white, black, minutes, increment, label }) => {
          setTournamentRun(null);
          const id = genID();
          const tc = { seconds: minutes * 60 * 1000, increment: increment * 1000 };
          await createTab({
            id,
            tab: { name: label, type: "play" },
            setTabs,
            setActiveTab,
          });
          setPendingGameStart({
            id: Date.now() + Math.random(),
            tab: id,
            players: {
              white: {
                type: "engine",
                engine: white,
                go: { t: "Time", c: minutes * 60 * 1000 },
                timeControl: tc,
                timeUnit: "m",
                incrementUnit: "s",
              },
              black: {
                type: "engine",
                engine: black,
                go: { t: "Time", c: minutes * 60 * 1000 },
                timeControl: tc,
                timeUnit: "m",
                incrementUnit: "s",
              },
            },
          });
          setStatusAction(`Started Engine Match: ${label}`);
          navigate({ to: "/" });
        }}
        onStartTournament={startTournament}
      />
      <TestSuiteModal opened={testSuiteOpen} onClose={() => setTestSuiteOpen(false)} />
      <DatasetAnalysisModal />
      <CalculationTrainingWindow
        opened={calcTrainingOpen}
        initialFen={calculationContext.fen}
        variant={calculationContext.variant}
        onClose={() => setCalcTrainingOpen(false)}
      />
      <RatedGameWindow opened={ratedGameOpen} onClose={() => setRatedGameOpen(false)} />
    </div>
  );
}

export default Workbench;
