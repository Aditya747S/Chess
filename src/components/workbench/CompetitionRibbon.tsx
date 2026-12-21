import { Badge, Group, Modal, ScrollArea, Table, Text } from "@mantine/core";
import {
  IconArrowsExchange,
  IconChevronLeft,
  IconChevronRight,
  IconChevronsLeft,
  IconChevronsRight,
  IconCpu,
  IconPlayerStop,
  IconTrophy,
} from "@tabler/icons-react";
import { useAtomValue, useSetAtom } from "jotai";
import { useState } from "react";
import { currentGameIdAtom, currentPlayersAtom } from "@/state/atoms";
import { keyMapAtom } from "@/state/keybinds";
import {
  calculationContextAtom,
  competitionModeAtom,
  engineTournamentRunAtom,
  gameCommandAtom,
  workbenchLiveClocksAtom,
} from "@/state/workbench";
import { dispatchHotkey } from "@/utils/hotkeys";
import { computeStandings, getCurrentTournamentGame } from "@/utils/tournament";
import { variantInfo } from "@/utils/variants";
import classes from "../Workbench.module.css";

function formatClock(seconds: number | null | undefined): string {
  if (seconds == null) return "--:--";
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

export function CompetitionRibbon() {
  const mode = useAtomValue(competitionModeAtom);
  const players = useAtomValue(currentPlayersAtom);
  const clocks = useAtomValue(workbenchLiveClocksAtom);
  const keyMap = useAtomValue(keyMapAtom);
  const gameId = useAtomValue(currentGameIdAtom);
  const run = useAtomValue(engineTournamentRunAtom);
  const context = useAtomValue(calculationContextAtom);
  const setGameCommand = useSetAtom(gameCommandAtom);
  const setTournamentRun = useSetAtom(engineTournamentRunAtom);
  const [standingsOpen, setStandingsOpen] = useState(false);

  if (!mode) return null;

  const current = run ? getCurrentTournamentGame(run) : null;
  const standings = run ? computeStandings(run.plan.engines, run.completedGames) : [];
  const humanPlayers = run?.plan.humanPlayers ?? [];
  const playerName = (player: (typeof players)["white"]) =>
    player.type === "human" ? (player.name ?? "Player") : (player.engine?.name ?? "Engine");
  const whiteName = current?.pairing.white ?? playerName(players.white);
  const blackName = current?.pairing.black ?? playerName(players.black);
  const variantLabel = variantInfo(current?.rule.variant ?? context.variant).label;

  const stop = () => {
    if (gameId) {
      setGameCommand({ id: Date.now() + Math.random(), command: "resign" });
    }
    setTournamentRun(null);
  };

  const nav = (combo: string) => () => dispatchHotkey(combo);

  return (
    <>
    <section className={classes.ribbon} aria-label="Competition ribbon">
      <div className={classes.ribbonTabs}>
        <button type="button" className={classes.ribbonTab} data-active="true">
          {mode === "tournament" ? "Engine Tournament" : "Engine Match"}
        </button>
        <div className={classes.ribbonTabsSpacer} />
        <Badge size="xs" variant="light">
          {variantLabel}
        </Badge>
        <button
          type="button"
          className={classes.ribbonStyleBtn}
          onClick={stop}
          title="Stop competition"
        >
          <IconPlayerStop size={12} /> Stop
        </button>
      </div>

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
              <span className={classes.ribbonBigLabel}>Stop</span>
            </button>
            <button
              type="button"
              className={classes.ribbonBig}
              onClick={nav(keyMap.SWAP_ORIENTATION.keys)}
            >
              <span className={classes.ribbonBigIcon} data-flat="true">
                <IconArrowsExchange size={26} stroke={1.8} />
              </span>
              <span className={classes.ribbonBigLabel}>Flip Board</span>
            </button>
          </div>
          <div className={classes.ribbonGroupLabel}>Game</div>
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
                <span>First</span>
              </button>
              <button
                type="button"
                className={classes.ribbonSmall}
                onClick={nav(keyMap.PREVIOUS_MOVE.keys)}
              >
                <span className={classes.ribbonSmallIcon}>
                  <IconChevronLeft size={14} />
                </span>
                <span>Back</span>
              </button>
              <button
                type="button"
                className={classes.ribbonSmall}
                onClick={nav(keyMap.NEXT_MOVE.keys)}
              >
                <span className={classes.ribbonSmallIcon}>
                  <IconChevronRight size={14} />
                </span>
                <span>Forward</span>
              </button>
              <button
                type="button"
                className={classes.ribbonSmall}
                onClick={nav(keyMap.GO_TO_END.keys)}
              >
                <span className={classes.ribbonSmallIcon}>
                  <IconChevronsRight size={14} />
                </span>
                <span>Last</span>
              </button>
            </div>
          </div>
          <div className={classes.ribbonGroupLabel}>Navigation</div>
        </div>

        <div className={classes.ribbonGroup}>
          <div className={classes.ribbonGroupBody}>
            <Group gap="xs" px="xs" wrap="nowrap">
              <div>
                <Text size="10px" c="dimmed" tt="uppercase" fw={600}>
                  White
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
                  Black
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
          <div className={classes.ribbonGroupLabel}>Engines</div>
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
                <span className={classes.ribbonBigLabel}>Standings</span>
              </button>
              <Group gap="xs" px="xs" wrap="nowrap">
                <div>
                  <Text size="xs" fw={600}>
                    Round {current?.pairing.round ?? "-"} · Game {current?.gameNumber ?? "-"}
                  </Text>
                  <Text size="xs" c="dimmed">
                    {run.completedGames.length} games completed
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
            <div className={classes.ribbonGroupLabel}>Tournament</div>
          </div>
        )}
      </div>
    </section>
    <Modal
      opened={standingsOpen}
      onClose={() => setStandingsOpen(false)}
      title="Tournament standings"
      size="lg"
      centered
    >
      <ScrollArea h={380} scrollbars="y">
        <Table striped highlightOnHover withTableBorder fz="xs">
          <Table.Thead>
            <Table.Tr>
              <Table.Th>#</Table.Th>
              <Table.Th>Participant</Table.Th>
              <Table.Th>P</Table.Th>
              <Table.Th>W</Table.Th>
              <Table.Th>D</Table.Th>
              <Table.Th>L</Table.Th>
              <Table.Th>Pts</Table.Th>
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
                        Human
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
