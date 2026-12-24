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
  UnstyledButton,
} from "@mantine/core";
import { IconFileExport, IconRefresh, IconZoomCheck } from "@tabler/icons-react";
import { save } from "@tauri-apps/plugin-dialog";
import { writeTextFile } from "@tauri-apps/plugin-fs";
import equal from "fast-deep-equal";
import { useAtomValue, useSetAtom } from "jotai";
import { memo, useCallback, useContext, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import EvalChart from "@/components/common/EvalChart";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { activeTabAtom, currentReportModalOpenAtom } from "@/state/atoms";
import { reportLinesFamily } from "@/state/report";
import { annotateGame, type AnnotatedMove, type MoveClassification } from "@/utils/annotatedPgn";
import { ANNOTATION_INFO, isBasicAnnotation } from "@/utils/annotation";
import { getGameStats, getMainLine } from "@/utils/chess";
import { formatScore } from "@/utils/score";
import type { TreeNode } from "@/utils/treeReducer";
import classes from "./GameReport.module.css";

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

export function useGameReport() {
  const store = useContext(TreeStateContext)!;
  const activeTab = useAtomValue(activeTabAtom) ?? "";
  const root = useStore(store, (s) => s.root);
  const headers = useStore(store, (s) => s.headers);
  const variant = useStore(store, (s) => s.headers.variant);
  const reportLines = useAtomValue(reportLinesFamily(activeTab));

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

  const annotatedMoves = useMemo(
    () => annotated.moves.filter((move) => move.nag !== null || move.critical),
    [annotated.moves],
  );

  return { activeTab, store, root, headers, variant, stats, annotated, annotatedMoves };
}

function AnnotationRow({ move, onJump }: { move: AnnotatedMove; onJump: (ply: number) => void }) {
  const symbol = CLASSIFICATION_SYMBOL[move.classification];
  return (
    <UnstyledButton
      className={classes.annotationRow}
      aria-label={`${move.moveNumber}${move.color === "white" ? "." : "..."} ${move.san}`}
      onClick={() => onJump(move.index)}
    >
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
    </UnstyledButton>
  );
}

type Stats = ReturnType<typeof getGameStats>;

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

export function AccuracyCard({
  side,
  cpl,
  accuracy,
}: {
  side: "white" | "black";
  cpl: number;
  accuracy: number;
}) {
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

function GameReport() {
  const { t } = useTranslation();
  const { store, headers, stats, annotated, annotatedMoves } = useGameReport();
  const setReportingMode = useSetAtom(currentReportModalOpenAtom);
  const inProgress = useStore(store, (s) => s.report.inProgress);
  const goToMove = useStore(store, (s) => s.goToMove);

  const hasMoves = stats.totalMoves > 0;
  const hasScores = stats.evaluatedMoves > 0;
  const hasAnnotations =
    Object.values(stats.whiteAnnotations).some(Boolean) ||
    Object.values(stats.blackAnnotations).some(Boolean);
  const hasData = hasScores || hasAnnotations;
  const action =
    hasScores && stats.evaluatedMoves === stats.totalMoves
      ? t("Board.Analysis.Regenerate")
      : t("Board.Analysis.GenerateReport");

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

  if (!hasData) {
    return (
      <Stack p="lg" align="center" justify="center" gap="sm" c="dimmed" h="100%">
        <IconZoomCheck size={32} aria-hidden />
        <Text size="sm" ta="center">
          {inProgress ? t("Board.Analysis.GeneratingReport") : t("Board.Analysis.ReportHint")}
        </Text>
        {inProgress && <Progress value={100} striped animated size="xs" w="60%" />}
        <Button
          size="xs"
          variant="light"
          leftSection={<IconZoomCheck size={14} />}
          disabled={!hasMoves || inProgress}
          onClick={() => setReportingMode(true)}
        >
          {t("Board.Analysis.GenerateReport")}
        </Button>
      </Stack>
    );
  }

  const white = headers.white || "?";
  const black = headers.black || "?";
  const result = headers.result || "*";
  const meta = [headers.event, headers.date].filter(Boolean).join(" · ");

  return (
    <ScrollArea className={classes.scroll} offsetScrollbars>
      <div className={classes.content}>
        <Stack p="sm" gap="sm">
          <Group justify="space-between" align="flex-start" gap="xs" wrap="wrap">
            <Stack gap={2} style={{ minWidth: 0 }}>
              <Group gap={6} wrap="nowrap">
                <Text size="sm" fw={600} truncate>
                  {white} – {black}
                </Text>
                <Badge size="xs" variant="light" style={{ flexShrink: 0 }}>
                  {result}
                </Badge>
              </Group>
              {meta && (
                <Text size="xs" c="dimmed" truncate>
                  {meta}
                </Text>
              )}
            </Stack>
            <Group gap={6} wrap="nowrap">
              {hasScores && (
                <Button
                  size="xs"
                  variant="default"
                  leftSection={<IconFileExport size={14} />}
                  onClick={() => void exportPgn()}
                >
                  {t("PolyglotFactory.ExportPgn")}
                </Button>
              )}
              <Button
                size="xs"
                variant="light"
                leftSection={<IconRefresh size={14} />}
                onClick={() => setReportingMode(true)}
              >
                {action}
              </Button>
            </Group>
          </Group>

          {inProgress && (
            <Progress
              value={100}
              striped
              animated
              size="xs"
              aria-label={t("Board.Analysis.GeneratingReport")}
            />
          )}

          <div className={classes.grid} data-single={!hasScores || undefined}>
            <Stack gap="sm" className={classes.column}>
              {hasScores && (
                <SimpleGrid cols={2} spacing="xs">
                  <AccuracyCard side="white" accuracy={stats.whiteAccuracy} cpl={stats.whiteCPL} />
                  <AccuracyCard side="black" accuracy={stats.blackAccuracy} cpl={stats.blackCPL} />
                </SimpleGrid>
              )}
              {hasScores && (
                <Paper withBorder p="sm">
                  <EvalChart isAnalysing={inProgress} />
                </Paper>
              )}
              <GameStats {...stats} />
            </Stack>

            {hasScores && (
              <Paper withBorder p="xs" className={classes.column}>
                <Group justify="space-between" gap="xs" wrap="wrap">
                  <Group gap={6}>
                    <Text size="sm" fw={600}>
                      {t("Workbench.Annotations")}
                    </Text>
                    <Badge size="sm" variant="light">
                      {annotatedMoves.length}
                    </Badge>
                  </Group>
                  {annotated.criticalMoves.length > 0 && (
                    <Badge size="sm" variant="light" color="orange">
                      ≥150 × {annotated.criticalMoves.length}
                    </Badge>
                  )}
                </Group>
                {annotatedMoves.length > 0 ? (
                  <Stack gap={2} mt="xs">
                    {annotatedMoves.map((move) => (
                      <AnnotationRow
                        key={move.index}
                        move={move}
                        onJump={(ply) => goToMove(Array(ply + 1).fill(0))}
                      />
                    ))}
                  </Stack>
                ) : (
                  <Text size="xs" c="dimmed" mt="xs">
                    {t("Board.Analysis.NoAnnotatedMoves")}
                  </Text>
                )}
              </Paper>
            )}
          </div>
        </Stack>
      </div>
    </ScrollArea>
  );
}

export default memo(GameReport);
