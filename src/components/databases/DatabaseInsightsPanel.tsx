import {
  Alert,
  Badge,
  Card,
  Center,
  Group,
  Loader,
  Progress,
  ScrollArea,
  Select,
  SimpleGrid,
  Stack,
  Table,
  Text,
  Title,
} from "@mantine/core";
import {
  IconAlertTriangle,
  IconChartBar,
  IconInfoCircle,
  IconSparkles,
  IconTrendingDown,
  IconTrendingUp,
} from "@tabler/icons-react";
import { useContext, useEffect, useMemo, useState } from "react";
import {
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
import {
  computePlayerInsights,
  detectAccountPlayer,
  listPlayersFromGames,
  type OpeningPerformance,
  type PhaseAccuracy,
} from "@/utils/databaseInsights";
import { MAX_ELO, query_games } from "@/utils/db";
import { DatabaseViewStateContext } from "./DatabaseViewStateContext";

const SAMPLE_LIMIT = 500;

function accuracyColor(value: number | null): string {
  if (value === null) return "gray";
  if (value >= 85) return "teal";
  if (value >= 75) return "blue";
  if (value >= 60) return "orange";
  return "red";
}

function PhaseBar({ label, sublabel, phase }: { label: string; sublabel: string; phase: PhaseAccuracy }) {
  const color = accuracyColor(phase.accuracy);
  return (
    <Stack gap={4}>
      <Group justify="space-between">
        <Group gap={6}>
          <Text size="sm" fw={500}>
            {label}
          </Text>
          <Text size="xs" c="dimmed">
            {sublabel}
          </Text>
        </Group>
        <Text size="sm" fw={600} c={phase.accuracy !== null ? color : "dimmed"}>
          {phase.accuracy !== null
            ? `${phase.accuracy.toFixed(1)}% (${phase.acpl?.toFixed(1) ?? "—"} ACPL · ${phase.moveCount} moves)`
            : "No data"}
        </Text>
      </Group>
      <Progress value={phase.accuracy ?? 0} color={color} size="md" radius="sm" />
    </Stack>
  );
}

function OpeningBadgeList({
  title,
  openings,
  color,
}: {
  title: string;
  openings: OpeningPerformance[];
  color: string;
}) {
  return (
    <Card withBorder p="sm" radius="xs">
      <Stack gap="xs">
        <Text size="sm" fw={600}>
          {title}
        </Text>
        {openings.length === 0 ? (
          <Text size="xs" c="dimmed">
            No opening headers available in sampled games.
          </Text>
        ) : (
          openings.map((op) => (
            <Group key={op.key} justify="space-between" wrap="nowrap">
              <Text size="xs" truncate style={{ maxWidth: "65%" }} title={op.key}>
                {op.key}
              </Text>
              <Group gap={6} wrap="nowrap">
                <Badge size="xs" variant="light" color={color}>
                  {op.scorePct.toFixed(0)}%
                </Badge>
                <Text size="xs" c="dimmed">
                  {op.games}g
                </Text>
              </Group>
            </Group>
          ))
        )}
      </Stack>
    </Card>
  );
}

function DatabaseInsightsPanel() {
  const store = useContext(DatabaseViewStateContext)!;
  const database = useStore(store, (s) => s.database);
  const file = database?.file;

  const { data, error, isLoading } = useSWR(
    file ? ["database-insights-games", file] : null,
    () =>
      query_games(file!, {
        player1: undefined,
        range1: [0, MAX_ELO],
        player2: undefined,
        range2: [0, MAX_ELO],
        sides: "WhiteBlack",
        outcome: undefined,
        position: undefined,
        options: {
          sort: "date",
          direction: "desc",
          pageSize: SAMPLE_LIMIT,
          page: 1,
          skipCount: false,
        },
      }),
  );

  const games = data?.data ?? [];
  const totalCount = data?.count ?? database?.game_count ?? games.length;

  const detectedAccount = useMemo(
    () => detectAccountPlayer(database?.title, database?.file, games),
    [database?.title, database?.file, games],
  );

  const players = useMemo(() => listPlayersFromGames(games), [games]);

  const [selectedPlayer, setSelectedPlayer] = useState<string | null>(null);

  useEffect(() => {
    if (detectedAccount) {
      setSelectedPlayer(detectedAccount.player);
    } else if (
      players.length > 0 &&
      (!selectedPlayer || !players.some((p) => p.name === selectedPlayer))
    ) {
      setSelectedPlayer(players[0].name);
    }
  }, [detectedAccount, players, selectedPlayer]);

  const insights = useMemo(() => {
    if (!selectedPlayer || games.length === 0) return null;
    return computePlayerInsights(games, selectedPlayer);
  }, [games, selectedPlayer]);

  if (isLoading) {
    return (
      <Center h="100%">
        <Stack align="center" gap="xs">
          <Loader size="md" />
          <Text size="sm" c="dimmed">
            Computing accuracy and player insights…
          </Text>
        </Stack>
      </Center>
    );
  }

  if (error) {
    return (
      <Alert color="red" icon={<IconAlertTriangle size="1rem" />} title="Failed to load games">
        {error instanceof Error ? error.message : String(error)}
      </Alert>
    );
  }

  if (games.length === 0) {
    return (
      <Center h="100%">
        <Text c="dimmed">No games found in this database.</Text>
      </Center>
    );
  }

  const qualityTiles = insights
    ? [
        { label: "Brilliant (!!)", value: insights.moveCounts.brilliant, color: "cyan" },
        { label: "Good / Great (!)", value: insights.moveCounts.good, color: "teal" },
        { label: "Interesting (!?)", value: insights.moveCounts.interesting, color: "blue" },
        { label: "Inaccuracies (?!)", value: insights.moveCounts.inaccuracy, color: "yellow" },
        { label: "Mistakes (?)", value: insights.moveCounts.mistake, color: "orange" },
        { label: "Blunders (??)", value: insights.moveCounts.blunder, color: "red" },
      ]
    : [];

  return (
    <ScrollArea h="100%" offsetScrollbars>
      <Stack gap="md" pr="xs" pb="md">
        <Group justify="space-between" align="flex-end" wrap="wrap">
          <Group gap="sm" align="center">
            <Select
              label="Player"
              placeholder="Select a player to inspect"
              searchable
              value={selectedPlayer}
              onChange={setSelectedPlayer}
              data={players.map((p) => ({
                value: p.name,
                label: `${p.name} (${p.count} games)`,
              }))}
              w={300}
            />
            {detectedAccount && (
              <Badge
                mt="lg"
                variant="light"
                color="blue"
                leftSection={<IconSparkles size="0.8rem" />}
              >
                {detectedAccount.platform === "lichess" ? "Lichess Account" : "Chess.com Account"}
              </Badge>
            )}
          </Group>
          <Text size="xs" c="dimmed">
            Showing metrics from {games.length} most recent games
            {totalCount > games.length ? ` (of ${totalCount.toLocaleString()} total)` : ""}
          </Text>
        </Group>

        {insights && insights.analyzedGames === 0 && (
          <Alert icon={<IconInfoCircle size="1rem" />} color="blue" variant="light">
            None of {insights.player}&apos;s games in this sample contain stored engine evaluations
            ([%eval]). Run <strong>Analysis → Analyze Dataset</strong> to compute real accuracy,
            ACPL, phase breakdowns, and blunder diagnostics.
          </Alert>
        )}

        {insights && (
          <>
            <SimpleGrid cols={{ base: 2, sm: 4 }} spacing="sm">
              <Card withBorder p="sm" radius="xs">
                <Text size="xs" c="dimmed">
                  Games &amp; Score
                </Text>
                <Title order={3} ff="monospace">{insights.games}</Title>
                <Text size="xs" c="dimmed" ff="monospace">
                  {insights.wins}W · {insights.draws}D · {insights.losses}L ({insights.scorePct}%)
                </Text>
              </Card>
              <Card withBorder p="sm" radius="xs">
                <Text size="xs" c="dimmed">
                  Overall Accuracy
                </Text>
                <Title order={3} ff="monospace" c={accuracyColor(insights.avgAccuracy)}>
                  {insights.avgAccuracy !== null ? `${insights.avgAccuracy.toFixed(1)}%` : "—"}
                </Title>
                <Text size="xs" c="dimmed">
                  {insights.analyzedGames} analyzed game{insights.analyzedGames === 1 ? "" : "s"}
                </Text>
              </Card>
              <Card withBorder p="sm" radius="xs">
                <Text size="xs" c="dimmed">
                  White / Black Accuracy
                </Text>
                <Group gap={6} mt={4}>
                  <Text size="lg" fw={700} ff="monospace" c={accuracyColor(insights.whiteAccuracy)}>
                    {insights.whiteAccuracy !== null ? `${insights.whiteAccuracy.toFixed(1)}%` : "—"}
                  </Text>
                  <Text size="sm" c="dimmed">
                    /
                  </Text>
                  <Text size="lg" fw={700} ff="monospace" c={accuracyColor(insights.blackAccuracy)}>
                    {insights.blackAccuracy !== null ? `${insights.blackAccuracy.toFixed(1)}%` : "—"}
                  </Text>
                </Group>
                <Text size="xs" c="dimmed">
                  {insights.whiteGames}W · {insights.blackGames}B games
                </Text>
              </Card>
              <Card withBorder p="sm" radius="xs">
                <Text size="xs" c="dimmed">
                  Avg Centipawn Loss
                </Text>
                <Title order={3} ff="monospace">
                  {insights.avgAcpl !== null ? insights.avgAcpl.toFixed(1) : "—"}
                </Title>
                <Text size="xs" c="dimmed" ff="monospace">
                  W: {insights.whiteAcpl !== null ? insights.whiteAcpl.toFixed(1) : "—"} · B:{" "}
                  {insights.blackAcpl !== null ? insights.blackAcpl.toFixed(1) : "—"}
                </Text>
              </Card>
            </SimpleGrid>

            <Card withBorder p="sm" radius="xs">
              <Stack gap="xs">
                <Group justify="space-between">
                  <Text size="xs" fw={600} tt="uppercase" lts={0.4} c="dimmed">
                    Move Quality Distribution
                  </Text>
                  <Text size="xs" c="dimmed" ff="monospace">
                    {qualityTiles.reduce((sum, tile) => sum + tile.value, 0)} tagged moves
                  </Text>
                </Group>
                {(() => {
                  const totalTagged = qualityTiles.reduce((sum, tile) => sum + tile.value, 0);
                  if (totalTagged === 0) return null;
                  return (
                    <Progress.Root size={8} radius="xs">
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
                  );
                })()}
                <SimpleGrid cols={{ base: 3, sm: 6 }} spacing={0}>
                  {qualityTiles.map((tile, idx) => (
                    <div
                      key={tile.label}
                      style={{
                        padding: "8px 10px",
                        borderLeft: idx === 0 ? "none" : "1px solid var(--ui-border-subtle)",
                      }}
                    >
                      <Text size="10.5px" c="dimmed" truncate>
                        {tile.label}
                      </Text>
                      <Text
                        size="lg"
                        fw={700}
                        ff="monospace"
                        c={tile.color}
                        style={{ fontVariantNumeric: "tabular-nums" }}
                      >
                        {tile.value}
                      </Text>
                    </div>
                  ))}
                </SimpleGrid>
              </Stack>
            </Card>

            {insights.gameTrend.length >= 2 && (
              <Card withBorder p="md" radius="xs">
                <Stack gap="xs">
                  <Group justify="space-between">
                    <Group gap="xs">
                      <IconChartBar size="1rem" />
                      <Text size="sm" fw={600}>
                        Accuracy Trend
                      </Text>
                    </Group>
                    <Text size="xs" c="dimmed" ff="monospace">
                      {insights.gameTrend.length} analyzed games
                    </Text>
                  </Group>
                  <div style={{ width: "100%", height: 190 }}>
                    <ResponsiveContainer width="100%" height="100%">
                      <LineChart
                        data={insights.gameTrend}
                        margin={{ top: 6, right: 12, bottom: 2, left: -12 }}
                      >
                        <CartesianGrid strokeDasharray="3 3" stroke="var(--ui-border-subtle)" />
                        <XAxis
                          dataKey="index"
                          tick={{ fontSize: 11, fill: "var(--ui-ink-muted)" }}
                          tickLine={false}
                        />
                        <YAxis
                          domain={[0, 100]}
                          tick={{ fontSize: 11, fill: "var(--ui-ink-muted)" }}
                          tickLine={false}
                        />
                        <RechartsTooltip
                          contentStyle={{
                            background: "var(--ui-surface)",
                            border: "1px solid var(--ui-border)",
                            borderRadius: 3,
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
                          strokeWidth={2}
                          dot={{ r: 2.5, fill: "var(--ui-accent)" }}
                          activeDot={{ r: 4 }}
                        />
                      </LineChart>
                    </ResponsiveContainer>
                  </div>
                </Stack>
              </Card>
            )}

            <Card withBorder p="md" radius="xs">
              <Stack gap="sm">
                <Group gap="xs">
                  <IconChartBar size="1rem" />
                  <Text size="sm" fw={600}>
                    Phase Accuracy
                  </Text>
                </Group>
                <PhaseBar label="Opening" sublabel="Moves 1–12" phase={insights.phases.opening} />
                <PhaseBar
                  label="Middlegame"
                  sublabel="Moves 13–30"
                  phase={insights.phases.middlegame}
                />
                <PhaseBar label="Endgame" sublabel="Moves 31+" phase={insights.phases.endgame} />
              </Stack>
            </Card>

            <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
              <Card withBorder p="md" radius="xs">
                <Stack gap="xs">
                  <Group gap="xs">
                    <IconTrendingUp size="1rem" color="var(--mantine-color-teal-6)" />
                    <Text size="sm" fw={600}>
                      Strengths
                    </Text>
                  </Group>
                  {insights.strengths.length === 0 ? (
                    <Text size="xs" c="dimmed">
                      Analyze more games to surface clear strengths.
                    </Text>
                  ) : (
                    insights.strengths.map((item) => (
                      <Text key={item} size="sm">
                        • {item}
                      </Text>
                    ))
                  )}
                </Stack>
              </Card>
              <Card withBorder p="md" radius="xs">
                <Stack gap="xs">
                  <Group gap="xs">
                    <IconTrendingDown size="1rem" color="var(--mantine-color-orange-6)" />
                    <Text size="sm" fw={600}>
                      Weaknesses
                    </Text>
                  </Group>
                  {insights.weaknesses.length === 0 ? (
                    <Text size="xs" c="dimmed">
                      No major weaknesses flagged from the current sample.
                    </Text>
                  ) : (
                    insights.weaknesses.map((item) => (
                      <Text key={item} size="sm">
                        • {item}
                      </Text>
                    ))
                  )}
                </Stack>
              </Card>
            </SimpleGrid>

            <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
              <OpeningBadgeList
                title="Best Openings"
                openings={insights.bestOpenings}
                color="teal"
              />
              <OpeningBadgeList
                title="Openings to Review"
                openings={insights.worstOpenings}
                color="orange"
              />
            </SimpleGrid>

            {insights.openings.length > 0 && (
              <Card withBorder p="md" radius="xs">
                <Text size="sm" fw={600} mb="xs">
                  Opening Performance ({insights.openings.length})
                </Text>
                <Table striped highlightOnHover withTableBorder>
                  <Table.Thead>
                    <Table.Tr>
                      <Table.Th>Opening</Table.Th>
                      <Table.Th>Games</Table.Th>
                      <Table.Th>W / D / L</Table.Th>
                      <Table.Th>Score</Table.Th>
                      <Table.Th>Avg Accuracy</Table.Th>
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
                          <Text size="sm" fw={600} c={accuracyColor(op.avgAccuracy)}>
                            {op.avgAccuracy !== null ? `${op.avgAccuracy.toFixed(1)}%` : "—"}
                          </Text>
                        </Table.Td>
                      </Table.Tr>
                    ))}
                  </Table.Tbody>
                </Table>
              </Card>
            )}
          </>
        )}
      </Stack>
    </ScrollArea>
  );
}

export default DatabaseInsightsPanel;
