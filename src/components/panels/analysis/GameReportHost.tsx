import { ActionIcon, Button, Group, Paper, Portal, Progress, Text } from "@mantine/core";
import { IconFocusCentered, IconMinus, IconX } from "@tabler/icons-react";
import { getDefaultStore, useAtom, useAtomValue, useSetAtom } from "jotai";
import {
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from "react";
import { useTranslation } from "react-i18next";
import Draggable from "react-draggable";
import { useStore } from "zustand";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { useStackedCard } from "@/hooks/useStackedCard";
import { currentReportModalOpenAtom } from "@/state/atoms";
import { reportLinesFamily, reportMinimizedFamily, reportOpenFamily } from "@/state/report";
import { fullscreenBoardModeAtom } from "@/state/workbench";
import type { AnnotatedLine } from "@/utils/annotatedPgn";
import { getMainLine } from "@/utils/chess";
import GameReport from "./GameReport";
import classes from "./GameReport.module.css";
import ReportModal from "./ReportModal";

const GEOMETRY_KEY = "wb-game-report-window";

interface ReportGeometry {
  x: number;
  y: number;
  width: number;
  height: number;
}

function clampGeometry(geometry: ReportGeometry): ReportGeometry {
  const viewportWidth = typeof window === "undefined" ? 1280 : window.innerWidth;
  const viewportHeight = typeof window === "undefined" ? 800 : window.innerHeight;
  const width = Math.max(520, Math.min(geometry.width, Math.max(520, viewportWidth - 24)));
  const height = Math.max(420, Math.min(geometry.height, Math.max(420, viewportHeight - 48)));
  const x = Math.max(0, Math.min(geometry.x, Math.max(0, viewportWidth - width)));
  const y = Math.max(0, Math.min(geometry.y, Math.max(0, viewportHeight - 48)));
  return { x, y, width, height };
}

function defaultGeometry(): ReportGeometry {
  const viewportWidth = typeof window === "undefined" ? 1280 : window.innerWidth;
  const viewportHeight = typeof window === "undefined" ? 800 : window.innerHeight;
  const width = Math.min(920, Math.max(600, viewportWidth - 120));
  const height = Math.min(720, Math.max(480, viewportHeight - 120));
  return clampGeometry({
    x: Math.max(24, viewportWidth - width - 36),
    y: 72,
    width,
    height,
  });
}

function readGeometry(): ReportGeometry {
  try {
    const raw = localStorage.getItem(GEOMETRY_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<ReportGeometry>;
      if (
        typeof parsed.x === "number" &&
        typeof parsed.y === "number" &&
        typeof parsed.width === "number" &&
        typeof parsed.height === "number" &&
        [parsed.x, parsed.y, parsed.width, parsed.height].every(Number.isFinite)
      ) {
        return clampGeometry(parsed as ReportGeometry);
      }
    }
  } catch {
    // Ignore invalid stored geometry and use the default.
  }
  return defaultGeometry();
}

function persistGeometry(geometry: ReportGeometry) {
  try {
    localStorage.setItem(GEOMETRY_KEY, JSON.stringify(geometry));
  } catch {
    // Storage can be unavailable; geometry still works for this session.
  }
}

/**
 * Owns the single report settings modal, the floating report window and its
 * minimized restore bar for one board tab.
 */
function GameReportHost({ tab }: { tab: string }) {
  const { t } = useTranslation();
  const store = useContext(TreeStateContext)!;
  const root = useStore(store, (s) => s.root);
  const variant = useStore(store, (s) => s.headers.variant);
  const inProgress = useStore(store, (s) => s.report.inProgress);
  const setInProgress = useStore(store, (s) => s.setReportInProgress);
  const mainLine = useMemo(() => getMainLine(root, variant), [root, variant]);

  const [reportingMode, setReportingMode] = useAtom(currentReportModalOpenAtom);
  const reportOpen = useAtomValue(reportOpenFamily(tab));
  const reportMinimized = useAtomValue(reportMinimizedFamily(tab));
  const setReportMinimized = useSetAtom(reportMinimizedFamily(tab));
  const setReportOpen = useSetAtom(reportOpenFamily(tab));
  const fullscreen = useAtomValue(fullscreenBoardModeAtom);

  const [geometry, setGeometry] = useState<ReportGeometry>(() => readGeometry());
  const [dragKey, setDragKey] = useState(0);
  const nodeRef = useRef<HTMLDivElement>(null);

  const barVisible = reportOpen && reportMinimized && !fullscreen;
  const floatingVisible = reportOpen && !reportMinimized;
  const stackedBottom = useStackedCard("game-report", barVisible);

  const updateGeometry = useCallback((update: (previous: ReportGeometry) => ReportGeometry) => {
    setGeometry((previous) => {
      const next = clampGeometry(update(previous));
      persistGeometry(next);
      return next;
    });
  }, []);

  useEffect(() => {
    if (!floatingVisible) return;
    const element = nodeRef.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver((entries) => {
      const rect = entries[0]?.contentRect;
      if (!rect) return;
      updateGeometry((previous) => ({
        ...previous,
        width: Math.round(rect.width),
        height: Math.round(rect.height),
      }));
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [floatingVisible, dragKey, updateGeometry]);

  const closeReportingMode = useCallback(() => setReportingMode(false), [setReportingMode]);

  const onAnalyzed = useCallback(
    (lines: AnnotatedLine[][]) => {
      const jotaiStore = getDefaultStore();
      jotaiStore.set(reportLinesFamily(tab), lines);
      jotaiStore.set(reportMinimizedFamily(tab), false);
      jotaiStore.set(reportOpenFamily(tab), true);
    },
    [tab],
  );

  const closeReport = useCallback(() => {
    setReportMinimized(false);
    setReportOpen(false);
  }, [setReportMinimized, setReportOpen]);

  return (
    <>
      <ReportModal
        tab={tab}
        initialFen={root.fen}
        moves={mainLine}
        reportingMode={reportingMode}
        closeReportingMode={closeReportingMode}
        setInProgress={setInProgress}
        onAnalyzed={onAnalyzed}
      />
      {floatingVisible && (
        <Portal>
          <Draggable
            key={dragKey}
            nodeRef={nodeRef as RefObject<HTMLElement>}
            defaultPosition={{ x: geometry.x, y: geometry.y }}
            handle=".report-drag-handle"
            cancel=".report-no-drag"
            onStop={(_event, data) => {
              updateGeometry((previous) => ({ ...previous, x: data.x, y: data.y }));
            }}
          >
            <div
              ref={nodeRef}
              className={classes.reportWindow}
              role="dialog"
              aria-label={t("Board.Analysis.GameReport")}
              style={{ width: geometry.width, height: geometry.height }}
            >
              <div className={`${classes.reportWindowHeader} report-drag-handle`}>
                <Text size="sm" fw={600} truncate>
                  {t("Board.Analysis.GameReport")}
                </Text>
                <Group gap={2} className="report-no-drag">
                  <ActionIcon
                    size="sm"
                    variant="subtle"
                    aria-label={t("Common.Minimize")}
                    title={t("Common.Minimize")}
                    onClick={() => setReportMinimized(true)}
                  >
                    <IconMinus size={14} />
                  </ActionIcon>
                  <ActionIcon
                    size="sm"
                    variant="subtle"
                    aria-label="Reset report position"
                    title="Reset report position"
                    onClick={() => {
                      const next = defaultGeometry();
                      setGeometry(next);
                      persistGeometry(next);
                      setDragKey((value) => value + 1);
                    }}
                  >
                    <IconFocusCentered size={14} />
                  </ActionIcon>
                  <ActionIcon
                    size="sm"
                    variant="subtle"
                    aria-label={t("Common.Close")}
                    title={t("Common.Close")}
                    onClick={closeReport}
                  >
                    <IconX size={14} />
                  </ActionIcon>
                </Group>
              </div>
              <div className={classes.reportWindowBody}>
                <GameReport />
              </div>
            </div>
          </Draggable>
        </Portal>
      )}
      {barVisible && (
        <Paper
          withBorder
          shadow="md"
          p="xs"
          style={{
            position: "fixed",
            right: 16,
            bottom: stackedBottom,
            zIndex: 500,
            minWidth: 260,
          }}
        >
          <Group justify="space-between" gap="xs">
            <Text size="sm" fw={600}>
              {t("Board.Analysis.GameReport")}
            </Text>
            <Button size="xs" variant="light" onClick={() => setReportMinimized(false)}>
              {t("Common.Restore")}
            </Button>
          </Group>
          {inProgress && (
            <Progress
              value={100}
              striped
              animated
              size="xs"
              mt={6}
              aria-label={t("Board.Analysis.GeneratingReport")}
            />
          )}
        </Paper>
      )}
    </>
  );
}

export default GameReportHost;
