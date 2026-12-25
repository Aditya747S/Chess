import { Badge, Group, Modal, ScrollArea, Table, Text } from "@mantine/core";
import {
  IconArrowsExchange,
  IconChevronLeft,
  IconChevronRight,
  IconChevronsLeft,
  IconChevronsRight,
  IconChessKnight,
  IconCpu,
  IconPlayerStop,
  IconTrophy,
} from "@tabler/icons-react";
import { useAtomValue, useSetAtom } from "jotai";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { commands } from "@/bindings";
import { activeTabAtom, currentGameIdAtom, currentPlayersAtom, enginesAtom } from "@/state/atoms";
import { eloFlavourSelectedAtom, eloFlavoursAtom, eloRangesAtom } from "@/state/eloFlavours";
import { keyMapAtom } from "@/state/keybinds";
import { tutorProgressAtom, tutorSummaryAtom } from "@/state/tutor";
import {
  calculationContextAtom,
  competitionModeAtom,
  engineTournamentRunAtom,
  gameCommandAtom,
  workbenchLiveClocksAtom,
} from "@/state/workbench";
import type { LocalEngine } from "@/utils/engines";
import { formatDelta, formatRangeLabel, recommendedOpponentInRange } from "@/utils/eloFlavours";
import { dispatchHotkey } from "@/utils/hotkeys";
import { computeStandings, getCurrentTournamentGame } from "@/utils/tournament";
import { DEFAULT_RIVAL_ELO, nextRecommendedRival } from "@/utils/tutorProgress";
import { variantInfo } from "@/utils/variants";
import { GmTrainingWindow } from "./GmTrainingWindow";
import classes from "../Workbench.module.css";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function formatClock(seconds: number | null | undefined): string {
  if (seconds == null) return "--:--";
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

export function CompetitionRibbon() {
  const { t } = useTranslation();
  const mode = useAtomValue(competitionModeAtom);
  const players = useAtomValue(currentPlayersAtom);
  const clocks = useAtomValue(workbenchLiveClocksAtom);
  const keyMap = useAtomValue(keyMapAtom);
  const gameId = useAtomValue(currentGameIdAtom);
  const activeTab = useAtomValue(activeTabAtom);
  const run = useAtomValue(engineTournamentRunAtom);
  const context = useAtomValue(calculationContextAtom);
  const setGameCommand = useSetAtom(gameCommandAtom);
  const setTournamentRun = useSetAtom(engineTournamentRunAtom);
  const allEngines = useAtomValue(enginesAtom) ?? [];
  const tutorProgress = useAtomValue(tutorProgressAtom);
  const tutorSummary = useAtomValue(tutorSummaryAtom);
  const eloFlavour = useAtomValue(eloFlavourSelectedAtom);
  const eloState = useAtomValue(eloFlavoursAtom);
  const eloRanges = useAtomValue(eloRangesAtom);
  const [standingsOpen, setStandingsOpen] = useState(false);
  const [gmOpen, setGmOpen] = useState(false);
  const [collapsed, setCollapsed] = useState(false);

  if (!mode) return null;

  const eloProfile = eloState.profiles[eloFlavour];
  const eloRange = eloRanges[eloFlavour];
  const nextElo = recommendedOpponentInRange(eloProfile, eloFlavour, eloRange);
  const lastEloGame = eloProfile.history.at(-1);

  const tutorRivals = allEngines
    .filter((engine): engine is LocalEngine => engine.type === "local")
    .map((engine) => ({
      id: engine.id,
      name: engine.name,
      elo: engine.elo ?? DEFAULT_RIVAL_ELO,
    }));
  const nextTutorRival = nextRecommendedRival(tutorRivals, tutorProgress);

  const current = run ? getCurrentTournamentGame(run) : null;
  const standings = run ? computeStandings(run.plan.engines, run.completedGames) : [];
  const humanPlayers = run?.plan.humanPlayers ?? [];
  const playerName = (player: (typeof players)["white"]) =>
    player.type === "human"
      ? (player.name ?? t("Competition.Player"))
      : (player.engine?.name ?? t("Common.Engine"));
  const whiteName = current?.pairing.white ?? playerName(players.white);
  const blackName = current?.pairing.black ?? playerName(players.black);
  const variantLabel = variantInfo(current?.rule.variant ?? context.variant).label;

  const stop = () => {
    if (run) {
      const { tabId, activeGameId } = run;
      setTournamentRun(null);
      if (IS_TAURI) {
        void commands
          .abortGame(activeGameId)
          .catch(() => {})
          .then(() => commands.killEngines(tabId))
          .catch(() => {});
      }
      // The tournament tab may be hidden; when visible, update the board too.
      if (activeTab === tabId) {
        setGameCommand({ id: Date.now() + Math.random(), command: "stop" });
      }
      return;
    }
    if (gameId) {
      setGameCommand({ id: Date.now() + Math.random(), command: "resign" });
    }
  };

  const nav = (combo: string) => () => dispatchHotkey(combo);

  return (
    <>
      <section className={classes.ribbon} aria-label={t("Competition.Ribbon")}>
        <div className={classes.ribbonTabs}>
          <button
            type="button"
            className={classes.ribbonTab}
            data-active="true"
            onClick={() => {
              if (collapsed) setCollapsed(false);
            }}
            onDoubleClick={() => setCollapsed((v) => !v)}
            title={t("RatedGame.Ribbon.ToggleCollapsed")}
          >
            {mode === "tournament"
              ? t("Competition.EngineTournament")
              : t("Competition.EngineMatch")}
          </button>
          <div className={classes.ribbonTabsSpacer} />
          <Badge size="xs" variant="light">
            {variantLabel}
          </Badge>
          <button
            type="button"
            className={classes.ribbonStyleBtn}
            onClick={stop}
            title={t("Competition.Stop")}
          >
            <IconPlayerStop size={12} /> {t("Common.Stop")}
          </button>
        </div>

        {!collapsed && (
        <div className={classes.ribbonPanel}>
          <div className={classes.ribbonGroup}>
            <div className={classes.ribbonGroupBody}>
              <button type="button" className={classes.ribbonBig} onClick={stop}>
                <span
                  className={classes.ribbonBigIcon}
                  data-flat="true"
                  style={{ ["--icon-accent" as string]: "#b52828" }}
                >
                  <IconPlayerStop size={26} stroke={1.8} />
                </span>
                <span className={classes.ribbonBigLabel}>{t("Common.Stop")}</span>
              </button>
              <button
                type="button"
                className={classes.ribbonBig}
                onClick={nav(keyMap.SWAP_ORIENTATION.keys)}
              >
                <span className={classes.ribbonBigIcon} data-flat="true">
                  <IconArrowsExchange size={26} stroke={1.8} />
                </span>
                <span className={classes.ribbonBigLabel}>{t("Menu.View.FlipBoard")}</span>
              </button>
            </div>
            <div className={classes.ribbonGroupLabel}>{t("Competition.Game")}</div>
          </div>

          <div className={classes.ribbonGroup}>
            <div className={classes.ribbonGroupBody}>
              <div className={classes.ribbonSmallList}>
                <button
                  type="button"
                  className={classes.ribbonSmall}
                  onClick={nav(keyMap.GO_TO_START.keys)}
                >
                  <span className={classes.ribbonSmallIcon}>
                    <IconChevronsLeft size={14} />
                  </span>
                  <span>{t("Competition.First")}</span>
                </button>
                <button
                  type="button"
                  className={classes.ribbonSmall}
                  onClick={nav(keyMap.PREVIOUS_MOVE.keys)}
                >
                  <span className={classes.ribbonSmallIcon}>
                    <IconChevronLeft size={14} />
                  </span>
                  <span>{t("Competition.Back")}</span>
                </button>
                <button
                  type="button"
                  className={classes.ribbonSmall}
                  onClick={nav(keyMap.NEXT_MOVE.keys)}
                >
                  <span className={classes.ribbonSmallIcon}>
                    <IconChevronRight size={14} />
                  </span>
                  <span>{t("Competition.Forward")}</span>
                </button>
                <button
                  type="button"
                  className={classes.ribbonSmall}
                  onClick={nav(keyMap.GO_TO_END.keys)}
                >
                  <span className={classes.ribbonSmallIcon}>
                    <IconChevronsRight size={14} />
                  </span>
                  <span>{t("Competition.Last")}</span>
                </button>
              </div>
            </div>
            <div className={classes.ribbonGroupLabel}>{t("Competition.Navigation")}</div>
          </div>

          <div className={classes.ribbonGroup}>
            <div className={classes.ribbonGroupBody}>
              <Group gap="xs" px="xs" wrap="nowrap">
                <div>
                  <Text size="10px" c="dimmed" tt="uppercase" fw={600}>
                    {t("Fen.White")}
                  </Text>
                  <Text size="sm" fw={700} ff="monospace">
                    {whiteName}
                  </Text>
                  <Text size="xs" c="dimmed">
                    {formatClock(clocks.whiteTime)}
                  </Text>
                </div>
                <IconCpu size={18} />
                <div>
                  <Text size="10px" c="dimmed" tt="uppercase" fw={600}>
                    {t("Fen.Black")}
                  </Text>
                  <Text size="sm" fw={700} ff="monospace">
                    {blackName}
                  </Text>
                  <Text size="xs" c="dimmed">
                    {formatClock(clocks.blackTime)}
                  </Text>
                </div>
              </Group>
            </div>
            <div className={classes.ribbonGroupLabel}>{t("Competition.Engines")}</div>
          </div>

          {run && (
            <div className={classes.ribbonGroup}>
              <div className={classes.ribbonGroupBody}>
                <button
                  type="button"
                  className={classes.ribbonBig}
                  onClick={() => setStandingsOpen(true)}
                >
                  <span className={classes.ribbonBigIcon} data-flat="true">
                    <IconTrophy size={26} stroke={1.8} />
                  </span>
                  <span className={classes.ribbonBigLabel}>{t("Competition.Standings")}</span>
                </button>
                <Group gap="xs" px="xs" wrap="nowrap">
                  <div>
                    <Text size="xs" fw={600}>
                      {t("Competition.RoundGame", {
                        round: current?.pairing.round ?? "-",
                        game: current?.gameNumber ?? "-",
                      })}
                    </Text>
                    <Text size="xs" c="dimmed">
                      {t("Competition.GamesCompleted", { count: run.completedGames.length })}
                    </Text>
                  </div>
                  <Group gap={4}>
                    {standings.slice(0, 3).map((standing) => (
                      <Badge key={standing.engine} size="xs" variant="light">
                        {standing.engine} {standing.points}
                      </Badge>
                    ))}
                  </Group>
                </Group>
              </div>
              <div className={classes.ribbonGroupLabel}>{t("Competition.Tournament")}</div>
            </div>
          )}

          {mode === "tournament" && tutorRivals.length > 0 && (
            <div className={classes.ribbonGroup}>
              <div className={classes.ribbonGroupBody}>
                <Group gap="xs" px="xs" wrap="nowrap">
                  <div>
                    <Text size="xs" fw={600}>
                      {t("Tutor.Title", "Tutor")}
                    </Text>
                    <Text size="xs" c="dimmed">
                      {t("Tutor.PointsTotal", {
                        points: tutorSummary.points,
                        defaultValue: "{{points}} points",
                      })}
                    </Text>
                  </div>
                  <Badge size="xs" variant="light" color={nextTutorRival ? "blue" : "teal"}>
                    {nextTutorRival
                      ? t("Tutor.NextOpponent", {
                          defaultValue: "Next: {{opponent}}",
                          opponent: nextTutorRival.name ?? nextTutorRival.id,
                        })
                      : t("Tutor.AllCleared", "All cleared")}
                  </Badge>
                </Group>
              </div>
              <div className={classes.ribbonGroupLabel}>
                {t("Tutor.Progress", "Tutor progress")}
              </div>
            </div>
          )}

          {mode === "tournament" && (
          <div className={classes.ribbonGroup}>
            <div className={classes.ribbonGroupBody}>
              <Group gap="xs" px="xs" wrap="nowrap">
                <div>
                  <Text size="xs" fw={600}>
                    {formatRangeLabel(eloRange, eloFlavour)}
                  </Text>
                  <Text size="xs" c="dimmed">
                    {t("EloFlavours.RatingSummary", {
                      rating: eloProfile.rating,
                      games: eloProfile.games,
                      defaultValue: "{{rating}} · {{games}} played",
                    })}
                  </Text>
                </div>
                <Badge
                  size="xs"
                  variant="light"
                  color={lastEloGame && lastEloGame.delta < 0 ? "red" : "teal"}
                >
                  {lastEloGame ? formatDelta(lastEloGame.delta) : formatDelta(0)}
                </Badge>
                <Badge size="xs" variant="outline">
                  {t("EloFlavours.NextOpponentShort", {
                    elo: nextElo,
                    defaultValue: "Next {{elo}}",
                  })}
                </Badge>
              </Group>
            </div>
            <div className={classes.ribbonGroupLabel}>{t("EloFlavours.RibbonLabel", "Rating")}</div>
          </div>
          )}

          {mode === "tournament" && (
          <div className={classes.ribbonGroup}>
            <div className={classes.ribbonGroupBody}>
              <button type="button" className={classes.ribbonBig} onClick={() => setGmOpen(true)}>
                <span className={classes.ribbonBigIcon} data-flat="true">
                  <IconChessKnight size={26} stroke={1.8} />
                </span>
                <span className={classes.ribbonBigLabel}>
                  {t("Gm.Open", "Play like a Grandmaster")}
                </span>
              </button>
            </div>
            <div className={classes.ribbonGroupLabel}>{t("Gm.CoachGroup", "Coach")}</div>
          </div>
          )}
        </div>
        )}
      </section>
      <GmTrainingWindow opened={gmOpen} onClose={() => setGmOpen(false)} />
      <Modal
        opened={standingsOpen}
        onClose={() => setStandingsOpen(false)}
        title={t("Competition.TournamentStandings")}
        size="lg"
        centered
      >
        <ScrollArea h={380} scrollbars="y">
          <Table striped highlightOnHover withTableBorder fz="xs">
            <Table.Thead>
              <Table.Tr>
                <Table.Th>#</Table.Th>
                <Table.Th>{t("Competition.Participant")}</Table.Th>
                <Table.Th>P</Table.Th>
                <Table.Th>W</Table.Th>
                <Table.Th>D</Table.Th>
                <Table.Th>L</Table.Th>
                <Table.Th>{t("Competition.Pts")}</Table.Th>
                <Table.Th>%</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {standings.map((standing, index) => (
                <Table.Tr key={standing.engine}>
                  <Table.Td>{index + 1}</Table.Td>
                  <Table.Td>
                    <Group gap={6} wrap="nowrap">
                      <Text size="xs" fw={600}>
                        {standing.engine}
                      </Text>
                      {humanPlayers.includes(standing.engine) && (
                        <Badge size="xs" variant="light" color="teal">
                          {t("Board.Opponent.Human")}
                        </Badge>
                      )}
                    </Group>
                  </Table.Td>
                  <Table.Td>{standing.played}</Table.Td>
                  <Table.Td>{standing.wins}</Table.Td>
                  <Table.Td>{standing.draws}</Table.Td>
                  <Table.Td>{standing.losses}</Table.Td>
                  <Table.Td>{standing.points}</Table.Td>
                  <Table.Td>{standing.scorePct}%</Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </ScrollArea>
      </Modal>
    </>
  );
}

export default CompetitionRibbon;
