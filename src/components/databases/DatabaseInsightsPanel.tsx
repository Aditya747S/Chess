import {
  Alert,
  Badge,
  Center,
  Checkbox,
  Group,
  Loader,
  NumberInput,
  Paper,
  Progress,
  RangeSlider,
  ScrollArea,
  SegmentedControl,
  Select,
  SimpleGrid,
  Stack,
  Table,
  Text,
} from "@mantine/core";
import { useDebouncedValue } from "@mantine/hooks";
import { IconAlertTriangle, IconInfoCircle } from "@tabler/icons-react";
import { useContext, useDeferredValue, useEffect, useMemo, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import {
  Bar,
  BarChart,
  CartesianGrid,
  ErrorBar,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip as RechartsTooltip,
  XAxis,
  YAxis,
} from "recharts";
import useSWR from "swr";
import { useStore } from "zustand";
import type { NormalizedGame } from "@/bindings";
import { commands } from "@/bindings";
import {
  buildInsightChart,
  CLOCK_BUCKET_KEYS,
  detectAccountPlayer,
  formatInsightsDate,
  INSIGHT_AGGREGATION_KEYS,
  INSIGHT_AGGREGATIONS,
  INSIGHT_CHART_LABEL_KEYS,
  INSIGHT_DIMENSION_KEYS,
  INSIGHT_DIMENSIONS,
  INSIGHT_METRIC_KEYS,
  INSIGHT_METRICS,
  type InsightAggregation,
  type InsightDimensionKey,
  type InsightMetricKey,
  listPlayersFromGames,
  parseInsightsDate,
  type OpeningPerformance,
  type OpeningColorStat,
  type PhaseAccuracy,
  type PlayerInsights,
  TERMINATION_KEYS,
  TREND_LABEL_KEYS,
} from "@/utils/databaseInsights";
import { MAX_ELO, query_games } from "@/utils/db";
import { loadLucasFormulas } from "@/utils/lucasFormulas";
import {
  type GameSpeed,
  GAME_SPEED_KEYS,
  GAME_SPEEDS,
  matchesDatasetFilters,
} from "@/utils/datasetAnalysis";
import { DatabaseViewStateContext } from "./DatabaseViewStateContext";
import { DatabaseInsightsDeep } from "./DatabaseInsightsDeep";
import classes from "./DatabaseInsightsPanel.module.css";

const DEFAULT_SAMPLE_LIMIT = 500;
// i32::MAX: one query for the whole range instead of hundreds of pages.
const ALL_GAMES_PAGE_SIZE = 2_147_483_647;
const DAY_MS = 86_400_000;
const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const PROFILE_TONE_COLORS: Record<string, string> = {
  success: "teal",
  accent: "blue",
  neutral: "gray",
  warn: "yellow",
  danger: "red",
};

const ACCURACY_DIFF_KEYS: Record<string, string> = {
  muchBetter: "Insights.Bucket.muchBetter",
  better: "Insights.Bucket.better",
  even: "Insights.Bucket.even",
  worse: "Insights.Bucket.worse",
  muchWorse: "Insights.Bucket.muchWorse",
};

/** Rust rows carry the pre-computed maths; only the string unions need narrowing. */
type ScopeMode = "recent" | "all" | "range";

const PIECE_ROLE_KEYS: Record<string, string> = {
  king: "Scoutfish.Piece.King",
  queen: "Scoutfish.Piece.Queen",
  rook: "Scoutfish.Piece.Rook",
  bishop: "Scoutfish.Piece.Bishop",
  knight: "Scoutfish.Piece.Knight",
  pawn: "Scoutfish.Piece.Pawn",
};

function accuracyColor(value: number | null): string {
  if (value === null) return "gray";
  if (value >= 85) return "teal";
  if (value >= 75) return "blue";
  if (value >= 60) return "orange";
  return "red";
}

function accuracyInk(value: number | null): string {
  if (value === null) return "var(--ui-ink)";
  if (value >= 85) return "var(--mantine-color-teal-6)";
  if (value >= 75) return "var(--mantine-color-blue-6)";
  if (value >= 60) return "var(--mantine-color-orange-6)";
  return "var(--mantine-color-red-6)";
}

function formatClock(totalSeconds: number): string {
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = Math.round(totalSeconds % 60);
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

function fmt(value: number | null | undefined, digits = 1, suffix = ""): string {
  return value === null || value === undefined ? "—" : `${value.toFixed(digits)}${suffix}`;
}

function fmtSigned(value: number | null | undefined, digits = 1, suffix = ""): string {
  if (value === null || value === undefined) return "—";
  return `${value > 0 ? "+" : ""}${value.toFixed(digits)}${suffix}`;
}

function MiniStat({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <Text size="xs" c="dimmed">
        {label}
      </Text>
      <Text size="sm" fw={600}>
        {value}
      </Text>
    </div>
  );
}

/** A labelled bar: words stay short, the proportion carries the meaning. */
function BarRow({
  label,
  meta,
  value,
  color,
}: {
  label: string;
  meta?: string;
  value: number;
  color?: string;
}) {
  return (
    <div className={classes.phaseRow}>
      <div className={classes.phaseHeader}>
        <Text size="xs" ff="monospace">
          {label}
        </Text>
        {meta && (
          <Text size="xs" c="dimmed">
            {meta}
          </Text>
        )}
      </div>
      <Progress value={Math.max(0, Math.min(100, value))} size={8} radius="xl" color={color} />
    </div>
  );
}

function truncate(value: string, max = 18): string {
  return value.length > max ? `${value.slice(0, max - 1)}…` : value;
}

function formatDay(offset: number, start: number) {
  return new Date(start + offset * DAY_MS).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
    timeZone: "UTC",
  });
}

function DateRangeSlider({
  startMs,
  maxDay,
  value,
  onChangeEnd,
}: {
  startMs: number;
  maxDay: number;
  value: [number, number];
  onChangeEnd: (value: [number, number]) => void;
}) {
  const { t } = useTranslation();
  // Keep the drag local so moving the thumbs does not re-render the whole insights panel.
  const [draft, setDraft] = useState<[number, number]>(value);

  useEffect(() => setDraft(value), [value]);

  return (
    <Stack gap={2}>
      <Group justify="space-between">
        <Text size="xs" c="dimmed">
          {t("Insights.SelectedPeriod")}
        </Text>
        <Text size="xs" c="dimmed" ff="monospace">
          {formatDay(draft[0], startMs)} – {formatDay(Math.min(draft[1], maxDay), startMs)}
        </Text>
      </Group>
      {maxDay > 0 && (
        <RangeSlider
          pt="xs"
          pb="xs"
          size="xs"
          color="gray.6"
          thumbSize={12}
          thumbFromLabel={t("Common.StartDate")}
          thumbToLabel={t("Common.EndDate")}
          label={(offset) => formatDay(offset, startMs)}
          value={[Math.min(draft[0], maxDay), Math.min(draft[1], maxDay)]}
          onChange={setDraft}
          onChangeEnd={onChangeEnd}
          min={0}
          max={maxDay}
          step={1}
          minRange={1}
          styles={{
            thumb: { borderWidth: 1, backgroundColor: "var(--mantine-color-body)" },
            root: {
              paddingLeft: "0.5rem",
              paddingRight: "0.5rem",
            },
          }}
        />
      )}
    </Stack>
  );
}

function scorePctOf(record: { wins: number; draws: number; losses: number }): number {
  const decided = record.wins + record.draws + record.losses;
  return decided > 0 ? Math.round(((record.wins + record.draws * 0.5) / decided) * 1000) / 10 : 0;
}

function insightsQueryBase() {
  return {
    player1: undefined,
    range1: [0, MAX_ELO] as [number, number],
    player2: undefined,
    range2: [0, MAX_ELO] as [number, number],
    sides: "WhiteBlack" as const,
    outcome: undefined,
    position: undefined,
  };
}

async function fetchInsightsDateBounds(file: string) {
  const [oldestRes, newestRes] = await Promise.all([
    query_games(file, {
      ...insightsQueryBase(),
      options: { sort: "date", direction: "asc", pageSize: 1, page: 1, skipCount: true },
    }),
    query_games(file, {
      ...insightsQueryBase(),
      options: { sort: "date", direction: "desc", pageSize: 1, page: 1, skipCount: true },
    }),
  ]);
  const oldest = oldestRes.data[0]?.date ?? null;
  const newest = newestRes.data[0]?.date ?? null;
  if (
    !oldest ||
    !newest ||
    parseInsightsDate(oldest) === null ||
    parseInsightsDate(newest) === null
  ) {
    return null;
  }
  return { oldest, newest };
}

async function fetchInsightsGames(
  file: string,
  mode: ScopeMode,
  count: number,
  startDate?: string,
  endDate?: string,
): Promise<{ data: NormalizedGame[]; count: number }> {
  if (mode === "recent") {
    const res = await query_games(file, {
      ...insightsQueryBase(),
      options: {
        sort: "date",
        direction: "desc",
        pageSize: count,
        page: 1,
        skipCount: false,
      },
    });
    return { data: res.data, count: res.count ?? res.data.length };
  }

  // One query for the whole range instead of hundreds of 500-game round trips.
  // The panel keeps every game in memory anyway, so paging only added latency.
  const res = await query_games(file, {
    ...insightsQueryBase(),
    start_date: mode === "range" ? startDate : undefined,
    end_date: mode === "range" ? endDate : undefined,
    options: {
      sort: "id",
      direction: "asc",
      pageSize: ALL_GAMES_PAGE_SIZE,
      page: 1,
      skipCount: true,
    },
  });

  const games = res.data;
  games.sort((a, b) => (b.date ?? "").localeCompare(a.date ?? ""));
  return { data: games, count: games.length };
}

function PhaseBar({
  label,
  sublabel,
  phase,
}: {
  label: string;
  sublabel: string;
  phase: PhaseAccuracy;
}) {
  const { t } = useTranslation();
  const color = accuracyColor(phase.accuracy);
  return (
    <div className={classes.phaseRow}>
      <div className={classes.phaseHeader}>
        <Group gap={6}>
          <Text size="sm" fw={500}>
            {label}
          </Text>
          <Text size="xs" c="dimmed">
            {sublabel}
          </Text>
        </Group>
        <Text size="xs" ff="monospace" c={phase.accuracy !== null ? color : "dimmed"}>
          {phase.accuracy !== null
            ? t("Insights.PhaseStats", {
                accuracy: phase.accuracy.toFixed(1),
                acpl: phase.acpl?.toFixed(1) ?? "—",
                moves: phase.moveCount,
              })
            : t("Insights.NoData")}
        </Text>
      </div>
      <Progress value={phase.accuracy ?? 0} color={color} size={6} radius="xl" />
    </div>
  );
}

function OpeningList({ title, openings }: { title: string; openings: OpeningPerformance[] }) {
  const { t } = useTranslation();
  return (
    <div className={classes.section}>
      <div className={classes.sectionHeader}>
        <span className={classes.sectionTitle}>{title}</span>
      </div>
      {openings.length === 0 ? (
        <Text size="xs" c="dimmed">
          {t("Insights.NoOpeningHeaders")}
        </Text>
      ) : (
        <Stack gap={6}>
          {openings.map((op) => (
            <Group key={op.key} justify="space-between" wrap="nowrap" gap="sm">
              <Text size="sm" truncate title={op.key}>
                {op.key}
              </Text>
              <Group gap={8} wrap="nowrap">
                <Text size="xs" c="dimmed" ff="monospace">
                  {op.scorePct.toFixed(0)}%
                </Text>
                <Text size="xs" c="dimmed" ff="monospace">
                  {t("Insights.GamesShort", { count: op.games })}
                </Text>
              </Group>
            </Group>
          ))}
        </Stack>
      )}
    </div>
  );
}

function OpeningColorTable({ rows }: { rows: OpeningColorStat[] }) {
  const { t } = useTranslation();
  return (
    <Table highlightOnHover horizontalSpacing="sm" verticalSpacing={6} className={classes.table}>
      <Table.Thead>
        <Table.Tr>
          <Table.Th>{t("Insights.Opening")}</Table.Th>
          <Table.Th>{t("Insights.Dimension.Color")}</Table.Th>
          <Table.Th>{t("Common.Games")}</Table.Th>
          <Table.Th>{t("Insights.Score")}</Table.Th>
          <Table.Th>{t("Insights.Metric.Accuracy")}</Table.Th>
        </Table.Tr>
      </Table.Thead>
      <Table.Tbody>
        {rows.map((row) => (
          <Table.Tr key={`${row.opening}|${row.color}`}>
            <Table.Td>{row.opening}</Table.Td>
            <Table.Td>{row.color === "white" ? t("Common.White") : t("Common.Black")}</Table.Td>
            <Table.Td>{row.games}</Table.Td>
            <Table.Td>{fmt(row.scorePct, 1, "%")}</Table.Td>
            <Table.Td>{fmt(row.accuracy, 1, "%")}</Table.Td>
          </Table.Tr>
        ))}
      </Table.Tbody>
    </Table>
  );
}

function DatabaseInsightsPanel() {
  const { t } = useTranslation();
  const store = useContext(DatabaseViewStateContext)!;
  const database = useStore(store, (s) => s.database);
  const file = database?.file;

  const [scopeMode, setScopeMode] = useState<ScopeMode>("recent");
  const [variantScope, setVariantScope] = useState<"all" | "standard" | "variants">("all");
  const [speedFilters, setSpeedFilters] = useState<GameSpeed[]>([]);
  const [countInput, setCountInput] = useState<number | string>(DEFAULT_SAMPLE_LIMIT);
  const [debouncedCount] = useDebouncedValue(countInput, 400);
  const parsedCount = Number(debouncedCount);
  const requestedCount =
    Number.isFinite(parsedCount) && parsedCount >= 1
      ? Math.floor(parsedCount)
      : DEFAULT_SAMPLE_LIMIT;
  const recentCount =
    database?.game_count && database.game_count > 0
      ? Math.min(requestedCount, database.game_count)
      : requestedCount;

  const { data: dateBounds } = useSWR(
    file ? ["database-insights-date-bounds", file, database?.game_count] : null,
    () => fetchInsightsDateBounds(file!),
  );

  const boundsMs = useMemo(() => {
    if (!dateBounds) return null;
    const start = parseInsightsDate(dateBounds.oldest);
    const end = parseInsightsDate(dateBounds.newest);
    if (start === null || end === null || end < start) return null;
    return { start, end, maxDay: Math.round((end - start) / DAY_MS) };
  }, [dateBounds]);

  const [committedRange, setCommittedRange] = useState<[number, number]>([0, 0]);

  useEffect(() => {
    if (!boundsMs) {
      setCommittedRange([0, 0]);
      return;
    }
    setCommittedRange([0, boundsMs.maxDay]);
  }, [boundsMs?.start, boundsMs?.end]);

  useEffect(() => {
    setScopeMode("recent");
    setCountInput(DEFAULT_SAMPLE_LIMIT);
    setSelectedPlayer(null);
  }, [file]);

  const rangeStartDate =
    boundsMs && scopeMode === "range"
      ? formatInsightsDate(boundsMs.start + committedRange[0] * DAY_MS)
      : undefined;
  const rangeEndDate =
    boundsMs && scopeMode === "range"
      ? formatInsightsDate(boundsMs.start + Math.min(committedRange[1], boundsMs.maxDay) * DAY_MS)
      : undefined;
  const rangeReady = scopeMode !== "range" || Boolean(rangeStartDate && rangeEndDate);

  const { data, error, isLoading } = useSWR(
    file && rangeReady
      ? [
          "database-insights-games",
          file,
          scopeMode,
          scopeMode === "recent" ? recentCount : null,
          rangeStartDate ?? null,
          rangeEndDate ?? null,
        ]
      : null,
    () => fetchInsightsGames(file!, scopeMode, recentCount, rangeStartDate, rangeEndDate),
    // Keep the last insights on screen while a new range loads, and never
    // refetch the whole range just because the window regained focus.
    { keepPreviousData: true, revalidateOnFocus: false },
  );

  const games = data?.data ?? [];
  const filteredGames = useMemo(
    () =>
      games.filter((game) =>
        matchesDatasetFilters(game, { variants: variantScope, speeds: speedFilters }),
      ),
    [games, variantScope, speedFilters],
  );
  const databaseTotal = database?.game_count ?? data?.count ?? games.length;

  const detectedAccount = useMemo(
    () => detectAccountPlayer(database?.title, database?.file, games),
    [database?.title, database?.file, games],
  );

  const players = useMemo(() => listPlayersFromGames(games), [games]);
  const [selectedPlayer, setSelectedPlayer] = useState<string | null>(null);

  const activePlayer = useMemo(() => {
    if (selectedPlayer && players.some((p) => p.name === selectedPlayer)) return selectedPlayer;
    if (detectedAccount && players.some((p) => p.name === detectedAccount.player)) {
      return detectedAccount.player;
    }
    return players[0]?.name ?? null;
  }, [selectedPlayer, players, detectedAccount]);

  // Insights over a large range is expensive; deferring keeps the panel
  // responsive while React recomputes it in the background.
  const deferredFilteredGames = useDeferredValue(filteredGames);

  // The formula maths runs in Rust; this only loads the .formula files and
  // invokes the command. Files are optional assets, so absent ones mean fewer
  // metrics.
  const { data: lucasFormulas } = useSWR("lucas-formulas", () => loadLucasFormulas(), {
    revalidateOnFocus: false,
    shouldRetryOnError: false,
  });
  const { data: lucasMetrics = [] } = useSWR(
    IS_TAURI && lucasFormulas && deferredFilteredGames.length > 0
      ? [
          "lucas-metrics",
          deferredFilteredGames.map((game) => game.id).join(","),
          Object.keys(lucasFormulas).sort().join(","),
        ]
      : null,
    () =>
      commands.computeLucasMetrics(
        deferredFilteredGames.map((game) => ({ fen: game.fen, moves: game.moves })),
        lucasFormulas!,
      ),
    { revalidateOnFocus: false, keepPreviousData: true },
  );

  // The whole aggregation runs in Rust. There is deliberately no TypeScript
  // fallback: computing it on the UI thread is what made the panel hang.
  const { data: rustInsights, error: insightsError } = useSWR(
    IS_TAURI && activePlayer && deferredFilteredGames.length > 0
      ? [
          "player-insights-rust",
          deferredFilteredGames.map((game) => game.id).join(","),
          activePlayer,
        ]
      : null,
    async () => {
      const json = await commands.computeInsights(deferredFilteredGames, activePlayer ?? "");
      return JSON.parse(json) as PlayerInsights;
    },
    { revalidateOnFocus: false, keepPreviousData: true },
  );

  const insights = rustInsights ?? null;
  const ratingCurve = insights?.ratingCurve ?? [];
  const estimatedRating = insights?.estimatedRating ?? null;

  const [chartMetric, setChartMetric] = useState<InsightMetricKey>("accuracy");
  const [chartDimension, setChartDimension] = useState<InsightDimensionKey>("opening");
  const [chartAggregation, setChartAggregation] = useState<InsightAggregation>("average");
  const chartMetricInfo =
    INSIGHT_METRICS.find((item) => item.key === chartMetric) ?? INSIGHT_METRICS[0];
  const chartData = useMemo(
    () =>
      insights
        ? buildInsightChart(insights.samples, chartMetric, chartDimension, chartAggregation)
        : [],
    [insights, chartMetric, chartDimension, chartAggregation],
  );

  // Grouped bars: accuracy per phase, split by result.
  const phaseOutcomeData = useMemo(() => {
    const rows = insights?.phaseOutcomes ?? [];
    const phaseLabel: Record<string, string> = {
      opening: t("Insights.Opening"),
      middlegame: t("Board.Analysis.Middlegame"),
      endgame: t("Board.Analysis.Endgame"),
    };
    return (["opening", "middlegame", "endgame"] as const)
      .map((phase) => {
        const phaseRows = rows.filter((row) => row.phase === phase);
        const value = (outcome: "win" | "draw" | "loss") =>
          phaseRows.find((row) => row.outcome === outcome)?.accuracy ?? null;
        return {
          phase: phaseLabel[phase],
          win: value("win"),
          draw: value("draw"),
          loss: value("loss"),
        };
      })
      .filter((row) => row.win !== null || row.draw !== null || row.loss !== null);
  }, [insights, t]);

  // Keep the rolling-performance error bars inside the y-axis domain.
  const ratingDomain = useMemo(() => {
    let min = Number.POSITIVE_INFINITY;
    let max = Number.NEGATIVE_INFINITY;
    for (const point of ratingCurve) {
      min = Math.min(min, point.opponentElo, point.rollingPerformance - point.rollingPerfError);
      max = Math.max(max, point.opponentElo, point.rollingPerformance + point.rollingPerfError);
    }
    if (!Number.isFinite(min) || !Number.isFinite(max)) return undefined;
    return [Math.floor(min / 100) * 100, Math.ceil(max / 100) * 100] as [number, number];
  }, [ratingCurve]);
  const chartIsOrdered =
    chartDimension === "phase" ||
    chartDimension === "opponentRating" ||
    chartDimension === "form" ||
    chartDimension === "month";
  const chartMetricLabel = t(INSIGHT_METRIC_KEYS[chartMetric]);
  const chartDimensionLabel = t(INSIGHT_DIMENSION_KEYS[chartDimension]);
  const chartFormat =
    chartAggregation === "games"
      ? (value: number) => `${Math.round(value)}`
      : chartMetricInfo.format;
  const chartTitle =
    chartAggregation === "games"
      ? t("Insights.ChartTitleGames", { dimension: chartDimensionLabel.toLowerCase() })
      : t("Insights.ChartTitle", {
          metric: chartMetricLabel,
          dimension: chartDimensionLabel.toLowerCase(),
        });

  const squareIndex = useMemo(
    () => new Map((insights?.squareErrors ?? []).map((item) => [item.square, item])),
    [insights],
  );
  const maxSquareLoss = useMemo(
    () => Math.max(1, ...(insights?.squareErrors ?? []).map((item) => item.avgLossCp)),
    [insights],
  );
  const heatSquares = useMemo(() => {
    const files = ["a", "b", "c", "d", "e", "f", "g", "h"];
    return Array.from({ length: 64 }, (_, index) => {
      const rank = 8 - Math.floor(index / 8);
      return `${files[index % 8]}${rank}`;
    });
  }, []);

  const scopeSummary = isLoading
    ? t("Insights.LoadingGames")
    : error
      ? t("Insights.LoadGamesError")
      : scopeMode === "recent"
        ? databaseTotal > games.length
          ? t("Insights.ScopeRecentTotal", {
              count: games.length,
              total: databaseTotal.toLocaleString(),
            })
          : t("Insights.ScopeRecent", { count: games.length })
        : scopeMode === "all"
          ? t("Insights.ScopeAll", { count: games.length })
          : boundsMs
            ? databaseTotal > games.length
              ? t("Insights.ScopeRangeTotal", {
                  count: games.length,
                  start: formatDay(committedRange[0], boundsMs.start),
                  end: formatDay(Math.min(committedRange[1], boundsMs.maxDay), boundsMs.start),
                  total: databaseTotal.toLocaleString(),
                })
              : t("Insights.ScopeRange", {
                  count: games.length,
                  start: formatDay(committedRange[0], boundsMs.start),
                  end: formatDay(Math.min(committedRange[1], boundsMs.maxDay), boundsMs.start),
                })
            : t("Insights.ScopeRangeNoBounds", { count: games.length });

  const qualityTiles = insights
    ? [
        { label: t("Annotate.Brilliant"), value: insights.moveCounts.brilliant, color: "cyan" },
        { label: t("Annotate.Good"), value: insights.moveCounts.good, color: "teal" },
        { label: t("Annotate.Interesting"), value: insights.moveCounts.interesting, color: "blue" },
        { label: t("Insights.Inaccuracy"), value: insights.moveCounts.inaccuracy, color: "yellow" },
        { label: t("Annotate.Mistake"), value: insights.moveCounts.mistake, color: "orange" },
        { label: t("Annotate.Blunder"), value: insights.moveCounts.blunder, color: "red" },
        { label: t("Annotate.Miss"), value: insights.moveCounts.miss, color: "grape" },
      ]
    : [];
  const totalTagged = qualityTiles.reduce((sum, tile) => sum + tile.value, 0);
  const engineProfile = insights?.engineProfile ?? {
    stats: [],
    style: null,
    errorProfile: null,
    headline: null,
  };

  return (
    <ScrollArea h="100%" offsetScrollbars>
      <Stack gap="sm" pr="xs" pb="md" className={classes.panel}>
        <Paper withBorder p="sm" radius="sm" className={classes.toolbar}>
          <Stack gap="sm">
            <Group justify="space-between" align="flex-end" wrap="wrap" gap="sm">
              <Group align="flex-end" gap="sm" wrap="wrap">
                <Select
                  label={t("Insights.Player")}
                  size="xs"
                  placeholder={t("Insights.SelectPlayer")}
                  searchable
                  value={activePlayer}
                  onChange={setSelectedPlayer}
                  data={players.map((p) => ({
                    value: p.name,
                    label: t("Insights.PlayerOption", { name: p.name, count: p.count }),
                  }))}
                  w={260}
                />
                {detectedAccount && (
                  <Badge mb={4} variant="light" color="blue" size="sm">
                    {detectedAccount.platform === "lichess"
                      ? t("Insights.LichessAccount")
                      : t("Insights.ChessComAccount")}
                  </Badge>
                )}
              </Group>
              <Group align="flex-end" gap="sm" wrap="wrap">
                <div>
                  <Text size="xs" fw={500} c="dimmed" mb={4}>
                    {t("Insights.Scope")}
                  </Text>
                  <SegmentedControl
                    size="xs"
                    value={scopeMode}
                    onChange={(value) => setScopeMode(value as ScopeMode)}
                    data={[
                      { value: "recent", label: t("Insights.LatestN") },
                      { value: "all", label: t("Insights.AllGames") },
                      { value: "range", label: t("Insights.DateRange"), disabled: !boundsMs },
                    ]}
                  />
                </div>
                {scopeMode === "recent" && (
                  <NumberInput
                    label={t("Insights.GamesToAnalyze")}
                    size="xs"
                    value={countInput}
                    onChange={setCountInput}
                    min={1}
                    max={database?.game_count || undefined}
                    step={100}
                    w={132}
                  />
                )}
              </Group>
            </Group>

            <Group gap="md" align="flex-end" wrap="wrap">
              <div>
                <Text size="xs" fw={500} c="dimmed" mb={4}>
                  {t("Insights.Variants")}
                </Text>
                <SegmentedControl
                  size="xs"
                  value={variantScope}
                  onChange={(value) =>
                    setVariantScope((value as "all" | "standard" | "variants" | null) ?? "all")
                  }
                  data={[
                    { value: "all", label: t("Insights.All") },
                    { value: "standard", label: t("Insights.Standard") },
                    { value: "variants", label: t("Insights.Variants") },
                  ]}
                />
              </div>
              <Checkbox.Group
                label={t("Insights.Speed")}
                size="xs"
                value={speedFilters}
                onChange={(value) => setSpeedFilters(value as GameSpeed[])}
              >
                <Group gap="md" mt={4}>
                  {GAME_SPEEDS.map((speed) => (
                    <Checkbox
                      key={speed.value}
                      value={speed.value}
                      label={t(GAME_SPEED_KEYS[speed.value])}
                    />
                  ))}
                </Group>
              </Checkbox.Group>
            </Group>

            {scopeMode === "range" && boundsMs && (
              <DateRangeSlider
                startMs={boundsMs.start}
                maxDay={boundsMs.maxDay}
                value={committedRange}
                onChangeEnd={setCommittedRange}
              />
            )}

            <Text size="xs" c="dimmed">
              {scopeSummary}
              {filteredGames.length !== games.length
                ? ` · ${t("Insights.GamesAfterFilters", { count: filteredGames.length })}`
                : ""}
            </Text>
          </Stack>
        </Paper>

        {isLoading ? (
          <Center py="xl">
            <Stack align="center" gap="xs">
              <Loader size="sm" />
              <Text size="sm" c="dimmed">
                {t("Insights.Computing")}
              </Text>
            </Stack>
          </Center>
        ) : error ? (
          <Alert
            color="red"
            icon={<IconAlertTriangle size="1rem" />}
            title={t("Insights.LoadGamesFailed")}
          >
            {error instanceof Error ? error.message : String(error)}
          </Alert>
        ) : games.length === 0 ? (
          <Center py="xl">
            <Text c="dimmed" size="sm">
              {scopeMode === "range"
                ? t("Insights.NoGamesInRange")
                : t("Insights.NoGamesInDatabase")}
            </Text>
          </Center>
        ) : (
          <>
            {insightsError && (
              <Alert
                color="red"
                variant="light"
                icon={<IconAlertTriangle size="1rem" />}
                title={t("Insights.ComputeFailed")}
              >
                {insightsError instanceof Error ? insightsError.message : String(insightsError)}
              </Alert>
            )}
            {!insights && !insightsError && (
              <Center py="xl">
                <Stack align="center" gap="xs">
                  <Loader size="sm" />
                  <Text size="sm" c="dimmed">
                    {t("Insights.Computing")}
                  </Text>
                </Stack>
              </Center>
            )}
            {insights && (
              <>
                {insights.analyzedGames === 0 && (
                  <Alert icon={<IconInfoCircle size="1rem" />} color="blue" variant="light">
                    <Trans
                      i18nKey="Insights.NoEvaluations"
                      values={{ player: insights.player }}
                      components={{ strong: <strong /> }}
                    />
                  </Alert>
                )}

                <div className={classes.metrics}>
                  <div className={classes.metric}>
                    <div className={classes.metricLabel}>{t("Insights.GamesAndScore")}</div>
                    <div className={classes.metricValue}>{insights.games.toLocaleString()}</div>
                    <div className={classes.metricSub}>
                      {t("Insights.RecordLine", {
                        wins: insights.wins,
                        draws: insights.draws,
                        losses: insights.losses,
                        score: insights.scorePct,
                      })}
                    </div>
                  </div>
                  <div className={classes.metric}>
                    <div className={classes.metricLabel}>{t("Insights.OverallAccuracy")}</div>
                    <div
                      className={classes.metricValue}
                      style={{ color: accuracyInk(insights.avgAccuracy) }}
                    >
                      {insights.avgAccuracy !== null ? `${insights.avgAccuracy.toFixed(1)}%` : "—"}
                    </div>
                    <div className={classes.metricSub}>
                      {t("Insights.AnalyzedGames", { count: insights.analyzedGames })}
                    </div>
                  </div>
                  <div className={classes.metric}>
                    <div className={classes.metricLabel}>{t("Insights.ColorAccuracy")}</div>
                    <div
                      className={classes.metricValue}
                      style={{
                        color: accuracyInk(
                          insights.whiteAccuracy !== null && insights.blackAccuracy !== null
                            ? (insights.whiteAccuracy + insights.blackAccuracy) / 2
                            : null,
                        ),
                      }}
                    >
                      {insights.whiteAccuracy !== null
                        ? `${insights.whiteAccuracy.toFixed(1)}%`
                        : "—"}{" "}
                      /{" "}
                      {insights.blackAccuracy !== null
                        ? `${insights.blackAccuracy.toFixed(1)}%`
                        : "—"}
                    </div>
                    <div className={classes.metricSub}>
                      {t("Insights.ColorGamesLine", {
                        white: insights.whiteGames,
                        black: insights.blackGames,
                      })}
                    </div>
                  </div>
                  <div className={classes.metric}>
                    <div className={classes.metricLabel}>{t("Insights.AvgCentipawnLoss")}</div>
                    <div className={classes.metricValue}>
                      {insights.avgAcpl !== null ? insights.avgAcpl.toFixed(1) : "—"}
                    </div>
                    <div className={classes.metricSub}>
                      {t("Insights.AcplByColor", {
                        white: insights.whiteAcpl !== null ? insights.whiteAcpl.toFixed(1) : "—",
                        black: insights.blackAcpl !== null ? insights.blackAcpl.toFixed(1) : "—",
                      })}
                    </div>
                  </div>
                  <div className={classes.metric}>
                    <div className={classes.metricLabel}>{t("Insights.Performance")}</div>
                    <div className={classes.metricValue}>{insights.performanceRating ?? "—"}</div>
                    <div className={classes.metricSub}>
                      {t("Insights.PerformanceLine", {
                        elo: insights.avgOpponentElo ?? "—",
                        white: insights.whitePerformance ?? "—",
                        black: insights.blackPerformance ?? "—",
                      })}
                    </div>
                  </div>
                  <div className={classes.metric}>
                    <div className={classes.metricLabel}>{t("Insights.Streaks")}</div>
                    <div className={classes.metricValue}>
                      {t("Insights.StreakWl", {
                        wins: insights.longestWinStreak,
                        losses: insights.longestLossStreak,
                      })}
                    </div>
                    <div className={classes.metricSub}>
                      {t("Insights.CurrentStreak", {
                        value:
                          insights.currentStreak > 0
                            ? `${insights.currentStreak}W`
                            : insights.currentStreak < 0
                              ? `${-insights.currentStreak}L`
                              : "—",
                      })}
                    </div>
                  </div>
                  <div className={classes.metric}>
                    <div className={classes.metricLabel}>{t("Insights.TimePerMove")}</div>
                    <div className={classes.metricValue}>
                      {insights.timeManagement
                        ? `${insights.timeManagement.avgMoveSeconds.toFixed(1)}s`
                        : "—"}
                    </div>
                    <div className={classes.metricSub}>
                      {insights.timeManagement
                        ? t("Insights.TimeLeftLine", {
                            white:
                              insights.timeManagement.finalWhiteSec !== null
                                ? formatClock(insights.timeManagement.finalWhiteSec)
                                : "—",
                            black:
                              insights.timeManagement.finalBlackSec !== null
                                ? formatClock(insights.timeManagement.finalBlackSec)
                                : "—",
                          })
                        : t("Insights.NoClockData")}
                    </div>
                  </div>
                  <div className={classes.metric}>
                    <div className={classes.metricLabel}>{t("Insights.MissedWins")}</div>
                    <div className={classes.metricValue}>{insights.moveCounts.miss}</div>
                    <div className={classes.metricSub}>{t("Insights.MissedWinsHint")}</div>
                  </div>
                  {insights.engineAnalysis && insights.engineAnalysis.analyzedMoves > 0 && (
                    <>
                      <div className={classes.metric}>
                        <div className={classes.metricLabel}>
                          {t("Insights.EngineDepth", { defaultValue: "Engine depth" })}
                        </div>
                        <div className={classes.metricValue}>
                          {insights.engineAnalysis.avgDepth !== null
                            ? insights.engineAnalysis.avgDepth.toFixed(1)
                            : "—"}
                        </div>
                        <div className={classes.metricSub}>
                          {t("Insights.EngineDepthLine", {
                            max: insights.engineAnalysis.maxDepth ?? "—",
                            moves: insights.engineAnalysis.analyzedMoves.toLocaleString(),
                            defaultValue: "max {{max}} · {{moves}} moves",
                          })}
                        </div>
                      </div>
                      <div className={classes.metric}>
                        <div className={classes.metricLabel}>
                          {t("Insights.EngineMatch", { defaultValue: "Engine match" })}
                        </div>
                        <div className={classes.metricValue}>
                          {insights.engineAnalysis.bestMoveMatchPct !== null
                            ? `${insights.engineAnalysis.bestMoveMatchPct.toFixed(1)}%`
                            : "—"}
                        </div>
                        <div className={classes.metricSub}>
                          {t("Insights.EngineMatchLine", {
                            multipv:
                              insights.engineAnalysis.avgMultiPv !== null
                                ? insights.engineAnalysis.avgMultiPv.toFixed(1)
                                : "—",
                            engines:
                              insights.engineAnalysis.engines.map((entry) => entry.name).join(", ") ||
                              "—",
                            defaultValue: "avg MultiPV {{multipv}} · {{engines}}",
                          })}
                        </div>
                      </div>
                      <div className={classes.metric}>
                        <div className={classes.metricLabel}>
                          {t("Insights.EngineWdl", { defaultValue: "Engine WDL" })}
                        </div>
                        <div className={classes.metricValue}>
                          {insights.engineAnalysis.wdl
                            ? `${Math.round(insights.engineAnalysis.wdl.win)}/${Math.round(insights.engineAnalysis.wdl.draw)}/${Math.round(insights.engineAnalysis.wdl.loss)}`
                            : "—"}
                        </div>
                        <div className={classes.metricSub}>
                          {t("Insights.EngineWdlLine", {
                            nodes:
                              insights.engineAnalysis.totalNodes !== null
                                ? insights.engineAnalysis.totalNodes.toLocaleString()
                                : "—",
                            nps:
                              insights.engineAnalysis.avgNps !== null
                                ? Math.round(insights.engineAnalysis.avgNps).toLocaleString()
                                : "—",
                            defaultValue: "{{nodes}} nodes · {{nps}} nps",
                          })}
                        </div>
                      </div>
                    </>
                  )}
                </div>

                <div className={classes.section}>
                  <div className={classes.sectionHeader}>
                    <span className={classes.sectionTitle}>
                      {t("Insights.MoveQualityDistribution")}
                    </span>
                    <span className={classes.meta}>
                      {t("Insights.TaggedMoves", { count: totalTagged })}
                    </span>
                  </div>
                  {totalTagged > 0 && (
                    <Progress.Root size={6} radius="xl">
                      {qualityTiles.map((tile) =>
                        tile.value > 0 ? (
                          <Progress.Section
                            key={tile.label}
                            value={(tile.value / totalTagged) * 100}
                            color={tile.color}
                            title={`${tile.label}: ${tile.value}`}
                          />
                        ) : null,
                      )}
                    </Progress.Root>
                  )}
                  <div className={classes.qualityGrid}>
                    {qualityTiles.map((tile) => (
                      <div key={tile.label} className={classes.qualityCell}>
                        <span className={classes.qualityLabel}>
                          <span
                            className={classes.qualityDot}
                            style={{
                              backgroundColor: `var(--mantine-color-${tile.color}-6)`,
                            }}
                          />
                          {tile.label}
                        </span>
                        <span className={classes.qualityValue}>{tile.value.toLocaleString()}</span>
                      </div>
                    ))}
                  </div>
                </div>

                {engineProfile.stats.length > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>
                        {t("Insights.PlayingProfile", { defaultValue: "Playing profile" })}
                      </span>
                      {engineProfile.style && (
                        <Badge size="xs" variant="light">
                          {engineProfile.style.label}
                        </Badge>
                      )}
                    </div>
                    {engineProfile.headline && (
                      <Text size="xs" c="dimmed">
                        {engineProfile.headline}
                      </Text>
                    )}
                    <div className={classes.qualityGrid}>
                      {engineProfile.stats.map((stat) => (
                        <div key={stat.key} className={classes.qualityCell} title={stat.hint}>
                          <span className={classes.qualityLabel}>{stat.label}</span>
                          <span className={classes.qualityValue}>{stat.level}</span>
                          <Progress.Root size={4} radius="xl">
                            <Progress.Section
                              value={stat.score}
                              color={PROFILE_TONE_COLORS[stat.tone] ?? "gray"}
                            />
                          </Progress.Root>
                        </div>
                      ))}
                    </div>
                    {engineProfile.errorProfile && (
                      <Text size="xs" c="dimmed">
                        {engineProfile.errorProfile.label} · {engineProfile.errorProfile.count}
                      </Text>
                    )}
                  </div>
                )}

                {lucasMetrics.length > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>
                        {t("Insights.LucasIndexes", { defaultValue: "Lucas Chess indexes" })}
                      </span>
                    </div>
                    <SimpleGrid cols={{ base: 2, md: 4 }} spacing="xs">
                      {lucasMetrics.map((metric) => (
                        <MiniStat
                          key={metric.name}
                          label={metric.label}
                          value={
                            metric.name === "gamestage"
                              ? metric.level
                              : `${metric.value.toFixed(1)} · ${metric.level}`
                          }
                        />
                      ))}
                    </SimpleGrid>
                  </div>
                )}

                {insights.gameTrend.length >= 2 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.AccuracyTrend")}</span>
                      <span className={classes.meta}>
                        {t("Insights.AnalyzedGames", { count: insights.gameTrend.length })}
                      </span>
                    </div>
                    <div style={{ width: "100%", height: 180 }}>
                      <ResponsiveContainer width="100%" height="100%">
                        <LineChart
                          data={insights.gameTrend}
                          margin={{ top: 6, right: 12, bottom: 2, left: -12 }}
                        >
                          <CartesianGrid
                            strokeDasharray="3 3"
                            stroke="var(--ui-border-subtle)"
                            vertical={false}
                          />
                          <XAxis
                            dataKey="index"
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <YAxis
                            domain={[0, 100]}
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <RechartsTooltip
                            contentStyle={{
                              background: "var(--ui-surface)",
                              border: "1px solid var(--ui-border)",
                              borderRadius: "var(--ui-radius-sm)",
                              fontSize: 12,
                            }}
                            formatter={(val: unknown) => [
                              `${Number(val).toFixed(1)}%`,
                              t("Board.Analysis.Accuracy"),
                            ]}
                            labelFormatter={(idx) => {
                              const row = insights.gameTrend[Number(idx) - 1];
                              return row
                                ? t("Insights.TrendPoint", {
                                    index: idx,
                                    opponent: row.opponent,
                                    color: row.color,
                                  })
                                : t("Insights.PointIndex", { index: idx });
                            }}
                          />
                          <Line
                            type="monotone"
                            dataKey="accuracy"
                            stroke="var(--ui-accent)"
                            strokeWidth={1.75}
                            dot={false}
                            activeDot={{ r: 4 }}
                          />
                        </LineChart>
                      </ResponsiveContainer>
                    </div>
                  </div>
                )}

                {ratingCurve.length >= 2 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>
                        {t("Insights.RatingPerformance")}
                      </span>
                      <span className={classes.meta}>
                        {estimatedRating !== null
                          ? t("Insights.EstimatedElo", { rating: estimatedRating })
                          : ""}
                      </span>
                    </div>
                    <div style={{ width: "100%", height: 180 }}>
                      <ResponsiveContainer width="100%" height="100%">
                        <LineChart
                          data={ratingCurve}
                          margin={{ top: 6, right: 12, bottom: 2, left: -12 }}
                        >
                          <CartesianGrid
                            strokeDasharray="3 3"
                            stroke="var(--ui-border-subtle)"
                            vertical={false}
                          />
                          <XAxis
                            dataKey="index"
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <YAxis
                            domain={ratingDomain}
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <RechartsTooltip
                            contentStyle={{
                              background: "var(--ui-surface)",
                              border: "1px solid var(--ui-border)",
                              borderRadius: "var(--ui-radius-sm)",
                              fontSize: 12,
                            }}
                            labelFormatter={(idx) => {
                              const row = ratingCurve[Number(idx) - 1];
                              if (!row) return t("Insights.PointIndex", { index: idx });
                              return row.accuracy === null
                                ? t("Insights.RatingPoint", { index: idx, date: row.date })
                                : t("Insights.RatingPointAccuracy", {
                                    index: idx,
                                    date: row.date,
                                    accuracy: row.accuracy,
                                  });
                            }}
                          />
                          <Line
                            type="monotone"
                            dataKey="rollingPerformance"
                            name={t("Insights.RollingPerformance")}
                            stroke="var(--ui-accent)"
                            strokeWidth={1.75}
                            dot={false}
                            activeDot={{ r: 4 }}
                          >
                            <ErrorBar
                              dataKey="rollingPerfError"
                              direction="y"
                              width={3}
                              stroke="var(--ui-accent)"
                              strokeOpacity={0.45}
                            />
                          </Line>
                          <Line
                            type="monotone"
                            dataKey="opponentElo"
                            name={t("Insights.OpponentElo")}
                            stroke="var(--ui-ink-subtle)"
                            strokeWidth={1.25}
                            strokeDasharray="4 3"
                            dot={false}
                          />
                          <Line
                            type="monotone"
                            dataKey="playerElo"
                            name={t("Insights.YourElo")}
                            stroke="var(--ui-ink)"
                            strokeWidth={1.25}
                            dot={false}
                            connectNulls
                          />
                        </LineChart>
                      </ResponsiveContainer>
                    </div>
                  </div>
                )}

                {insights.opponentAnalysis && insights.opponentAnalysis.games > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.Opponent")}</span>
                      <span className={classes.meta}>
                        {t("Insights.AnalyzedGames", { count: insights.opponentAnalysis.games })}
                      </span>
                    </div>
                    <SimpleGrid cols={{ base: 2, md: 4 }} spacing="xs">
                      <MiniStat
                        label={t("Insights.Metric.OpponentAccuracy")}
                        value={fmt(insights.opponentAnalysis.accuracy, 1, "%")}
                      />
                      <MiniStat
                        label={t("Insights.Metric.AvgCentipawnLoss")}
                        value={fmt(insights.opponentAnalysis.acpl)}
                      />
                      <MiniStat
                        label={t("Insights.Metric.AccuracyDiff")}
                        value={fmtSigned(insights.opponentAnalysis.accuracyDiff, 1, "%")}
                      />
                      <MiniStat
                        label={t("Insights.Metric.YourErrors")}
                        value={`${insights.opponentAnalysis.errors.player} / ${insights.opponentAnalysis.errors.opponent}`}
                      />
                    </SimpleGrid>
                    {insights.opponentAnalysis.conversion.length > 0 && (
                      <Stack gap={6}>
                        {insights.opponentAnalysis.conversion.map((row) => (
                          <BarRow
                            key={row.bucket}
                            label={t(ACCURACY_DIFF_KEYS[row.bucket] ?? row.bucket)}
                            meta={t("Insights.GamesShort", { count: row.games })}
                            value={row.scorePct ?? 0}
                          />
                        ))}
                      </Stack>
                    )}
                    {insights.opponentAnalysis.quickLosses.length > 0 && (
                      <Text size="xs" c="dimmed">
                        {t("Insights.QuickLosses")}:{" "}
                        {insights.opponentAnalysis.quickLosses
                          .map((row) => `${row.opening} (${row.games})`)
                          .join(" · ")}
                      </Text>
                    )}
                  </div>
                )}

                {insights.ratingAnalytics && insights.ratingAnalytics.gamesWithExpected > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>
                        {t("Insights.RatingCalibration")}
                      </span>
                      <span className={classes.meta}>
                        {t("Insights.GamesCount", {
                          count: insights.ratingAnalytics.gamesWithExpected,
                        })}
                      </span>
                    </div>
                    <SimpleGrid cols={{ base: 2, md: 5 }} spacing="xs">
                      <MiniStat
                        label={t("Insights.BrierScore")}
                        value={fmt(insights.ratingAnalytics.brier, 3)}
                      />
                      <MiniStat
                        label={t("Insights.ScoreVsExpected")}
                        value={fmtSigned(insights.ratingAnalytics.scoreVsExpected, 1, "%")}
                      />
                      <MiniStat
                        label={t("Insights.Volatility")}
                        value={fmt(insights.ratingAnalytics.volatility, 0)}
                      />
                      <MiniStat
                        label={t("Insights.MaxDrawdown")}
                        value={fmt(insights.ratingAnalytics.maxDrawdown, 0)}
                      />
                      <MiniStat
                        label={t("Insights.EvalPerformance")}
                        value={
                          insights.ratingAnalytics.evalPerformance === null
                            ? "—"
                            : String(insights.ratingAnalytics.evalPerformance)
                        }
                      />
                    </SimpleGrid>
                    {insights.ratingAnalytics.calibration.length > 0 && (
                      <div style={{ width: "100%", height: 180 }}>
                        <ResponsiveContainer width="100%" height="100%">
                          <BarChart
                            data={insights.ratingAnalytics.calibration}
                            margin={{ top: 6, right: 12, bottom: 2, left: -12 }}
                          >
                            <CartesianGrid
                              strokeDasharray="3 3"
                              stroke="var(--ui-border-subtle)"
                              vertical={false}
                            />
                            <XAxis
                              dataKey="label"
                              tick={{ fontSize: 10, fill: "var(--ui-ink-subtle)" }}
                              tickLine={false}
                              axisLine={false}
                            />
                            <YAxis
                              domain={[0, 100]}
                              tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                              tickLine={false}
                              axisLine={false}
                            />
                            <RechartsTooltip
                              cursor={{ fill: "var(--ui-hover)" }}
                              contentStyle={{
                                background: "var(--ui-surface)",
                                border: "1px solid var(--ui-border)",
                                borderRadius: "var(--ui-radius-sm)",
                                fontSize: 12,
                              }}
                            />
                            <Bar
                              dataKey="expectedPct"
                              name={t("Insights.Expected")}
                              fill="var(--ui-ink-subtle)"
                              radius={[2, 2, 0, 0]}
                            />
                            <Bar
                              dataKey="actualPct"
                              name={t("Insights.Actual")}
                              fill="var(--ui-accent)"
                              radius={[2, 2, 0, 0]}
                            />
                          </BarChart>
                        </ResponsiveContainer>
                      </div>
                    )}
                  </div>
                )}

                {insights.clockAnalytics && insights.clockAnalytics.gamesWithClock > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.Clock")}</span>
                      <span className={classes.meta}>
                        {t("Insights.GamesCount", {
                          count: insights.clockAnalytics.gamesWithClock,
                        })}
                      </span>
                    </div>
                    <SimpleGrid cols={{ base: 2, md: 4 }} spacing="xs">
                      <MiniStat
                        label={t("Insights.Metric.ClockDiff")}
                        value={fmtSigned(insights.clockAnalytics.avgClockDiffPct, 0, "%")}
                      />
                      <MiniStat
                        label={t("Insights.Metric.MinClock")}
                        value={fmt(insights.clockAnalytics.avgMinClockPct, 0, "%")}
                      />
                      <MiniStat
                        label={t("Insights.MovesUnder10s")}
                        value={String(insights.clockAnalytics.movesBelow10Pct)}
                      />
                      <MiniStat
                        label={t("Insights.FlagLosses")}
                        value={String(insights.clockAnalytics.flagLosses)}
                      />
                    </SimpleGrid>
                    {insights.clockAnalytics.accuracyByClock.length > 0 && (
                      <div style={{ width: "100%", height: 180 }}>
                        <ResponsiveContainer width="100%" height="100%">
                          <BarChart
                            data={insights.clockAnalytics.accuracyByClock}
                            margin={{ top: 6, right: 12, bottom: 2, left: -12 }}
                          >
                            <CartesianGrid
                              strokeDasharray="3 3"
                              stroke="var(--ui-border-subtle)"
                              vertical={false}
                            />
                            <XAxis
                              dataKey="label"
                              tick={{ fontSize: 10, fill: "var(--ui-ink-subtle)" }}
                              tickLine={false}
                              axisLine={false}
                            />
                            <YAxis
                              domain={[0, 100]}
                              tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                              tickLine={false}
                              axisLine={false}
                            />
                            <RechartsTooltip
                              cursor={{ fill: "var(--ui-hover)" }}
                              contentStyle={{
                                background: "var(--ui-surface)",
                                border: "1px solid var(--ui-border)",
                                borderRadius: "var(--ui-radius-sm)",
                                fontSize: 12,
                              }}
                            />
                            <Bar
                              dataKey="accuracy"
                              name={t("Insights.Metric.Accuracy")}
                              fill="var(--ui-accent)"
                              radius={[2, 2, 0, 0]}
                            />
                            <Bar
                              dataKey="errorRate"
                              name={t("Insights.ErrorRate")}
                              fill="var(--mantine-color-orange-6)"
                              radius={[2, 2, 0, 0]}
                            />
                          </BarChart>
                        </ResponsiveContainer>
                      </div>
                    )}
                    {insights.clockAnalytics.thinkTime && (
                      <Text size="xs" c="dimmed">
                        {t("Insights.ThinkTime")}:{" "}
                        {t("Insights.LongThinkLoss", {
                          value: fmt(insights.clockAnalytics.thinkTime.longThinkLoss),
                        })}{" "}
                        ·{" "}
                        {t("Insights.ShortThinkLoss", {
                          value: fmt(insights.clockAnalytics.thinkTime.shortThinkLoss),
                        })}
                      </Text>
                    )}
                    {insights.clockAnalytics.timeAtMove.length > 0 && (
                      <div style={{ width: "100%", height: 180 }}>
                        <ResponsiveContainer width="100%" height="100%">
                          <BarChart
                            data={insights.clockAnalytics.timeAtMove}
                            margin={{ top: 6, right: 12, bottom: 2, left: -12 }}
                          >
                            <CartesianGrid
                              strokeDasharray="3 3"
                              stroke="var(--ui-border-subtle)"
                              vertical={false}
                            />
                            <XAxis
                              dataKey="move"
                              tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                              tickLine={false}
                              axisLine={false}
                            />
                            <YAxis
                              domain={[0, 100]}
                              tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                              tickLine={false}
                              axisLine={false}
                            />
                            <RechartsTooltip
                              cursor={{ fill: "var(--ui-hover)" }}
                              contentStyle={{
                                background: "var(--ui-surface)",
                                border: "1px solid var(--ui-border)",
                                borderRadius: "var(--ui-radius-sm)",
                                fontSize: 12,
                              }}
                            />
                            <Bar
                              dataKey="win"
                              name={t("Insights.Result.Win")}
                              fill="var(--mantine-color-green-6)"
                              radius={[2, 2, 0, 0]}
                            />
                            <Bar
                              dataKey="draw"
                              name={t("Insights.Result.Draw")}
                              fill="var(--mantine-color-gray-5)"
                              radius={[2, 2, 0, 0]}
                            />
                            <Bar
                              dataKey="loss"
                              name={t("Insights.Result.Loss")}
                              fill="var(--mantine-color-red-6)"
                              radius={[2, 2, 0, 0]}
                            />
                          </BarChart>
                        </ResponsiveContainer>
                      </div>
                    )}
                  </div>
                )}

                {phaseOutcomeData.length > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.PhaseAccuracy")}</span>
                      <span className={classes.meta}>{t("Insights.Deep.ByResult")}</span>
                    </div>
                    <div style={{ width: "100%", height: 180 }}>
                      <ResponsiveContainer width="100%" height="100%">
                        <BarChart
                          data={phaseOutcomeData}
                          margin={{ top: 6, right: 12, bottom: 2, left: -12 }}
                        >
                          <CartesianGrid
                            strokeDasharray="3 3"
                            stroke="var(--ui-border-subtle)"
                            vertical={false}
                          />
                          <XAxis
                            dataKey="phase"
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <YAxis
                            domain={[0, 100]}
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <RechartsTooltip
                            cursor={{ fill: "var(--ui-hover)" }}
                            contentStyle={{
                              background: "var(--ui-surface)",
                              border: "1px solid var(--ui-border)",
                              borderRadius: "var(--ui-radius-sm)",
                              fontSize: 12,
                            }}
                          />
                          <Bar
                            dataKey="win"
                            name={t("Insights.Result.Win")}
                            fill="var(--mantine-color-green-6)"
                            radius={[2, 2, 0, 0]}
                          />
                          <Bar
                            dataKey="draw"
                            name={t("Insights.Result.Draw")}
                            fill="var(--mantine-color-gray-5)"
                            radius={[2, 2, 0, 0]}
                          />
                          <Bar
                            dataKey="loss"
                            name={t("Insights.Result.Loss")}
                            fill="var(--mantine-color-red-6)"
                            radius={[2, 2, 0, 0]}
                          />
                        </BarChart>
                      </ResponsiveContainer>
                    </div>
                  </div>
                )}

                {(insights.openingColors?.length ?? 0) > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.Opening")}</span>
                      <span className={classes.meta}>{t("Insights.ResultsByColor")}</span>
                    </div>
                    <OpeningColorTable rows={insights.openingColors ?? []} />
                  </div>
                )}

                <div className={classes.section}>
                  <div className={classes.sectionHeader}>
                    <span className={classes.sectionTitle}>{t("Insights.ChartBuilder")}</span>
                    <span className={classes.meta}>{chartTitle}</span>
                  </div>
                  <Group gap="xs" mb="sm" wrap="wrap">
                    <Select
                      size="xs"
                      w={190}
                      aria-label={t("Insights.ChartMetric")}
                      data={INSIGHT_METRICS.map((item) => ({
                        value: item.key,
                        label: t(INSIGHT_METRIC_KEYS[item.key]),
                      }))}
                      value={chartMetric}
                      allowDeselect={false}
                      onChange={(value) => {
                        if (!value) return;
                        const next = value as InsightMetricKey;
                        setChartMetric(next);
                        const info = INSIGHT_METRICS.find((item) => item.key === next);
                        if (chartDimension === "phase" && !info?.supportsPhase) {
                          setChartDimension("opening");
                        }
                      }}
                    />
                    <Select
                      size="xs"
                      w={190}
                      aria-label={t("Insights.ChartDimension")}
                      data={INSIGHT_DIMENSIONS.map((item) => ({
                        value: item.key,
                        label: t(INSIGHT_DIMENSION_KEYS[item.key]),
                        disabled:
                          item.key === "phase" &&
                          (!chartMetricInfo.supportsPhase || chartAggregation === "games"),
                      }))}
                      value={chartDimension}
                      allowDeselect={false}
                      onChange={(value) => value && setChartDimension(value as InsightDimensionKey)}
                    />
                    <Select
                      size="xs"
                      w={130}
                      aria-label={t("Insights.ChartAggregation")}
                      data={INSIGHT_AGGREGATIONS.map((item) => ({
                        value: item.key,
                        label: t(INSIGHT_AGGREGATION_KEYS[item.key]),
                      }))}
                      value={chartAggregation}
                      allowDeselect={false}
                      onChange={(value) => {
                        if (!value) return;
                        const next = value as InsightAggregation;
                        setChartAggregation(next);
                        if (next === "games" && chartDimension === "phase") {
                          setChartDimension("opening");
                        }
                      }}
                    />
                  </Group>
                  {chartData.length === 0 ? (
                    <Text size="xs" c="dimmed">
                      {t("Insights.NoChartData")}
                    </Text>
                  ) : chartIsOrdered ? (
                    <div style={{ width: "100%", height: 220 }}>
                      <ResponsiveContainer width="100%" height="100%">
                        <LineChart
                          data={chartData}
                          margin={{ top: 6, right: 12, bottom: 2, left: -12 }}
                        >
                          <CartesianGrid
                            strokeDasharray="3 3"
                            stroke="var(--ui-border-subtle)"
                            vertical={false}
                          />
                          <XAxis
                            dataKey="label"
                            interval={0}
                            tickFormatter={(value) =>
                              t(INSIGHT_CHART_LABEL_KEYS[String(value)] ?? String(value))
                            }
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <YAxis
                            tickFormatter={(value) => chartFormat(Number(value))}
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <RechartsTooltip
                            contentStyle={{
                              background: "var(--ui-surface)",
                              border: "1px solid var(--ui-border)",
                              borderRadius: "var(--ui-radius-sm)",
                              fontSize: 12,
                            }}
                            formatter={(value: unknown) => [
                              chartFormat(Number(value)),
                              chartMetricLabel,
                            ]}
                          />
                          <Line
                            type="monotone"
                            dataKey="value"
                            stroke="var(--ui-accent)"
                            strokeWidth={2}
                            dot={{ r: 3 }}
                            activeDot={{ r: 5 }}
                          />
                        </LineChart>
                      </ResponsiveContainer>
                    </div>
                  ) : (
                    <div
                      style={{ width: "100%", height: Math.max(180, chartData.length * 26 + 40) }}
                    >
                      <ResponsiveContainer width="100%" height="100%">
                        <BarChart
                          data={chartData}
                          layout="vertical"
                          margin={{ top: 4, right: 20, bottom: 4, left: 8 }}
                          barCategoryGap={6}
                        >
                          <CartesianGrid
                            strokeDasharray="3 3"
                            stroke="var(--ui-border-subtle)"
                            horizontal={false}
                          />
                          <XAxis
                            type="number"
                            tickFormatter={(value) => chartFormat(Number(value))}
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <YAxis
                            type="category"
                            dataKey="label"
                            width={140}
                            tickFormatter={(value) =>
                              truncate(t(INSIGHT_CHART_LABEL_KEYS[String(value)] ?? String(value)))
                            }
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <RechartsTooltip
                            contentStyle={{
                              background: "var(--ui-surface)",
                              border: "1px solid var(--ui-border)",
                              borderRadius: "var(--ui-radius-sm)",
                              fontSize: 12,
                            }}
                            formatter={(
                              value: unknown,
                              _name: unknown,
                              item: { payload?: { games?: number } },
                            ) => [
                              t("Insights.BarTooltip", {
                                value: chartFormat(Number(value)),
                                count: item?.payload?.games ?? 0,
                              }),
                              chartMetricLabel,
                            ]}
                          />
                          <Bar
                            dataKey="value"
                            fill="var(--ui-accent)"
                            radius={[0, 4, 4, 0]}
                            maxBarSize={18}
                          />
                        </BarChart>
                      </ResponsiveContainer>
                    </div>
                  )}
                </div>

                {insights.trends.length > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.Trends")}</span>
                      <span className={classes.meta}>{t("Insights.TrendsMeta")}</span>
                    </div>
                    <Table
                      highlightOnHover
                      horizontalSpacing="sm"
                      verticalSpacing={6}
                      className={classes.table}
                    >
                      <Table.Thead>
                        <Table.Tr>
                          <Table.Th>{t("Insights.Measure")}</Table.Th>
                          <Table.Th>{t("Insights.Slope")}</Table.Th>
                          <Table.Th>R²</Table.Th>
                          <Table.Th>t</Table.Th>
                          <Table.Th>{t("Common.Games")}</Table.Th>
                        </Table.Tr>
                      </Table.Thead>
                      <Table.Tbody>
                        {insights.trends.map((trend) => (
                          <Table.Tr key={trend.label}>
                            <Table.Td>{t(TREND_LABEL_KEYS[trend.label] ?? trend.label)}</Table.Td>
                            <Table.Td>
                              <Text size="xs" ff="monospace" fw={600}>
                                {trend.slope > 0 ? "+" : ""}
                                {trend.slope} {trend.unit}
                              </Text>
                            </Table.Td>
                            <Table.Td>{trend.r2.toFixed(2)}</Table.Td>
                            <Table.Td>{trend.t.toFixed(2)}</Table.Td>
                            <Table.Td>{trend.samples}</Table.Td>
                          </Table.Tr>
                        ))}
                      </Table.Tbody>
                    </Table>
                  </div>
                )}

                <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
                  {insights.pieceErrors.length > 0 && (
                    <div className={classes.section}>
                      <div className={classes.sectionHeader}>
                        <span className={classes.sectionTitle}>{t("Insights.ErrorsByPiece")}</span>
                        <span className={classes.meta}>
                          {t("Insights.MovesCount", {
                            count: insights.pieceErrors.reduce(
                              (sum, piece) => sum + piece.moves,
                              0,
                            ),
                          })}
                        </span>
                      </div>
                      <Table
                        highlightOnHover
                        horizontalSpacing="sm"
                        verticalSpacing={6}
                        className={classes.table}
                      >
                        <Table.Thead>
                          <Table.Tr>
                            <Table.Th>{t("Insights.Piece")}</Table.Th>
                            <Table.Th>{t("Insights.Moves")}</Table.Th>
                            <Table.Th>?!</Table.Th>
                            <Table.Th>?</Table.Th>
                            <Table.Th>??</Table.Th>
                            <Table.Th>{t("Insights.AvgLoss")}</Table.Th>
                          </Table.Tr>
                        </Table.Thead>
                        <Table.Tbody>
                          {insights.pieceErrors.map((piece) => (
                            <Table.Tr key={piece.role}>
                              <Table.Td>{t(PIECE_ROLE_KEYS[piece.role] ?? piece.role)}</Table.Td>
                              <Table.Td>{piece.moves}</Table.Td>
                              <Table.Td>{piece.inaccuracies}</Table.Td>
                              <Table.Td>{piece.mistakes}</Table.Td>
                              <Table.Td>{piece.blunders}</Table.Td>
                              <Table.Td>{piece.avgLossCp.toFixed(1)}</Table.Td>
                            </Table.Tr>
                          ))}
                        </Table.Tbody>
                      </Table>
                    </div>
                  )}

                  {insights.timePressure.length > 0 && (
                    <div className={classes.section}>
                      <div className={classes.sectionHeader}>
                        <span className={classes.sectionTitle}>{t("Insights.TimePressure")}</span>
                        <span className={classes.meta}>{t("Insights.TimePressureMeta")}</span>
                      </div>
                      <Table
                        highlightOnHover
                        horizontalSpacing="sm"
                        verticalSpacing={6}
                        className={classes.table}
                      >
                        <Table.Thead>
                          <Table.Tr>
                            <Table.Th>{t("Insights.Clock")}</Table.Th>
                            <Table.Th>{t("Insights.Moves")}</Table.Th>
                            <Table.Th>{t("Insights.AvgLoss")}</Table.Th>
                            <Table.Th>{t("Insights.ErrorRate")}</Table.Th>
                          </Table.Tr>
                        </Table.Thead>
                        <Table.Tbody>
                          {insights.timePressure.map((bucket) => (
                            <Table.Tr key={bucket.bucket}>
                              <Table.Td>
                                {t(CLOCK_BUCKET_KEYS[bucket.bucket] ?? bucket.bucket)}
                                <div className={classes.meta}>
                                  {t("Insights.UpToClock", {
                                    clock: `${Math.round(bucket.maxClockPct)}%`,
                                  })}
                                </div>
                              </Table.Td>
                              <Table.Td>{bucket.moves}</Table.Td>
                              <Table.Td>{bucket.avgLossCp.toFixed(1)}</Table.Td>
                              <Table.Td>{bucket.errorRate.toFixed(0)}%</Table.Td>
                            </Table.Tr>
                          ))}
                        </Table.Tbody>
                      </Table>
                    </div>
                  )}
                </SimpleGrid>

                {insights.squareErrors.length > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.ErrorHeatmap")}</span>
                      <span className={classes.meta}>{t("Insights.HeatmapMeta")}</span>
                    </div>
                    <div className={classes.heatmap}>
                      {heatSquares.map((square) => {
                        const stat = squareIndex.get(square);
                        const ratio = stat ? Math.min(1, stat.avgLossCp / maxSquareLoss) : 0;
                        return (
                          <div
                            key={square}
                            className={classes.heatCell}
                            data-empty={!stat || undefined}
                            title={
                              stat
                                ? t("Insights.SquareTooltip", {
                                    square,
                                    loss: stat.avgLossCp,
                                    errors: stat.errors,
                                    moves: stat.moves,
                                  })
                                : square
                            }
                          >
                            {stat && (
                              <div
                                className={classes.heatFill}
                                style={{ opacity: 0.08 + ratio * 0.72 }}
                              />
                            )}
                            <span>{square}</span>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}

                {insights.moveTimeline.length > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.ErrorTimeline")}</span>
                      <span className={classes.meta}>{t("Insights.TimelineMeta")}</span>
                    </div>
                    <div style={{ width: "100%", height: 200 }}>
                      <ResponsiveContainer width="100%" height="100%">
                        <LineChart
                          data={insights.moveTimeline}
                          margin={{ top: 6, right: 12, bottom: 2, left: -12 }}
                        >
                          <CartesianGrid
                            strokeDasharray="3 3"
                            stroke="var(--ui-border-subtle)"
                            vertical={false}
                          />
                          <XAxis
                            dataKey="bucket"
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <YAxis
                            tick={{ fontSize: 11, fill: "var(--ui-ink-subtle)" }}
                            tickLine={false}
                            axisLine={false}
                          />
                          <RechartsTooltip
                            contentStyle={{
                              background: "var(--ui-surface)",
                              border: "1px solid var(--ui-border)",
                              borderRadius: "var(--ui-radius-sm)",
                              fontSize: 12,
                            }}
                            formatter={(
                              value: unknown,
                              _name: unknown,
                              item: { payload?: { errorRate?: number } },
                            ) => [
                              t("Insights.TimelineTooltip", {
                                loss: Number(value).toFixed(1),
                                rate: item?.payload?.errorRate ?? 0,
                              }),
                              t("Insights.AverageLoss"),
                            ]}
                          />
                          <Line
                            type="monotone"
                            dataKey="avgLossCp"
                            stroke="var(--ui-accent)"
                            strokeWidth={1.75}
                            dot={{ r: 3 }}
                            activeDot={{ r: 5 }}
                          />
                        </LineChart>
                      </ResponsiveContainer>
                    </div>
                  </div>
                )}

                <div className={classes.section}>
                  <div className={classes.sectionHeader}>
                    <span className={classes.sectionTitle}>{t("Insights.PhaseAccuracy")}</span>
                  </div>
                  <Stack gap="sm">
                    <PhaseBar
                      label={t("Insights.Opening")}
                      sublabel={t("Insights.Moves1to12")}
                      phase={insights.phases.opening}
                    />
                    <PhaseBar
                      label={t("Board.Analysis.Middlegame")}
                      sublabel={t("Insights.Moves13to30")}
                      phase={insights.phases.middlegame}
                    />
                    <PhaseBar
                      label={t("Board.Analysis.Endgame")}
                      sublabel={t("Insights.Moves31plus")}
                      phase={insights.phases.endgame}
                    />
                  </Stack>
                </div>

                <DatabaseInsightsDeep insights={insights} />

                <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.ResultsByColor")}</span>
                    </div>
                    <Stack gap="sm">
                      {[
                        {
                          label: t("Databases.Side.White"),
                          record: insights.whiteRecord,
                          games: insights.whiteGames,
                        },
                        {
                          label: t("Databases.Side.Black"),
                          record: insights.blackRecord,
                          games: insights.blackGames,
                        },
                      ].map(({ label, record, games }) => {
                        const score = scorePctOf(record);
                        const decided = record.wins + record.draws + record.losses;
                        const share = (n: number) => (decided > 0 ? (n / decided) * 100 : 0);
                        return (
                          <div key={label} className={classes.phaseRow}>
                            <div className={classes.phaseHeader}>
                              <Text size="sm" fw={500}>
                                {label}
                              </Text>
                              <Text size="xs" ff="monospace" c="dimmed">
                                {t("Insights.ColorRecordLine", {
                                  wins: record.wins,
                                  draws: record.draws,
                                  losses: record.losses,
                                  score,
                                  games,
                                })}
                              </Text>
                            </div>
                            <Progress.Root size={6} radius="xl">
                              <Progress.Section value={share(record.wins)} color="teal" />
                              <Progress.Section value={share(record.draws)} color="gray" />
                              <Progress.Section value={share(record.losses)} color="red" />
                            </Progress.Root>
                          </div>
                        );
                      })}
                    </Stack>
                  </div>
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.GameEndings")}</span>
                      <span className={classes.meta}>
                        {t("Insights.GamesCount", {
                          count: insights.terminations.reduce((sum, t) => sum + t.count, 0),
                        })}
                      </span>
                    </div>
                    {insights.terminations.length === 0 ? (
                      <Text size="xs" c="dimmed">
                        {t("Insights.NoTerminationData")}
                      </Text>
                    ) : (
                      <Stack gap={8}>
                        {insights.terminations.map((term) => {
                          const total = insights.terminations.reduce((sum, x) => sum + x.count, 0);
                          return (
                            <div key={term.key} className={classes.phaseRow}>
                              <div className={classes.phaseHeader}>
                                <Text size="sm">{t(TERMINATION_KEYS[term.key] ?? term.key)}</Text>
                                <Text size="xs" ff="monospace" c="dimmed">
                                  {term.count} · {Math.round((term.count / total) * 100)}%
                                </Text>
                              </div>
                              <Progress
                                value={(term.count / total) * 100}
                                color="blue"
                                size={6}
                                radius="xl"
                              />
                            </div>
                          );
                        })}
                      </Stack>
                    )}
                  </div>
                </SimpleGrid>

                <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>
                        {t("Insights.ResultsByTimeControl")}
                      </span>
                    </div>
                    {insights.speedRecords.length === 0 ? (
                      <Text size="xs" c="dimmed">
                        {t("Insights.NoTimeControlData")}
                      </Text>
                    ) : (
                      <Stack gap="sm">
                        {insights.speedRecords.map(({ speed, record }) => {
                          const decided = record.wins + record.draws + record.losses;
                          const share = (n: number) => (decided > 0 ? (n / decided) * 100 : 0);
                          return (
                            <div key={speed} className={classes.phaseRow}>
                              <div className={classes.phaseHeader}>
                                <Text size="sm" fw={500}>
                                  {t(GAME_SPEED_KEYS[speed])}
                                </Text>
                                <Text size="xs" ff="monospace" c="dimmed">
                                  {record.wins}W · {record.draws}D · {record.losses}L ·{" "}
                                  {scorePctOf(record)}%
                                </Text>
                              </div>
                              <Progress.Root size={6} radius="xl">
                                <Progress.Section value={share(record.wins)} color="teal" />
                                <Progress.Section value={share(record.draws)} color="gray" />
                                <Progress.Section value={share(record.losses)} color="red" />
                              </Progress.Root>
                            </div>
                          );
                        })}
                      </Stack>
                    )}
                  </div>
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Board.Analysis.FirstMoves")}</span>
                      <span className={classes.meta}>
                        {t("Insights.DistinctCount", { count: insights.firstMoves.length })}
                      </span>
                    </div>
                    {insights.firstMoves.length === 0 ? (
                      <Text size="xs" c="dimmed">
                        {t("Insights.NoMovesRecorded")}
                      </Text>
                    ) : (
                      <Stack gap={6}>
                        {insights.firstMoves.slice(0, 8).map((entry) => (
                          <Group key={entry.move} justify="space-between" wrap="nowrap" gap="sm">
                            <Text size="sm" ff="monospace">
                              {entry.move}
                            </Text>
                            <Group gap={10} wrap="nowrap">
                              <Text size="xs" c="dimmed" ff="monospace">
                                {entry.scorePct.toFixed(0)}%
                              </Text>
                              <Text size="xs" c="dimmed" ff="monospace">
                                {t("Insights.GamesShort", { count: entry.games })}
                              </Text>
                            </Group>
                          </Group>
                        ))}
                      </Stack>
                    )}
                  </div>
                </SimpleGrid>

                <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.MovePatterns")}</span>
                    </div>
                    <Stack gap={6}>
                      {(
                        [
                          [t("Insights.Captures"), insights.movePatterns.captures],
                          [t("Insights.Checks"), insights.movePatterns.checks],
                          [t("Insights.Checkmates"), insights.movePatterns.mates],
                          [t("Insights.Castles"), insights.movePatterns.castles],
                          [t("Insights.Promotions"), insights.movePatterns.promotions],
                        ] as [string, number][]
                      ).map(([label, value]) => (
                        <Group key={label} justify="space-between" wrap="nowrap">
                          <Text size="sm">{label}</Text>
                          <Text size="sm" ff="monospace" fw={600}>
                            {value.toLocaleString()}
                          </Text>
                        </Group>
                      ))}
                    </Stack>
                  </div>
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.GameLength")}</span>
                    </div>
                    {insights.gameLength === null ? (
                      <Text size="xs" c="dimmed">
                        {t("Insights.NoGameLengthData")}
                      </Text>
                    ) : (
                      <Stack gap={6}>
                        {(
                          [
                            [
                              t("Insights.AverageGame"),
                              t("Insights.Plies", { count: insights.gameLength.avgPlies }),
                            ],
                            [
                              t("Insights.AverageWin"),
                              insights.gameLength.avgWinPlies !== null
                                ? t("Insights.Plies", { count: insights.gameLength.avgWinPlies })
                                : "—",
                            ],
                            [
                              t("Insights.AverageLostGame"),
                              insights.gameLength.avgLossPlies !== null
                                ? t("Insights.Plies", { count: insights.gameLength.avgLossPlies })
                                : "—",
                            ],
                          ] as [string, string][]
                        ).map(([label, value]) => (
                          <Group key={label} justify="space-between" wrap="nowrap">
                            <Text size="sm">{label}</Text>
                            <Text size="sm" ff="monospace" fw={600}>
                              {value}
                            </Text>
                          </Group>
                        ))}
                      </Stack>
                    )}
                  </div>
                </SimpleGrid>

                <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.Strengths")}</span>
                    </div>
                    {insights.strengths.length === 0 ? (
                      <Text size="xs" c="dimmed">
                        {t("Insights.NoStrengths")}
                      </Text>
                    ) : (
                      <Group gap={4} wrap="wrap">
                        {insights.strengths.map((item) => (
                          <Badge
                            key={item}
                            size="xs"
                            variant="light"
                            color="teal"
                            title={item}
                            maw="100%"
                            tt="none"
                            styles={{ label: { overflow: "hidden", textOverflow: "ellipsis" } }}
                          >
                            {item}
                          </Badge>
                        ))}
                      </Group>
                    )}
                  </div>
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>{t("Insights.Weaknesses")}</span>
                    </div>
                    {insights.weaknesses.length === 0 ? (
                      <Text size="xs" c="dimmed">
                        {t("Insights.NoWeaknesses")}
                      </Text>
                    ) : (
                      <Group gap={4} wrap="wrap">
                        {insights.weaknesses.map((item) => (
                          <Badge
                            key={item}
                            size="xs"
                            variant="light"
                            color="red"
                            title={item}
                            maw="100%"
                            tt="none"
                            styles={{ label: { overflow: "hidden", textOverflow: "ellipsis" } }}
                          >
                            {item}
                          </Badge>
                        ))}
                      </Group>
                    )}
                  </div>
                </SimpleGrid>

                <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
                  <OpeningList
                    title={t("Insights.BestOpenings")}
                    openings={insights.bestOpenings}
                  />
                  <OpeningList
                    title={t("Insights.OpeningsToReview")}
                    openings={insights.worstOpenings}
                  />
                </SimpleGrid>

                {insights.openings.length > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>
                        {t("Insights.OpeningPerformance")}
                      </span>
                      <span className={classes.meta}>
                        {t("Insights.OpeningsCount", { count: insights.openings.length })}
                      </span>
                    </div>
                    <Table
                      highlightOnHover
                      horizontalSpacing="sm"
                      verticalSpacing={6}
                      className={classes.table}
                    >
                      <Table.Thead>
                        <Table.Tr>
                          <Table.Th>{t("Insights.Opening")}</Table.Th>
                          <Table.Th>{t("Common.Games")}</Table.Th>
                          <Table.Th>{t("Insights.Wdl")}</Table.Th>
                          <Table.Th>{t("Insights.Score")}</Table.Th>
                          <Table.Th>{t("Insights.AvgAccuracy")}</Table.Th>
                        </Table.Tr>
                      </Table.Thead>
                      <Table.Tbody>
                        {insights.openings.slice(0, 20).map((op) => (
                          <Table.Tr key={op.key}>
                            <Table.Td>{op.key}</Table.Td>
                            <Table.Td>{op.games}</Table.Td>
                            <Table.Td>
                              {op.wins} / {op.draws} / {op.losses}
                            </Table.Td>
                            <Table.Td>{op.scorePct.toFixed(1)}%</Table.Td>
                            <Table.Td>
                              <Text
                                size="xs"
                                fw={600}
                                ff="monospace"
                                c={accuracyColor(op.avgAccuracy)}
                              >
                                {op.avgAccuracy !== null ? `${op.avgAccuracy.toFixed(1)}%` : "—"}
                              </Text>
                            </Table.Td>
                          </Table.Tr>
                        ))}
                      </Table.Tbody>
                    </Table>
                  </div>
                )}

                {insights.transpositions.length > 0 && (
                  <div className={classes.section}>
                    <div className={classes.sectionHeader}>
                      <span className={classes.sectionTitle}>
                        {t("Insights.TranspositionClusters")}
                      </span>
                      <span className={classes.meta}>{t("Insights.TranspositionMeta")}</span>
                    </div>
                    <Table
                      highlightOnHover
                      horizontalSpacing="sm"
                      verticalSpacing={6}
                      className={classes.table}
                    >
                      <Table.Thead>
                        <Table.Tr>
                          <Table.Th>{t("Insights.OpeningsSharingPosition")}</Table.Th>
                          <Table.Th>{t("Common.Games")}</Table.Th>
                          <Table.Th>{t("Insights.Score")}</Table.Th>
                        </Table.Tr>
                      </Table.Thead>
                      <Table.Tbody>
                        {insights.transpositions.map((cluster) => (
                          <Table.Tr key={cluster.key}>
                            <Table.Td>{cluster.openings.join(" · ")}</Table.Td>
                            <Table.Td>{cluster.games}</Table.Td>
                            <Table.Td>{cluster.scorePct.toFixed(0)}%</Table.Td>
                          </Table.Tr>
                        ))}
                      </Table.Tbody>
                    </Table>
                  </div>
                )}
              </>
            )}
          </>
        )}
      </Stack>
    </ScrollArea>
  );
}

export default DatabaseInsightsPanel;
