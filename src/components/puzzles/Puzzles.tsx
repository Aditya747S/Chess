import {
  Accordion,
  ActionIcon,
  Alert,
  Badge,
  Box,
  Button,
  Divider,
  Group,
  Loader,
  Modal,
  Paper,
  Portal,
  Progress,
  RangeSlider,
  ScrollArea,
  Select,
  SimpleGrid,
  Stack,
  Switch,
  Text,
  Tooltip,
} from "@mantine/core";
import { useSessionStorage } from "@mantine/hooks";
import {
  IconAlertTriangle,
  IconCalendarEvent,
  IconChevronLeft,
  IconChevronRight,
  IconFlame,
  IconGauge,
  IconMovie,
  IconPlus,
  IconSettings,
  IconTarget,
  IconTrash,
  IconX,
  IconZoomCheck,
} from "@tabler/icons-react";
import { isNormal, makeSquare, makeUci, type NormalMove, parseSquare, parseUci } from "chessops";
import { chessgroundDests } from "chessops/compat";
import { INITIAL_FEN, makeFen, parseFen } from "chessops/fen";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import {
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { commands, type PuzzleDatabaseInfo } from "@/bindings";
import { Chessground } from "@/chessground/Chessground";
import {
  activeTabAtom,
  currentPuzzleAtom,
  currentPuzzleTimerAtom,
  enginesAtom,
  hidePuzzleRatingAtom,
  jumpToNextPuzzleAtom,
  progressivePuzzlesAtom,
  puzzleRatingRangeAtom,
  puzzleThemeAtom,
  selectedPuzzleDbAtom,
  tabsAtom,
  trackPuzzleTimeAtom,
} from "@/state/atoms";
import {
  challenge101HistoryAtom,
  dailyTestHistoryAtom,
  strengthAttemptsAtom,
} from "@/state/dailyTest";
import { pathTo2000LevelCompletionAtom, pathTo2000SelectedLevelAtom } from "@/state/pathTo2000";
import { positionFromFen } from "@/utils/chessops";
import {
  averageScore,
  averageTime,
  centipawnLoss,
  challengeDayScore,
  challengePoints,
  type DayResult,
  dateKey,
  difficultyFromLabel,
  estimateElo,
  historyEntries,
  loadGames,
  loadTacticsPool,
  pickChallengePositions,
  pickDailyPositions,
  pickMiniature,
  pickStrengthPositions,
  type PoolPosition,
  positionAtPly,
  positionScore,
  recordHistory,
  recordStrengthAttempt,
  scoreToCentipawns,
  solveRate,
} from "@/utils/dailyTest";
import { getBestMoves, killEngine, type LocalEngine, stopEngine } from "@/utils/engines";
import { formatThemeLabel, formatTime } from "@/utils/format";
import { type Completion, getPuzzleDatabases, type Puzzle } from "@/utils/puzzles";
import { createTab } from "@/utils/tabs";
import { defaultTree } from "@/utils/treeReducer";
import { unwrap } from "@/utils/unwrap";
import type { GameRecord } from "@/utils/visionTraining";
import ChallengeHistory from "../common/ChallengeHistory";
import ConfirmModal from "../common/ConfirmModal";
import GameNotation from "../common/GameNotation";
import { PathTo2000Window } from "../workbench/PathTo2000Window";
import MoveControls from "../common/MoveControls";
import { TreeStateContext } from "../common/TreeStateContext";
import AddPuzzle from "./AddPuzzle";
import PuzzleBoard from "./PuzzleBoard";

// --------------------------------------------------------------- training modes

type TrainingMode = "daily" | "challenge" | "strength" | "miniature";

/** One engine scope per mode; each modal stops and kills its scope on close. */
const ENGINE_SCOPES: Record<TrainingMode, string> = {
  daily: "daily-test",
  challenge: "challenge-101",
  strength: "strength-test",
  miniature: "miniature-of-the-day",
};

function engineOptionsFor(engine: LocalEngine) {
  return [
    ...(engine.settings ?? [])
      .filter(
        (setting) =>
          !["multipv", "uci_variant", "uci_chess960"].includes(setting.name.toLowerCase()),
      )
      .map((setting) => ({ name: setting.name, value: setting.value?.toString() ?? "" })),
    { name: "MultiPV", value: "1" },
  ];
}

function useLocalEngine(): LocalEngine | undefined {
  const engines = useAtomValue(enginesAtom);
  return useMemo(
    () =>
      (engines ?? []).find(
        (candidate): candidate is LocalEngine =>
          candidate.type === "local" && Boolean(candidate.loaded),
      ),
    [engines],
  );
}

/**
 * Owns one engine scope for a modal. The returned teardown bumps the
 * generation (so stale replies are ignored) and stops then kills the process.
 */
function useEngineScope(engine: LocalEngine | undefined, scope: string) {
  const generation = useRef(0);
  const teardown = useCallback(() => {
    generation.current++;
    if (!engine) {
      // No local engine is loaded here, but a leftover process may still hold
      // this scope; release it.
      void commands.killEngines(scope).catch(() => {});
      return;
    }
    void stopEngine(engine, scope)
      .catch(() => {})
      .finally(() => {
        void killEngine(engine, scope).catch(() => {});
      });
  }, [engine, scope]);
  useEffect(() => teardown, [teardown]);
  return { generation, teardown };
}

/** For modes that never start a search but still must release their scope. */
function useScopeTeardown(scope: string) {
  useEngineScope(useLocalEngine(), scope);
}

function useEvaluator(
  engine: LocalEngine | undefined,
  scope: string,
  generation: { current: number },
) {
  const search = useRef<Promise<number | null> | null>(null);
  return useCallback(
    async (fen: string): Promise<number | null> => {
      if (!engine) return null;
      const gen = generation.current;
      const pending = getBestMoves(
        engine,
        scope,
        { t: "Time", c: 700 },
        { fen, moves: [], extraOptions: engineOptionsFor(engine) },
      )
        .then((result) => {
          if (gen !== generation.current) return null;
          const score = result?.[1]?.[0]?.score;
          if (!score) return null;
          const [pos] = positionFromFen(fen);
          return scoreToCentipawns(score.value, pos?.turn ?? "white");
        })
        .catch(() => null)
        .finally(() => {
          if (search.current !== pending) return;
          search.current = null;
          if (gen === generation.current) return;
          // Teardown killed the scope while this search was in flight; sweep it
          // again now that the search settled so it cannot leave a process.
          void killEngine(engine, scope).catch(() => {});
        });
      search.current = pending;
      return pending;
    },
    [engine, scope, generation],
  );
}

function moveUci(fen: string, orig: string, dest: string): string | null {
  const [pos] = positionFromFen(fen);
  const from = parseSquare(orig);
  const to = parseSquare(dest);
  if (!pos || from === undefined || to === undefined) return null;
  const piece = pos.board.get(from);
  if (!piece) return null;
  const promotion = piece.role === "pawn" && (to < 8 || to >= 56) ? ("queen" as const) : undefined;
  const move: NormalMove = promotion ? { from, to, promotion } : { from, to };
  return pos.isLegal(move) ? makeUci(move) : null;
}

function TrainingBoard({
  fen,
  movable,
  onMove,
}: {
  fen: string;
  movable: boolean;
  onMove: (orig: string, dest: string) => void;
}) {
  const [pos] = positionFromFen(fen);
  const dests = useMemo(() => (pos ? chessgroundDests(pos) : undefined), [pos]);
  return (
    <Box
      w={300}
      style={{
        flex: "none",
        borderRadius: 6,
        overflow: "hidden",
        border: "1px solid var(--ui-border)",
      }}
    >
      <Chessground
        fen={fen}
        coordinates
        orientation={pos?.turn ?? "white"}
        turnColor={pos?.turn ?? "white"}
        check={pos?.isCheck()}
        movable={{
          free: false,
          color: movable ? (pos?.turn ?? "white") : undefined,
          dests,
          events: { after: onMove },
        }}
      />
    </Box>
  );
}

function DayHistoryList({ entries }: { entries: DayResult[] }) {
  if (entries.length === 0) return null;
  return (
    <Stack gap={2}>
      {entries.slice(0, 5).map((entry) => (
        <Group key={entry.date} justify="space-between">
          <Text size="xs">{entry.date}</Text>
          <Text size="xs" c="dimmed">
            {entry.score}%{entry.avgTimeMs > 0 ? ` · ${formatTime(entry.avgTimeMs)}` : ""}
          </Text>
        </Group>
      ))}
    </Stack>
  );
}

function TrainingCard({
  icon,
  title,
  detail,
  onClick,
}: {
  icon: ReactNode;
  title: string;
  detail: string;
  onClick: () => void;
}) {
  return (
    <Paper withBorder p="xs" style={{ cursor: "pointer" }} onClick={onClick}>
      <Group gap="xs" wrap="nowrap">
        {icon}
        <div style={{ minWidth: 0 }}>
          <Text size="sm" fw={600} lineClamp={1}>
            {title}
          </Text>
          <Text size="xs" c="dimmed" lineClamp={1}>
            {detail}
          </Text>
        </div>
      </Group>
    </Paper>
  );
}

// ------------------------------------------------------------------ daily test

function DailyTestModal({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const engine = useLocalEngine();
  const scope = ENGINE_SCOPES.daily;
  const { generation, teardown } = useEngineScope(engine, scope);
  const evaluate = useEvaluator(engine, scope, generation);
  const [history, setHistory] = useAtom(dailyTestHistoryAtom);

  const [positions, setPositions] = useState<PoolPosition[]>([]);
  const [loading, setLoading] = useState(true);
  const [index, setIndex] = useState(0);
  const [fen, setFen] = useState("");
  const [phase, setPhase] = useState<"solve" | "scored" | "done">("solve");
  const [busy, setBusy] = useState(false);
  const [losses, setLosses] = useState<number[]>([]);
  const [times, setTimes] = useState<number[]>([]);
  const [startedAt, setStartedAt] = useState(() => Date.now());
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    loadTacticsPool()
      .then((pool) => {
        if (cancelled) return;
        const picked = pickDailyPositions(pool);
        setPositions(picked);
        setFen(picked[0]?.fen ?? "");
        setStartedAt(Date.now());
        setLoading(false);
      })
      .catch(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const finish = () => {
    const result: DayResult = {
      date: dateKey(),
      score: averageScore(losses.map(positionScore)),
      avgTimeMs: averageTime(times),
      positions: positions.length,
    };
    setHistory((current) => recordHistory(current, result));
    teardown();
    setPhase("done");
  };

  const handleMove = async (orig: string, dest: string) => {
    const current = positions[index];
    if (!current || phase !== "solve" || busy) return;
    const uci = moveUci(fen, orig, dest);
    if (!uci) return;
    const [pos] = positionFromFen(fen);
    const move = parseUci(uci);
    if (!pos || !move) return;

    const next = pos.clone();
    next.play(move);
    const nextFen = makeFen(next.toSetup());
    const gen = generation.current;
    setBusy(true);
    setFen(nextFen);

    const bestCp = await evaluate(fen);
    if (gen !== generation.current) return;
    const afterCp = bestCp === null ? null : await evaluate(nextFen);
    if (gen !== generation.current) return;

    const solved = current.solution[0] === uci;
    const loss =
      bestCp !== null && afterCp !== null ? centipawnLoss(bestCp, -afterCp) : solved ? 0 : 300;

    setLosses((value) => [...value, loss]);
    setTimes((value) => [...value, Date.now() - startedAt]);
    setMessage(
      loss === 0
        ? t("Puzzle.Daily.Best", { defaultValue: "Best move. No deduction." })
        : t("Puzzle.Daily.Deduction", {
            defaultValue: "Deduction: {{loss}} cp. The main line starts {{best}}.",
            loss,
            best: current.solution[0],
          }),
    );
    setPhase("scored");
    setBusy(false);
  };

  const next = () => {
    if (index + 1 >= positions.length) {
      finish();
      return;
    }
    const i = index + 1;
    setIndex(i);
    setFen(positions[i].fen);
    setPhase("solve");
    setMessage(null);
    setStartedAt(Date.now());
  };

  return (
    <Modal
      opened
      onClose={onClose}
      size="lg"
      centered
      title={t("Puzzle.Daily.Title", { defaultValue: "Your daily test" })}
    >
      {loading ? (
        <Group justify="center" p="xl">
          <Loader />
        </Group>
      ) : positions.length === 0 ? (
        <Alert color="yellow">
          {t("Puzzle.Mode.LoadError", { defaultValue: "Could not load the training positions." })}
        </Alert>
      ) : phase === "done" ? (
        <Stack gap="sm">
          <Text fw={600}>
            {t("Puzzle.Daily.Summary", { defaultValue: "Today's average" })}:{" "}
            {history[dateKey()]?.score ?? 0}%
          </Text>
          <Text size="sm" c="dimmed">
            {t("Puzzle.Daily.AverageTime", { defaultValue: "Average time" })}:{" "}
            {formatTime(averageTime(times))}
          </Text>
          <Stack gap={4}>
            {losses.map((loss, i) => (
              <Group key={i} justify="space-between">
                <Text size="sm">
                  {i + 1}. {positions[i]?.label.replace(/<br>/g, " ").slice(0, 40) || `#${i + 1}`}
                </Text>
                <Text size="sm" c={loss === 0 ? "teal" : "orange"}>
                  -{loss} cp
                </Text>
              </Group>
            ))}
          </Stack>
          <Divider />
          <Text size="xs" fw={600}>
            {t("Puzzle.Daily.History", { defaultValue: "History" })}
          </Text>
          <DayHistoryList entries={historyEntries(history)} />
          <Button onClick={onClose}>{t("Common.Close", { defaultValue: "Close" })}</Button>
        </Stack>
      ) : (
        <Group align="flex-start" gap="md" wrap="wrap">
          <TrainingBoard fen={fen} movable={phase === "solve" && !busy} onMove={handleMove} />
          <Stack gap="xs" style={{ flex: 1, minWidth: 220 }}>
            <Text size="xs" c="dimmed">
              {index + 1} / {positions.length}
            </Text>
            <Progress
              value={((index + (phase === "scored" ? 1 : 0)) / positions.length) * 100}
              size="sm"
            />
            <Text size="sm" fw={500} lineClamp={2}>
              {positions[index]?.label.replace(/<br>/g, " · ")}
            </Text>
            {busy && (
              <Group gap="xs">
                <Loader size="xs" />
                <Text size="xs" c="dimmed">
                  {t("Puzzle.Mode.EngineThinking", { defaultValue: "Engine is thinking…" })}
                </Text>
              </Group>
            )}
            {message && <Alert p="xs">{message}</Alert>}
            {phase === "scored" && (
              <Button onClick={next}>
                {index + 1 >= positions.length
                  ? t("Puzzle.Daily.Finish", { defaultValue: "Finish" })
                  : t("Puzzle.Daily.Next", { defaultValue: "Next position" })}
              </Button>
            )}
            {!engine && (
              <Text size="xs" c="dimmed">
                {t("Puzzle.Daily.NoEngine", {
                  defaultValue:
                    "No local engine loaded - moves are checked against the stored solution.",
                })}
              </Text>
            )}
          </Stack>
        </Group>
      )}
    </Modal>
  );
}

// ---------------------------------------------------------------- challenge 101

function Challenge101Modal({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  useScopeTeardown(ENGINE_SCOPES.challenge);
  const [history, setHistory] = useAtom(challenge101HistoryAtom);
  const [positions, setPositions] = useState<PoolPosition[]>([]);
  const [loading, setLoading] = useState(true);
  const [index, setIndex] = useState(0);
  const [fen, setFen] = useState("");
  const [phase, setPhase] = useState<"solve" | "scored" | "done">("solve");
  const [earned, setEarned] = useState(0);
  const [possible, setPossible] = useState(0);
  const [solved, setSolved] = useState(0);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    loadTacticsPool()
      .then((pool) => {
        if (cancelled) return;
        const picked = pickChallengePositions(pool);
        setPositions(picked);
        setFen(picked[0]?.fen ?? "");
        setLoading(false);
      })
      .catch(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const finish = () => {
    setHistory((current) =>
      recordHistory(current, {
        date: dateKey(),
        score: challengeDayScore(earned, possible),
        avgTimeMs: 0,
        positions: positions.length,
      }),
    );
    setPhase("done");
  };

  const handleMove = (orig: string, dest: string) => {
    const current = positions[index];
    if (!current || phase !== "solve") return;
    const uci = moveUci(fen, orig, dest);
    if (!uci) return;
    const correct = current.solution[0] === uci;
    const points = challengePoints(current.difficulty);
    setPossible((value) => value + points);
    if (correct) {
      setEarned((value) => value + points);
      setSolved((value) => value + 1);
    }
    const [pos] = positionFromFen(fen);
    const move = parseUci(uci);
    if (pos && move) {
      const next = pos.clone();
      next.play(move);
      setFen(makeFen(next.toSetup()));
    }
    setMessage(
      correct
        ? t("Puzzle.Challenge.Correct", {
            defaultValue: "Correct (+{{points}}).",
            points,
          })
        : t("Puzzle.Challenge.Wrong", {
            defaultValue: "Not the move. The line starts {{best}}.",
            best: current.solution[0],
          }),
    );
    setPhase("scored");
  };

  const next = () => {
    if (index + 1 >= positions.length) {
      finish();
      return;
    }
    const i = index + 1;
    setIndex(i);
    setFen(positions[i].fen);
    setPhase("solve");
    setMessage(null);
  };

  return (
    <Modal
      opened
      onClose={onClose}
      size="lg"
      centered
      title={t("Puzzle.Challenge.Title", { defaultValue: "Challenge 101" })}
    >
      {loading ? (
        <Group justify="center" p="xl">
          <Loader />
        </Group>
      ) : positions.length === 0 ? (
        <Alert color="yellow">
          {t("Puzzle.Mode.LoadError", { defaultValue: "Could not load the training positions." })}
        </Alert>
      ) : phase === "done" ? (
        <Stack gap="sm">
          <Text fw={600}>
            {t("Puzzle.Challenge.Summary", { defaultValue: "Today's total" })}:{" "}
            {history[dateKey()]?.score ?? 0}%
          </Text>
          <Text size="sm" c="dimmed">
            {solved} / {positions.length}{" "}
            {t("Puzzle.Challenge.SolvedCount", { defaultValue: "solved" })}
          </Text>
          <Divider />
          <Text size="xs" fw={600}>
            {t("Puzzle.Daily.History", { defaultValue: "History" })}
          </Text>
          <DayHistoryList entries={historyEntries(history)} />
          <Button onClick={onClose}>{t("Common.Close", { defaultValue: "Close" })}</Button>
        </Stack>
      ) : (
        <Group align="flex-start" gap="md" wrap="wrap">
          <TrainingBoard fen={fen} movable={phase === "solve"} onMove={handleMove} />
          <Stack gap="xs" style={{ flex: 1, minWidth: 220 }}>
            <Group justify="space-between">
              <Text size="xs" c="dimmed">
                {index + 1} / {positions.length}
              </Text>
              <Badge size="xs" variant="light">
                {t("Puzzle.Challenge.Difficulty", { defaultValue: "Difficulty" })}{" "}
                {"★".repeat(difficultyFromLabel(positions[index]?.label ?? ""))}
              </Badge>
            </Group>
            <Progress
              value={((index + (phase === "scored" ? 1 : 0)) / positions.length) * 100}
              size="sm"
            />
            <Text size="sm" fw={500} lineClamp={2}>
              {positions[index]?.label.replace(/<br>/g, " · ")}
            </Text>
            {message && <Alert p="xs">{message}</Alert>}
            {phase === "scored" && (
              <Button onClick={next}>
                {index + 1 >= positions.length
                  ? t("Puzzle.Challenge.Finish", { defaultValue: "Finish" })
                  : t("Puzzle.Daily.Next", { defaultValue: "Next position" })}
              </Button>
            )}
          </Stack>
        </Group>
      )}
    </Modal>
  );
}

// -------------------------------------------------------------- strength test

function StrengthModal({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const engine = useLocalEngine();
  const scope = ENGINE_SCOPES.strength;
  const { generation, teardown } = useEngineScope(engine, scope);
  const evaluate = useEvaluator(engine, scope, generation);
  const [attempts, setAttempts] = useAtom(strengthAttemptsAtom);

  const [positions, setPositions] = useState<{ id: string; fen: string }[]>([]);
  const [loading, setLoading] = useState(true);
  const [index, setIndex] = useState(0);
  const [fen, setFen] = useState("");
  const [phase, setPhase] = useState<"solve" | "scored" | "done">("solve");
  const [busy, setBusy] = useState(false);
  const [losses, setLosses] = useState<number[]>([]);

  useEffect(() => {
    let cancelled = false;
    loadGames()
      .then((games) => {
        if (cancelled) return;
        const picked = pickStrengthPositions(games, `${dateKey()}-${attempts.length}`);
        setPositions(picked);
        setFen(picked[0]?.fen ?? "");
        setLoading(false);
      })
      .catch(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
    // Attempts only seed the sample; reloading on each attempt is not wanted.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const finish = () => {
    const avgCpLoss =
      losses.length === 0
        ? 0
        : Math.round(losses.reduce((sum, value) => sum + value, 0) / losses.length);
    const rate = solveRate(losses);
    const elo = estimateElo(avgCpLoss, rate);
    setAttempts((current) =>
      recordStrengthAttempt(current, {
        date: dateKey(),
        elo,
        avgCpLoss,
        solveRate: rate,
        positions: positions.length,
      }),
    );
    teardown();
    setPhase("done");
  };

  const handleMove = async (orig: string, dest: string) => {
    if (!engine || phase !== "solve" || busy) return;
    const uci = moveUci(fen, orig, dest);
    if (!uci) return;
    const [pos] = positionFromFen(fen);
    const move = parseUci(uci);
    if (!pos || !move) return;
    const next = pos.clone();
    next.play(move);
    const nextFen = makeFen(next.toSetup());
    const gen = generation.current;
    setBusy(true);
    setFen(nextFen);

    const bestCp = await evaluate(fen);
    if (gen !== generation.current) return;
    const afterCp = bestCp === null ? null : await evaluate(nextFen);
    if (gen !== generation.current) return;

    const loss = bestCp !== null && afterCp !== null ? centipawnLoss(bestCp, -afterCp) : 500;
    setLosses((value) => [...value, loss]);
    setPhase("scored");
    setBusy(false);
  };

  const next = () => {
    if (index + 1 >= positions.length) {
      finish();
      return;
    }
    const i = index + 1;
    setIndex(i);
    setFen(positions[i].fen);
    setPhase("solve");
  };

  const latest = attempts[0];

  return (
    <Modal
      opened
      onClose={onClose}
      size="lg"
      centered
      title={t("Puzzle.Strength.Title", { defaultValue: "Calculate your strength" })}
    >
      {!engine ? (
        <Stack gap="sm">
          <Alert color="yellow">
            {t("Puzzle.Strength.NoEngine", {
              defaultValue: "Load a local engine in the analysis board to measure your strength.",
            })}
          </Alert>
          {latest && (
            <Text size="sm">
              {t("Puzzle.Strength.LastEstimate", {
                defaultValue: "Last estimate: {{elo}} Elo",
                elo: latest.elo,
              })}
            </Text>
          )}
          <Button onClick={onClose}>{t("Common.Close", { defaultValue: "Close" })}</Button>
        </Stack>
      ) : loading ? (
        <Group justify="center" p="xl">
          <Loader />
        </Group>
      ) : positions.length === 0 ? (
        <Alert color="yellow">
          {t("Puzzle.Mode.LoadError", { defaultValue: "Could not load the training positions." })}
        </Alert>
      ) : phase === "done" ? (
        <Stack gap="sm">
          <Text fw={600}>
            {t("Puzzle.Strength.Result", { defaultValue: "Estimated strength" })}:{" "}
            {latest?.elo ?? 0} {t("Puzzle.Strength.EloUnit", { defaultValue: "Elo" })}
          </Text>
          <Text size="sm" c="dimmed">
            {t("Puzzle.Strength.Detail", {
              defaultValue: "Average loss {{loss}} cp · solve rate {{rate}}%",
              loss: latest?.avgCpLoss ?? 0,
              rate: Math.round((latest?.solveRate ?? 0) * 100),
            })}
          </Text>
          <Divider />
          <Text size="xs" fw={600}>
            {t("Puzzle.Strength.Attempts", { defaultValue: "Past attempts" })}
          </Text>
          <Stack gap={2}>
            {attempts.slice(0, 5).map((attempt, i) => (
              <Group key={`${attempt.date}-${i}`} justify="space-between">
                <Text size="xs">{attempt.date}</Text>
                <Text size="xs" c="dimmed">
                  {attempt.elo} Elo · {attempt.avgCpLoss} cp
                </Text>
              </Group>
            ))}
          </Stack>
          <Button onClick={onClose}>{t("Common.Close", { defaultValue: "Close" })}</Button>
        </Stack>
      ) : (
        <Group align="flex-start" gap="md" wrap="wrap">
          <TrainingBoard fen={fen} movable={phase === "solve" && !busy} onMove={handleMove} />
          <Stack gap="xs" style={{ flex: 1, minWidth: 220 }}>
            <Text size="xs" c="dimmed">
              {index + 1} / {positions.length}
            </Text>
            <Progress
              value={((index + (phase === "scored" ? 1 : 0)) / positions.length) * 100}
              size="sm"
            />
            <Text size="sm" fw={500}>
              {t("Puzzle.Strength.Prompt", {
                defaultValue: "Play the best move you can find.",
              })}
            </Text>
            {busy && (
              <Group gap="xs">
                <Loader size="xs" />
                <Text size="xs" c="dimmed">
                  {t("Puzzle.Mode.EngineThinking", { defaultValue: "Engine is thinking…" })}
                </Text>
              </Group>
            )}
            {phase === "scored" && (
              <Alert p="xs">
                {t("Puzzle.Strength.Loss", {
                  defaultValue: "Centipawn loss: {{loss}}",
                  loss: losses[losses.length - 1] ?? 0,
                })}
              </Alert>
            )}
            {phase === "scored" && (
              <Button onClick={next}>
                {index + 1 >= positions.length
                  ? t("Puzzle.Strength.Finish", { defaultValue: "See estimate" })
                  : t("Puzzle.Daily.Next", { defaultValue: "Next position" })}
              </Button>
            )}
            <Text size="xs" c="dimmed">
              {t("Puzzle.Strength.Formula", {
                defaultValue:
                  "Elo = 1000 + 1000 × solve rate − 1.2 × average centipawn loss (clamped 400–2800).",
              })}
            </Text>
          </Stack>
        </Group>
      )}
    </Modal>
  );
}

// -------------------------------------------------------------------- miniature

function MiniatureModal({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  useScopeTeardown(ENGINE_SCOPES.miniature);
  const [game, setGame] = useState<GameRecord | null>(null);
  const [loading, setLoading] = useState(true);
  const [ply, setPly] = useState(0);

  useEffect(() => {
    let cancelled = false;
    loadGames()
      .then((games) => {
        if (cancelled) return;
        setGame(pickMiniature(games));
        setLoading(false);
      })
      .catch(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const moves = game?.moves ?? [];
  const fen = positionAtPly(moves, ply) ?? INITIAL_FEN;
  const headers = game?.headers ?? {};

  return (
    <Modal
      opened
      onClose={onClose}
      size="lg"
      centered
      title={t("Puzzle.Miniature.Title", { defaultValue: "Miniature of the day" })}
    >
      {loading ? (
        <Group justify="center" p="xl">
          <Loader />
        </Group>
      ) : !game ? (
        <Alert color="yellow">
          {t("Puzzle.Mode.LoadError", { defaultValue: "Could not load the training positions." })}
        </Alert>
      ) : (
        <Group align="flex-start" gap="md" wrap="wrap">
          <TrainingBoard fen={fen} movable={false} onMove={() => {}} />
          <Stack gap="xs" style={{ flex: 1, minWidth: 220 }}>
            <Text size="sm" fw={600}>
              {headers.White ?? "?"} - {headers.Black ?? "?"}
            </Text>
            <Text size="xs" c="dimmed">
              {headers.Event ?? ""} {headers.Date ?? ""} {headers.Result ?? ""}
            </Text>
            <Text size="xs">
              {t("Puzzle.Miniature.Ply", { defaultValue: "Move" })} {ply} / {moves.length}
            </Text>
            <Group gap="xs">
              <Button
                size="xs"
                variant="default"
                onClick={() => setPly(0)}
                disabled={ply === 0}
                aria-label={t("Puzzle.Miniature.Start", { defaultValue: "Start" })}
              >
                <IconChevronLeft size={16} />
                <IconChevronLeft size={16} />
              </Button>
              <Button
                size="xs"
                variant="default"
                onClick={() => setPly((value) => Math.max(0, value - 1))}
                disabled={ply === 0}
              >
                <IconChevronLeft size={16} />
              </Button>
              <Button
                size="xs"
                variant="default"
                onClick={() => setPly((value) => Math.min(moves.length, value + 1))}
                disabled={ply >= moves.length}
              >
                <IconChevronRight size={16} />
              </Button>
              <Button
                size="xs"
                variant="default"
                onClick={() => setPly(moves.length)}
                disabled={ply >= moves.length}
              >
                <IconChevronRight size={16} />
                <IconChevronRight size={16} />
              </Button>
            </Group>
          </Stack>
        </Group>
      )}
    </Modal>
  );
}

function Puzzles({ id }: { id: string }) {
  const { t } = useTranslation();
  const store = useContext(TreeStateContext)!;
  const setFen = useStore(store, (s) => s.setFen);
  const goToStart = useStore(store, (s) => s.goToStart);
  const reset = useStore(store, (s) => s.reset);
  const makeMove = useStore(store, (s) => s.makeMove);
  const setShapes = useStore(store, (s) => s.setShapes);
  const currentMove = useStore(store, (s) => s.currentNode().move);
  const [puzzles, setPuzzles] = useSessionStorage<Puzzle[]>({
    key: `${id}-puzzles`,
    defaultValue: [],
  });
  const [currentPuzzle, setCurrentPuzzle] = useAtom(currentPuzzleAtom);

  const [puzzleDbs, setPuzzleDbs] = useState<PuzzleDatabaseInfo[]>([]);
  const [selectedDb, setSelectedDb] = useAtom(selectedPuzzleDbAtom);

  const [settingsOpened, setSettingsOpened] = useState(false);
  const [pathOpened, setPathOpened] = useState(false);
  const pathLevel = useAtomValue(pathTo2000SelectedLevelAtom);
  const pathCompletion = useAtomValue(pathTo2000LevelCompletionAtom);
  const [trainingMode, setTrainingMode] = useState<TrainingMode | null>(null);
  const dailyHistory = useAtomValue(dailyTestHistoryAtom);
  const challengeHistory = useAtomValue(challenge101HistoryAtom);
  const strengthAttempts = useAtomValue(strengthAttemptsAtom);
  const todayKey = dateKey();

  useEffect(() => {
    getPuzzleDatabases().then((databases) => {
      setPuzzleDbs(databases);
      setSelectedDb((current) => (databases.some((db) => db.path === current) ? current : null));
    });
  }, [setSelectedDb]);

  const [ratingRange, setRatingRange] = useAtom(puzzleRatingRangeAtom);

  const [selectedTheme, setSelectedTheme] = useAtom(puzzleThemeAtom);
  const [availableThemes, setAvailableThemes] = useState<string[]>([]);
  const [themesTableMissing, setThemesTableMissing] = useState(false);
  const effectiveSelectedTheme =
    selectedTheme && availableThemes.includes(selectedTheme) ? selectedTheme : null;

  useEffect(() => {
    setThemesTableMissing(false);

    if (!selectedDb) {
      setAvailableThemes([]);
      return;
    }

    commands.getPuzzleThemes(selectedDb).then((res) => {
      if (res.status === "ok") {
        setAvailableThemes(res.data);
        return;
      }

      setAvailableThemes([]);

      if (typeof res.error === "string" && res.error.includes("no such table")) {
        setThemesTableMissing(true);
      }
    });
  }, [selectedDb]);

  const [jumpToNextPuzzleImmediately, setJumpToNextPuzzleImmediately] =
    useAtom(jumpToNextPuzzleAtom);

  const wonPuzzles = puzzles.filter((p) => p.completion === "correct");
  const lostPuzzles = puzzles.filter((p) => p.completion === "incorrect");

  const totalCompleted = wonPuzzles.length + lostPuzzles.length;
  const accuracy =
    totalCompleted > 0 ? Math.round((wonPuzzles.length / totalCompleted) * 100) : null;

  let currentStreak = 0;
  for (let i = puzzles.length - 1; i >= 0; i--) {
    if (puzzles[i].completion === "correct") currentStreak++;
    else if (puzzles[i].completion === "incorrect") break;
  }

  const avgTimeSeconds =
    wonPuzzles.length > 0
      ? wonPuzzles.reduce((acc, p) => acc + (p.timeSpent || 0), 0) / wonPuzzles.length / 1000
      : 0;

  function setPuzzle(puzzle: { fen: string; moves: string[] }) {
    setFen(puzzle.fen);
    makeMove({ payload: parseUci(puzzle.moves[0])! });
  }

  const solutionAbortRef = useRef<AbortController | null>(null);

  async function generatePuzzle(db: string, force: boolean = false) {
    let nextIndex = puzzles.findIndex((p, i) => i > currentPuzzle && p.completion === "incomplete");
    if (nextIndex === -1) {
      nextIndex = puzzles.findIndex((p, i) => i < currentPuzzle && p.completion === "incomplete");
    }

    if (nextIndex !== -1 && !force) {
      solutionAbortRef.current?.abort();
      setIsPlayingSolution(false);
      setCurrentPuzzle(nextIndex);
      setPuzzle(puzzles[nextIndex]);
      if (trackTime) {
        setTimerStart(Date.now() - (puzzles[nextIndex].timeSpent || 0));
      }
      return;
    }

    solutionAbortRef.current?.abort();
    setIsPlayingSolution(false);

    let range = ratingRange;
    if (progressive) {
      const rating = puzzles[currentPuzzle]?.rating;
      if (rating) {
        range = [rating + 50, rating + 100];
        setRatingRange([rating + 50, rating + 100]);
      }
    }
    const res = await commands.getPuzzle(db, range[0], range[1], effectiveSelectedTheme);
    const puzzle = unwrap(res);
    const newPuzzle: Puzzle = {
      ...puzzle,
      moves: puzzle.moves.split(" "),
      completion: "incomplete",
    };
    setPuzzles((puzzles) => {
      return [...puzzles, newPuzzle];
    });
    setCurrentPuzzle(puzzles.length);
    setPuzzle(newPuzzle);
    if (trackTime) {
      setTimerStart(Date.now());
    }
  }

  async function changeCompletion(completion: Completion) {
    const timeSpent = timerStart !== null ? Date.now() - timerStart : 0;
    const puzzle = puzzles[currentPuzzle];
    setPuzzles((puzzles) => {
      puzzles[currentPuzzle].completion = completion;
      puzzles[currentPuzzle].timeSpent = timeSpent;
      return [...puzzles];
    });
    setTimerStart(null);

    if (selectedDb && puzzle?.id) {
      const res = await commands.getThemesForPuzzle(selectedDb, puzzle.id);
      if (res.status === "ok") {
        setPuzzles((puzzles) => {
          puzzles[currentPuzzle].themes = res.data;
          return [...puzzles];
        });
      }
    }
  }

  const [addOpened, setAddOpened] = useState(false);
  const [deleteModalOpened, setDeleteModalOpened] = useState(false);
  const [isPlayingSolution, setIsPlayingSolution] = useState(false);

  const [progressive, setProgressive] = useAtom(progressivePuzzlesAtom);
  const [hideRating, setHideRating] = useAtom(hidePuzzleRatingAtom);
  const [trackTime, setTrackTime] = useAtom(trackPuzzleTimeAtom);

  const [timerStart, setTimerStart] = useAtom(currentPuzzleTimerAtom);
  const [, setTick] = useState(0);
  const isPuzzleIncomplete = puzzles[currentPuzzle]?.completion === "incomplete";
  const elapsedTime =
    timerStart && isPuzzleIncomplete && trackTime
      ? Date.now() - timerStart
      : puzzles[currentPuzzle]?.timeSpent || 0;

  useEffect(() => {
    if (trackTime && isPuzzleIncomplete && timerStart === null) {
      setTimerStart(Date.now());
    }
  }, [trackTime, isPuzzleIncomplete, timerStart, setTimerStart]);

  useEffect(() => {
    if (!trackTime || !isPuzzleIncomplete || timerStart === null) return;

    const displayInterval = setInterval(() => {
      setTick((t) => t + 1);
    }, 100);

    return () => clearInterval(displayInterval);
  }, [trackTime, isPuzzleIncomplete, timerStart]);

  useEffect(() => {
    return () => {
      if (trackTime && timerStart !== null && isPuzzleIncomplete) {
        const finalElapsed = Date.now() - timerStart;
        setPuzzles((prev) => {
          const newPuzzles = [...prev];
          if (newPuzzles[currentPuzzle]) {
            newPuzzles[currentPuzzle].timeSpent = finalElapsed;
          }
          return newPuzzles;
        });
      }
    };
  }, [trackTime, timerStart, currentPuzzle, isPuzzleIncomplete, setPuzzles]);

  const [, setTabs] = useAtom(tabsAtom);
  const setActiveTab = useSetAtom(activeTabAtom);

  const turnToMove =
    puzzles[currentPuzzle] !== undefined
      ? positionFromFen(puzzles[currentPuzzle]?.fen)[0]?.turn
      : null;

  const currentlyOnLastMoveOrNoLastMove = (): boolean => {
    if (!currentMove) return true;

    const moves = puzzles[currentPuzzle]?.moves;
    if (!moves) return true;

    const lastMoveIndex = moves.indexOf(makeUci(currentMove));
    return lastMoveIndex + 1 === moves.length;
  };

  const nextMoveUci = () => {
    const curPuzzle = puzzles[currentPuzzle];
    if (!curPuzzle || !currentMove) return;

    const indexOfNextMoveToPlay = curPuzzle.moves.indexOf(makeUci(currentMove)) + 1;
    const nextMoveUci = curPuzzle.moves[indexOfNextMoveToPlay];
    if (!nextMoveUci) return;

    const nextMove = parseUci(nextMoveUci);
    if (!nextMove || !isNormal(nextMove)) return;

    return nextMove;
  };

  return (
    <>
      <Portal target="#left" style={{ height: "100%" }}>
        <PuzzleBoard
          key={currentPuzzle}
          puzzles={puzzles}
          currentPuzzle={currentPuzzle}
          changeCompletion={changeCompletion}
          generatePuzzle={generatePuzzle}
          db={selectedDb}
        />
      </Portal>
      <Portal target="#topRight" style={{ height: "100%" }}>
        <Paper
          h="100%"
          withBorder
          p="md"
          style={{
            overflow: "hidden",
          }}
        >
          <PathTo2000Window opened={pathOpened} onClose={() => setPathOpened(false)} />
          <Paper
            withBorder
            p="sm"
            mb="sm"
            style={{ cursor: "pointer" }}
            onClick={() => setPathOpened(true)}
          >
            <Group justify="space-between" wrap="nowrap">
              <div>
                <Text fw={600}>{t("PathTo2000.Title", { defaultValue: "Path to 2000" })}</Text>
                <Text size="xs" c="dimmed">
                  {t("PathTo2000.Level", { defaultValue: "Level" })} {pathLevel} · {pathCompletion}%
                </Text>
              </div>
              <IconChevronRight size={18} />
            </Group>
            <Progress value={pathCompletion} size="sm" mt="xs" />
          </Paper>
          <Paper withBorder p="sm" mb="sm">
            <Text fw={600} mb="xs">
              {t("Puzzle.TrainingModes", { defaultValue: "Training modes" })}
            </Text>
            <SimpleGrid cols={2} spacing="xs">
              <TrainingCard
                icon={<IconCalendarEvent size={22} />}
                title={t("Puzzle.Daily.Title", { defaultValue: "Your daily test" })}
                detail={
                  dailyHistory[todayKey]
                    ? `${dailyHistory[todayKey].score}% · ${formatTime(dailyHistory[todayKey].avgTimeMs)}`
                    : t("Puzzle.Daily.Desc", { defaultValue: "5 positions for today" })
                }
                onClick={() => setTrainingMode("daily")}
              />
              <TrainingCard
                icon={<IconTarget size={22} />}
                title={t("Puzzle.Challenge.Title", { defaultValue: "Challenge 101" })}
                detail={
                  challengeHistory[todayKey]
                    ? `${challengeHistory[todayKey].score}%`
                    : t("Puzzle.Challenge.Desc", { defaultValue: "10 positions for today" })
                }
                onClick={() => setTrainingMode("challenge")}
              />
              <TrainingCard
                icon={<IconGauge size={22} />}
                title={t("Puzzle.Strength.Title", { defaultValue: "Calculate your strength" })}
                detail={
                  strengthAttempts[0]
                    ? `${strengthAttempts[0].elo} ${t("Puzzle.Strength.EloUnit", { defaultValue: "Elo" })}`
                    : t("Puzzle.Strength.Desc", { defaultValue: "Estimate your Elo" })
                }
                onClick={() => setTrainingMode("strength")}
              />
              <TrainingCard
                icon={<IconMovie size={22} />}
                title={t("Puzzle.Miniature.Title", { defaultValue: "Miniature of the day" })}
                detail={t("Puzzle.Miniature.Desc", { defaultValue: "Replay a short game" })}
                onClick={() => setTrainingMode("miniature")}
              />
            </SimpleGrid>
          </Paper>
          {trainingMode === "daily" && <DailyTestModal onClose={() => setTrainingMode(null)} />}
          {trainingMode === "challenge" && (
            <Challenge101Modal onClose={() => setTrainingMode(null)} />
          )}
          {trainingMode === "strength" && <StrengthModal onClose={() => setTrainingMode(null)} />}
          {trainingMode === "miniature" && <MiniatureModal onClose={() => setTrainingMode(null)} />}
          <AddPuzzle
            puzzleDbs={puzzleDbs}
            opened={addOpened}
            setOpened={setAddOpened}
            setPuzzleDbs={setPuzzleDbs}
          />
          <ConfirmModal
            title={t("Puzzle.DeleteDatabaseTitle")}
            description={t("Puzzle.DeleteDatabaseMessage")}
            opened={deleteModalOpened}
            onClose={() => setDeleteModalOpened(false)}
            onConfirm={async () => {
              if (selectedDb) {
                await commands.deletePuzzleDatabase(selectedDb);
                setPuzzleDbs((dbs) => dbs.filter((db) => db.path !== selectedDb));
                setSelectedDb(null);
                setPuzzles([]);
                reset();
                setTimerStart(null);
                setIsPlayingSolution(false);
              }
              setDeleteModalOpened(false);
            }}
          />
          <Group justify="space-between" pb="sm">
            <Select
              style={{ flex: 1 }}
              data={puzzleDbs
                .map((p) => ({
                  label: p.title.replace(/\.(duckdb|db3)$/i, ""),
                  value: p.path,
                }))
                .concat({ label: `+ ${t("Common.AddNew")}`, value: "add" })}
              value={selectedDb}
              clearable={false}
              placeholder={t("Puzzle.SelectDatabase")}
              onChange={(v) => {
                if (v === "add") {
                  setAddOpened(true);
                } else {
                  setSelectedDb(v);
                }
              }}
            />
            <Group gap="xs">
              <Tooltip label={t("Puzzle.DeleteDatabase")}>
                <ActionIcon
                  color="red"
                  disabled={!selectedDb}
                  onClick={() => setDeleteModalOpened(true)}
                >
                  <IconTrash size={20} />
                </ActionIcon>
              </Tooltip>
              <Tooltip label={t("SideBar.Settings")}>
                <ActionIcon onClick={() => setSettingsOpened((o) => !o)}>
                  <IconSettings size={20} />
                </ActionIcon>
              </Tooltip>
            </Group>
          </Group>
          <Accordion
            value={settingsOpened ? "settings" : null}
            onChange={(v) => setSettingsOpened(v === "settings")}
            mb="sm"
          >
            <Accordion.Item value="settings">
              <Accordion.Panel>
                <Stack gap="md">
                  {themesTableMissing && (
                    <Alert
                      icon={<IconAlertTriangle />}
                      title={t("Puzzle.OutdatedTitle")}
                      color="yellow"
                    >
                      {t("Puzzle.OutdatedMessage")}
                    </Alert>
                  )}
                  <div>
                    <Text size="sm" fw={500} mb={4}>
                      {t("Puzzle.RatingRange")}
                    </Text>
                    <RangeSlider
                      min={600}
                      my="md"
                      max={2800}
                      value={ratingRange}
                      onChange={setRatingRange}
                      disabled={progressive}
                      marks={[
                        { value: 600, label: "600" },
                        { value: 1700, label: "1700" },
                        { value: 2800, label: "2800" },
                      ]}
                    />
                  </div>
                  <Select
                    label={t("Puzzle.Theme")}
                    placeholder={t("Puzzle.AllThemes")}
                    data={availableThemes.map((theme) => ({
                      label: formatThemeLabel(theme),
                      value: theme,
                    }))}
                    value={effectiveSelectedTheme}
                    onChange={setSelectedTheme}
                    clearable
                    searchable
                  />
                  <SimpleGrid cols={2} spacing="sm">
                    <Switch
                      label={t("Puzzle.Progressive")}
                      description={t("Puzzle.Progressive.Desc")}
                      checked={progressive}
                      onChange={(event) => setProgressive(event.currentTarget.checked)}
                    />
                    <Switch
                      label={t("Puzzle.HideRating")}
                      description={t("Puzzle.HideRating.Desc")}
                      checked={hideRating}
                      onChange={(event) => setHideRating(event.currentTarget.checked)}
                    />
                    <Switch
                      label={t("Puzzle.JumpToNextPuzzleImmediately")}
                      description={t("Puzzle.JumpToNextPuzzleImmediately.Desc")}
                      checked={jumpToNextPuzzleImmediately}
                      onChange={(event) =>
                        setJumpToNextPuzzleImmediately(event.currentTarget.checked)
                      }
                    />
                    <Switch
                      label={t("Puzzle.TrackPuzzleTime")}
                      description={t("Puzzle.TrackPuzzleTime.Desc")}
                      checked={trackTime}
                      onChange={(event) => {
                        if (!event.currentTarget.checked) {
                          setTimerStart(null);
                          setTrackTime(false);
                        } else {
                          setTrackTime(true);
                        }
                      }}
                    />
                  </SimpleGrid>
                </Stack>
              </Accordion.Panel>
            </Accordion.Item>
          </Accordion>
          <Group grow>
            <Paper withBorder p="xs">
              <Text size="xs" c="dimmed">
                {t("Puzzle.Rating")}
              </Text>
              <Text fw={700} size="lg">
                {isPuzzleIncomplete && hideRating && puzzles[currentPuzzle]?.rating
                  ? "?"
                  : puzzles[currentPuzzle]?.rating || "-"}
              </Text>
            </Paper>

            {trackTime && (
              <Paper withBorder p="xs">
                <Text size="xs" c="dimmed">
                  {t("Puzzle.Time")}
                </Text>
                <Text fw={700} size="lg" ff="monospace">
                  {formatTime(elapsedTime)}
                </Text>
              </Paper>
            )}

            <Paper withBorder p="xs">
              <Text size="xs" c="dimmed">
                {t("Puzzle.Accuracy")}
              </Text>
              <Text
                fw={700}
                size="lg"
                c={accuracy === null ? "dimmed" : accuracy >= 50 ? "teal" : "orange"}
              >
                {accuracy !== null ? `${accuracy}%` : "-"}
              </Text>
            </Paper>

            <Paper withBorder p="xs">
              <Text size="xs" c="dimmed">
                {t("Puzzle.Streak")}
              </Text>
              <Group gap={2}>
                <Text fw={700} size="lg">
                  {currentStreak}
                </Text>
                <IconFlame size={20} color="orange" />
              </Group>
            </Paper>

            {trackTime && avgTimeSeconds > 0 && (
              <Paper withBorder p="xs">
                <Text size="xs" c="dimmed">
                  {t("Puzzle.AvgTime")}
                </Text>
                <Text fw={700} size="lg">
                  {avgTimeSeconds.toFixed(1)}s
                </Text>
              </Paper>
            )}
          </Group>
          <Divider my="sm" />
          {!isPuzzleIncomplete && (puzzles[currentPuzzle]?.themes?.length ?? 0) > 0 && (
            <Group gap="xs" mb="sm">
              {puzzles[currentPuzzle]?.themes?.map((theme) => (
                <Badge key={theme} variant="light" size="sm">
                  {formatThemeLabel(theme)}
                </Badge>
              ))}
            </Group>
          )}
          <Group justify="space-between">
            <Group gap="xs" wrap="nowrap">
              {turnToMove && (
                <Box
                  aria-hidden="true"
                  w="1.25rem"
                  h="1.25rem"
                  style={{
                    flexShrink: 0,
                    backgroundColor: turnToMove === "white" ? "#000" : "#fff",
                    border: "1px solid var(--mantine-color-gray-6)",
                    borderRadius: "2px",
                  }}
                />
              )}
              <Text fz="1.75rem" fw={500}>
                {!turnToMove
                  ? ""
                  : turnToMove === "white"
                    ? t("Fen.BlackToMove")
                    : t("Fen.WhiteToMove")}
              </Text>
            </Group>
            <Group gap="xs">
              <Tooltip label={t("Puzzle.NewPuzzle")}>
                <ActionIcon
                  disabled={!selectedDb}
                  onClick={() => generatePuzzle(selectedDb!, true)}
                >
                  <IconPlus />
                </ActionIcon>
              </Tooltip>
              <Tooltip label={t("Puzzle.AnalyzePosition")}>
                <ActionIcon
                  disabled={!selectedDb}
                  onClick={() =>
                    createTab({
                      tab: {
                        name: "Puzzle Analysis",
                        type: "analysis",
                      },
                      setTabs,
                      setActiveTab,
                      pgn: puzzles[currentPuzzle]?.moves.join(" "),
                      headers: {
                        ...defaultTree().headers,
                        fen: puzzles[currentPuzzle]?.fen,
                        orientation:
                          parseFen(puzzles[currentPuzzle].fen).unwrap().turn === "white"
                            ? "black"
                            : "white",
                      },
                    })
                  }
                >
                  <IconZoomCheck />
                </ActionIcon>
              </Tooltip>
              <Tooltip label={t("Puzzle.ClearSession")}>
                <ActionIcon
                  onClick={() => {
                    setPuzzles([]);
                    reset();
                    setTimerStart(null);
                    setIsPlayingSolution(false);
                  }}
                >
                  <IconX />
                </ActionIcon>
              </Tooltip>
            </Group>
          </Group>
          <Group grow>
            <Button
              mt="sm"
              variant="light"
              fullWidth
              onClick={async () => {
                solutionAbortRef.current?.abort();
                setIsPlayingSolution(false);
                const abortController = new AbortController();
                solutionAbortRef.current = abortController;
                const curPuzzle = puzzles[currentPuzzle];

                if (curPuzzle.completion === "incomplete") {
                  changeCompletion("incorrect");
                }

                if (currentlyOnLastMoveOrNoLastMove()) return;

                const nextMove = nextMoveUci();
                if (!nextMove) return;

                const from = makeSquare(nextMove.from);
                const to = makeSquare(nextMove.to);
                const currentShapes = store.getState().currentNode().shapes;

                // Progressive hints: circle > arrow > clear
                const hasCircle = currentShapes.some((s) => s.orig === from && !s.dest);
                const hasArrow = currentShapes.some((s) => s.orig === from && s.dest === to);

                if (hasArrow) {
                  // Third click: Remove all hint shapes for this move
                  setShapes(
                    currentShapes.filter((s) => !(s.orig === from && (!s.dest || s.dest === to))),
                  );
                } else if (hasCircle) {
                  // Second click: Replace circle with arrow
                  setShapes([
                    ...currentShapes.filter((s) => !(s.orig === from && !s.dest)),
                    { orig: from, dest: to, brush: "green" },
                  ]);
                } else {
                  // First click: Add circle
                  setShapes([...currentShapes, { orig: from, dest: undefined, brush: "green" }]);
                }
              }}
              disabled={
                puzzles.length === 0 || currentlyOnLastMoveOrNoLastMove() || isPlayingSolution
              }
            >
              {t("Puzzle.GetAHint")}
            </Button>
            <Button
              mt="sm"
              variant="light"
              fullWidth
              onClick={async () => {
                solutionAbortRef.current?.abort();
                const abortController = new AbortController();
                solutionAbortRef.current = abortController;

                const curPuzzle = puzzles[currentPuzzle];
                if (curPuzzle.completion === "incomplete") {
                  changeCompletion("incorrect");
                }
                setIsPlayingSolution(true);
                goToStart();
                for (let i = 0; i < curPuzzle.moves.length; i++) {
                  if (abortController.signal.aborted) break;
                  makeMove({
                    payload: parseUci(curPuzzle.moves[i])!,
                    mainline: true,
                  });
                  await new Promise((r) => setTimeout(r, 500));
                }
                setIsPlayingSolution(false);
              }}
              disabled={puzzles.length === 0}
            >
              {t("Puzzle.ViewSolution")}
            </Button>
          </Group>
        </Paper>
      </Portal>
      <Portal target="#bottomRight" style={{ height: "100%" }}>
        <Stack h="100%" gap="xs">
          <Paper withBorder p="md" mih="5rem">
            <ScrollArea h="100%" offsetScrollbars>
              <ChallengeHistory
                challenges={puzzles.map((p) => ({
                  ...p,
                  label: p.rating?.toString() ?? "-",
                }))}
                current={currentPuzzle}
                select={(i) => {
                  if (i === currentPuzzle) return;
                  solutionAbortRef.current?.abort();
                  setIsPlayingSolution(false);
                  setCurrentPuzzle(i);
                  setPuzzle(puzzles[i]);
                  if (puzzles[i].completion === "incomplete") {
                    setTimerStart(Date.now() - (puzzles[i].timeSpent || 0));
                  } else {
                    setTimerStart(null);
                  }
                }}
              />
            </ScrollArea>
          </Paper>
          <Stack flex={1} gap="xs">
            <GameNotation />
            <MoveControls readOnly />
          </Stack>
        </Stack>
      </Portal>
    </>
  );
}

export default Puzzles;
