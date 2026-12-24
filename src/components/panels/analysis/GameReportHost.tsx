import { Button, Group, Paper, Progress, Text } from "@mantine/core";
import { getDefaultStore, useAtom, useAtomValue, useSetAtom } from "jotai";
import { useCallback, useContext, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { useStackedCard } from "@/hooks/useStackedCard";
import { currentReportModalOpenAtom } from "@/state/atoms";
import { reportLinesFamily, reportMinimizedFamily, reportOpenFamily } from "@/state/report";
import { fullscreenBoardModeAtom } from "@/state/workbench";
import type { AnnotatedLine } from "@/utils/annotatedPgn";
import { getMainLine } from "@/utils/chess";
import ReportModal from "./ReportModal";

/**
 * Owns the single report settings modal and the minimized restore bar for one
 * board tab, so both the report summary and the report dock can control them.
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
  const fullscreen = useAtomValue(fullscreenBoardModeAtom);

  const barVisible = reportOpen && reportMinimized && !fullscreen;
  const stackedBottom = useStackedCard("game-report", barVisible);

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
