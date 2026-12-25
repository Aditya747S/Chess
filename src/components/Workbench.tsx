import {
  ActionIcon,
  Button,
  Group,
  Menu,
  Modal,
  ScrollArea,
  Stack,
  Text,
  Tooltip,
  UnstyledButton,
  useMantineColorScheme,
} from "@mantine/core";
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
  IconCheck,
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
  IconRoute,
  IconSettings,
  IconScale,
  IconShield,
  IconSword,
  IconTargetArrow,
  IconTrophy,
  IconTypography,
  IconUser,
  IconWorld,
  IconX,
  IconZoomCheck,
  type Icon,
} from "@tabler/icons-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { exit } from "@tauri-apps/plugin-process";
import { useNavigate, useRouterState } from "@tanstack/react-router";
import { getDefaultStore, useAtom, useAtomValue, useSetAtom, useStore as useJotaiStore } from "jotai";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  activeTabAtom,
  allEnabledAtom,
  autoPromoteAtom,
  boardEditingFamily,
  coachAtom,
  currentAnalysisTabAtom,
  currentDbTabAtom,
  currentEvalOpenAtom,
  currentReportModalOpenAtom,
  currentTabAtom,
  currentTabSelectedAtom,
  currentThreatAtom,
  enableAllAtom,
  enginesAtom,
  flipBoardAfterMoveAtom,
  fontSizeAtom,
  funEnginesSeededAtom,
  standardFunEnginesSeededAtom,
  defaultEngineMatrixAtom,
  engineDefaultsSeededAtom,
  pinnedEngineIdsAtom,
  is3dAtom,
  showEvalBarAtom,
  showMaterialAtom,
  soundVolumeAtom,
  tabsAtom,
} from "@/state/atoms";
import { runningReportIdsAtom } from "@/state/report";
import { positionSetupActiveAtom } from "@/state/positionSetup";
import { eloFlavourSelectedAtom } from "@/state/eloFlavours";
import type { EloFlavour } from "@/utils/eloFlavours";
import { keyMapAtom } from "@/state/keybinds";
import { tutorGradeAtom, tutorProgressAtom, tutorSummaryAtom } from "@/state/tutor";
import {
  analysisBoardOpenAtom,
  calculationContextAtom,
  clockStyleAtom,
  coachMessageAtom,
  competitionModeAtom,
  datasetAnalysisOpenAtom,
  datasetAnalysisQuitRequestAtom,
  datasetAnalysisRunningAtom,
  deepAnalysisOpenAtom,
  deepAnalysisQuitRequestAtom,
  deepAnalysisRunningAtom,
  deepAnalysisTargetAtom,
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
import DeepAnalysisModal from "./boards/DeepAnalysisModal";
import { defaultEngineMatrixFor, defaultPinnedEngineIds } from "@/utils/defaultEngineSetup";
import { planFunEngines } from "@/utils/funEngines";
import { strengthLevelFor, strengthSetupFor } from "@/utils/strengthLevels";
import { dispatchHotkey } from "@/utils/hotkeys";
import { hasBoardFeatures, hasDockLayout } from "@/utils/tabFeatures";
import { notifyUnavailable } from "@/utils/notifyUnavailable";
import { DEFAULT_RIVAL_ELO, gradeById, nextRecommendedRival } from "@/utils/tutorProgress";
import type { LocalEngine } from "@/utils/engines";
import { createTab, genID } from "@/utils/tabs";
import { tabHasUnsavedChanges, useTabClose } from "@/utils/tabClose";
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
import { OpenInTabConfirm } from "./common/OpenInTabConfirm";
import { TrainingSetupModal } from "./workbench/TrainingSetupModal";
import { BoardSquareGalleryButton, PieceGalleryButton } from "./workbench/BoardGalleries";
import { dispatchCoachAction, dispatchInsertNullMove } from "./coach/coachActions";
import { ClockStyleGalleryButton } from "./workbench/ClockStyleGallery";
import { ThemePresetPickerButton } from "./workbench/ThemePresetPicker";
import {
  AccentColorPickerButton,
  AccentColorSync,
  BoardBgPickerButton,
  BoardColorsPickerButton,
  BoardTexturePickerButton,
} from "./workbench/ColorPickers";
import { CoordinatesMenuButton } from "./workbench/CoordinatesMenu";
import { AssistedCalculationWindow } from "./workbench/AssistedCalculationWindow";
import { CalculationTrainingWindow } from "./workbench/CalculationTrainingWindow";
import { CompetitionRibbon } from "./workbench/CompetitionRibbon";
import { CustomTimeModal } from "./workbench/CustomTimeModal";
import { RatedGameWindow } from "./workbench/RatedGameWindow";
import { EloPlayWindow } from "./workbench/EloPlayWindow";
import { DatasetAnalysisModal } from "./workbench/DatasetAnalysisModal";
import { EndgameTrainingModal } from "./workbench/EndgameTrainingModal";
import { EngineEventModal, type EngineEventMode } from "./workbench/EngineEventModal";
import { GameSetupModal } from "./workbench/GameSetupModal";
import { OpeningTrainingModal, type OpeningTrainingEntry } from "./workbench/OpeningTrainingModal";
import { EndgameLibraryModal } from "./workbench/EndgameLibraryModal";
import { TrainingIntroModal } from "./workbench/TrainingIntroModal";
import { TestSuiteModal } from "./workbench/TestSuiteModal";
import { ThemeBlitzModal } from "./workbench/ThemeBlitzModal";
import { DefaultKibitzerSettings } from "./settings/DefaultKibitzerSettings";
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
  FiKibitzer,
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
  /** Shown instead of the label in the tooltip when the item is disabled. */
  disabledHint?: string;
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
  const { t } = useTranslation();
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
        aria-label={t("Common.Minimize")}
        title={t("Common.Minimize")}
        onClick={() => act("minimize")}
      >
        <svg viewBox="0 0 12 12" aria-hidden="true">
          <path d="M2 8.5h8" />
        </svg>
      </button>
      <button
        type="button"
        className={classes.windowButton}
        aria-label={maximized ? t("Common.Restore") : t("Common.Maximize")}
        title={maximized ? t("Common.Restore") : t("Common.Maximize")}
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
        aria-label={t("Common.Close")}
        title={t("Common.Close")}
        onClick={() => act("close")}
      >
        <svg viewBox="0 0 12 12" aria-hidden="true">
          <path d="M2.5 2.5l7 7M9.5 2.5l-7 7" />
        </svg>
      </button>
    </div>
  );
}

function MenuCheckItem({
  checked,
  onClick,
  children,
}: {
  checked: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <Menu.Item
      role="menuitemcheckbox"
      aria-checked={checked}
      leftSection={checked ? <IconCheck size={14} /> : <span style={{ width: 14 }} />}
      onClick={onClick}
    >
      {children}
    </Menu.Item>
  );
}

function TitleBar({
  onAbout,
  onNewAnalysis,
  onNewGame,
  onOpenFile,
  onQuit,
}: {
  onAbout: () => void;
  onNewAnalysis: () => void;
  onNewGame: () => void;
  onOpenFile: () => void;
  onQuit: () => void;
}) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [ribbonCollapsed, setRibbonCollapsed] = useAtom(ribbonCollapsedAtom);
  const [showStatusBar, setShowStatusBar] = useAtom(showStatusBarAtom);
  const currentTab = useAtomValue(currentTabAtom);
  const isBoardTab = hasBoardFeatures(currentTab?.type);
  const printBoard = (kind: string) => () => {
    if (!isBoardTab) {
      notifyUnavailable(t("Workbench.Print"));
      return;
    }
    window.dispatchEvent(new CustomEvent("ag-print", { detail: kind }));
  };

  return (
    <header className={classes.titleBar} data-tauri-drag-region>
      <div className={classes.orbArea}>
        <Menu position="bottom-start" width={220} shadow="md" offset={4}>
          <Menu.Target>
            <UnstyledButton
              className={classes.orbButton}
              aria-label={t("Workbench.ChessMenu")}
              onContextMenu={(e) => e.preventDefault()}
            >
              <img src="/logo.png" alt="" draggable={false} />
            </UnstyledButton>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Label>Chess</Menu.Label>
            <Menu.Item leftSection={<IconFilePlus size={15} />} onClick={onNewAnalysis}>
              {t("Menu.File.NewAnalysis")}
            </Menu.Item>
            <Menu.Item leftSection={<IconChess size={15} />} onClick={onNewGame}>
              {t("Menu.File.NewGame")}
            </Menu.Item>
            <Menu.Item leftSection={<IconFolderOpen size={15} />} onClick={onOpenFile}>
              {t("Workbench.OpenPGN")}...
            </Menu.Item>
            <Menu.Item
              leftSection={<IconDeviceFloppy size={15} />}
              onClick={() => {
                if (!isBoardTab) {
                  notifyUnavailable(t("Menu.File.SaveGame"));
                  return;
                }
                window.dispatchEvent(new CustomEvent("ag-save-game"));
              }}
            >
              {t("Menu.File.SaveGame")}
            </Menu.Item>
            <Menu.Sub>
              <Menu.Sub.Target>
                <Menu.Sub.Item leftSection={<IconPrinter size={15} />}>
                  {t("Workbench.PrintSavePDF")}
                </Menu.Sub.Item>
              </Menu.Sub.Target>
              <Menu.Sub.Dropdown>
                <Menu.Label>{t("Workbench.Print")}</Menu.Label>
                <Menu.Item leftSection={<IconFileText size={15} />} onClick={printBoard("game")}>
                  {t("Menu.File.PrintGame")}
                </Menu.Item>
                <Menu.Item leftSection={<IconChess size={15} />} onClick={printBoard("diagram")}>
                  {t("Menu.File.PrintDiagram")}
                </Menu.Item>
                <Menu.Item
                  leftSection={<IconChartBar size={15} />}
                  onClick={printBoard("evaluation")}
                >
                  {t("Menu.File.PrintEvaluation")}
                </Menu.Item>
                <Menu.Item leftSection={<IconNotes size={15} />} onClick={printBoard("scoresheet")}>
                  {t("Menu.File.PrintScoresheet")}
                </Menu.Item>
              </Menu.Sub.Dropdown>
            </Menu.Sub>
            <Menu.Divider />
            <Menu.Item
              leftSection={<IconSettings size={15} />}
              onClick={() => navigate({ to: "/settings" })}
            >
              {t("Workbench.OptionsSettings")}
            </Menu.Item>
            <Menu.Item leftSection={<IconInfoCircle size={15} />} onClick={onAbout}>
              {t("Menu.Application.About")}
            </Menu.Item>
            <Menu.Divider />
            <Menu.Item leftSection={<IconX size={15} />} disabled={!IS_TAURI} onClick={onQuit}>
              {t("Menu.File.Exit")}
            </Menu.Item>
          </Menu.Dropdown>
        </Menu>
        <div className={classes.quickAccess} data-tauri-drag-region>
          <TitleBarButton
            label={t("Workbench.SaveShortcut")}
            icon={FiSaveAero}
            onClick={() => dispatchHotkey("ctrl+s")}
          />
          <TitleBarButton
            label={t("Workbench.OpenPGNShortcut")}
            icon={FiOpenFolder}
            onClick={onOpenFile}
          />
          <TitleBarButton
            label={t("Settings.Keybinds.Actions.PREVIOUS_MOVE")}
            icon={FiUndoMove}
            onClick={() => dispatchHotkey("ArrowLeft")}
          />
          <TitleBarButton
            label={t("Workbench.FlipBoardShortcut")}
            icon={FiFlipBoard}
            onClick={() => dispatchHotkey("f")}
          />
          <Menu position="bottom-start" width={205} shadow="md" offset={2}>
            <Menu.Target>
              <ActionIcon
                className={classes.quickButton}
                aria-label={t("Workbench.CustomizeQuickAccess")}
                title={t("Workbench.CustomizeQuickAccess")}
                variant="subtle"
                size={20}
              >
                <IconChevronDown size={11} />
              </ActionIcon>
            </Menu.Target>
            <Menu.Dropdown>
              <Menu.Label>{t("Workbench.CustomizeToolbar")}</Menu.Label>
              <MenuCheckItem
                checked={!ribbonCollapsed}
                onClick={() => setRibbonCollapsed((v) => !v)}
              >
                {t("Workbench.MinimizeRibbon")}
              </MenuCheckItem>
              <MenuCheckItem checked={showStatusBar} onClick={() => setShowStatusBar((v) => !v)}>
                {t("Workbench.ShowStatusBar")}
              </MenuCheckItem>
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
  const { t } = useTranslation();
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
          title={item.disabledHint ?? item.label}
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
              title={t("Workbench.MoreOptions", { label: item.label })}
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
      title={item.disabledHint ?? item.label}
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
      role="checkbox"
      aria-checked={item.checked}
      className={classes.ribbonCheck}
      disabled={item.disabled}
      onClick={item.onToggle}
      title={item.label}
    >
      <span
        aria-hidden="true"
        className={classes.ribbonCheckBox}
        data-checked={item.checked || undefined}
      >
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
  onOpenSts,
  onOpenEndgameLibrary,
  onOpenMate15,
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
  onOpenGameSetup: (preset?: "blitz" | "long" | null, variant?: VariantKey) => void;
  onOpenCustomTime: () => void;
  onOpenOpeningTraining: () => void;
  onOpenEndgameTraining: () => void;
  onOpenTacticalTraining: (mode: TacticalDrillMode) => void;
  onOpenSts: () => void;
  onOpenEndgameLibrary: () => void;
  onOpenMate15: () => void;
  onOpenThemeBlitz: () => void;
  onOpenTrainingLevels: (mode: TrainingLevelMode) => void;
  onOpenCalculationTraining: () => void;
  onOpenRatedGame: (flavour?: EloFlavour | "none") => void;
  onOpenEngineEvent: (mode: EngineEventMode) => void;
  onOpenTestSuite: () => void;
  activeTimeMode: "analysis" | "blitz" | "long" | "custom" | "position";
}) {
  const { t } = useTranslation();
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
  const tutorGrade = useAtomValue(tutorGradeAtom);
  const tutorProgress = useAtomValue(tutorProgressAtom);
  const tutorSummary = useAtomValue(tutorSummaryAtom);
  const [explainMovesOpen, setExplainMovesOpen] = useAtom(explainMovesOpenAtom);
  const [assistedCalcOpen, setAssistedCalcOpen] = useAtom(assistedCalcOpenAtom);
  const [analysisBoardOpen, setAnalysisBoardOpen] = useAtom(analysisBoardOpenAtom);
  const setDeepAnalysisOpen = useSetAtom(deepAnalysisOpenAtom);
  const setDatasetAnalysisOpen = useSetAtom(datasetAnalysisOpenAtom);
  const [tabTarget, setTabTarget] = useState<TabTargetRequest | null>(null);
  const [kibitzersOpen, setKibitzersOpen] = useState(false);
  const [is3d, setIs3d] = useAtom(is3dAtom);
  const [showMaterial, setShowMaterial] = useAtom(showMaterialAtom);
  const [autoPromote, setAutoPromote] = useAtom(autoPromoteAtom);
  const [soundVolume, setSoundVolume] = useAtom(soundVolumeAtom);
  const setFontSize = useSetAtom(fontSizeAtom);
  const setLastAction = useSetAtom(lastActionAtom);
  const keyMap = useAtomValue(keyMapAtom);
  const eloFlavour = useAtomValue(eloFlavourSelectedAtom);
  const [newTraining, setNewTraining] = useState<{
    type: "vision";
    title: string;
  } | null>(null);
  const [trainingSetup, setTrainingSetup] = useState<"gm" | "path" | "campaign" | null>(null);

  const openNewTrainingTab = useCallback(() => {
    if (!newTraining) return;
    const request = newTraining;
    setNewTraining(null);
    void createTab({
      tab: { name: request.title, type: request.type },
      setTabs: setOpenTabs,
      setActiveTab: setActiveTabId,
    });
    navigate({ to: "/" });
  }, [navigate, newTraining, setActiveTabId, setOpenTabs]);

  const report = useCallback(
    (label: string, fn: () => void) => () => {
      fn();
      setLastAction(label);
    },
    [setLastAction],
  );

  const hotspot = useCallback(
    (combo: string, label?: string) => () => {
      dispatchHotkey(combo);
      if (label) setLastAction(label);
    },
    [setLastAction],
  );

  const setCurrentTabSelected = useSetAtom(currentTabSelectedAtom);
  const setCurrentAnalysisTab = useSetAtom(currentAnalysisTabAtom);
  const setReportModalOpen = useSetAtom(currentReportModalOpenAtom);
  const setCurrentDbTab = useSetAtom(currentDbTabAtom);
  const [storedEngines, setEngines] = useAtom(enginesAtom);
  const engines = storedEngines ?? [];
  const tutorGradeInfo = gradeById(tutorGrade);
  const nextTutorRival = nextRecommendedRival(
    engines
      .filter((engine): engine is LocalEngine => engine.type === "local")
      .map((engine) => ({
        id: engine.id,
        name: engine.name,
        elo: engine.elo ?? DEFAULT_RIVAL_ELO,
      })),
    tutorProgress,
  );
  const allEnabled = useAtomValue(allEnabledAtom);
  const enableAll = useSetAtom(enableAllAtom);
  const hasLoadedEngines = engines.some((e) => e.loaded);

  // Once engines are available, predefine the fun engines so they are usable
  // without any setup. Runs once per set; removals and renames are kept after.
  const [funEnginesSeeded, setFunEnginesSeeded] = useAtom(funEnginesSeededAtom);
  const [standardFunEnginesSeeded, setStandardFunEnginesSeeded] = useAtom(
    standardFunEnginesSeededAtom,
  );
  useEffect(() => {
    if (funEnginesSeeded && standardFunEnginesSeeded) return;
    const { created, seeds } = planFunEngines(engines, {
      variant: funEnginesSeeded,
      standard: standardFunEnginesSeeded,
    });
    if (seeds.variant !== funEnginesSeeded) setFunEnginesSeeded(seeds.variant);
    if (seeds.standard !== standardFunEnginesSeeded) setStandardFunEnginesSeeded(seeds.standard);
    if (created.length > 0) {
      setEngines(async (prev) => [...(await prev), ...created]);
    }
  }, [
    engines,
    funEnginesSeeded,
    standardFunEnginesSeeded,
    setEngines,
    setFunEnginesSeeded,
    setStandardFunEnginesSeeded,
  ]);

  // First run: sensible engine defaults for every variant and time control,
  // and the included engines pinned in the analysis panel. Only fills what is
  // missing, and only for the engines that ship with the app when installed.
  const [, setDefaultEngineMatrix] = useAtom(defaultEngineMatrixAtom);
  const [pinnedEngineIds, setPinnedEngineIds] = useAtom(pinnedEngineIdsAtom);
  const [engineDefaultsSeeded, setEngineDefaultsSeeded] = useAtom(engineDefaultsSeededAtom);
  useEffect(() => {
    if (engineDefaultsSeeded || engines.length === 0) return;
    const defaults = defaultEngineMatrixFor(engines);
    if (Object.keys(defaults).length === 0) return;
    setDefaultEngineMatrix((prev) => {
      const missing = Object.entries(defaults).filter(([key]) => !prev[key]);
      if (missing.length === 0) return prev;
      const next = { ...prev };
      for (const [key, speeds] of missing) next[key] = speeds;
      return next;
    });
    const pins = defaultPinnedEngineIds(engines);
    if (pinnedEngineIds.length === 0) setPinnedEngineIds(pins);
    // Mark done only once both included engines are installed, so adding Fairy later still fills variants.
    if (pins.length === 2) {
      setEngineDefaultsSeeded(true);
    }
  }, [
    engines,
    engineDefaultsSeeded,
    pinnedEngineIds,
    setEngineDefaultsSeeded,
    setDefaultEngineMatrix,
    setPinnedEngineIds,
  ]);

  const toggleEnginesDirectly = useCallback(() => {
    if (!hasLoadedEngines) {
      notifications.show({
        title: t("Workbench.NoEngineLoaded"),
        message: t("Workbench.NoEngineLoaded.Desc"),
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

  const openDockTab = useCallback(
    (tabValue: "database" | "info" | "annotate" | "notation", label: string) => () => {
      setShowGameSetupDock(true);
      openAnalysisTarget(label, t("Workbench.WhereToOpen", { target: label }), () => {
        setCurrentTabSelected(tabValue);
        navigate({ to: "/" });
        setLastAction(`Done - ${label}`);
      });
    },
    [navigate, openAnalysisTarget, setCurrentTabSelected, setLastAction, setShowGameSetupDock, t],
  );

  const requestPositionSetup = useCallback(() => {
    setTabTarget({
      title: t("Workbench.PositionSetup"),
      question: t("Workbench.WherePositionSetup"),
      onCurrentTab: async () => {
        const current = openTabs.find((tab) => tab.value === activeTabId);
        if (current && current.type !== "analysis") {
          notifyUnavailable(t("Workbench.PositionSetup"));
          return;
        }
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
    openTabs,
    setLastAction,
    setOpenTabs,
    setActiveTabId,
    setShowGameSetupDock,
    t,
  ]);

  // Leaving Position Setup before starting any mode: the guard restores the
  // windows it suspended and the engine listeners resume from the user's settings.
  const exitPositionSetup = useCallback(() => {
    if (activeTabId) jotaiStore.set(boardEditingFamily(activeTabId), false);
  }, [activeTabId, jotaiStore]);

  const requestNewAnalysis = useCallback(() => {
    setTabTarget({
      title: t("Menu.File.NewAnalysis"),
      question: t("Workbench.WhereToOpen", { target: t("Menu.File.NewAnalysis") }),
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
    t,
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

  // Docked panels only render on tabs with the dock layout (see BoardsPage.TabSwitch).
  // Hide a panel freely, but say why showing it does nothing.
  const currentTabType = openTabs.find((tab) => tab.value === activeTabId)?.type;
  const hasDocks = hasDockLayout(currentTabType);
  const isBoardTab = hasBoardFeatures(currentTabType);
  const guardedToggle = useCallback(
    (available: boolean, checked: boolean, feature: string, toggle: () => void) => () => {
      if (!available && !checked) {
        notifyUnavailable(feature);
        return;
      }
      toggle();
    },
    [],
  );
  const boardAction = useCallback(
    (feature: string, event: string, done?: string) => () => {
      if (!isBoardTab) {
        notifyUnavailable(feature);
        return;
      }
      window.dispatchEvent(new CustomEvent(event));
      if (done) setLastAction(done);
    },
    [isBoardTab, setLastAction],
  );

  const { closeTab, closeOtherTabs } = useTabClose();

  const handleCloseTab = useCallback(
    (value: string) => {
      if (closeTab(value)) setLastAction("Closed tab");
    },
    [closeTab, setLastAction],
  );

  const handleCloseOtherTabs = useCallback(() => {
    const closed = closeOtherTabs();
    if (closed > 0) setLastAction("Closed other tabs");
  }, [closeOtherTabs, setLastAction]);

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

  const soundEnabled = soundVolume > 0;

  const tabs: RibbonTab[] = [
    {
      id: "home",
      label: t("Workbench.Home"),
      groups: [
        {
          label: t("Workbench.Clipboard"),
          items: [
            {
              label: t("Workbench.CopyPGN"),
              icon: IconClipboard,
              customIcon: FiClipboard,
              onClick: boardAction(t("Workbench.CopyPGN"), "ag-copy-pgn", "Done - Copy PGN"),
            },
          ],
          small: [
            {
              label: t("Workbench.CopyGame"),
              icon: IconCopy,
              iconColor: "#336699",
              onClick: boardAction(
                t("Workbench.CopyGame"),
                "ag-copy-game",
                "Done - Copy Game (entire game to clipboard)",
              ),
            },
            {
              label: t("Workbench.SaveGame"),
              icon: IconDeviceFloppy,
              iconColor: "#1d5d96",
              onClick: boardAction(t("Workbench.SaveGame"), "ag-save-game", "Done - Save Game"),
            },
            {
              label: t("Workbench.OpenPGN"),
              icon: IconFolderOpen,
              iconColor: "#b57c16",
              onClick: report("Open PGN", onOpenFile),
            },
          ],
        },
        {
          label: t("Workbench.Game"),
          items: [
            {
              label: t("Workbench.NewGame"),
              icon: IconChess,
              customIcon: FiNewGame,
              onClick: report("New Game", onNewGame),
              dropdown: [
                {
                  label: t("Workbench.NewGame"),
                  icon: IconChess,
                  onClick: report("New Game", onNewGame),
                },
                {
                  label: t("Workbench.GameSetup"),
                  icon: IconSettings,
                  onClick: report("Game Setup", () => onOpenGameSetup(null)),
                },
                ...VARIANTS.filter((variant) => variant.key !== "standard").map((variant) => ({
                  label: variant.label,
                  icon: IconChess,
                  onClick: () => onOpenGameSetup(null, variant.key),
                })),
              ],
            },
            {
              label: t("Workbench.PositionSetup"),
              icon: IconTargetArrow,
              customIcon: FiGameSetup,
              active: activeTimeMode === "position",
              onClick: () => {
                if (activeTimeMode === "position") {
                  exitPositionSetup();
                  setLastAction("Position Setup closed");
                } else {
                  requestPositionSetup();
                }
              },
            },
            {
              label: t("Workbench.CancelMove"),
              icon: IconArrowLeft,
              customIcon: FiUndoMove,
              onClick: hotspot(keyMap.PREVIOUS_MOVE.keys, "Previous Move"),
            },
            {
              label: t("Workbench.FlipBoard"),
              icon: IconArrowsExchange,
              customIcon: FiFlipBoard,
              onClick: hotspot(keyMap.SWAP_ORIENTATION.keys, "Flip Board"),
            },
          ],
          small: [
            {
              label: t("Workbench.FirstMove"),
              icon: IconChevronsLeft,
              onClick: hotspot(keyMap.GO_TO_START.keys, "First Move"),
            },
            {
              label: t("Workbench.NextMove"),
              icon: IconChevronRight,
              onClick: hotspot(keyMap.NEXT_MOVE.keys, "Next Move"),
            },
            {
              label: t("Workbench.LastMove"),
              icon: IconChevronsRight,
              onClick: hotspot(keyMap.GO_TO_END.keys, "Last Move"),
            },
          ],
        },
        {
          label: t("Workbench.GameControl"),
          items: [],
          small: [
            {
              label: t("Workbench.Resign"),
              icon: IconShield,
              iconColor: "#8b3440",
              disabled: !isPlayTab,
              onClick: sendGameCommand("resign", "Resign"),
            },
            {
              label: t("Workbench.OfferDraw"),
              icon: IconScale,
              iconColor: "#1d5d96",
              disabled: !isPlayTab,
              onClick: sendGameCommand("offer-draw", "Draw offer sent to engine"),
            },
            {
              label: t("Workbench.EngineLogs"),
              icon: IconFileText,
              iconColor: "#2e4d6b",
              disabled: !isPlayTab,
              onClick: sendGameCommand("logs", "Engine Logs"),
            },
          ],
        },
        {
          label: t("Workbench.TimeControl"),
          items: [
            {
              label: t("Workbench.InfiniteAnalysis"),
              icon: IconZoomCheck,
              customIcon: FiInfiniteAnalysis,
              active: activeTimeMode === "analysis",
              onClick: report("Infinite Analysis", () => {
                exitPositionSetup();
                onInfiniteAnalysis();
              }),
            },
            {
              label: t("Workbench.BlitzGame"),
              icon: IconBolt,
              customIcon: FiBlitzGame,
              active: activeTimeMode === "blitz",
              onClick: report("Blitz Setup", () => {
                exitPositionSetup();
                onOpenGameSetup("blitz");
              }),
            },
            {
              label: t("Workbench.LongGame"),
              icon: IconClock,
              customIcon: FiLongGame,
              active: activeTimeMode === "long",
              onClick: report("Long Game Setup", () => {
                exitPositionSetup();
                onOpenGameSetup("long");
              }),
            },
            {
              label: t("Workbench.CustomTime"),
              icon: IconGauge,
              customIcon: FiLevels,
              active: activeTimeMode === "custom",
              onClick: report("Custom Time Control", () => {
                exitPositionSetup();
                onOpenCustomTime();
              }),
            },
          ],
        },
      ],
    },
    {
      id: "insert",
      label: t("Workbench.Insert"),
      groups: [
        {
          label: t("Workbench.Moves"),
          items: [
            {
              label: t("Workbench.First"),
              icon: IconChevronsLeft,
              onClick: hotspot(keyMap.GO_TO_START.keys, "First Move"),
            },
            {
              label: t("Common.Back"),
              icon: IconChevronLeft,
              onClick: hotspot(keyMap.PREVIOUS_MOVE.keys, "Previous Move"),
            },
            {
              label: t("Common.Forward"),
              icon: IconChevronRight,
              onClick: hotspot(keyMap.NEXT_MOVE.keys, "Next Move"),
            },
            {
              label: t("Workbench.Last"),
              icon: IconChevronsRight,
              onClick: hotspot(keyMap.GO_TO_END.keys, "Last Move"),
            },
          ],
        },
        {
          label: t("Workbench.Annotations"),
          items: [
            {
              label: t("Workbench.AnnotateMove"),
              icon: IconNotes,
              iconColor: "#1e5b96",
              onClick: hotspot(keyMap.ANNOTATE_TAB.keys, "Annotate"),
            },
            {
              label: t("Workbench.ClearShapes"),
              icon: IconEraser,
              iconColor: "#8c4610",
              onClick: hotspot(keyMap.CLEAR_SHAPES.keys, "Clear Shapes"),
            },
            {
              label: t("Workbench.InsertNullMove"),
              icon: IconPlayerPause,
              iconColor: "#475569",
              onClick: () => dispatchInsertNullMove(),
            },
          ],
          small: [
            {
              label: t("Workbench.Brilliant"),
              icon: IconBulb,
              iconColor: "#0e8a8a",
              onClick: hotspot(keyMap.ANNOTATION_BRILLIANT.keys, "Mark !!"),
            },
            {
              label: t("Workbench.Good"),
              icon: IconTargetArrow,
              iconColor: "#1f7a38",
              onClick: hotspot(keyMap.ANNOTATION_GOOD.keys, "Mark !"),
            },
            {
              label: t("Workbench.Mistake"),
              icon: IconAlertTriangle,
              iconColor: "#c85b12",
              onClick: hotspot(keyMap.ANNOTATION_MISTAKE.keys, "Mark ?"),
            },
          ],
        },
        {
          label: t("Workbench.LibraryTabs"),
          items: [
            {
              label: t("Workbench.NewAnalysis"),
              icon: IconZoomCheck,
              customIcon: FiInfiniteAnalysis,
              onClick: requestNewAnalysis,
            },
          ],
          small: [
            {
              label: t("Workbench.GameInfo"),
              icon: IconInfoCircle,
              onClick: openDockTab("info", t("Workbench.GameInfo")),
            },
          ],
        },
      ],
    },
    {
      id: "board",
      label: t("Workbench.Board"),
      groups: [
        {
          label: t("Workbench.Board"),
          items: [
            {
              label: t("Workbench.FlipBoard"),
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
              label: t("Workbench.BoardSounds"),
              checked: soundEnabled,
              onToggle: () => {
                setSoundVolume(soundEnabled ? 0 : 0.8);
                setLastAction(soundEnabled ? "Board sounds muted" : "Board sounds enabled");
              },
            },
            {
              label: t("Workbench.AlwaysPromoteToQ"),
              checked: autoPromote,
              onToggle: () => setAutoPromote((v) => !v),
            },
          ],
        },
        {
          label: t("Workbench.BoardDesign"),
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
          label: t("Common.View"),
          items: [
            {
              label: is3d ? t("Workbench.Board2D") : t("Workbench.Board3D"),
              icon: IconCube,
              customIcon: FiCube3D,
              active: is3d,
              onClick: () => {
                setIs3d((v) => !v);
                setLastAction(!is3d ? "Switched to 3D board" : "Switched to 2D board");
              },
            },
            {
              label: t("Workbench.ClearMarks"),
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
      label: t("Workbench.Training"),
      groups: [
        {
          label: t("Workbench.TrainingLevels"),
          items: [
            {
              label: t("Workbench.RatedGame"),
              icon: IconChess,
              customIcon: FiNewGame,
              onClick: report("Rated Game", onOpenRatedGame),
            },
            {
              label: t("Workbench.Sparring"),
              icon: IconTrophy,
              customIcon: FiTrophy,
              onClick: report("Sparring", () => onOpenTrainingLevels("sparring")),
            },
          ],
          small: [
            {
              label: t("Workbench.FriendMode"),
              icon: IconTargetArrow,
              iconColor: "#26733b",
              onClick: report("Friend Mode", () => onOpenTrainingLevels("friend")),
            },
            {
              label: t("Workbench.HandicapAndFun"),
              icon: IconPuzzle,
              iconColor: "#7e3c9c",
              onClick: report("Handicap and Fun", () => onOpenTrainingLevels("fun")),
            },
            {
              label: t("Workbench.HandicapPosition"),
              icon: IconTargetArrow,
              iconColor: "#7e3c9c",
              onClick: report("Handicap Position", () => onOpenTrainingLevels("handicap")),
            },
            {
              label: t("Workbench.PlayElo", "Play vs Elo"),
              icon: IconTargetArrow,
              iconColor: "#1d5d96",
              onClick: report("Rated Game (Elo)", () => onOpenRatedGame(eloFlavour)),
            },
            {
              label: t("Gm.Open", "Play like a Grandmaster"),
              icon: IconTrophy,
              iconColor: "#205a8f",
              onClick: () => setTrainingSetup("gm"),
            },
          ],
        },
        {
          label: t("Workbench.NewTraining", "New training"),
          items: [],
          small: [
            {
              label: t("Training.BoardVision"),
              icon: IconEye,
              iconColor: "#1d5d96",
              onClick: () => setNewTraining({ type: "vision", title: t("Training.BoardVision") }),
            },
            {
              label: t("PathTo2000.Title", { defaultValue: "Path to 2000" }),
              icon: IconRoute,
              iconColor: "#b57c16",
              onClick: () => setTrainingSetup("path"),
            },
            {
              label: t("Campaign.Open", { defaultValue: "Campaigns" }),
              icon: IconWorld,
              iconColor: "#7e3c9c",
              onClick: () => setTrainingSetup("campaign"),
            },
          ],
        },
        {
          label: t("Workbench.CalculationTraining"),
          items: [
            {
              label: t("Workbench.CalculationTraining"),
              icon: IconCalculator,
              iconColor: "#4a6178",
              onClick: report("Calculation Training", onOpenCalculationTraining),
            },
          ],
        },
        {
          label: t("Workbench.Games"),
          items: [],
          small: [
            {
              label: t("Workbench.ThemeBlitz"),
              icon: IconBolt,
              iconColor: "#b86b00",
              onClick: report("Theme Blitz", onOpenThemeBlitz),
            },
            {
              label: t("Workbench.OpeningTraining"),
              icon: IconBook,
              iconColor: "#b52828",
              onClick: report("Opening Training", onOpenOpeningTraining),
            },
            {
              label: t("Workbench.EndgameTraining"),
              icon: IconTrophy,
              iconColor: "#205a8f",
              onClick: report("Endgame Training", onOpenEndgameTraining),
            },
          ],
        },
        {
          label: t("Workbench.Tactics", "Tactics"),
          items: [],
          small: [
            {
              label: t("Workbench.AttackTraining"),
              icon: IconSword,
              iconColor: "#b52828",
              onClick: report("Attack Training", () => onOpenTacticalTraining("attack")),
            },
            {
              label: t("Workbench.DefenceTraining"),
              icon: IconShield,
              iconColor: "#1f5da0",
              onClick: report("Defence Training", () => onOpenTacticalTraining("defence")),
            },
            {
              label: t("Workbench.CheckTraining"),
              icon: IconAlertTriangle,
              iconColor: "#b87a00",
              onClick: report("Check Training", () => onOpenTacticalTraining("check")),
            },
            {
              label: t("Workbench.StsTest", "STS Test"),
              icon: IconChartBar,
              iconColor: "#4a6178",
              onClick: report("STS Test", onOpenSts),
            },
            {
              label: t("Training.Mate15Title", "Mate 15 training"),
              icon: IconTrophy,
              iconColor: "#b57c16",
              onClick: report("Mate 15", onOpenMate15),
            },
          ],
        },
      ],
    },
    {
      id: "coach",
      label: t("Workbench.Coach"),
      groups: [
        {
          label: t("Workbench.Guidance"),
          items: [
            {
              label: t("Workbench.Hint"),
              icon: IconBulb,
              customIcon: FiHintBulb,
              onClick: () => dispatchCoachAction("hint"),
            },
            {
              label: t("Workbench.Suggestion"),
              icon: IconHelpCircle,
              iconColor: "#c03232",
              onClick: () => dispatchCoachAction("suggestion"),
            },
            {
              label: t("Workbench.ExplainMoves"),
              icon: IconInfoCircle,
              iconColor: "#1d68b0",
              active: explainMovesOpen,
              onClick: guardedToggle(
                isBoardTab,
                explainMovesOpen,
                t("Workbench.ExplainMoves"),
                () => setExplainMovesOpen((v) => !v),
              ),
            },
            {
              label: t("Workbench.AssistedCalculation"),
              icon: IconTargetArrow,
              iconColor: "#15803d",
              active: assistedCalcOpen,
              onClick: () => setAssistedCalcOpen(true),
            },
          ],
        },
        {
          label: t("Workbench.Overlays", "Overlays"),
          items: [
            {
              label: threat ? t("Workbench.HideThreat") : t("Workbench.Threat"),
              icon: IconAlertTriangle,
              iconColor: "#c82828",
              active: threat,
              onClick: () => {
                setThreat((v) => !v);
                setLastAction(!threat ? "Threat view on" : "Threat view off");
              },
            },
            {
              label: t("Coach.Threshold", {
                defaultValue: `Mistake: ${coachSettings.thresholdCp ?? 50} cp`,
                cp: coachSettings.thresholdCp ?? 50,
              }),
              icon: IconTargetArrow,
              iconColor: "#a85519",
              onClick: () => {
                const steps = [30, 50, 80, 100, 150, 200, 300];
                const current = coachSettings.thresholdCp ?? 50;
                const next = steps[(steps.indexOf(current) + 1) % steps.length] ?? 50;
                setCoachSettings((prev) => ({ ...prev, thresholdCp: next }));
                setLastAction(`Mistake: ${next} cp`);
              },
            },
          ],
          checks: [
            {
              label: t("Workbench.CoachIsWatching"),
              checked: coachSettings.enabled,
              onToggle: () => {
                setCoachSettings((prev) => ({ ...prev, enabled: !prev.enabled }));
                setLastAction(
                  coachSettings.enabled ? "Coach Is Watching off" : "Coach Is Watching on",
                );
              },
            },
            {
              label: t("Workbench.DynamicHints"),
              checked: coachSettings.dynamicHints,
              onToggle: () => {
                setCoachSettings((prev) => ({ ...prev, dynamicHints: !prev.dynamicHints }));
                setLastAction(
                  coachSettings.dynamicHints ? "Dynamic hints off" : "Dynamic hints on",
                );
              },
            },
            {
              label: t("Workbench.Spy"),
              checked: coachSettings.showSpy,
              onToggle: () => {
                setCoachSettings((prev) => ({ ...prev, showSpy: !prev.showSpy }));
                setLastAction(coachSettings.showSpy ? "Spy overlay off" : "Spy overlay on");
              },
            },
            {
              label: t("Workbench.OpeningHints"),
              checked: coachSettings.openingHints,
              onToggle: () => {
                setCoachSettings((prev) => ({ ...prev, openingHints: !prev.openingHints }));
                setLastAction(
                  coachSettings.openingHints ? "Opening hints off" : "Opening hints on",
                );
              },
            },
            {
              label: t("Workbench.ThreatenedSquares"),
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
              label: t("Workbench.ShowPlans"),
              checked: coachSettings.showPlans,
              onToggle: () => {
                setCoachSettings((prev) => ({ ...prev, showPlans: !prev.showPlans }));
                setLastAction(coachSettings.showPlans ? "Plans overlay off" : "Plans overlay on");
              },
            },
          ],
        },
        {
          label: t("Workbench.Repertoire"),
          items: [
            {
              label: t("Workbench.Practice"),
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
                    title: t("Workbench.OpenRepertoireFirst"),
                    message: t("Workbench.OpenRepertoireFirst.Desc"),
                    color: "blue",
                  });
                  navigate({ to: "/files" });
                  setLastAction("Opened Repertoires for Practice");
                }
              },
            },
            {
              label: t("Workbench.Repertoires"),
              icon: IconFiles,
              iconColor: "#2c7a7b",
              onClick: report("Files & Repertoires", () => navigate({ to: "/files" })),
            },
          ],
        },
        {
          label: t("Tutor.Title", "Tutor"),
          custom: (
            <Stack gap={2} px="xs" justify="center">
              <Text size="xs" fw={700}>
                {tutorGradeInfo.label} · {tutorSummary.points} {t("Tutor.PointsShort", "pts")}
              </Text>
              <Text size="xs" c="dimmed">
                {t("Tutor.HintBudget", {
                  count: tutorGradeInfo.hints,
                  defaultValue: "{{count}} hints per game",
                })}
              </Text>
              <Text size="xs" c="dimmed">
                {nextTutorRival
                  ? t("Tutor.NextOpponent", {
                      opponent: nextTutorRival.name ?? nextTutorRival.id,
                      defaultValue: "Next: {{opponent}}",
                    })
                  : t("Tutor.AllCleared", "All cleared")}
              </Text>
            </Stack>
          ),
          items: [
            {
              label: t("Workbench.PlayTutor", "Play Tutor"),
              icon: IconTrophy,
              customIcon: FiTrophy,
              onClick: report("Tutor", () => onOpenRatedGame(eloFlavour)),
            },
          ],
        },
      ],
    },
    {
      id: "analysis",
      label: t("Workbench.Analysis"),
      groups: [
        {
          label: t("Workbench.Analysis"),
          items: [
            {
              label: t("Workbench.DeepAnalysis"),
              icon: IconChartBar,
              onClick: () => setDeepAnalysisOpen(true),
            },
            {
              label: t("Workbench.AnalyzeDataset"),
              icon: IconDatabase,
              onClick: () => setDatasetAnalysisOpen(true),
            },
            {
              label: t("Workbench.FullAnalysis"),
              icon: IconFileText,
              customIcon: FiPlayCircle,
              onClick: report("Generate Report", () => {
                if (!activeTabId) return;
                setCurrentAnalysisTab("report");
                setReportModalOpen(true);
              }),
            },
            {
              label: t("Workbench.ExplainMoves"),
              icon: IconBulb,
              customIcon: FiHintBulb,
              active: explainMovesOpen,
              onClick: guardedToggle(
                isBoardTab,
                explainMovesOpen,
                t("Workbench.ExplainMoves"),
                () => setExplainMovesOpen((v) => !v),
              ),
            },
          ],
          small: [
            {
              label: t("Workbench.StartStopEngine"),
              icon: IconPlayerPlay,
              iconColor: "#217a36",
              active: hasLoadedEngines && allEnabled,
              onClick: toggleEnginesDirectly,
            },
            {
              label: t("Workbench.ThreatCheck"),
              icon: IconAlertTriangle,
              iconColor: "#c02b2b",
              active: threat,
              onClick: () => {
                setThreat((v) => !v);
                setLastAction(!threat ? "Threat check enabled" : "Threat check off");
              },
            },
            {
              label: t("Workbench.ToggleEngineArrows"),
              icon: IconEye,
              iconColor: "#1d64aa",
              active: evalOpen,
              onClick: toggleEval,
            },
          ],
        },
        {
          label: t("Workbench.OpeningsBook"),
          items: [
            {
              label: t("Workbench.OpeningsBook"),
              icon: IconBook,
              customIcon: FiOpeningsBook,
              onClick: () => {
                setCurrentDbTab("book");
                openDockTab("database", t("Workbench.OpeningsBook"))();
              },
            },
          ],
          small: [
            {
              label: t("Workbench.DatabaseManager"),
              icon: IconDatabase,
              iconColor: "#8c2626",
              onClick: report("Databases", () => navigate({ to: "/databases" })),
            },
            {
              label: t("Workbench.OpeningTraining"),
              icon: IconTargetArrow,
              iconColor: "#1d5d96",
              onClick: report("Opening Training", onOpenOpeningTraining),
            },
          ],
        },
        {
          label: t("Workbench.Output"),
          items: [],
          small: [
            {
              label: t("Workbench.CopyPGN"),
              icon: IconCopy,
              onClick: boardAction(t("Workbench.CopyPGN"), "ag-copy-pgn", "Done - Copy PGN"),
            },
            {
              label: t("Workbench.SavePGN"),
              icon: IconDeviceFloppy,
              onClick: boardAction(t("Workbench.SavePGN"), "ag-save-game", "Done - Save PGN"),
            },
            {
              label: t("Workbench.ManageEngines"),
              icon: IconCpu,
              onClick: report("Engines", () => navigate({ to: "/engines" })),
            },
          ],
        },
      ],
    },
    {
      id: "engine",
      label: t("Workbench.Engine"),
      groups: [
        {
          label: t("Workbench.Engines"),
          items: [
            {
              label: t("Workbench.EngineManager"),
              icon: IconCpu,
              customIcon: FiEngineChip,
              onClick: report("Engines", () => navigate({ to: "/engines" })),
            },
            {
              label: t("Workbench.GoStop"),
              icon: IconPlayerPause,
              customIcon: FiPlayCircle,
              active: hasLoadedEngines && allEnabled,
              onClick: toggleEnginesDirectly,
            },
            {
              label: t("Kibitzers.Title"),
              icon: IconCpu,
              customIcon: FiKibitzer,
              onClick: () => setKibitzersOpen(true),
            },
          ],
        },
        {
          label: t("Workbench.MatchesEvents"),
          items: [
            {
              label: t("Workbench.EngineMatch"),
              icon: IconSword,
              iconColor: "#8c3024",
              onClick: report("Engine Match", () => onOpenEngineEvent("match")),
            },
            {
              label: t("Workbench.Tournament"),
              icon: IconTrophy,
              customIcon: FiTrophy,
              onClick: report("Engine Tournament", () => onOpenEngineEvent("tournament")),
            },
          ],
        },
        {
          label: t("Workbench.LiveAnalysis"),
          items: [],
          small: [
            {
              label: t("Workbench.ToggleEngineArrows"),
              icon: IconEye,
              active: evalOpen,
              onClick: toggleEval,
            },
          ],
        },
        {
          label: t("Workbench.ToolsGroup", "Tools"),
          items: [],
          small: [
            {
              label: t("Workbench.EPDTestSuite"),
              icon: IconGauge,
              onClick: report("EPD Test Suite", onOpenTestSuite),
            },
          ],
        },
      ],
    },
    {
      id: "library",
      label: t("Workbench.Library"),
      groups: [
        {
          label: t("Workbench.Files"),
          items: [
            {
              label: t("Workbench.FilesBrowser"),
              icon: IconFiles,
              customIcon: FiOpenFolder,
              onClick: report("Files Browser", () => navigate({ to: "/files" })),
            },
            {
              label: t("Training.EndgameLibrary", "Endgame Library"),
              icon: IconBook,
              iconColor: "#7e3c9c",
              onClick: report("Endgame Library", onOpenEndgameLibrary),
            },
          ],
          small: [
            {
              label: t("Workbench.PuzzleCollections"),
              icon: IconPuzzle,
              onClick: report("Files Browser", () => navigate({ to: "/files" })),
            },
          ],
        },
        {
          label: t("Workbench.Databases"),
          items: [
            {
              label: t("Workbench.Databases"),
              icon: IconDatabase,
              customIcon: FiDatabase,
              onClick: report("Databases", () => navigate({ to: "/databases" })),
            },
            {
              label: t("Workbench.OpeningsBook"),
              icon: IconBook,
              customIcon: FiOpeningsBook,
              onClick: () => {
                setCurrentDbTab("book");
                openDockTab("database", t("Workbench.OpeningsBook"))();
              },
            },
          ],
          small: [
            {
              label: t("Workbench.BoardWorkspace"),
              icon: IconChess,
              onClick: () => navigate({ to: "/" }),
            },
            {
              label: t("Workbench.EditGameData"),
              icon: IconInfoCircle,
              onClick: openDockTab("info", t("Workbench.GameInfo")),
            },
          ],
        },
      ],
    },
    {
      id: "users",
      label: t("Workbench.Users"),
      groups: [
        {
          label: t("Workbench.Accounts"),
          items: [
            {
              label: t("Workbench.UserAccounts"),
              icon: IconUser,
              iconColor: "#1d5d96",
              onClick: report("User Accounts", () => navigate({ to: "/accounts" })),
            },
          ],
        },
        {
          label: t("Workbench.Preferences"),
          items: [
            {
              label: t("Workbench.Settings"),
              icon: IconSettings,
              iconColor: "#2e4d6b",
              onClick: report("Settings", () => navigate({ to: "/settings" })),
            },
            {
              label: t("Workbench.About"),
              icon: IconInfoCircle,
              iconColor: "#1b5e9c",
              onClick: onAbout,
            },
          ],
        },
      ],
    },
    {
      id: "view",
      label: t("Common.View"),
      groups: [
        {
          label: t("Workbench.Panes"),
          items: [],
          checks: [
            {
              label: t("Workbench.Clocks"),
              checked: showClockDock,
              onToggle: guardedToggle(hasDocks, showClockDock, t("Workbench.Clocks"), () =>
                setShowClockDock((v) => !v),
              ),
            },
            {
              label: t("Workbench.GameSetupNotation"),
              checked: showGameSetupDock,
              onToggle: guardedToggle(
                hasDocks,
                showGameSetupDock,
                t("Workbench.GameSetupNotation"),
                () => setShowGameSetupDock((v) => !v),
              ),
            },
            {
              label: t("Workbench.MovesControls"),
              checked: showMoveControlsDock,
              onToggle: guardedToggle(
                hasDocks,
                showMoveControlsDock,
                t("Workbench.MovesControls"),
                () => setShowMoveControlsDock((v) => !v),
              ),
            },
            {
              label: t("Workbench.MaterialBalance"),
              checked: showMaterial,
              onToggle: guardedToggle(hasDocks, showMaterial, t("Workbench.MaterialBalance"), () =>
                setShowMaterial((v) => !v),
              ),
            },
            {
              label: t("Workbench.EvaluationChart"),
              checked: showEvalPanel,
              onToggle: guardedToggle(
                hasDocks && currentTabType !== "new",
                showEvalPanel,
                t("Workbench.EvaluationChart"),
                () => setShowEvalPanel((v) => !v),
              ),
            },
            {
              label: showEvalBar ? t("Workbench.HideEvalBar") : t("Workbench.ShowEvalBar"),
              checked: showEvalBar,
              onToggle: guardedToggle(
                hasDocks && currentTabType !== "new",
                showEvalBar,
                t("Workbench.ShowEvalBar"),
                () => setShowEvalBar((v) => !v),
              ),
            },
            {
              label: t("Workbench.AutoFlipBoard"),
              checked: flipBoardAfterMove,
              onToggle: () => setFlipBoardAfterMove((v) => !v),
            },
            {
              label: t("Workbench.StatusBar"),
              checked: showStatusBar,
              onToggle: () => setShowStatusBar((v) => !v),
            },
            {
              label: t("Workbench.AnalysisBoard"),
              checked: analysisBoardOpen,
              onToggle: guardedToggle(
                isBoardTab,
                analysisBoardOpen,
                t("Workbench.AnalysisBoard"),
                () => setAnalysisBoardOpen((v) => !v),
              ),
            },
          ],
        },
        {
          label: t("Workbench.DefaultLayout"),
          items: [
            {
              label: t("Workbench.StandardLayout"),
              icon: IconLayoutSidebar,
              iconColor: "#1b5e9c",
              onClick: () => {
                setShowStatusBar(true);
                if (!hasDocks) {
                  notifyUnavailable(t("Workbench.StandardLayout"));
                  return;
                }
                setShowClockDock(true);
                setShowGameSetupDock(true);
                setShowMoveControlsDock(true);
                setLastAction("Restored standard layout");
              },
            },
            {
              label: t("Workbench.RestoreFontSize"),
              icon: IconTypography,
              iconColor: "#2c7a7b",
              onClick: () => {
                setFontSize(100);
                setLastAction("Font size reset to 100%");
              },
            },
            {
              label: t("Workbench.FullScreen"),
              icon: IconMaximize,
              iconColor: "#224d78",
              onClick: report("Full Screen", onToggleFullscreen),
            },
          ],
        },
        {
          label: t("Workbench.Style"),
          items: [
            {
              label: colorScheme === "dark" ? t("Workbench.LightTheme") : t("Workbench.DarkTheme"),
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
              <ThemePresetPickerButton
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
    <section className={classes.ribbon} aria-label={t("Workbench.Ribbon")}>
      <TabTargetPrompt request={tabTarget} onClose={() => setTabTarget(null)} />
      <OpenInTabConfirm
        opened={newTraining !== null}
        target={newTraining?.title ?? ""}
        onCancel={() => setNewTraining(null)}
        onOpen={openNewTrainingTab}
      />
      <TrainingSetupModal kind={trainingSetup} onClose={() => setTrainingSetup(null)} />
      <AccentColorSync />
      <div className={classes.ribbonTabs} role="tablist" aria-label={t("Workbench.Ribbon")}>
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            id={`ribbon-tab-${tab.id}`}
            aria-selected={tab.id === selected.id}
            aria-controls={`ribbon-panel-${tab.id}`}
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
            <button type="button" className={classes.ribbonStyleBtn} title={t("Common.OpenTabs")}>
              {t("Workbench.TabsCount", { count: openTabs.length })} <IconChevronDown size={11} />
            </button>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Label>{t("Workbench.OpenTabsCount", { count: openTabs.length })}</Menu.Label>
            {openTabs.map((tab) => {
              const isActive = tab.value === activeTabId;
              const TabIcon =
                tab.type === "play"
                  ? IconChess
                  : tab.type === "puzzles"
                    ? IconPuzzle
                    : tab.type === "gm"
                      ? IconTrophy
                      : tab.type === "vision"
                        ? IconEye
                        : tab.type === "path"
                          ? IconRoute
                          : tab.type === "campaign"
                            ? IconWorld
                            : IconZoomCheck;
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
                    <TabIcon size={13} style={{ flex: "none", opacity: isActive ? 1 : 0.7 }} />
                    <span style={{ overflow: "hidden", textOverflow: "ellipsis" }}>{tab.name}</span>
                  </button>
                  <button
                    type="button"
                    className={classes.tabRowClose}
                    aria-label={t("Common.CloseTab", { name: tab.name })}
                    title={t("Common.CloseTab", { name: tab.name })}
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
              {t("Workbench.NewAnalysisTab")}
            </Menu.Item>
            <Menu.Item
              closeMenuOnClick
              leftSection={<IconChess size={14} />}
              onClick={report("New Game", onNewGame)}
            >
              {t("Workbench.NewGameTab")}
            </Menu.Item>
            <Menu.Divider />
            <Menu.Item
              closeMenuOnClick
              leftSection={<IconX size={14} />}
              disabled={!activeTabId}
              onClick={() => activeTabId && handleCloseTab(activeTabId)}
            >
              {t("Workbench.CloseActiveTab")}
            </Menu.Item>
            <Menu.Item
              closeMenuOnClick
              leftSection={<IconX size={14} />}
              disabled={openTabs.length <= 1}
              onClick={handleCloseOtherTabs}
            >
              {t("Workbench.CloseOtherTabs")}
            </Menu.Item>
          </Menu.Dropdown>
        </Menu>
        <Menu position="bottom-end" width={190} shadow="md" offset={2}>
          <Menu.Target>
            <button type="button" className={classes.ribbonStyleBtn}>
              {t("Workbench.Style")} <IconChevronDown size={11} />
            </button>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Label>{t("Workbench.WorkbenchStyle")}</Menu.Label>
            <MenuCheckItem
              checked={colorScheme === "light"}
              onClick={() => setColorScheme("light")}
            >
              {t("Workbench.LightTheme")}
            </MenuCheckItem>
            <MenuCheckItem checked={colorScheme === "dark"} onClick={() => setColorScheme("dark")}>
              {t("Workbench.DarkTheme")}
            </MenuCheckItem>
            <Menu.Divider />
            <MenuCheckItem checked={!collapsed} onClick={() => setCollapsed((v) => !v)}>
              {t("Workbench.ShowRibbon")}
            </MenuCheckItem>
            <MenuCheckItem checked={showStatusBar} onClick={() => setShowStatusBar((v) => !v)}>
              {t("Workbench.StatusBar")}
            </MenuCheckItem>
          </Menu.Dropdown>
        </Menu>
        <button
          type="button"
          className={classes.ribbonHelpBtn}
          title={t("Menu.Application.About")}
          aria-label={t("Menu.Application.About")}
          onClick={onAbout}
        >
          ?
        </button>
        <button
          type="button"
          className={classes.ribbonCollapse}
          title={
            collapsed ? t("Workbench.ExpandRibbonShortcut") : t("Workbench.CollapseRibbonShortcut")
          }
          aria-label={collapsed ? t("Workbench.ExpandRibbon") : t("Workbench.CollapseRibbon")}
          onClick={() => setCollapsed((v) => !v)}
        >
          <svg viewBox="0 0 12 12" aria-hidden="true">
            <path d={collapsed ? "M2 4l4 4 4-4" : "M2 8l4-4 4 4"} />
          </svg>
        </button>
      </div>
      {!collapsed && (
        <div
          className={classes.ribbonPanel}
          role="tabpanel"
          id={`ribbon-panel-${selected.id}`}
          aria-labelledby={`ribbon-tab-${selected.id}`}
        >
          {selected.groups.map((group) => (
            <RibbonGroupView key={group.label} group={group} />
          ))}
        </div>
      )}
      <Modal
        opened={kibitzersOpen}
        onClose={() => setKibitzersOpen(false)}
        title={t("Kibitzers.Title")}
        size="xl"
        centered
      >
        <ScrollArea.Autosize mah="70vh">
          <DefaultKibitzerSettings />
        </ScrollArea.Autosize>
      </Modal>
    </section>
  );
}

function StatusBar() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [tabs] = useAtom(tabsAtom);
  const [activeId, setActiveTabId] = useAtom(activeTabAtom);
  const { closeTab } = useTabClose();
  const engines = useAtomValue(enginesAtom);
  const lastAction = useAtomValue(lastActionAtom);
  const coachMessage = useAtomValue(coachMessageAtom);
  const opening = useAtomValue(workbenchOpeningAtom);
  const timeControl = useAtomValue(workbenchTimeControlAtom);
  const score = useAtomValue(workbenchScoreAtom);
  const loaded = engines?.filter((engine) => engine.loaded).length ?? 0;

  return (
    <footer className={classes.statusBar}>
      <div className={classes.statusMessages} role="status" aria-live="polite">
        {opening && <div className={classes.statusItem}>{opening}</div>}
        <div className={classes.statusItem}>{lastAction}</div>
        {coachMessage && <div className={classes.statusItem}>{coachMessage}</div>}
      </div>
      <div className={classes.statusTabs} role="group" aria-label={t("Common.OpenTabs")}>
        {tabs.map((tab) => {
          const isActive = tab.value === activeId;
          const dirty = tabHasUnsavedChanges(tab);
          return (
            <div
              key={tab.value}
              className={`${classes.statusTab} ${isActive ? classes.statusTabActive : ""}`}
            >
              <button
                type="button"
                aria-current={isActive ? "page" : undefined}
                aria-label={dirty ? `${tab.name} - ${t("Tab.UnsavedChanges")}` : undefined}
                title={dirty ? `${tab.name} - ${t("Tab.UnsavedChanges")}` : tab.name}
                className={classes.statusTabButton}
                onClick={() => {
                  setActiveTabId(tab.value);
                  navigate({ to: "/" });
                }}
              >
                {tab.name}
                {dirty && (
                  <span className={classes.statusTabDirty} aria-hidden="true">
                    •
                  </span>
                )}
              </button>
              <button
                type="button"
                className={classes.statusTabClose}
                aria-label={t("Common.CloseTab", { name: tab.name })}
                title={t("Common.CloseTab", { name: tab.name })}
                onClick={() => closeTab(tab.value)}
              >
                <IconX size={12} stroke={2} />
              </button>
            </div>
          );
        })}
      </div>
      <div className={classes.statusSpacer} />
      {score && <div className={classes.statusItem}>{t("Workbench.Eval", { score })}</div>}
      <div className={classes.statusItem}>{timeControl || t("Workbench.FreeAnalysis")}</div>
      <div className={classes.statusItem}>
        {loaded > 0 ? t("Workbench.EnginesLoaded", { count: loaded }) : t("Workbench.EnginesIdle")}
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
  const { t } = useTranslation();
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
  const [deepAnalysisOpen, setDeepAnalysisOpen] = useAtom(deepAnalysisOpenAtom);
  const deepAnalysisTarget = useAtomValue(deepAnalysisTargetAtom);
  const deepAnalysisRunning = useAtomValue(deepAnalysisRunningAtom);
  const datasetAnalysisRunning = useAtomValue(datasetAnalysisRunningAtom);
  const setDeepAnalysisQuitRequest = useSetAtom(deepAnalysisQuitRequestAtom);
  const setDatasetAnalysisQuitRequest = useSetAtom(datasetAnalysisQuitRequestAtom);
  const setDatasetAnalysisOpen = useSetAtom(datasetAnalysisOpenAtom);
  const setActiveTab = setActiveTabId;
  const setEnableAll = useSetAtom(enableAllAtom);
  const showStatusBar = useAtomValue(showStatusBarAtom);
  const [minimizedPath, setMinimizedPath] = useState<string | null>(null);
  const [isPopupMaximized, setIsPopupMaximized] = useState(false);
  const pagePaneRef = useRef<HTMLElement | null>(null);
  const isPopupMinimized = !isBoardRoute && minimizedPath === pathname;

  // The page pane floats over the board. The ribbon, title bar and status bar
  // stay usable while it is open, so it is a dialog, not a modal: move focus in
  // on open and restore it on close.
  useEffect(() => {
    if (isBoardRoute || isPopupMinimized) return;
    const pane = pagePaneRef.current;
    if (!pane) return;
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    pane
      .querySelector<HTMLElement>(
        'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
      )
      ?.focus();
    return () => previous?.focus();
  }, [isBoardRoute, isPopupMinimized]);

  const newTab = useCallback(
    async (type: "analysis" | "play", name: string) => {
      await createTab({ tab: { name, type }, setTabs, setActiveTab });
      navigate({ to: "/" });
    },
    [navigate, setActiveTab, setTabs],
  );

  /** Training runs in its own tab; popups only explain it. */
  const openTrainingTab = useCallback(
    async (type: "sts" | "mate15" | "tactics", name: string, config?: Record<string, string>) => {
      const id = genID();
      if (config) {
        sessionStorage.setItem(`training-tab-config:${id}`, JSON.stringify(config));
      }
      await createTab({ id, tab: { name, type }, setTabs, setActiveTab });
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
  const [assistedCalcOpen, setAssistedCalcOpen] = useAtom(assistedCalcOpenAtom);
  const calculationContext = useAtomValue(calculationContextAtom);
  const competitionMode = useAtomValue(competitionModeAtom);
  const [ratedGameOpen, setRatedGameOpen] = useState(false);
  const [eloPlayOpen, setEloPlayOpen] = useState(false);
  const [ratedFlavour, setRatedFlavour] = useState<EloFlavour | "none">("none");
  const [endgameTrainingOpen, setEndgameTrainingOpen] = useState(false);
  const [tacticsIntroOpen, setTacticsIntroOpen] = useState(false);
  const [stsIntroOpen, setStsIntroOpen] = useState(false);
  const [endgameLibraryOpen, setEndgameLibraryOpen] = useState(false);
  const [mate15IntroOpen, setMate15IntroOpen] = useState(false);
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
  const tournamentRun = useAtomValue(engineTournamentRunAtom);
  const tournamentEngines = useAtomValue(enginesAtom);
  const [selectedTimeMode, setSelectedTimeMode] = useState<
    "analysis" | "blitz" | "long" | "custom"
  >("analysis");
  const setPendingGameStart = useSetAtom(pendingGameStartAtom);
  const startTournament = useCallback(
    (plan: TournamentPlan, dirPath: string | null = null) => {
      const tabId = crypto.randomUUID();
      const gameId = `${tabId}-tournament-1`;
      const run = createTournamentRun(plan, tabId, gameId, crypto.randomUUID(), dirPath);
      const firstGame = getCurrentTournamentGame(run);
      if (!firstGame) {
        throw new Error("The tournament schedule has no playable first game.");
      }

      const humans = new Set(run.plan.humanPlayers ?? []);
      const makePlayer = (name: string, minutes: number): OpponentSettings => {
        const timeControl = {
          seconds: minutes * 60_000,
          increment: firstGame.rule.increment * 1_000,
        };
        if (humans.has(name)) {
          return { type: "human", name, timeControl, timeUnit: "m", incrementUnit: "s" };
        }
        const engine = tournamentEngines?.find(
          (item) => item.type === "local" && item.name === name,
        );
        if (!engine || engine.type !== "local") {
          throw new Error(`Engine ${name} is no longer available.`);
        }
        return {
          type: "engine",
          engine,
          go: { t: "Time", c: minutes * 60_000 },
          timeControl,
          timeUnit: "m",
          incrementUnit: "s",
        };
      };

      const players = {
        white: makePlayer(firstGame.pairing.white, firstGame.rule.whiteMinutes),
        black: makePlayer(firstGame.pairing.black, firstGame.rule.blackMinutes),
      };
      setTournamentRun(run);
      setPendingGameStart({
        id: Date.now() + Math.random(),
        tab: tabId,
        gameId,
        initialFen: firstGame.initialFen,
        variant:
          firstGame.rule.variant === "standard"
            ? undefined
            : headerName(variantInfo(firstGame.rule.variant)),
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
  const positionSetupActive = useAtomValue(positionSetupActiveAtom);
  const activeTimeMode: "analysis" | "blitz" | "long" | "custom" | "position" = positionSetupActive
    ? "position"
    : currentTabType === "play"
      ? selectedTimeMode === "analysis"
        ? "analysis"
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
      // Leaving the game mode: abort its loop and release the tab's engine
      // processes before Infinite Analysis starts a fresh search.
      void commands
        .abortGame(`${current.value}-game`)
        .then(() => commands.killEngines(current.value))
        .catch(() => {})
        .finally(() => setEnableAll(true));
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
        setSelectedTimeMode(mode);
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
    openGameSetup(null, "standard");
  }, [openGameSetup]);

  const PAGE_TABS: { path: string; label: string }[] = [
    { path: "/accounts", label: t("Workbench.Accounts") },
    { path: "/databases", label: t("SideBar.Databases") },
    { path: "/files", label: t("SideBar.Files") },
    { path: "/engines", label: t("SideBar.Engines") },
    { path: "/settings", label: t("SideBar.Settings") },
  ];
  const activePageTitle =
    PAGE_TABS.find((p) => pathname.startsWith(p.path))?.label ?? t("Workbench.Panel");

  const [quitOpen, setQuitOpen] = useState(false);
  // Set while a quit waits on an analysis' own stop confirmation.
  const [pendingQuit, setPendingQuit] = useState(false);
  const runningReportIds = useAtomValue(runningReportIdsAtom);
  const dirtyTabCount = tabs.filter((tab) => tabHasUnsavedChanges(tab)).length;
  const hasLiveGame = tournamentRun !== null || tabs.some((tab) => tab.type === "play");
  const hasRunningReports = runningReportIds.length > 0;

  // Returns true when something must be resolved before quitting. A running
  // analysis gets its own cancel confirmation first; everything else shares
  // the quit dialog.
  const guardQuit = useCallback((): boolean => {
    if (deepAnalysisRunning) {
      setQuitOpen(false);
      setPendingQuit(true);
      setDeepAnalysisOpen(true);
      setDeepAnalysisQuitRequest((n) => n + 1);
      return true;
    }
    if (datasetAnalysisRunning) {
      setQuitOpen(false);
      setPendingQuit(true);
      setDatasetAnalysisOpen(true);
      setDatasetAnalysisQuitRequest((n) => n + 1);
      return true;
    }
    if (dirtyTabCount > 0 || hasLiveGame || hasRunningReports) {
      setQuitOpen(true);
      return true;
    }
    return false;
  }, [
    datasetAnalysisRunning,
    deepAnalysisRunning,
    dirtyTabCount,
    hasLiveGame,
    hasRunningReports,
    setDatasetAnalysisOpen,
    setDatasetAnalysisQuitRequest,
    setDeepAnalysisOpen,
    setDeepAnalysisQuitRequest,
  ]);

  const requestQuit = useCallback(() => {
    if (!guardQuit() && IS_TAURI) void exit(0);
  }, [guardQuit]);

  // Continue a quit once the analysis it was waiting on has stopped.
  useEffect(() => {
    if (!pendingQuit || deepAnalysisRunning || datasetAnalysisRunning) return;
    setPendingQuit(false);
    requestQuit();
  }, [pendingQuit, deepAnalysisRunning, datasetAnalysisRunning, requestQuit]);

  // The window close button and the Exit menu both go through this guard, so
  // quitting is as careful as closing a single dirty tab.
  useEffect(() => {
    if (!IS_TAURI) return;
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void getCurrentWindow()
      .onCloseRequested((event) => {
        if (!guardQuit()) return;
        event.preventDefault();
      })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [guardQuit]);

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
          onQuit={requestQuit}
        />
      )}
      {!fullscreenBoardMode &&
        (competitionMode ? (
          <CompetitionRibbon />
        ) : (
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
              setTacticsIntroOpen(true);
            }}
            onOpenSts={() => setStsIntroOpen(true)}
            onOpenEndgameLibrary={() => setEndgameLibraryOpen(true)}
            onOpenMate15={() => setMate15IntroOpen(true)}
            onOpenThemeBlitz={() => setThemeBlitzOpen(true)}
            onOpenTrainingLevels={(mode) => {
              setLevelsMode(mode);
              setLevelsOpen(true);
            }}
            onOpenCalculationTraining={() => setCalcTrainingOpen(true)}
            onOpenRatedGame={(flavour) => {
              if (flavour) {
                setRatedFlavour(flavour);
                setEloPlayOpen(true);
              } else {
                setRatedGameOpen(true);
              }
            }}
            onOpenEngineEvent={(mode) => {
              setEngineEventMode(mode);
              setEngineEventOpen(true);
            }}
            onOpenTestSuite={() => setTestSuiteOpen(true)}
            activeTimeMode={activeTimeMode}
          />
        ))}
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
              <strong>{t("Workbench.OpeningTraining")}:</strong>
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
                (
                {openingTrainingSession.userSide === "black"
                  ? t("Common.Black")
                  : t("Common.White")}
                {openingTrainingSession.learnMoves
                  ? ` • ${Math.min(openingTrainingSession.step, openingTrainingSession.sans.length)}/${openingTrainingSession.sans.length}`
                  : ""}
                {openingTrainingSession.changeSides ? ` • ${t("Workbench.AutoSwitch")}` : ""})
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
                  {t("Workbench.NextMoveLabel", { move: openingTrainingSession.revealedMove })}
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
                  {t("Workbench.LineLabel", { line: openingTrainingSession.pgn })}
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
                {openingTrainingSession.hintVisible
                  ? t("Workbench.HideLine")
                  : t("Workbench.ShowLine")}
              </button>
              <button
                type="button"
                aria-label={t("Workbench.TurnOffOpeningTraining")}
                title={t("Workbench.TurnOffOpeningTraining")}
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
                {t("Workbench.SwitchOff")}
              </button>
            </div>
          </div>
        )}
      <div className={classes.workspace} data-page-open={!isBoardRoute || undefined}>
        {/* The board workspace stays mounted across routes so play state and engines survive page navigation. */}
        <div className={classes.boardPane} inert={!isBoardRoute && !isPopupMinimized}>
          <BoardsPage />
        </div>
        {!isBoardRoute && (
          <>
            {!isPopupMinimized && <div className={classes.pageBackdrop} aria-hidden="true" />}
            <main
              ref={pagePaneRef}
              className={classes.pagePane}
              role="dialog"
              aria-label={activePageTitle}
              data-minimized={isPopupMinimized || undefined}
              data-maximized={isPopupMaximized || undefined}
            >
              <header className={classes.pagePaneHeader}>
                <nav className={classes.pagePaneNav} aria-label={t("Workbench.PanelSwitcher")}>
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
                    title={t("Workbench.MinimizeWindow")}
                    aria-label={t("Workbench.MinimizeWindow")}
                    onClick={() => setMinimizedPath(pathname)}
                  >
                    <IconMinus size={14} />
                  </button>
                  <button
                    type="button"
                    className={classes.pageWinBtn}
                    title={
                      isPopupMaximized ? t("Workbench.RestoreSize") : t("Workbench.MaximizeWindow")
                    }
                    aria-label={
                      isPopupMaximized ? t("Workbench.RestoreSize") : t("Workbench.MaximizeWindow")
                    }
                    onClick={() => setIsPopupMaximized((v) => !v)}
                  >
                    {isPopupMaximized ? <IconMinimize size={14} /> : <IconMaximize size={14} />}
                  </button>
                  <button
                    type="button"
                    className={`${classes.pageWinBtn} ${classes.pageWinClose}`}
                    title={t("Workbench.CloseWindowShortcut")}
                    aria-label={t("Workbench.CloseWindow")}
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
                  title={t("Workbench.RestorePage", { name: activePageTitle })}
                  onClick={() => setMinimizedPath(null)}
                >
                  <IconMaximize size={13} />
                  <span>{activePageTitle}</span>
                </button>
                <button
                  type="button"
                  className={classes.pageMinimizedClose}
                  title={t("Common.CloseTab", { name: activePageTitle })}
                  aria-label={t("Common.CloseTab", { name: activePageTitle })}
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
      <Modal
        opened={quitOpen}
        onClose={() => setQuitOpen(false)}
        title={t("Menu.Application.Quit")}
        withCloseButton={false}
        centered
      >
        <Stack gap="md">
          <Text>{t("Quit.ConfirmMessage")}</Text>
          {hasRunningReports && (
            <Text size="sm" c="dimmed">
              {runningReportIds.length} report(s) still running. Quitting will stop them.
            </Text>
          )}
          <Group justify="flex-end">
            <Button variant="default" onClick={() => setQuitOpen(false)}>
              {t("Common.Cancel")}
            </Button>
            <Button
              color="red"
              onClick={() => {
                setQuitOpen(false);
                if (!IS_TAURI) return;
                void (async () => {
                  const store = getDefaultStore();
                  const reportIds = store.get(runningReportIdsAtom);
                  await Promise.allSettled(reportIds.map((id) => commands.cancelAnalysis(id)));
                  const allTabs = store.get(tabsAtom);
                  if (tournamentRun?.activeGameId) {
                    await commands.abortGame(tournamentRun.activeGameId).catch(() => {});
                  }
                  await Promise.allSettled(allTabs.map((tab) => commands.killEngines(tab.value)));
                  await exit(0);
                })();
              }}
            >
              {t("Quit.QuitWithoutSaving")}
            </Button>
          </Group>
        </Stack>
      </Modal>
      <DeepAnalysisModal
        opened={deepAnalysisOpen}
        onClose={() => setDeepAnalysisOpen(false)}
        target={deepAnalysisTarget}
        onQuitCancel={() => setPendingQuit(false)}
      />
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
        onStartMate={async (kind, config) => {
          const id = genID();
          const name =
            kind === "mateCourse"
              ? `${t("Training.MateCourse", "Mate course")} ${config.levelId} · ${t("Training.BlockLabel", { index: (config.blockIndex ?? 0) + 1 })}`
              : `${t("Training.MateIn1Half", "Mate in 1½")} · ${(config.levelIndex ?? 0) + 1}`;
          sessionStorage.setItem(`training-tab-config:${id}`, JSON.stringify(config));
          await createTab({ id, tab: { name, type: kind }, setTabs, setActiveTab });
          setEndgameTrainingOpen(false);
          navigate({ to: "/" });
        }}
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
      <TrainingIntroModal
        opened={tacticsIntroOpen}
        title={t("Training.TacticalTraining")}
        description={t(
          "Training.TacticsIntro",
          "Play real tactical positions from the bundled Lucas Chess collections. Choose a collection, find the winning line and the opponent answers automatically.",
        )}
        onStart={() =>
          void openTrainingTab("tactics", t("Training.TacticalTraining"), { mode: tacticalMode })
        }
        onClose={() => setTacticsIntroOpen(false)}
      />
      <TrainingIntroModal
        opened={stsIntroOpen}
        title={t("Training.StsTraining", "STS Training")}
        description={t(
          "Training.StsIntro",
          "The Strategic Test Suite: 15 themes with 100 positions each. Find the best move; the STS points of your move (0-10) are your score.",
        )}
        onStart={() => void openTrainingTab("sts", t("Training.StsTraining", "STS Training"))}
        onClose={() => setStsIntroOpen(false)}
      />
      <TrainingIntroModal
        opened={mate15IntroOpen}
        title={t("Training.Mate15Title", "Mate 15 training")}
        description={t(
          "Training.Mate15Intro",
          "Find the mating move within 15 seconds. The defence is played for you, then you deliver mate.",
        )}
        onStart={() =>
          void openTrainingTab("mate15", t("Training.Mate15Title", "Mate 15 training"))
        }
        onClose={() => setMate15IntroOpen(false)}
      />
      <EndgameLibraryModal
        opened={endgameLibraryOpen}
        onClose={() => setEndgameLibraryOpen(false)}
        onStart={async (entry, changeSides) => {
          const id = genID();
          const tree = defaultTree(entry.fen);
          tree.headers = {
            ...tree.headers,
            event: `Endgame Library: ${entry.title}`,
            orientation: changeSides ? "black" : "white",
          };
          sessionStorage.setItem(id, JSON.stringify({ version: 0, state: tree }));
          await createTab({
            id,
            tab: { name: entry.title, type: "play" },
            setTabs,
            setActiveTab,
          });
          setStatusAction(`Endgame Library: ${entry.title}`);
          navigate({ to: "/" });
        }}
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
        onOpenRatedGame={() => setRatedGameOpen(true)}
        onOpenTactics={() => {
          setTacticalMode("attack");
          setTacticsIntroOpen(true);
        }}
        onOpenEndgames={() => setEndgameTrainingOpen(true)}
        onOpenOpenings={() => setOpeningTrainingOpen(true)}
        onOpenThemeBlitz={() => setThemeBlitzOpen(true)}
        onOpenTestSuite={() => setTestSuiteOpen(true)}
        onOpenCalculation={() => setCalcTrainingOpen(true)}
        onStart={async ({ label, oddsFen, side, opponentType, engine, elo }) => {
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
            const supportsElo = baseOptions.some((o) => o.name === "UCI_Elo");
            const level = strengthLevelFor(elo, { supportsElo });
            const { options: engineSettings, go } = strengthSetupFor(level, baseOptions);
            const humanPlayer = {
              type: "human" as const,
              name: "You",
            };
            const enginePlayer = {
              type: "engine" as const,
              engine,
              go,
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
        onStartMatch={async ({ white, black, label }) => {
          setTournamentRun(null);
          const id = genID();
          await createTab({
            id,
            tab: { name: label, type: "play" },
            setTabs,
            setActiveTab,
          });
          setPendingGameStart({
            id: Date.now() + Math.random(),
            tab: id,
            players: { white, black },
          });
          setStatusAction(`Started Engine Match: ${label}`);
          navigate({ to: "/" });
        }}
        onStartTournament={startTournament}
      />
      <TestSuiteModal opened={testSuiteOpen} onClose={() => setTestSuiteOpen(false)} />
      <DatasetAnalysisModal onQuitCancel={() => setPendingQuit(false)} />
      <CalculationTrainingWindow
        opened={calcTrainingOpen}
        initialFen={calculationContext.fen}
        variant={calculationContext.variant}
        onClose={() => setCalcTrainingOpen(false)}
      />
      <AssistedCalculationWindow
        opened={assistedCalcOpen}
        fen={calculationContext.fen}
        variant={calculationContext.variant}
        onClose={() => setAssistedCalcOpen(false)}
      />
      <RatedGameWindow opened={ratedGameOpen} onClose={() => setRatedGameOpen(false)} />
      <EloPlayWindow
        opened={eloPlayOpen}
        initialFlavour={ratedFlavour}
        onClose={() => setEloPlayOpen(false)}
      />
    </div>
  );
}

export default Workbench;
