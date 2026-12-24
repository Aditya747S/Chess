import { Badge, Button, Group, Paper, ScrollArea, SimpleGrid, Stack, Text } from "@mantine/core";
import { IconFileText, IconRefresh, IconZoomCheck } from "@tabler/icons-react";
import { useAtomValue, useSetAtom } from "jotai";
import { useCallback, useContext } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { commands } from "@/bindings";
import ProgressButton from "@/components/common/ProgressButton";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { activeTabAtom, currentReportModalOpenAtom } from "@/state/atoms";
import { reportMinimizedFamily, reportOpenFamily } from "@/state/report";
import { AccuracyCard, useGameReport } from "./GameReport";

function ReportPanel() {
  const { t } = useTranslation();

  const activeTab = useAtomValue(activeTabAtom) ?? "";
  const store = useContext(TreeStateContext)!;
  const { stats, annotatedMoves } = useGameReport();

  const setReportingMode = useSetAtom(currentReportModalOpenAtom);
  const setReportOpen = useSetAtom(reportOpenFamily(activeTab));
  const setReportMinimized = useSetAtom(reportMinimizedFamily(activeTab));
  const inProgress = useStore(store, (s) => s.report.inProgress);
  const setInProgress = useStore(store, (s) => s.setReportInProgress);

  const hasMoves = stats.totalMoves > 0;
  const hasScores = stats.evaluatedMoves > 0;
  const hasAnnotations =
    Object.values(stats.whiteAnnotations).some(Boolean) ||
    Object.values(stats.blackAnnotations).some(Boolean);
  const compact = hasScores && !inProgress;
  const action =
    hasScores && stats.evaluatedMoves === stats.totalMoves
      ? t("Board.Analysis.Regenerate")
      : t("Board.Analysis.GenerateReport");

  const openReport = useCallback(() => {
    setReportMinimized(false);
    setReportOpen(true);
  }, [setReportMinimized, setReportOpen]);

  const handleCancel = useCallback(() => {
    commands.cancelAnalysis(`report_${activeTab}`);
  }, [activeTab]);

  return (
    <ScrollArea offsetScrollbars>
      <Stack p="sm" gap="sm">
        <Group justify="space-between" gap={4}>
          {compact && (
            <Text size="xs" c="dimmed">
              {t("Board.Analysis.Coverage", {
                evaluated: stats.evaluatedMoves,
                total: stats.totalMoves,
              })}
            </Text>
          )}
          <div style={{ width: compact ? "auto" : "100%" }}>
            <ProgressButton
              compact={compact}
              id={`report_${activeTab}`}
              redoable
              disabled={!hasMoves}
              leftIcon={compact ? <IconRefresh size={14} /> : <IconZoomCheck size={14} />}
              onClick={() => setReportingMode(true)}
              onCancel={handleCancel}
              initInstalled={false}
              labels={{
                action,
                completed: action,
                inProgress: t("Board.Analysis.GeneratingReport"),
              }}
              inProgress={inProgress}
              setInProgress={setInProgress}
            />
          </div>
        </Group>

        {hasScores && (
          <SimpleGrid cols={2} spacing="xs">
            <AccuracyCard side="white" accuracy={stats.whiteAccuracy} cpl={stats.whiteCPL} />
            <AccuracyCard side="black" accuracy={stats.blackAccuracy} cpl={stats.blackCPL} />
          </SimpleGrid>
        )}

        {(hasScores || hasAnnotations) && (
          <Stack gap={6}>
            <Button
              variant="light"
              size="sm"
              fullWidth
              leftSection={<IconFileText size={15} />}
              onClick={openReport}
            >
              {t("Board.Analysis.OpenReport")}
            </Button>
            {hasScores && (
              <Group gap="xs" justify="center">
                <Text size="xs" c="dimmed">
                  {t("Workbench.Annotations")}
                </Text>
                <Badge size="sm" variant="light">
                  {annotatedMoves.length}
                </Badge>
                {annotatedMoves.some((move) => move.critical) && (
                  <Badge size="sm" variant="light" color="orange">
                    ≥150 × {annotatedMoves.filter((move) => move.critical).length}
                  </Badge>
                )}
              </Group>
            )}
          </Stack>
        )}

        {!hasScores && !hasAnnotations && !inProgress && (
          <Paper withBorder p="lg">
            <Stack align="center" gap="xs" c="dimmed">
              <IconZoomCheck size={32} aria-hidden />
              <Text size="sm" ta="center">
                {t("Board.Analysis.ReportHint")}
              </Text>
            </Stack>
          </Paper>
        )}
      </Stack>
    </ScrollArea>
  );
}

export default ReportPanel;
