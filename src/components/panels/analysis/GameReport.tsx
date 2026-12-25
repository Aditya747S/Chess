import {
  Badge,
  Button,
  Checkbox,
  Group,
  Paper,
  Progress,
  ScrollArea,
  SegmentedControl,
  SimpleGrid,
  Stack,
  Table,
  Tabs,
  Text,
} from "@mantine/core";
import { IconFileExport, IconRefresh, IconZoomCheck } from "@tabler/icons-react";
import { save } from "@tauri-apps/plugin-dialog";
import { writeTextFile } from "@tauri-apps/plugin-fs";
import { useAtomValue, useSetAtom } from "jotai";
import { memo, useCallback, useContext, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Bar,
  CartesianGrid,
  ComposedChart,
  Line,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import type { CategoricalChartFunc } from "recharts/types/chart/types";
import { useStore } from "zustand";
import EvalChart from "@/components/common/EvalChart";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { activeTabAtom, currentReportModalOpenAtom } from "@/state/atoms";
import { reportLinesFamily } from "@/state/report";
import { annotateGame } from "@/utils/annotatedPgn";
import { ANNOTATION_INFO } from "@/utils/annotation";
import { getGameStats, getMainLine } from "@/utils/chess";
import {
  buildGameAnalysisReport,
  summarizeMoves,
  type GameReportMove,
  type GraphPoint,
  type SummaryGroup,
} from "@/utils/gameAnalysisReport";
import { formatScore } from "@/utils/score";
import type { TreeNode } from "@/utils/treeReducer";
import classes from "./GameReport.module.css";

const GROUP_SYMBOL: Record<SummaryGroup, string> = {
  brilliant: "!!",
  great: "!",
  best: "",
  interesting: "!?",
  playable: "",
  dubious: "?!",
  mistake: "?",
  blunder: "??",
  notAnalyzed: "",
};

const GROUP_COLOR: Record<SummaryGroup, string> = {
  brilliant: "cyan",
  great: "teal",
  best: "gray",
  interesting: "blue",
  playable: "gray",
  dubious: "lime",
  mistake: "orange",
  blunder: "red",
  notAnalyzed: "gray",
};

const PHASE_ICON: Record<string, string> = {
  opening: "📖",
  middlegame: "⚡",
  endgame: "🎯",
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
  const report = useMemo(
    () => buildGameAnalysisReport(root, variant, reportLines),
    [root, variant, reportLines],
  );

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

  return {
    activeTab,
    store,
    root,
    headers,
    variant,
    stats,
    report,
    annotated,
    annotatedMoves,
  };
}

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

function phaseLabel(phase: string): string {
  return phase === "opening" ? "Opening" : phase === "middlegame" ? "Middlegame" : "Endgame";
}

function formatIndexValue(row: { unit: string }, value: number, label?: string): string {
  if (row.unit === "pws") return `${value.toFixed(2)} pws`;
  const pct = `${value.toFixed(2)}%`;
  return label ? `${pct} (${label})` : pct;
}

function MovesTable({
  moves,
  onJump,
}: {
  moves: GameReportMove[];
  onJump: (ply: number) => void;
}) {
  return (
    <Table.ScrollContainer minWidth={860}>
      <Table striped highlightOnHover verticalSpacing={4} horizontalSpacing={6}>
        <Table.Thead>
          <Table.Tr>
            <Table.Th>N.</Table.Th>
            <Table.Th>Phase</Table.Th>
            <Table.Th>Move</Table.Th>
            <Table.Th>Best move</Table.Th>
            <Table.Th>Difference</Table.Th>
            <Table.Th>Time</Table.Th>
            <Table.Th>Accuracy</Table.Th>
            <Table.Th>Elo</Table.Th>
            <Table.Th>Win / Draw / Loss</Table.Th>
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {moves.map((move) => {
            const symbol = GROUP_SYMBOL[move.group];
            return (
              <Table.Tr
                key={move.index}
                style={{ cursor: "pointer" }}
                onClick={() => onJump(move.index)}
              >
                <Table.Td>
                  <Text size="xs" c="dimmed">
                    {move.moveNumber}
                    {move.color === "white" ? "." : "…"}
                  </Text>
                </Table.Td>
                <Table.Td>
                  <span title={phaseLabel(move.phase)}>{PHASE_ICON[move.phase]}</span>
                </Table.Td>
                <Table.Td>
                  <Group gap={5} wrap="nowrap">
                    <Text size="xs" fw={600}>
                      {move.san}
                    </Text>
                    {symbol && (
                      <Badge size="xs" variant="light" color={GROUP_COLOR[move.group]} px={4}>
                        {symbol}
                      </Badge>
                    )}
                    {move.evalAfter && (
                      <Text size="xs" c="dimmed">
                        {formatScore(move.evalAfter)}
                      </Text>
                    )}
                  </Group>
                </Table.Td>
                <Table.Td>
                  <Text size="xs" c="dimmed">
                    {move.bestSan ?? "—"}
                  </Text>
                </Table.Td>
                <Table.Td>
                  <Text size="xs" c={move.diffCp && move.diffCp >= 100 ? "red" : "dimmed"}>
                    {move.diffText || "—"}
                  </Text>
                </Table.Td>
                <Table.Td>
                  <Text size="xs" c="dimmed">
                    {move.timeSeconds != null ? `${move.timeSeconds.toFixed(1)}s` : "—"}
                  </Text>
                </Table.Td>
                <Table.Td>
                  <Text size="xs">{move.accuracy != null ? `${move.accuracy.toFixed(0)}%` : "—"}</Text>
                </Table.Td>
                <Table.Td>
                  <Text size="xs">{move.elo != null ? Math.round(move.elo) : "—"}</Text>
                </Table.Td>
                <Table.Td>
                  <Text size="xs" c="dimmed">
                    {move.wdl
                      ? `${(move.wdl[0] / 10).toFixed(1)} / ${(move.wdl[1] / 10).toFixed(1)} / ${(move.wdl[2] / 10).toFixed(1)}`
                      : "—"}
                  </Text>
                </Table.Td>
              </Table.Tr>
            );
          })}
        </Table.Tbody>
      </Table>
    </Table.ScrollContainer>
  );
}

function GraphTooltip({
  active,
  payload,
}: {
  active?: boolean;
  payload?: { payload?: GraphPoint }[];
}) {
  if (!active || !payload?.length) return null;
  const point = payload[0]?.payload;
  if (!point) return null;
  return (
    <Paper shadow="sm" p="xs" withBorder>
      <Text size="xs" fw={600}>
        {point.label}
      </Text>
      {point.whiteEvalPawns != null && (
        <Text size="xs">Eval: {point.whiteEvalPawns >= 0 ? "+" : ""}{point.whiteEvalPawns.toFixed(2)}</Text>
      )}
      <Text size="xs">Accuracy: {point.accuracy != null ? `${point.accuracy.toFixed(0)}%` : "—"}</Text>
      <Text size="xs">Elo: {point.elo != null ? Math.round(point.elo) : "—"}</Text>
      {point.diffText && <Text size="xs">Loss: {point.diffText}</Text>}
    </Paper>
  );
}

function GameReport() {
  const { t } = useTranslation();
  const { store, headers, stats, report, annotated, annotatedMoves } = useGameReport();
  const setReportingMode = useSetAtom(currentReportModalOpenAtom);
  const inProgress = useStore(store, (s) => s.report.inProgress);
  const goToMove = useStore(store, (s) => s.goToMove);
  const [reportTab, setReportTab] = useState("moves");
  const [sideFilter, setSideFilter] = useState<"all" | "white" | "black">("all");
  const [phaseFilter, setPhaseFilter] = useState<"all" | "opening" | "middlegame" | "endgame">("all");
  const [summaryPhase, setSummaryPhase] = useState<"all" | "opening" | "middlegame" | "endgame">("all");
  const [graphMode, setGraphMode] = useState<"values" | "elo">("values");
  const [showLost, setShowLost] = useState(true);

  const hasMoves = stats.totalMoves > 0;
  const hasScores = stats.evaluatedMoves > 0;
  const hasAnnotations =
    Object.values(stats.whiteAnnotations).some(Boolean) ||
    Object.values(stats.blackAnnotations).some(Boolean);
  const hasData = hasScores || hasAnnotations || report.analyzedTotal > 0;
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

  const filteredMoves = useMemo(
    () =>
      report.moves.filter(
        (move) =>
          (sideFilter === "all" || move.color === sideFilter) &&
          (phaseFilter === "all" || move.phase === phaseFilter),
      ),
    [report.moves, sideFilter, phaseFilter],
  );
  const summaryMoves = useMemo(
    () => report.moves.filter((move) => summaryPhase === "all" || move.phase === summaryPhase),
    [report.moves, summaryPhase],
  );
  const summaryRows = useMemo(() => summarizeMoves(summaryMoves), [summaryMoves]);
  const summaryCounts = useMemo(() => {
    const counts = {
      white: summaryMoves.filter((move) => move.color === "white").length,
      black: summaryMoves.filter((move) => move.color === "black").length,
      analyzedWhite: summaryMoves.filter((move) => move.isAnalyzed && move.color === "white").length,
      analyzedBlack: summaryMoves.filter((move) => move.isAnalyzed && move.color === "black").length,
    };
    return counts;
  }, [summaryMoves]);

  const graphData = useMemo(
    () =>
      report.graph.map((point) => ({
        ...point,
        whiteEval: point.color === "white" ? point.whiteEvalPawns : null,
        blackEval: point.color === "black" ? point.whiteEvalPawns : null,
        whiteElo: point.color === "white" ? point.eloAvg : null,
        blackElo: point.color === "black" ? point.eloAvg : null,
      })),
    [report.graph],
  );

  const onGraphClick: CategoricalChartFunc = (event) => {
    const match = graphData.find((point) => point.label === event.activeLabel);
    if (match) goToMove(Array(match.index + 1).fill(0));
  };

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

          {hasScores && (
            <SimpleGrid cols={2} spacing="xs">
              <AccuracyCard side="white" accuracy={stats.whiteAccuracy} cpl={stats.whiteCPL} />
              <AccuracyCard side="black" accuracy={stats.blackAccuracy} cpl={stats.blackCPL} />
            </SimpleGrid>
          )}

          <Tabs value={reportTab} onChange={(value) => setReportTab(value ?? "moves")}>
            <Tabs.List>
              <Tabs.Tab value="moves">Moves</Tabs.Tab>
              <Tabs.Tab value="summary">Summary</Tabs.Tab>
              <Tabs.Tab value="indexes">Indexes</Tabs.Tab>
              <Tabs.Tab value="elo">Elo</Tabs.Tab>
              <Tabs.Tab value="graph">Graph</Tabs.Tab>
            </Tabs.List>

            <Tabs.Panel value="moves" pt="xs">
              <Stack gap="xs">
                <Group gap="xs" wrap="wrap">
                  <SegmentedControl
                    size="xs"
                    value={sideFilter}
                    onChange={(value) => setSideFilter(value as "all" | "white" | "black")}
                    data={[
                      { label: "All moves", value: "all" },
                      { label: "White", value: "white" },
                      { label: "Black", value: "black" },
                    ]}
                  />
                  <SegmentedControl
                    size="xs"
                    value={phaseFilter}
                    onChange={(value) =>
                      setPhaseFilter(value as "all" | "opening" | "middlegame" | "endgame")
                    }
                    data={[
                      { label: "All", value: "all" },
                      { label: "📖", value: "opening" },
                      { label: "⚡", value: "middlegame" },
                      { label: "🎯", value: "endgame" },
                    ]}
                  />
                  <Text size="xs" c="dimmed">
                    {annotatedMoves.length} annotated · {report.analyzedTotal}/{report.moves.length} analysed
                  </Text>
                </Group>
                <MovesTable moves={filteredMoves} onJump={(ply) => goToMove(Array(ply + 1).fill(0))} />
              </Stack>
            </Tabs.Panel>

            <Tabs.Panel value="summary" pt="xs">
              <Stack gap="xs">
                <SegmentedControl
                  size="xs"
                  value={summaryPhase}
                  onChange={(value) =>
                    setSummaryPhase(value as "all" | "opening" | "middlegame" | "endgame")
                  }
                  data={[
                    { label: "All phases", value: "all" },
                    { label: "Opening", value: "opening" },
                    { label: "Middlegame", value: "middlegame" },
                    { label: "Endgame", value: "endgame" },
                  ]}
                />
                <Table.ScrollContainer minWidth={560}>
                  <Table striped verticalSpacing={4} horizontalSpacing={6}>
                    <Table.Thead>
                      <Table.Tr>
                        <Table.Th>Move quality</Table.Th>
                        <Table.Th ta="center">White</Table.Th>
                        <Table.Th ta="center">Black</Table.Th>
                        <Table.Th ta="center">Total</Table.Th>
                        <Table.Th ta="center">% White</Table.Th>
                        <Table.Th ta="center">% Black</Table.Th>
                        <Table.Th ta="center">% Total</Table.Th>
                      </Table.Tr>
                    </Table.Thead>
                    <Table.Tbody>
                      {summaryRows.map((row) => {
                        const isNotAnalysed = row.key === "notAnalyzed";
                        const whiteBase = isNotAnalysed ? summaryCounts.white : summaryCounts.analyzedWhite;
                        const blackBase = isNotAnalysed ? summaryCounts.black : summaryCounts.analyzedBlack;
                        const totalBase = whiteBase + blackBase;
                        const pct = (value: number, base: number) =>
                          base ? `${((value * 100) / base).toFixed(1)}%` : "—";
                        return (
                          <Table.Tr
                            key={row.key}
                            style={row.isGroup ? { fontWeight: 700 } : undefined}
                          >
                            <Table.Td>{row.label}</Table.Td>
                            <Table.Td ta="center">{row.white}</Table.Td>
                            <Table.Td ta="center">{row.black}</Table.Td>
                            <Table.Td ta="center">{row.total}</Table.Td>
                            <Table.Td ta="center">{pct(row.white, whiteBase)}</Table.Td>
                            <Table.Td ta="center">{pct(row.black, blackBase)}</Table.Td>
                            <Table.Td ta="center">{pct(row.total, totalBase)}</Table.Td>
                          </Table.Tr>
                        );
                      })}
                    </Table.Tbody>
                  </Table>
                </Table.ScrollContainer>
              </Stack>
            </Tabs.Panel>

            <Tabs.Panel value="indexes" pt="xs">
              <Table.ScrollContainer minWidth={720}>
                <Table striped verticalSpacing={4} horizontalSpacing={6}>
                  <Table.Thead>
                    <Table.Tr>
                      <Table.Th>Index</Table.Th>
                      <Table.Th ta="center">White</Table.Th>
                      <Table.Th ta="center">Black</Table.Th>
                      <Table.Th ta="center">Total</Table.Th>
                    </Table.Tr>
                  </Table.Thead>
                  <Table.Tbody>
                    {report.indexes.map((row) => (
                      <Table.Tr key={row.key}>
                        <Table.Td>{row.label}</Table.Td>
                        <Table.Td ta="center">
                          {formatIndexValue(row, row.white, row.whiteLabel)}
                        </Table.Td>
                        <Table.Td ta="center">
                          {formatIndexValue(row, row.black, row.blackLabel)}
                        </Table.Td>
                        <Table.Td ta="center">
                          {formatIndexValue(row, row.total, row.totalLabel)}
                        </Table.Td>
                      </Table.Tr>
                    ))}
                  </Table.Tbody>
                </Table>
              </Table.ScrollContainer>
            </Tabs.Panel>

            <Tabs.Panel value="elo" pt="xs">
              <Table.ScrollContainer minWidth={460}>
                <Table striped verticalSpacing={4} horizontalSpacing={6}>
                  <Table.Thead>
                    <Table.Tr>
                      <Table.Th>Elo performance</Table.Th>
                      <Table.Th ta="center">White</Table.Th>
                      <Table.Th ta="center">Black</Table.Th>
                      <Table.Th ta="center">Total</Table.Th>
                    </Table.Tr>
                  </Table.Thead>
                  <Table.Tbody>
                    {report.eloRows.map((row) => (
                      <Table.Tr key={row.label} style={row.label === "Elo performance" ? { fontWeight: 700 } : undefined}>
                        <Table.Td>{row.label}</Table.Td>
                        <Table.Td ta="center">{row.white || "—"}</Table.Td>
                        <Table.Td ta="center">{row.black || "—"}</Table.Td>
                        <Table.Td ta="center">{row.total || "—"}</Table.Td>
                      </Table.Tr>
                    ))}
                  </Table.Tbody>
                </Table>
              </Table.ScrollContainer>
            </Tabs.Panel>

            <Tabs.Panel value="graph" pt="xs">
              <Stack gap="sm">
                <Group gap="sm">
                  <SegmentedControl
                    size="xs"
                    value={graphMode}
                    onChange={(value) => setGraphMode(value as "values" | "elo")}
                    data={[
                      { label: "Values", value: "values" },
                      { label: "Elo average", value: "elo" },
                    ]}
                  />
                  {graphMode === "values" && (
                    <Checkbox
                      size="xs"
                      label="Show pawns lost"
                      checked={showLost}
                      onChange={(event) => setShowLost(event.currentTarget.checked)}
                    />
                  )}
                </Group>
                <Paper withBorder p="xs">
                  <ResponsiveContainer width="100%" height={280}>
                    <ComposedChart data={graphData} onClick={onGraphClick} style={{ cursor: "pointer" }}>
                      <CartesianGrid strokeDasharray="3 3" />
                      <XAxis dataKey="label" tick={{ fontSize: 10 }} interval="preserveStartEnd" />
                      {graphMode === "values" ? (
                        <YAxis yAxisId="main" tick={{ fontSize: 10 }} domain={["auto", "auto"]} />
                      ) : (
                        <YAxis yAxisId="main" tick={{ fontSize: 10 }} domain={[0, 3600]} />
                      )}
                      {graphMode === "values" && showLost && (
                        <YAxis yAxisId="lost" orientation="right" hide domain={[0, "auto"]} />
                      )}
                      <Tooltip content={<GraphTooltip />} />
                      {graphMode === "values" ? (
                        <>
                          <Line
                            yAxisId="main"
                            type="monotone"
                            dataKey="whiteEval"
                            stroke="#2563a8"
                            strokeWidth={2}
                            dot={{ r: 3 }}
                            connectNulls
                          />
                          <Line
                            yAxisId="main"
                            type="monotone"
                            dataKey="blackEval"
                            stroke="#d97706"
                            strokeWidth={2}
                            dot={{ r: 3 }}
                            connectNulls
                          />
                          {showLost && (
                            <Bar
                              yAxisId="lost"
                              dataKey="lostPawns"
                              fill="rgba(220, 38, 38, 0.25)"
                              isAnimationActive={false}
                            />
                          )}
                        </>
                      ) : (
                        <>
                          <Line
                            yAxisId="main"
                            type="monotone"
                            dataKey="whiteElo"
                            stroke="#2563a8"
                            strokeWidth={2}
                            dot={{ r: 3 }}
                            connectNulls
                          />
                          <Line
                            yAxisId="main"
                            type="monotone"
                            dataKey="blackElo"
                            stroke="#d97706"
                            strokeWidth={2}
                            dot={{ r: 3 }}
                            connectNulls
                          />
                        </>
                      )}
                    </ComposedChart>
                  </ResponsiveContainer>
                </Paper>
                {hasScores && (
                  <Paper withBorder p="sm">
                    <EvalChart isAnalysing={inProgress} />
                  </Paper>
                )}
              </Stack>
            </Tabs.Panel>
          </Tabs>
        </Stack>
      </div>
    </ScrollArea>
  );
}

export default memo(GameReport);
