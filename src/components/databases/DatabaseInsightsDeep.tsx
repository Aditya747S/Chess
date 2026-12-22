import { Badge, Group, Progress, ScrollArea, SimpleGrid, Stack, Table, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import type {
  ActivityMonth,
  InsightArchetype,
  PlayerInsights,
  SkillKey,
} from "@/utils/databaseInsights";
import classes from "./DatabaseInsightsPanel.module.css";

const PHASES = ["opening", "middlegame", "endgame"] as const;
type Phase = (typeof PHASES)[number];

const PHASE_KEYS: Record<Phase, string> = {
  opening: "Insights.Opening",
  middlegame: "Board.Analysis.Middlegame",
  endgame: "Board.Analysis.Endgame",
};

const PIECE_ORDER = ["king", "queen", "rook", "bishop", "knight", "pawn"];
const PIECE_KEYS: Record<string, string> = {
  king: "Scoutfish.Piece.King",
  queen: "Scoutfish.Piece.Queen",
  rook: "Scoutfish.Piece.Rook",
  bishop: "Scoutfish.Piece.Bishop",
  knight: "Scoutfish.Piece.Knight",
  pawn: "Scoutfish.Piece.Pawn",
};

export const SKILL_KEYS: Record<SkillKey, string> = {
  opening: "Insights.Deep.Skill.Opening",
  middlegame: "Insights.Deep.Skill.Middlegame",
  endgame: "Insights.Deep.Skill.Endgame",
  tactics: "Insights.Deep.Skill.Tactics",
  timeManagement: "Insights.Deep.Skill.TimeManagement",
  consistency: "Insights.Deep.Skill.Consistency",
  conversion: "Insights.Deep.Skill.Conversion",
};

export const ARCHETYPE_KEYS: Record<InsightArchetype, string> = {
  converter: "Insights.Deep.Archetype.Converter",
  streaky: "Insights.Deep.Archetype.Streaky",
  endgameGrinder: "Insights.Deep.Archetype.EndgameGrinder",
  openingExpert: "Insights.Deep.Archetype.OpeningExpert",
  timeScrambler: "Insights.Deep.Archetype.TimeScrambler",
  clutchDefender: "Insights.Deep.Archetype.ClutchDefender",
};

const pct = (value: number | null) => (value === null ? "–" : `${value.toFixed(1)}%`);
const num = (value: number | null) => (value === null ? "–" : value.toFixed(1));
const count = (value: number | null) => (value === null ? "–" : `${value}%`);

const MONTHS = Array.from({ length: 12 }, (_, index) => index + 1);

/**
 * One column per year, twelve month squares stacked in each. Scrolls
 * horizontally so long histories stay readable.
 */
function ActivityHeatmap({ activity, max }: { activity: ActivityMonth[]; max: number }) {
  const { t } = useTranslation();
  const byYear = new Map<number, number[]>();
  for (const entry of activity) {
    const [year, month] = entry.month.split(".").map(Number);
    if (!year || !month) continue;
    const months = byYear.get(year) ?? Array.from({ length: 12 }, () => 0);
    months[month - 1] = entry.games;
    byYear.set(year, months);
  }
  const years = [...byYear.keys()].sort((a, b) => a - b);
  if (years.length === 0) return null;
  const first = years[0];
  const last = years[years.length - 1];
  const range = Array.from({ length: last - first + 1 }, (_, index) => first + index);

  return (
    <div className={classes.activityWrap}>
      <div className={classes.activityAxis} aria-hidden="true">
        {MONTHS.map((month) => (
          <span key={month}>{month}</span>
        ))}
        <span />
      </div>
      <ScrollArea type="always" scrollbars="x" offsetScrollbars className={classes.activityScroll}>
        <div className={classes.activityHeat}>
          {range.map((year) => (
            <div key={year} className={classes.activityYear}>
              <div className={classes.activityMonths}>
                {MONTHS.map((month) => {
                  const games = byYear.get(year)?.[month - 1] ?? 0;
                  return (
                    <div
                      key={month}
                      className={classes.activityCell}
                      data-empty={games === 0 || undefined}
                      style={{ opacity: games === 0 ? 0.18 : 0.3 + (games / max) * 0.7 }}
                      title={`${year}.${String(month).padStart(2, "0")} · ${t(
                        "Insights.GamesShort",
                        { count: games },
                      )}`}
                    />
                  );
                })}
              </div>
              <Text size="xs" ff="monospace" c="dimmed">
                {year}
              </Text>
            </div>
          ))}
        </div>
      </ScrollArea>
    </div>
  );
}

/** Sections that need more than the headline metrics: pieces per phase, bands, endgames, form. */
export function DatabaseInsightsDeep({ insights }: { insights: PlayerInsights }) {
  const { t } = useTranslation();
  const {
    radar,
    archetypes,
    piecePhases,
    colorPhases,
    ratingBands,
    byResult,
    evalStates,
    endgameTypes,
    headToHead,
    openingRating,
    phaseTimes,
    errorClustering,
    tiltAccuracy,
    conversion,
    activity,
  } = insights;

  const pieces = PIECE_ORDER.filter((piece) => piecePhases.some((entry) => entry.piece === piece));
  const conversionRate =
    conversion.winningGames > 0
      ? Math.round((conversion.wonWinning / conversion.winningGames) * 100)
      : null;
  const saveRate =
    conversion.losingGames > 0
      ? Math.round((conversion.savedLosing / conversion.losingGames) * 100)
      : null;
  const maxActivity = Math.max(1, ...activity.map((entry) => entry.games));

  return (
    <Stack gap="md">
      {radar.length > 0 && (
        <div className={classes.section}>
          <div className={classes.sectionHeader}>
            <span className={classes.sectionTitle}>{t("Insights.Deep.Skills")}</span>
            <Group gap={4}>
              {archetypes.map((archetype) => (
                <Badge key={archetype} size="xs" variant="light" color="teal">
                  {t(ARCHETYPE_KEYS[archetype])}
                </Badge>
              ))}
            </Group>
          </div>
          <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="xs">
            {radar.map((entry) => (
              <div key={entry.skill}>
                <Group justify="space-between" gap="xs">
                  <Text size="xs">{t(SKILL_KEYS[entry.skill])}</Text>
                  <Text size="xs" fw={600} ff="monospace">
                    {entry.value}
                  </Text>
                </Group>
                <Progress value={entry.value} size={6} radius="xl" />
              </div>
            ))}
          </SimpleGrid>
        </div>
      )}

      {pieces.length > 0 && (
        <div className={classes.section}>
          <div className={classes.sectionHeader}>
            <span className={classes.sectionTitle}>{t("Insights.Deep.PiecePhase")}</span>
            <span className={classes.meta}>{t("Insights.Deep.AccuracyByMoves")}</span>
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
                {PHASES.map((phase) => (
                  <Table.Th key={phase}>{t(PHASE_KEYS[phase])}</Table.Th>
                ))}
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {pieces.map((piece) => (
                <Table.Tr key={piece}>
                  <Table.Td>{t(PIECE_KEYS[piece] ?? piece)}</Table.Td>
                  {PHASES.map((phase) => {
                    const entry = piecePhases.find(
                      (item) => item.piece === piece && item.phase === phase,
                    );
                    return (
                      <Table.Td key={phase}>
                        {entry ? (
                          <Text size="xs" ff="monospace">
                            {pct(entry.accuracy)}
                            <Text span size="xs" c="dimmed">
                              {" "}
                              · {entry.moves}
                            </Text>
                          </Text>
                        ) : (
                          "–"
                        )}
                      </Table.Td>
                    );
                  })}
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </div>
      )}

      {ratingBands.length > 0 && (
        <div className={classes.section}>
          <div className={classes.sectionHeader}>
            <span className={classes.sectionTitle}>{t("Insights.Deep.RatingBands")}</span>
            <span className={classes.meta}>{t("Insights.Deep.RatingBandsMeta")}</span>
          </div>
          <Table
            highlightOnHover
            horizontalSpacing="sm"
            verticalSpacing={6}
            className={classes.table}
          >
            <Table.Thead>
              <Table.Tr>
                <Table.Th>{t("Insights.Dimension.OpponentRating")}</Table.Th>
                <Table.Th>{t("Common.Games")}</Table.Th>
                <Table.Th>{t("Insights.Score")}</Table.Th>
                <Table.Th>{t("Board.Analysis.Accuracy")}</Table.Th>
                <Table.Th>{t("Insights.AvgLoss")}</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {ratingBands.map((band) => (
                <Table.Tr key={band.band}>
                  <Table.Td>{band.band}</Table.Td>
                  <Table.Td>{band.games}</Table.Td>
                  <Table.Td>{band.scorePct}%</Table.Td>
                  <Table.Td>{pct(band.accuracy)}</Table.Td>
                  <Table.Td>{num(band.acpl)}</Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </div>
      )}

      <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
        <div className={classes.section}>
          <div className={classes.sectionHeader}>
            <span className={classes.sectionTitle}>{t("Insights.Deep.EvalStates")}</span>
          </div>
          <Stack gap={8}>
            {evalStates.map((entry) => (
              <div key={entry.state} className={classes.phaseRow}>
                <div className={classes.phaseHeader}>
                  <Text size="sm">{t(`Insights.Deep.State.${entry.state}`)}</Text>
                  <Text size="xs" ff="monospace" c="dimmed">
                    {t("Insights.Deep.StateLine", {
                      accuracy: pct(entry.accuracy),
                      acpl: num(entry.acpl),
                      moves: entry.moves,
                    })}
                  </Text>
                </div>
                <Progress value={entry.accuracy ?? 0} size={6} radius="xl" />
              </div>
            ))}
          </Stack>
        </div>

        <div className={classes.section}>
          <div className={classes.sectionHeader}>
            <span className={classes.sectionTitle}>{t("Insights.Deep.ByResult")}</span>
          </div>
          <Table
            highlightOnHover
            horizontalSpacing="sm"
            verticalSpacing={6}
            className={classes.table}
          >
            <Table.Thead>
              <Table.Tr>
                <Table.Th>{t("Board.Analysis.Result")}</Table.Th>
                <Table.Th>{t("Common.Games")}</Table.Th>
                <Table.Th>{t("Board.Analysis.Accuracy")}</Table.Th>
                <Table.Th>{t("Insights.AvgLoss")}</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {byResult.map((entry) => (
                <Table.Tr key={entry.result}>
                  <Table.Td>
                    {t(
                      `Insights.Result.${entry.result === "win" ? "Win" : entry.result === "draw" ? "Draw" : "Loss"}`,
                    )}
                  </Table.Td>
                  <Table.Td>{entry.games}</Table.Td>
                  <Table.Td>{pct(entry.accuracy)}</Table.Td>
                  <Table.Td>{num(entry.acpl)}</Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </div>
      </SimpleGrid>

      {colorPhases.length > 0 && (
        <div className={classes.section}>
          <div className={classes.sectionHeader}>
            <span className={classes.sectionTitle}>{t("Insights.Deep.PhaseByColor")}</span>
          </div>
          <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="xs">
            {(["white", "black"] as const).map((color) => (
              <Stack key={color} gap={6}>
                <Text size="xs" fw={600}>
                  {t(color === "white" ? "Common.White" : "Common.Black")}
                </Text>
                {colorPhases
                  .filter((entry) => entry.color === color)
                  .map((entry) => (
                    <Group key={entry.phase} justify="space-between" gap="xs">
                      <Text size="xs" c="dimmed">
                        {t(PHASE_KEYS[entry.phase])}
                      </Text>
                      <Text size="xs" ff="monospace">
                        {pct(entry.accuracy)} · {num(entry.acpl)}
                      </Text>
                    </Group>
                  ))}
              </Stack>
            ))}
          </SimpleGrid>
        </div>
      )}

      <SimpleGrid cols={{ base: 1, md: 2 }} spacing="sm">
        {endgameTypes.length > 0 && (
          <div className={classes.section}>
            <div className={classes.sectionHeader}>
              <span className={classes.sectionTitle}>{t("Insights.Deep.Endgames")}</span>
              <span className={classes.meta}>{t("Insights.Deep.EndgamesMeta")}</span>
            </div>
            <Table
              highlightOnHover
              horizontalSpacing="sm"
              verticalSpacing={6}
              className={classes.table}
            >
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>{t("Insights.Deep.Material")}</Table.Th>
                  <Table.Th>{t("Common.Games")}</Table.Th>
                  <Table.Th>{t("Insights.Score")}</Table.Th>
                  <Table.Th>W/D/L</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {endgameTypes.map((entry) => (
                  <Table.Tr key={entry.type}>
                    <Table.Td>{entry.type}</Table.Td>
                    <Table.Td>{entry.games}</Table.Td>
                    <Table.Td>{entry.scorePct}%</Table.Td>
                    <Table.Td>
                      {entry.wins}/{entry.draws}/{entry.losses}
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </div>
        )}

        {phaseTimes.length > 0 && (
          <div className={classes.section}>
            <div className={classes.sectionHeader}>
              <span className={classes.sectionTitle}>{t("Insights.Deep.TimePerPhase")}</span>
              <span className={classes.meta}>{t("Insights.Deep.TimePerPhaseMeta")}</span>
            </div>
            <Stack gap={8}>
              {phaseTimes.map((entry) => (
                <div key={entry.phase} className={classes.phaseRow}>
                  <div className={classes.phaseHeader}>
                    <Text size="sm">{t(PHASE_KEYS[entry.phase])}</Text>
                    <Text size="xs" ff="monospace" c="dimmed">
                      {t("Insights.Deep.SecondsPerMove", { seconds: entry.avgSeconds })}
                    </Text>
                  </div>
                  <Progress
                    value={
                      (entry.avgSeconds / Math.max(...phaseTimes.map((item) => item.avgSeconds))) *
                      100
                    }
                    size={6}
                    radius="xl"
                    color="blue"
                  />
                </div>
              ))}
            </Stack>
          </div>
        )}
      </SimpleGrid>

      <div className={classes.section}>
        <div className={classes.sectionHeader}>
          <span className={classes.sectionTitle}>{t("Insights.Deep.Form")}</span>
        </div>
        <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="xs">
          <Text size="xs">
            {t("Insights.Deep.AfterError", {
              after: count(errorClustering.afterError),
              good: count(errorClustering.afterGood),
            })}
          </Text>
          <Text size="xs">
            {t("Insights.Deep.Tilt", {
              win: pct(tiltAccuracy.afterWin),
              draw: pct(tiltAccuracy.afterDraw),
              loss: pct(tiltAccuracy.afterLoss),
            })}
          </Text>
          <Text size="xs">
            {t("Insights.Deep.Conversion", {
              converted: conversion.wonWinning,
              winning: conversion.winningGames,
              rate: count(conversionRate),
            })}
          </Text>
          <Text size="xs">
            {t("Insights.Deep.Resilience", {
              saved: conversion.savedLosing,
              losing: conversion.losingGames,
              rate: count(saveRate),
            })}
          </Text>
        </SimpleGrid>
      </div>

      {headToHead.length > 0 && (
        <div className={classes.section}>
          <div className={classes.sectionHeader}>
            <span className={classes.sectionTitle}>{t("Insights.Deep.HeadToHead")}</span>
            <span className={classes.meta}>{t("Insights.Deep.HeadToHeadMeta")}</span>
          </div>
          <Table
            highlightOnHover
            horizontalSpacing="sm"
            verticalSpacing={6}
            className={classes.table}
          >
            <Table.Thead>
              <Table.Tr>
                <Table.Th>{t("Insights.Opponent")}</Table.Th>
                <Table.Th>{t("Common.Games")}</Table.Th>
                <Table.Th>{t("Insights.Score")}</Table.Th>
                <Table.Th>{t("Board.Analysis.Accuracy")}</Table.Th>
                <Table.Th>{t("Insights.Deep.LastPlayed")}</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {headToHead.map((entry) => (
                <Table.Tr key={entry.opponent}>
                  <Table.Td>{entry.opponent}</Table.Td>
                  <Table.Td>{entry.games}</Table.Td>
                  <Table.Td>{entry.scorePct}%</Table.Td>
                  <Table.Td>{pct(entry.accuracy)}</Table.Td>
                  <Table.Td>{entry.lastDate ?? "–"}</Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </div>
      )}

      {openingRating.length > 0 && (
        <div className={classes.section}>
          <div className={classes.sectionHeader}>
            <span className={classes.sectionTitle}>{t("Insights.Deep.OpeningRating")}</span>
            <span className={classes.meta}>{t("Insights.Deep.OpeningRatingMeta")}</span>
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
                <Table.Th>{t("Insights.Dimension.OpponentRating")}</Table.Th>
                <Table.Th>{t("Common.Games")}</Table.Th>
                <Table.Th>{t("Insights.Score")}</Table.Th>
                <Table.Th>{t("Board.Analysis.Accuracy")}</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {openingRating.map((entry) => (
                <Table.Tr key={`${entry.opening}-${entry.band}`}>
                  <Table.Td>{entry.opening}</Table.Td>
                  <Table.Td>{entry.band}</Table.Td>
                  <Table.Td>{entry.games}</Table.Td>
                  <Table.Td>{entry.scorePct}%</Table.Td>
                  <Table.Td>{pct(entry.accuracy)}</Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </div>
      )}

      {activity.length > 0 && (
        <div className={classes.section}>
          <div className={classes.sectionHeader}>
            <span className={classes.sectionTitle}>{t("Insights.Deep.Activity")}</span>
            <span className={classes.meta}>{t("Insights.Deep.ActivityMeta")}</span>
          </div>
          <ActivityHeatmap activity={activity} max={maxActivity} />
        </div>
      )}
    </Stack>
  );
}
