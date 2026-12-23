import {
  Badge,
  Button,
  Group,
  Paper,
  Progress,
  ScrollArea,
  SimpleGrid,
  Stack,
  Table,
  Text,
} from "@mantine/core";
import { IconFileExport, IconRefresh, IconZoomCheck } from "@tabler/icons-react";
import { save } from "@tauri-apps/plugin-dialog";
import { writeTextFile } from "@tauri-apps/plugin-fs";
import equal from "fast-deep-equal";
import { useAtom, useAtomValue } from "jotai";
import { memo, useCallback, useContext, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { commands } from "@/bindings";
import EvalChart from "@/components/common/EvalChart";
import ProgressButton from "@/components/common/ProgressButton";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { activeTabAtom, currentReportModalOpenAtom } from "@/state/atoms";
import {
  annotateGame,
  type AnnotatedLine,
  type AnnotatedMove,
  type MoveClassification,
} from "@/utils/annotatedPgn";
import { ANNOTATION_INFO, isBasicAnnotation } from "@/utils/annotation";
import { getGameStats, getMainLine } from "@/utils/chess";
import { formatScore } from "@/utils/score";
import type { TreeNode } from "@/utils/treeReducer";

import ReportModal from "./ReportModal";

const CLASSIFICATION_SYMBOL: Record<MoveClassification, string> = {
  brilliant: "!!",
  good: "!",
  inaccuracy: "?!",
  mistake: "?",
  blunder: "??",
  best: "",
  ok: "",
  unrated: "",
};

const CLASSIFICATION_COLOR: Record<MoveClassification, string> = {
  brilliant: "cyan",
  good: "teal",
  inaccuracy: "lime",
  mistake: "orange",
  blunder: "red",
  best: "gray",
  ok: "gray",
  unrated: "gray",
};

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function AnnotationRow({ move }: { move: AnnotatedMove }) {
  const symbol = CLASSIFICATION_SYMBOL[move.classification];
  return (
    <Group gap={6} wrap="nowrap">
      <Text size="xs" c="dimmed" w={30} ta="right" style={{ flexShrink: 0 }}>
        {move.moveNumber}
        {move.color === "white" ? "." : "…"}
      </Text>
      <Text size="xs" fw={600} w={48} style={{ flexShrink: 0 }}>
        {move.san}
      </Text>
      {symbol && (
        <Badge size="xs" variant="light" color={CLASSIFICATION_COLOR[move.classification]} px={4}>
          {symbol}
        </Badge>
      )}
      {move.evalAfter && (
        <Text size="xs" c="dimmed">
          {formatScore(move.evalAfter)}
        </Text>
      )}
      {move.cpLoss !== null && move.cpLoss >= 50 && (
        <Text size="xs" c={move.cpLoss >= 100 ? "red" : "orange"}>
          -{(move.cpLoss / 100).toFixed(2)}
        </Text>
      )}
      {move.critical && (
        <Badge size="xs" variant="light" color="orange" px={4}>
          ≥150
        </Badge>
      )}
    </Group>
  );
}

function ReportPanel() {
  const { t } = useTranslation();

  const activeTab = useAtomValue(activeTabAtom);

  const store = useContext(TreeStateContext)!;
  const root = useStore(store, (s) => s.root);
  const headers = useStore(store, (s) => s.headers);
  const variant = useStore(store, (s) => s.headers.variant);
  const [reportingMode, setReportingMode] = useAtom(currentReportModalOpenAtom);
  const [reportLines, setReportLines] = useState<AnnotatedLine[][] | null>(null);

  const inProgress = useStore(store, (s) => s.report.inProgress);
  const setInProgress = useStore(store, (s) => s.setReportInProgress);

  const stats = useMemo(() => getGameStats(root), [root]);
  const mainLine = useMemo(() => getMainLine(root, variant), [root, variant]);

  const annotated = useMemo(() => {
    const nodes: TreeNode[] = [];
    let node = root.children[0];
    while (node) {
      nodes.push(node);
      node = node.children[0];
    }
    const headerRecord: Record<string, string> = {
      Event: headers.event || "?",
      Site: headers.site || "?",
      Date: headers.date || "????.??.??",
      Round: headers.round || "?",
      White: headers.white || "?",
      Black: headers.black || "?",
      ...headers.other,
      Result: headers.result || "*",
    };
    if (headers.time) headerRecord.UTCTime = headers.time;
    if (headers.white_elo != null) headerRecord.WhiteElo = String(headers.white_elo);
    if (headers.black_elo != null) headerRecord.BlackElo = String(headers.black_elo);

    return annotateGame({
      headers: headerRecord,
      startFen: root.fen,
      plies: nodes.map((item, i) => ({
        san: item.san ?? "",
        uci: mainLine[i],
        lines: reportLines?.[i] ?? null,
        scoreAfter: item.score?.value ?? null,
        comment: item.comment,
        nags: [
          ...item.annotations.map((a) => ANNOTATION_INFO[a].nag).filter((n): n is number => !!n),
          ...(item.unknownNags ?? []),
        ],
      })),
    });
  }, [root, headers, mainLine, reportLines]);

  const annotatedMoves = annotated.moves.filter((move) => move.nag !== null || move.critical);

  const exportPgn = useCallback(async () => {
    const content = `${annotated.pgn}\n`;
    if (!IS_TAURI) {
      const url = URL.createObjectURL(new Blob([content], { type: "application/x-chess-pgn" }));
      const link = document.createElement("a");
      link.href = url;
      link.download = "annotated-game.pgn";
      link.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      return;
    }
    const file = await save({
      title: t("PolyglotFactory.ExportPgn"),
      defaultPath: "annotated-game.pgn",
      filters: [{ name: "PGN", extensions: ["pgn"] }],
    });
    if (!file) return;
    await writeTextFile(file, content);
  }, [annotated.pgn, t]);

  const hasMoves = stats.totalMoves > 0;
  const hasScores = stats.evaluatedMoves > 0;
  const compact = hasScores && !inProgress;
  const action =
    hasScores && stats.evaluatedMoves === stats.totalMoves
      ? t("Board.Analysis.Regenerate")
      : t("Board.Analysis.GenerateReport");
  const hasAnnotations =
    Object.values(stats.whiteAnnotations).some(Boolean) ||
    Object.values(stats.blackAnnotations).some(Boolean);

  const handleCancel = useCallback(() => {
    commands.cancelAnalysis(`report_${activeTab}`);
  }, [activeTab]);

  const openReportingMode = useCallback(() => {
    setReportingMode(true);
  }, [setReportingMode]);

  const closeReportingMode = useCallback(() => {
    setReportingMode(false);
  }, [setReportingMode]);

  return (
    <ScrollArea offsetScrollbars>
      <ReportModal
        tab={activeTab!}
        initialFen={root.fen}
        moves={mainLine}
        reportingMode={reportingMode}
        closeReportingMode={closeReportingMode}
        setInProgress={setInProgress}
        onAnalyzed={(lines) => setReportLines(lines)}
      />
      <Stack mb="lg" gap="xs" mr="xs">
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
              onClick={openReportingMode}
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

        {hasScores || inProgress ? (
          <Paper withBorder p="sm">
            <EvalChart isAnalysing={inProgress} />
          </Paper>
        ) : (
          <Paper withBorder p="lg">
            <Stack align="center" gap="xs" c="dimmed">
              <IconZoomCheck size={32} aria-hidden />
              <Text size="sm" ta="center">
                {t("Board.Analysis.ReportHint")}
              </Text>
            </Stack>
          </Paper>
        )}

        {(hasScores || hasAnnotations) && <GameStats {...stats} />}

        {hasScores && (
          <Paper withBorder p="xs">
            <Group justify="space-between" gap="xs" wrap="nowrap">
              <Group gap={6} wrap="nowrap">
                <Text size="sm" fw={600}>
                  {t("Workbench.Annotations")}
                </Text>
                <Badge size="sm" variant="light">
                  {annotatedMoves.length}
                </Badge>
                {annotated.criticalMoves.length > 0 && (
                  <Badge size="sm" variant="light" color="orange">
                    ≥150 × {annotated.criticalMoves.length}
                  </Badge>
                )}
              </Group>
              <Button
                size="compact-xs"
                variant="light"
                leftSection={<IconFileExport size={14} />}
                onClick={exportPgn}
              >
                {t("PolyglotFactory.ExportPgn")}
              </Button>
            </Group>
            {annotatedMoves.length > 0 && (
              <ScrollArea.Autosize mah={180} mt="xs" offsetScrollbars>
                <Stack gap={2}>
                  {annotatedMoves.map((move) => (
                    <AnnotationRow key={move.index} move={move} />
                  ))}
                </Stack>
              </ScrollArea.Autosize>
            )}
          </Paper>
        )}
      </Stack>
    </ScrollArea>
  );
}

type Stats = ReturnType<typeof getGameStats>;
type Side = "white" | "black";

const GameStats = memo(
  function GameStats({ whiteAnnotations, blackAnnotations }: Stats) {
    const { t } = useTranslation();
    const store = useContext(TreeStateContext)!;
    const goToAnnotation = useStore(store, (s) => s.goToAnnotation);

    return (
      <Paper withBorder px="xs" py={4}>
        <Table verticalSpacing={3} horizontalSpacing={4}>
          <Table.Thead>
            <Table.Tr>
              <Table.Th>{t("Board.Analysis.MoveQuality")}</Table.Th>
              <Table.Th ta="center" w="23%">
                {t("Common.WHITE")}
              </Table.Th>
              <Table.Th ta="center" w="23%">
                {t("Common.BLACK")}
              </Table.Th>
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {Object.keys(ANNOTATION_INFO)
              .filter(isBasicAnnotation)
              .map((annotation) => {
                const { name, color, translationKey } = ANNOTATION_INFO[annotation];
                const label = translationKey ? t(`Annotate.${translationKey}`) : name;
                const active = whiteAnnotations[annotation] + blackAnnotations[annotation] > 0;
                return (
                  <Table.Tr key={annotation}>
                    <Table.Th scope="row">
                      <Group gap="xs" wrap="nowrap">
                        <Badge
                          variant="light"
                          color={active ? color : "gray"}
                          w={32}
                          px={0}
                          style={{ flexShrink: 0 }}
                        >
                          {annotation}
                        </Badge>
                        <Text
                          size="sm"
                          c={active ? undefined : "dimmed"}
                          style={{ overflowWrap: "anywhere" }}
                        >
                          {label}
                        </Text>
                      </Group>
                    </Table.Th>
                    {(["white", "black"] as const).map((side) => {
                      const count = (side === "white" ? whiteAnnotations : blackAnnotations)[
                        annotation
                      ];
                      const player = side === "white" ? t("Common.WHITE") : t("Common.BLACK");
                      return (
                        <Table.Td key={side} ta="center">
                          {count ? (
                            <Button
                              size="xs"
                              variant="light"
                              color={color}
                              fullWidth
                              px={0}
                              c="var(--mantine-color-text)"
                              aria-label={`${player}, ${label}, ${count}`}
                              onClick={() => goToAnnotation(annotation, side)}
                            >
                              {count}
                            </Button>
                          ) : (
                            <Text size="sm" c="dimmed" lh="1.875rem">
                              0
                            </Text>
                          )}
                        </Table.Td>
                      );
                    })}
                  </Table.Tr>
                );
              })}
          </Table.Tbody>
        </Table>
      </Paper>
    );
  },
  (prev, next) =>
    equal(prev.whiteAnnotations, next.whiteAnnotations) &&
    equal(prev.blackAnnotations, next.blackAnnotations),
);

function AccuracyCard({ side, cpl, accuracy }: { side: Side; cpl: number; accuracy: number }) {
  const { t } = useTranslation();
  const player = side === "white" ? t("Common.WHITE") : t("Common.BLACK");
  return (
    <Paper withBorder p="xs">
      <Stack gap={4}>
        <Group gap={6}>
          <span
            aria-hidden
            style={{
              background: side,
              border: "1px solid var(--mantine-color-gray-6)",
              width: 12,
              height: 12,
              borderRadius: "50%",
            }}
          />
          <Text size="sm" fw={600}>
            {player}
          </Text>
        </Group>
        {Number.isFinite(accuracy) ? (
          <>
            <Group gap={4} align="baseline">
              <Text size="lg" fw={700} lh={1}>
                {accuracy.toFixed(1)}%
              </Text>
              <Text size="xs" c="dimmed">
                {t("Board.Analysis.Accuracy")}
              </Text>
            </Group>
            <Progress
              size="xs"
              value={accuracy}
              aria-label={`${player} ${t("Board.Analysis.Accuracy")}`}
            />
            <Text size="xs" c="dimmed">
              {cpl.toFixed(1)} ACPL
            </Text>
          </>
        ) : (
          <Text size="sm" c="dimmed">
            {t("Board.Analysis.InsufficientData")}
          </Text>
        )}
      </Stack>
    </Paper>
  );
}
export default ReportPanel;
