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
import { useContext, useEffect, useMemo, useState } from "react";
import {
  Bar,
  BarChart,
  CartesianGrid,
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
import {
  buildInsightChart,
  computePlayerInsights,
  detectAccountPlayer,
  formatInsightsDate,
  INSIGHT_AGGREGATIONS,
  INSIGHT_DIMENSIONS,
  INSIGHT_METRICS,
  type InsightAggregation,
  type InsightDimensionKey,
  type InsightMetricKey,
  listPlayersFromGames,
  parseInsightsDate,
  type OpeningPerformance,
  type PhaseAccuracy,
} from "@/utils/databaseInsights";
import { MAX_ELO, query_games } from "@/utils/db";
import {
  type GameSpeed,
  GAME_SPEEDS,
  matchesDatasetFilters,
} from "@/utils/datasetAnalysis";
import { DatabaseViewStateContext } from "./DatabaseViewStateContext";
import classes from "./DatabaseInsightsPanel.module.css";

const DEFAULT_SAMPLE_LIMIT = 500;
const PAGE_SIZE = 500;
const DAY_MS = 86_400_000;

type ScopeMode = "recent" | "all" | "range";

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

function truncate(value: string, max = 18): string {
  return value.length > max ? `${value.slice(0, max - 1)}…` : value;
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

  const games: NormalizedGame[] = [];
  const seen = new Set<number>();
  let total = 0;

  for (let page = 1; ; page += 1) {
    const res = await query_games(file, {
      ...insightsQueryBase(),
      start_date: mode === "range" ? startDate : undefined,
      end_date: mode === "range" ? endDate : undefined,
      options: {
        sort: "id",
        direction: "asc",
        pageSize: PAGE_SIZE,
        page,
        skipCount: page > 1,
      },
    });
    if (page === 1) total = res.count ?? res.data.length;
    for (const game of res.data) {
      if (!seen.has(game.id)) {
        seen.add(game.id);
        games.push(game);
      }
    }
    if (res.data.length < PAGE_SIZE || games.length >= total) break;
  }

  games.sort((a, b) => (b.date ?? "").localeCompare(a.date ?? ""));
  return { data: games, count: total };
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
            ? `${phase.accuracy.toFixed(1)}% · ${phase.acpl?.toFixed(1) ?? "—"} ACPL · ${phase.moveCount} moves`
            : "No data"}
        </Text>
      </div>
      <Progress value={phase.accuracy ?? 0} color={color} size={6} radius="xl" />
    </div>
  );
}

function OpeningList({ title, openings }: { title: string; openings: OpeningPerformance[] }) {
  return (
    <div className={classes.section}>
      <div className={classes.sectionHeader}>
        <span className={classes.sectionTitle}>{title}</span>
      </div>
      {openings.length === 0 ? (
        <Text size="xs" c="dimmed">
          No opening headers available in sampled games.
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
                  {op.games}g
                </Text>
              </Group>
            </Group>
          ))}
        </Stack>
      )}
    </div>
  );
}

function DatabaseInsightsPanel() {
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

  const [draftRange, setDraftRange] = useState<[number, number]>([0, 0]);
  const [committedRange, setCommittedRange] = useState<[number, number]>([0, 0]);

  useEffect(() => {
    if (!boundsMs) {
      setDraftRange([0, 0]);
      setCommittedRange([0, 0]);
      return;
    }
    const fullRange: [number, number] = [0, boundsMs.maxDay];
    setDraftRange(fullRange);
    setCommittedRange(fullRange);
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
  );

  const games = data?.data ?? [];
  const filteredGames = useMemo(
    () => games.filter((game) => matchesDatasetFilters(game, { variants: variantScope, speeds: speedFilters })),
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

  const insights = useMemo(() => {
    if (!activePlayer || filteredGames.length === 0) return null;
    return computePlayerInsights(filteredGames, activePlayer);
  }, [filteredGames, activePlayer]);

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
  const chartIsOrdered =
    chartDimension === "phase" ||
    chartDimension === "opponentRating" ||
    chartDimension === "form" ||
    chartDimension === "month";
  const chartDimensionInfo =
    INSIGHT_DIMENSIONS.find((item) => item.key === chartDimension) ?? INSIGHT_DIMENSIONS[0];
  const chartFormat =
    chartAggregation === "games"
      ? (value: number) => `${Math.round(value)}`
      : chartMetricInfo.format;
  const chartTitle =
    chartAggregation === "games"
      ? `Games by ${chartDimensionInfo.label.toLowerCase()}`
      : `${chartMetricInfo.label} by ${chartDimensionInfo.label.toLowerCase()}`;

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

  const formatDay = (offset: number, start: number) =>
    new Date(start + offset * DAY_MS).toLocaleDateString(undefined, {
      month: "short",
      day: "numeric",
      year: "numeric",
      timeZone: "UTC",
    });

  const scopeSummary = isLoading
    ? "Loading games…"
    : error
      ? "Could not load games."
      : scopeMode === "recent"
        ? `Showing metrics from the ${games.length.toLocaleString()} most recent games${
            databaseTotal > games.length ? ` of ${databaseTotal.toLocaleString()} total` : ""
          }.`
        : scopeMode === "all"
          ? `Analyzing all ${games.length.toLocaleString()} games in this database.`
          : `Analyzing ${games.length.toLocaleString()} games${
              boundsMs
                ? ` from ${formatDay(committedRange[0], boundsMs.start)} to ${formatDay(Math.min(committedRange[1], boundsMs.maxDay), boundsMs.start)}`
                : ""
            }${databaseTotal > games.length ? ` (of ${databaseTotal.toLocaleString()} total)` : ""}.`;

  const qualityTiles = insights
    ? [
        { label: "Brilliant", value: insights.moveCounts.brilliant, color: "cyan" },
        { label: "Good", value: insights.moveCounts.good, color: "teal" },
        { label: "Interesting", value: insights.moveCounts.interesting, color: "blue" },
        { label: "Inaccuracy", value: insights.moveCounts.inaccuracy, color: "yellow" },
        { label: "Mistake", value: insights.moveCounts.mistake, color: "orange" },
        { label: "Blunder", value: insights.moveCounts.blunder, color: "red" },
        { label: "Miss", value: insights.moveCounts.miss, color: "grape" },
      ]
    : [];
  const totalTagged = qualityTiles.reduce((sum, tile) => sum + tile.value, 0);

  return (
    <ScrollArea h="100%" offsetScrollbars>
      <Stack gap="sm" pr="xs" pb="md" className={classes.panel}>
        <Paper withBorder p="sm" radius="sm" className={classes.toolbar}>
          <Stack gap="sm">
            <Group justify="space-between" align="flex-end" wrap="wrap" gap="sm">
              <Group align="flex-end" gap="sm" wrap="wrap">
                <Select
                  label="Player"
                  size="xs"
                  placeholder="Select a player to inspect"
                  searchable
                  value={activePlayer}
                  onChange={setSelectedPlayer}
                  data={players.map((p) => ({
                    value: p.name,
                    label: `${p.name} (${p.count} games)`,
                  }))}
                  w={260}
                />
                {detectedAccount && (
                  <Badge mb={4} variant="light" color="blue" size="sm">
                    {detectedAccount.platform === "lichess"
                      ? "Lichess account"
                      : "Chess.com account"}
                  </Badge>
                )}
              </Group>
              <Group align="flex-end" gap="sm" wrap="wrap">
                <div>
                  <Text size="xs" fw={500} c="dimmed" mb={4}>
                    Scope
                  </Text>
                  <SegmentedControl
                    size="xs"
                    value={scopeMode}
                    onChange={(value) => setScopeMode(value as ScopeMode)}
                    data={[
                      { value: "recent", label: "Latest N" },
                      { value: "all", label: "All games" },
                      { value: "range", label: "Date range", disabled: !boundsMs },
                    ]}
                  />
                </div>
                {scopeMode === "recent" && (
                  <NumberInput
                    label="Games to analyze"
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
                  Variants
                </Text>
                <SegmentedControl
                  size="xs"
                  value={variantScope}
                  onChange={(value) =>
                    setVariantScope((value as "all" | "standard" | "variants" | null) ?? "all")
                  }
                  data={[
                    { value: "all", label: "All" },
                    { value: "standard", label: "Standard" },
                    { value: "variants", label: "Variants" },
                  ]}
                />
              </div>
              <Checkbox.Group
                label="Speed"
                size="xs"
                value={speedFilters}
                onChange={(value) => setSpeedFilters(value as GameSpeed[])}
              >
                <Group gap="md" mt={4}>
                  {GAME_SPEEDS.map((speed) => (
                    <Checkbox key={speed.value} value={speed.value} label={speed.label} />
                  ))}
                </Group>
              </Checkbox.Group>
            </Group>

            {scopeMode === "range" && boundsMs && (
              <Stack gap={2}>
                <Group justify="space-between">
                  <Text size="xs" c="dimmed">
                    Selected period
                  </Text>
                  <Text size="xs" c="dimmed" ff="monospace">
                    {formatDay(draftRange[0], boundsMs.start)} –{" "}
                    {formatDay(Math.min(draftRange[1], boundsMs.maxDay), boundsMs.start)}
                  </Text>
                </Group>
                {boundsMs.maxDay > 0 && (
                  <RangeSlider
                    pt="xs"
                    pb="xs"
                    size="xs"
                    color="gray.6"
                    thumbSize={12}
                    thumbFromLabel="Start date"
                    thumbToLabel="End date"
                    label={(value) => formatDay(value, boundsMs.start)}
                    value={[
                      Math.min(draftRange[0], boundsMs.maxDay),
                      Math.min(draftRange[1], boundsMs.maxDay),
                    ]}
                    onChange={setDraftRange}
                    onChangeEnd={(value) => setCommittedRange(value)}
                    min={0}
                    max={boundsMs.maxDay}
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
            )}

            <Text size="xs" c="dimmed">
              {scopeSummary}
              {filteredGames.length !== games.length
                ? ` · ${filteredGames.length.toLocaleString()} games after filters`
                : ""}
            </Text>
          </Stack>
        </Paper>

        {isLoading ? (
          <Center py="xl">
            <Stack align="center" gap="xs">
              <Loader size="sm" />
              <Text size="sm" c="dimmed">
                Computing accuracy and player insights…
              </Text>
            </Stack>
          </Center>
        ) : error ? (
          <Alert color="red" icon={<IconAlertTriangle size="1rem" />} title="Failed to load games">
            {error instanceof Error ? error.message : String(error)}
          </Alert>
        ) : games.length === 0 ? (
          <Center py="xl">
            <Text c="dimmed" size="sm">
              {scopeMode === "range"
                ? "No games found in the selected date range."
                : "No games found in this database."}
            </Text>
          </Center>
        ) : (
          insights && (
            <>
              {insights.analyzedGames === 0 && (
                <Alert icon={<IconInfoCircle size="1rem" />} color="blue" variant="light">
                  None of {insights.player}&apos;s games in this scope contain stored engine
                  evaluations ([%eval]). Run <strong>Analysis → Analyze Dataset</strong> to compute
                  real accuracy, ACPL, phase breakdowns, and blunder diagnostics.
                </Alert>
              )}

              <div className={classes.metrics}>
                <div className={classes.metric}>
                  <div className={classes.metricLabel}>Games &amp; score</div>
                  <div className={classes.metricValue}>{insights.games.toLocaleString()}</div>
                  <div className={classes.metricSub}>
                    {insights.wins}W · {insights.draws}D · {insights.losses}L ({insights.scorePct}%)
                  </div>
                </div>
                <div className={classes.metric}>
                  <div className={classes.metricLabel}>Overall accuracy</div>
                  <div
                    className={classes.metricValue}
                    style={{ color: accuracyInk(insights.avgAccuracy) }}
                  >
                    {insights.avgAccuracy !== null ? `${insights.avgAccuracy.toFixed(1)}%` : "—"}
                  </div>
                  <div className={classes.metricSub}>
                    {insights.analyzedGames} analyzed game
                    {insights.analyzedGames === 1 ? "" : "s"}
                  </div>
                </div>
                <div className={classes.metric}>
                  <div className={classes.metricLabel}>White / Black accuracy</div>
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
                    {insights.whiteGames}W · {insights.blackGames}B games
                  </div>
                </div>
                <div className={classes.metric}>
                  <div className={classes.metricLabel}>Avg centipawn loss</div>
                  <div className={classes.metricValue}>
                    {insights.avgAcpl !== null ? insights.avgAcpl.toFixed(1) : "—"}
                  </div>
                  <div className={classes.metricSub}>
                    W: {insights.whiteAcpl !== null ? insights.whiteAcpl.toFixed(1) : "—"} · B:{" "}
                    {insights.blackAcpl !== null ? insights.blackAcpl.toFixed(1) : "—"}
                  </div>
                </div>
                <div className={classes.metric}>
                  <div className={classes.metricLabel}>Performance</div>
                  <div className={classes.metricValue}>{insights.performanceRating ?? "—"}</div>
                  <div className={classes.metricSub}>
                    vs avg {insights.avgOpponentElo ?? "—"} · W {insights.whitePerformance ?? "—"} / B{" "}
                    {insights.blackPerformance ?? "—"}
                  </div>
                </div>
                <div className={classes.metric}>
                  <div className={classes.metricLabel}>Streaks</div>
                  <div className={classes.metricValue}>
                    {insights.longestWinStreak}W / {insights.longestLossStreak}L
                  </div>
                  <div className={classes.metricSub}>
                    current:{" "}
                    {insights.currentStreak > 0
                      ? `${insights.currentStreak}W`
                      : insights.currentStreak < 0
                        ? `${-insights.currentStreak}L`
                        : "—"}
                  </div>
                </div>
                <div className={classes.metric}>
                  <div className={classes.metricLabel}>Time per move</div>
                  <div className={classes.metricValue}>
                    {insights.timeManagement
                      ? `${insights.timeManagement.avgMoveSeconds.toFixed(1)}s`
                      : "—"}
                  </div>
                  <div className={classes.metricSub}>
                    {insights.timeManagement
                      ? `left W ${insights.timeManagement.finalWhiteSec !== null ? formatClock(insights.timeManagement.finalWhiteSec) : "—"} · B ${insights.timeManagement.finalBlackSec !== null ? formatClock(insights.timeManagement.finalBlackSec) : "—"}`
                      : "No clock data"}
                  </div>
                </div>
                <div className={classes.metric}>
                  <div className={classes.metricLabel}>Missed wins</div>
                  <div className={classes.metricValue}>{insights.moveCounts.miss}</div>
                  <div className={classes.metricSub}>winning positions thrown away</div>
                </div>
              </div>

              <div className={classes.section}>
                <div className={classes.sectionHeader}>
                  <span className={classes.sectionTitle}>Move quality distribution</span>
                  <span className={classes.meta}>{totalTagged.toLocaleString()} tagged moves</span>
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

              {insights.gameTrend.length >= 2 && (
                <div className={classes.section}>
                  <div className={classes.sectionHeader}>
                    <span className={classes.sectionTitle}>Accuracy trend</span>
                    <span className={classes.meta}>{insights.gameTrend.length} analyzed games</span>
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
                          formatter={(val: unknown) => [`${Number(val).toFixed(1)}%`, "Accuracy"]}
                          labelFormatter={(idx) => {
                            const row = insights.gameTrend[Number(idx) - 1];
                            return row ? `#${idx} vs ${row.opponent} (${row.color})` : `#${idx}`;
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

              {insights.ratingCurve.length >= 2 && (
                <div className={classes.section}>
                  <div className={classes.sectionHeader}>
                    <span className={classes.sectionTitle}>Rating performance</span>
                    <span className={classes.meta}>
                      {insights.estimatedRating !== null
                        ? `estimated Elo ${insights.estimatedRating}`
                        : ""}
                    </span>
                  </div>
                  <div style={{ width: "100%", height: 180 }}>
                    <ResponsiveContainer width="100%" height="100%">
                      <LineChart
                        data={insights.ratingCurve}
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
                            const row = insights.ratingCurve[Number(idx) - 1];
                            return row ? `#${idx} ${row.date}` : `#${idx}`;
                          }}
                        />
                        <Line
                          type="monotone"
                          dataKey="rollingPerformance"
                          name="Rolling performance"
                          stroke="var(--ui-accent)"
                          strokeWidth={1.75}
                          dot={false}
                          activeDot={{ r: 4 }}
                        />
                        <Line
                          type="monotone"
                          dataKey="opponentElo"
                          name="Opponent Elo"
                          stroke="var(--ui-ink-subtle)"
                          strokeWidth={1.25}
                          strokeDasharray="4 3"
                          dot={false}
                        />
                      </LineChart>
                    </ResponsiveContainer>
                  </div>
                </div>
              )}

              <div className={classes.section}>
                <div className={classes.sectionHeader}>
                  <span className={classes.sectionTitle}>Chart builder</span>
                  <span className={classes.meta}>{chartTitle}</span>
                </div>
                <Group gap="xs" mb="sm" wrap="wrap">
                  <Select
                    size="xs"
                    w={190}
                    aria-label="Chart metric"
                    data={INSIGHT_METRICS.map((item) => ({ value: item.key, label: item.label }))}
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
                    aria-label="Chart dimension"
                    data={INSIGHT_DIMENSIONS.map((item) => ({
                      value: item.key,
                      label: item.label,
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
                    aria-label="Chart aggregation"
                    data={INSIGHT_AGGREGATIONS.map((item) => ({
                      value: item.key,
                      label: item.label,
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
                    No analyzed games for this metric and dimension yet.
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
                            chartMetricInfo.label,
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
                  <div style={{ width: "100%", height: Math.max(180, chartData.length * 26 + 40) }}>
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
                          tickFormatter={(value) => truncate(String(value))}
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
                          formatter={(value: unknown, _name: unknown, item: { payload?: { games?: number } }) => [
                            `${chartFormat(Number(value))} · ${item?.payload?.games ?? 0} games`,
                            chartMetricInfo.label,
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
                    <span className={classes.sectionTitle}>Trends</span>
                    <span className={classes.meta}>least squares over your games</span>
                  </div>
                  <Table
                    highlightOnHover
                    horizontalSpacing="sm"
                    verticalSpacing={6}
                    className={classes.table}
                  >
                    <Table.Thead>
                      <Table.Tr>
                        <Table.Th>Measure</Table.Th>
                        <Table.Th>Slope</Table.Th>
                        <Table.Th>R²</Table.Th>
                        <Table.Th>t</Table.Th>
                        <Table.Th>Games</Table.Th>
                      </Table.Tr>
                    </Table.Thead>
                    <Table.Tbody>
                      {insights.trends.map((trend) => (
                        <Table.Tr key={trend.label}>
                          <Table.Td>{trend.label}</Table.Td>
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
                      <span className={classes.sectionTitle}>Errors by piece</span>
                      <span className={classes.meta}>
                        {insights.pieceErrors.reduce((sum, piece) => sum + piece.moves, 0)} moves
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
                          <Table.Th>Piece</Table.Th>
                          <Table.Th>Moves</Table.Th>
                          <Table.Th>?!</Table.Th>
                          <Table.Th>?</Table.Th>
                          <Table.Th>??</Table.Th>
                          <Table.Th>Avg loss</Table.Th>
                        </Table.Tr>
                      </Table.Thead>
                      <Table.Tbody>
                        {insights.pieceErrors.map((piece) => (
                          <Table.Tr key={piece.role}>
                            <Table.Td style={{ textTransform: "capitalize" }}>{piece.role}</Table.Td>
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
                      <span className={classes.sectionTitle}>Time pressure</span>
                      <span className={classes.meta}>by your own clock</span>
                    </div>
                    <Table
                      highlightOnHover
                      horizontalSpacing="sm"
                      verticalSpacing={6}
                      className={classes.table}
                    >
                      <Table.Thead>
                        <Table.Tr>
                          <Table.Th>Clock</Table.Th>
                          <Table.Th>Moves</Table.Th>
                          <Table.Th>Avg loss</Table.Th>
                          <Table.Th>Error rate</Table.Th>
                        </Table.Tr>
                      </Table.Thead>
                      <Table.Tbody>
                        {insights.timePressure.map((bucket) => (
                          <Table.Tr key={bucket.bucket}>
                            <Table.Td>
                              {bucket.bucket.replace(" quartile", "")}
                              <div className={classes.meta}>
                                up to {formatClock(bucket.maxClockSec)}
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
                    <span className={classes.sectionTitle}>Error heatmap</span>
                    <span className={classes.meta}>average loss by destination square</span>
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
                              ? `${square}: ${stat.avgLossCp} avg loss · ${stat.errors} errors in ${stat.moves} moves`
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
                    <span className={classes.sectionTitle}>Error timeline</span>
                    <span className={classes.meta}>average loss by move range</span>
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
                          formatter={(value: unknown, _name: unknown, item: { payload?: { errorRate?: number } }) => [
                            `${Number(value).toFixed(1)} cp · ${item?.payload?.errorRate ?? 0}% errors`,
                            "Average loss",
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
                  <span className={classes.sectionTitle}>Phase accuracy</span>
                </div>
                <Stack gap="sm">
                  <PhaseBar label="Opening" sublabel="Moves 1–12" phase={insights.phases.opening} />
                  <PhaseBar
                    label="Middlegame"
                    sublabel="Moves 13–30"
                    phase={insights.phases.middlegame}
                  />
                  <PhaseBar label="Endgame" sublabel="Moves 31+" phase={insights.phases.endgame} />
                </Stack>
              </div>

              <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
                <div className={classes.section}>
                  <div className={classes.sectionHeader}>
                    <span className={classes.sectionTitle}>Results by color</span>
                  </div>
                  <Stack gap="sm">
                    {[
                      { label: "White", record: insights.whiteRecord, games: insights.whiteGames },
                      { label: "Black", record: insights.blackRecord, games: insights.blackGames },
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
                              {record.wins}W · {record.draws}D · {record.losses}L · {score}% ·{" "}
                              {games}g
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
                    <span className={classes.sectionTitle}>Game endings</span>
                    <span className={classes.meta}>
                      {insights.terminations.reduce((sum, t) => sum + t.count, 0)} games
                    </span>
                  </div>
                  {insights.terminations.length === 0 ? (
                    <Text size="xs" c="dimmed">
                      No termination data in these games.
                    </Text>
                  ) : (
                    <Stack gap={8}>
                      {insights.terminations.map((t) => {
                        const total = insights.terminations.reduce((sum, x) => sum + x.count, 0);
                        return (
                          <div key={t.key} className={classes.phaseRow}>
                            <div className={classes.phaseHeader}>
                              <Text size="sm">{t.key}</Text>
                              <Text size="xs" ff="monospace" c="dimmed">
                                {t.count} · {Math.round((t.count / total) * 100)}%
                              </Text>
                            </div>
                            <Progress value={(t.count / total) * 100} color="blue" size={6} radius="xl" />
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
                    <span className={classes.sectionTitle}>Results by time control</span>
                  </div>
                  {insights.speedRecords.length === 0 ? (
                    <Text size="xs" c="dimmed">
                      No time control data in these games.
                    </Text>
                  ) : (
                    <Stack gap="sm">
                      {insights.speedRecords.map(({ speed, record }) => {
                        const decided = record.wins + record.draws + record.losses;
                        const share = (n: number) => (decided > 0 ? (n / decided) * 100 : 0);
                        return (
                          <div key={speed} className={classes.phaseRow}>
                            <div className={classes.phaseHeader}>
                              <Text size="sm" fw={500} tt="capitalize">
                                {speed}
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
                    <span className={classes.sectionTitle}>First moves</span>
                    <span className={classes.meta}>{insights.firstMoves.length} distinct</span>
                  </div>
                  {insights.firstMoves.length === 0 ? (
                    <Text size="xs" c="dimmed">
                      No moves recorded in these games.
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
                              {entry.games}g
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
                    <span className={classes.sectionTitle}>Move patterns</span>
                  </div>
                  <Stack gap={6}>
                    {(
                      [
                        ["Captures", insights.movePatterns.captures],
                        ["Checks", insights.movePatterns.checks],
                        ["Checkmates", insights.movePatterns.mates],
                        ["Castles", insights.movePatterns.castles],
                        ["Promotions", insights.movePatterns.promotions],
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
                    <span className={classes.sectionTitle}>Game length</span>
                  </div>
                  {insights.gameLength === null ? (
                    <Text size="xs" c="dimmed">
                      No game length data.
                    </Text>
                  ) : (
                    <Stack gap={6}>
                      {(
                        [
                          ["Average game", `${insights.gameLength.avgPlies} plies`],
                          [
                            "Average win",
                            insights.gameLength.avgWinPlies !== null
                              ? `${insights.gameLength.avgWinPlies} plies`
                              : "—",
                          ],
                          [
                            "Average loss",
                            insights.gameLength.avgLossPlies !== null
                              ? `${insights.gameLength.avgLossPlies} plies`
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
                    <span className={classes.sectionTitle}>Strengths</span>
                  </div>
                  {insights.strengths.length === 0 ? (
                    <Text size="xs" c="dimmed">
                      Analyze more games to surface clear strengths.
                    </Text>
                  ) : (
                    <ul className={classes.list}>
                      {insights.strengths.map((item) => (
                        <li key={item}>{item}</li>
                      ))}
                    </ul>
                  )}
                </div>
                <div className={classes.section}>
                  <div className={classes.sectionHeader}>
                    <span className={classes.sectionTitle}>Weaknesses</span>
                  </div>
                  {insights.weaknesses.length === 0 ? (
                    <Text size="xs" c="dimmed">
                      No major weaknesses flagged from the current scope.
                    </Text>
                  ) : (
                    <ul className={classes.list}>
                      {insights.weaknesses.map((item) => (
                        <li key={item}>{item}</li>
                      ))}
                    </ul>
                  )}
                </div>
              </SimpleGrid>

              <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
                <OpeningList title="Best openings" openings={insights.bestOpenings} />
                <OpeningList title="Openings to review" openings={insights.worstOpenings} />
              </SimpleGrid>

              {insights.openings.length > 0 && (
                <div className={classes.section}>
                  <div className={classes.sectionHeader}>
                    <span className={classes.sectionTitle}>Opening performance</span>
                    <span className={classes.meta}>{insights.openings.length} openings</span>
                  </div>
                  <Table
                    highlightOnHover
                    horizontalSpacing="sm"
                    verticalSpacing={6}
                    className={classes.table}
                  >
                    <Table.Thead>
                      <Table.Tr>
                        <Table.Th>Opening</Table.Th>
                        <Table.Th>Games</Table.Th>
                        <Table.Th>W / D / L</Table.Th>
                        <Table.Th>Score</Table.Th>
                        <Table.Th>Avg accuracy</Table.Th>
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
                    <span className={classes.sectionTitle}>Transposition clusters</span>
                    <span className={classes.meta}>same position after 8 plies</span>
                  </div>
                  <Table
                    highlightOnHover
                    horizontalSpacing="sm"
                    verticalSpacing={6}
                    className={classes.table}
                  >
                    <Table.Thead>
                      <Table.Tr>
                        <Table.Th>Openings sharing a position</Table.Th>
                        <Table.Th>Games</Table.Th>
                        <Table.Th>Score</Table.Th>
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
          )
        )}
      </Stack>
    </ScrollArea>
  );
}

export default DatabaseInsightsPanel;
