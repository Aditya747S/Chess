import {
  Badge,
  Button,
  Group,
  Modal,
  Paper,
  ScrollArea,
  SegmentedControl,
  Stack,
  Text,
  TextInput,
} from "@mantine/core";
import { chessgroundDests } from "chessops/compat";
import { useAtom } from "jotai";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Chessground } from "@/chessground/Chessground";
import { gameDrillStatsAtom } from "@/state/gameDerivedTraining";
import { positionFromFen } from "@/utils/chessops";
import {
  buildLearnGame,
  countLegalMoves,
  type GameDrillId,
  formatLearnGame,
  isExpectedLearnMove,
  type LearnGameStep,
  recordGameDrill,
  replayGame,
  scoreCountAnswer,
  scoreTacticalAnswer,
  splitAnswerList,
  type TacticalAnswerScore,
  type TacticalFeatures,
  tacticalFeatures,
} from "@/utils/gameDerivedTraining";
import { parseGamesMfn, type GameRecord } from "@/utils/visionTraining";

const GAMES_URL = "/training/games/positions-games.mfn";
const BOARD_SIZE = 288;

let gamesCache: GameRecord[] | null = null;
let gamesRequest: Promise<GameRecord[]> | null = null;

function loadGames(): Promise<GameRecord[]> {
  if (gamesCache) return Promise.resolve(gamesCache);
  if (!gamesRequest) {
    gamesRequest = fetch(GAMES_URL)
      .then((response) => {
        if (!response.ok) throw new Error(String(response.status));
        return response.text();
      })
      .then((text) => {
        gamesCache = parseGamesMfn(text);
        return gamesCache;
      })
      .catch((error) => {
        gamesRequest = null;
        throw error;
      });
  }
  return gamesRequest;
}

function useGames(): GameRecord[] | null {
  const [games, setGames] = useState<GameRecord[] | null>(gamesCache);
  useEffect(() => {
    if (games) return;
    let cancelled = false;
    loadGames()
      .then((value) => {
        if (!cancelled) setGames(value);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [games]);
  return games;
}

function gameLabel(game: GameRecord): string {
  const white = game.headers.White ?? "?";
  const black = game.headers.Black ?? "?";
  return `${white} – ${black}`;
}

function randomGame(games: GameRecord[], minMoves: number): GameRecord | null {
  const pool = games.filter((game) => game.moves.length >= minMoves);
  if (pool.length === 0) return null;
  return pool[Math.floor(Math.random() * pool.length)];
}

function BoardFrame({ children }: { children: React.ReactNode }) {
  return (
    <div
      style={{
        width: BOARD_SIZE,
        height: BOARD_SIZE,
        flex: "none",
        overflow: "hidden",
        border: "1px solid var(--ui-border)",
        display: "flex",
        alignItems: "flex-end",
        background: "var(--ui-surface)",
      }}
    >
      {children}
    </div>
  );
}

function HiddenBoard({ text }: { text: string }) {
  return (
    <Stack align="center" justify="center" w="100%" h="100%" gap={4}>
      <Text size="xs" c="dimmed" ta="center" px="md">
        {text}
      </Text>
    </Stack>
  );
}

function StatLine({ stats }: { stats: ReturnType<typeof useStats> }) {
  const { t } = useTranslation();
  if (!stats) return null;
  return (
    <Text size="10.5px" c="dimmed" ff="monospace">
      {t("Training.Errors")}: {stats.errors} · {t("Training.Attempts")}: {stats.attempts}
      {stats.bestTimeMs ? ` · ${Math.round(stats.bestTimeMs / 100) / 10}s` : ""}
    </Text>
  );
}

function useStats(id: GameDrillId) {
  const [stats] = useAtom(gameDrillStatsAtom);
  return stats[id] ?? null;
}

export function GameDerivedTrainingModal({
  opened,
  onClose,
}: {
  opened: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [drill, setDrill] = useState<GameDrillId>("captures");
  const games = useGames();

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      size={760}
      radius="xs"
      centered
      title={
        <Text fw={600} size="sm" lts={0.2}>
          {t("Training.GameDerivedTraining")}
        </Text>
      }
    >
      <Stack gap="sm">
        <SegmentedControl
          fullWidth
          size="xs"
          radius="xs"
          value={drill}
          onChange={(value) => setDrill(value as GameDrillId)}
          data={[
            { label: t("Training.CapturesAndThreats"), value: "captures" },
            { label: t("Training.CountMoves"), value: "countMoves" },
            { label: t("Training.LearnAGame"), value: "learn" },
          ]}
        />
        {games === null ? (
          <Text size="sm" c="dimmed">
            {t("Training.LoadingGames")}
          </Text>
        ) : games.length === 0 ? (
          <Text size="sm" c="red">
            {t("Training.NoGamesLoaded")}
          </Text>
        ) : drill === "captures" ? (
          <CapturesDrill games={games} />
        ) : drill === "countMoves" ? (
          <CountMovesDrill games={games} />
        ) : (
          <LearnGameDrill games={games} />
        )}
      </Stack>
    </Modal>
  );
}

// ------------------------------------------------------- captures and threats

interface CaptureRound {
  fen: string;
  orientation: "white" | "black";
  features: TacticalFeatures;
  label: string;
}

function CapturesDrill({ games }: { games: GameRecord[] }) {
  const { t } = useTranslation();
  const [, setStats] = useAtom(gameDrillStatsAtom);
  const stats = useStats("captures");
  const [round, setRound] = useState<CaptureRound | null>(null);
  const [hidden, setHidden] = useState(false);
  const [captures, setCaptures] = useState("");
  const [threats, setThreats] = useState("");
  const [score, setScore] = useState<TacticalAnswerScore | null>(null);
  const [startedAt, setStartedAt] = useState(0);

  const newRound = useCallback(() => {
    for (let attempt = 0; attempt < 16; attempt++) {
      const game = randomGame(games, 12);
      if (!game) return;
      const steps = replayGame(game, 40);
      if (steps.length < 12) continue;
      const min = 8;
      const step = steps[min + Math.floor(Math.random() * (steps.length - min))];
      const features = tacticalFeatures(step.fenAfter);
      if (!features || (features.captures.length === 0 && features.threats.length === 0)) continue;
      const [pos] = positionFromFen(step.fenAfter);
      setRound({
        fen: step.fenAfter,
        orientation: pos?.turn ?? "white",
        features,
        label: gameLabel(game),
      });
      setHidden(false);
      setCaptures("");
      setThreats("");
      setScore(null);
      setStartedAt(Date.now());
      return;
    }
  }, [games]);

  useEffect(() => {
    if (!round) newRound();
  }, [round, newRound]);

  const check = () => {
    if (!round) return;
    const result = scoreTacticalAnswer(round.features, {
      captures: splitAnswerList(captures),
      threats: splitAnswerList(threats),
    });
    setScore(result);
    const errors =
      result.missingCaptures.length +
      result.extraCaptures.length +
      result.missingThreats.length +
      result.extraThreats.length;
    setStats((current) => recordGameDrill(current, "captures", errors, Date.now() - startedAt));
  };

  if (!round) {
    return (
      <Text size="sm" c="dimmed">
        {t("Training.NoGamesLoaded")}
      </Text>
    );
  }

  return (
    <Group align="flex-start" gap="md" wrap="nowrap">
      <BoardFrame>
        {hidden ? (
          <HiddenBoard text={t("Training.BoardHidden")} />
        ) : (
          <Chessground
            fen={round.fen}
            orientation={round.orientation}
            viewOnly
            coordinates={false}
            animation={{ enabled: false }}
          />
        )}
      </BoardFrame>
      <Paper
        withBorder
        radius="xs"
        p="sm"
        style={{ flex: 1, minWidth: 0, background: "var(--ui-surface)" }}
      >
        <Stack gap="xs">
          <Group justify="space-between" wrap="nowrap">
            <Text size="xs" fw={600} truncate>
              {t("Training.CapturesAndThreats")}
            </Text>
            <Badge size="xs" variant="light" style={{ flex: "none" }}>
              {round.label}
            </Badge>
          </Group>
          <StatLine stats={stats} />

          {!hidden ? (
            <>
              <Text size="11px" c="dimmed" lh={1.4}>
                {t("Training.BlindfoldHint")}
              </Text>
              <Button size="xs" radius="xs" onClick={() => setHidden(true)}>
                {t("Training.HideBoardAndAsk")}
              </Button>
            </>
          ) : (
            <>
              <TextInput
                size="xs"
                label={t("Training.CapturesQuestion")}
                placeholder="Nxf6, exd5"
                value={captures}
                disabled={score !== null}
                onChange={(event) => setCaptures(event.currentTarget.value)}
              />
              <TextInput
                size="xs"
                label={t("Training.ThreatsQuestion")}
                placeholder="f6, d5"
                value={threats}
                disabled={score !== null}
                onChange={(event) => setThreats(event.currentTarget.value)}
              />
              {score === null ? (
                <Button size="xs" radius="xs" onClick={check}>
                  {t("Training.CheckAnswer")}
                </Button>
              ) : (
                <Stack gap={4}>
                  <Text size="xs" fw={600} c={score.correct ? "teal" : "red"}>
                    {score.correct ? t("Training.Correct") : t("Training.WrongAnswer")}
                  </Text>
                  <Text size="11px" ff="monospace" lh={1.4}>
                    {t("Training.CapturesOnly")}: {round.features.captures.join(", ") || "—"}
                  </Text>
                  <Text size="11px" ff="monospace" lh={1.4}>
                    {t("Training.ThreatsOnly")}:{" "}
                    {round.features.threats.map((threat) => threat.square).join(", ") || "—"}
                  </Text>
                  <Button size="xs" radius="xs" onClick={newRound}>
                    {t("Training.NextPosition")}
                  </Button>
                </Stack>
              )}
            </>
          )}
        </Stack>
      </Paper>
    </Group>
  );
}

// ------------------------------------------------------------- counting moves

interface CountRound {
  fen: string;
  orientation: "white" | "black";
  expected: number;
  label: string;
}

function CountMovesDrill({ games }: { games: GameRecord[] }) {
  const { t } = useTranslation();
  const [, setStats] = useAtom(gameDrillStatsAtom);
  const stats = useStats("countMoves");
  const [round, setRound] = useState<CountRound | null>(null);
  const [hidden, setHidden] = useState(false);
  const [answer, setAnswer] = useState("");
  const [result, setResult] = useState<boolean | null>(null);
  const [startedAt, setStartedAt] = useState(0);

  const newRound = useCallback(() => {
    for (let attempt = 0; attempt < 16; attempt++) {
      const game = randomGame(games, 12);
      if (!game) return;
      const steps = replayGame(game, 40);
      if (steps.length < 12) continue;
      const step = steps[8 + Math.floor(Math.random() * (steps.length - 8))];
      const expected = countLegalMoves(step.fenAfter);
      if (expected === null || expected < 3) continue;
      const [pos] = positionFromFen(step.fenAfter);
      setRound({
        fen: step.fenAfter,
        orientation: pos?.turn ?? "white",
        expected,
        label: gameLabel(game),
      });
      setHidden(false);
      setAnswer("");
      setResult(null);
      setStartedAt(Date.now());
      return;
    }
  }, [games]);

  useEffect(() => {
    if (!round) newRound();
  }, [round, newRound]);

  const check = () => {
    if (!round) return;
    const value = Number.parseInt(answer, 10);
    const correct = scoreCountAnswer(round.expected, value);
    setResult(correct);
    setStats((current) =>
      recordGameDrill(current, "countMoves", correct ? 0 : 1, Date.now() - startedAt),
    );
  };

  if (!round) {
    return (
      <Text size="sm" c="dimmed">
        {t("Training.NoGamesLoaded")}
      </Text>
    );
  }

  return (
    <Group align="flex-start" gap="md" wrap="nowrap">
      <BoardFrame>
        {hidden ? (
          <HiddenBoard text={t("Training.BoardHidden")} />
        ) : (
          <Chessground
            fen={round.fen}
            orientation={round.orientation}
            viewOnly
            coordinates={false}
            animation={{ enabled: false }}
          />
        )}
      </BoardFrame>
      <Paper
        withBorder
        radius="xs"
        p="sm"
        style={{ flex: 1, minWidth: 0, background: "var(--ui-surface)" }}
      >
        <Stack gap="xs">
          <Group justify="space-between" wrap="nowrap">
            <Text size="xs" fw={600} truncate>
              {t("Training.CountMoves")}
            </Text>
            <Badge size="xs" variant="light" style={{ flex: "none" }}>
              {round.label}
            </Badge>
          </Group>
          <StatLine stats={stats} />

          {!hidden ? (
            <>
              <Text size="11px" c="dimmed" lh={1.4}>
                {t("Training.BlindfoldHint")}
              </Text>
              <Button size="xs" radius="xs" onClick={() => setHidden(true)}>
                {t("Training.HideBoardAndAsk")}
              </Button>
            </>
          ) : (
            <>
              <TextInput
                size="xs"
                label={t("Training.LegalMovesQuestion")}
                placeholder="20"
                inputMode="numeric"
                value={answer}
                disabled={result !== null}
                onChange={(event) => setAnswer(event.currentTarget.value.replace(/\D/g, ""))}
              />
              {result === null ? (
                <Button size="xs" radius="xs" onClick={check}>
                  {t("Training.CheckAnswer")}
                </Button>
              ) : (
                <Stack gap={4}>
                  <Text size="xs" fw={600} c={result ? "teal" : "red"}>
                    {result ? t("Training.Correct") : t("Training.WrongAnswer")} ·{" "}
                    {t("Training.Expected")}: {round.expected}
                  </Text>
                  <Button size="xs" radius="xs" onClick={newRound}>
                    {t("Training.NextPosition")}
                  </Button>
                </Stack>
              )}
            </>
          )}
        </Stack>
      </Paper>
    </Group>
  );
}

// -------------------------------------------------------------- learning a game

const LEARN_PLIES = 6;
const MEMORIZE_SECONDS = 10;

function LearnGameDrill({ games }: { games: GameRecord[] }) {
  const { t } = useTranslation();
  const [, setStats] = useAtom(gameDrillStatsAtom);
  const stats = useStats("learn");
  const [steps, setSteps] = useState<LearnGameStep[] | null>(null);
  const [index, setIndex] = useState(0);
  const [phase, setPhase] = useState<"memorize" | "play" | "done">("memorize");
  const [countdown, setCountdown] = useState(MEMORIZE_SECONDS);
  const [errors, setErrors] = useState(0);
  const [message, setMessage] = useState<string | null>(null);
  const [boardKey, setBoardKey] = useState(0);
  const [startedAt, setStartedAt] = useState(0);
  const [label, setLabel] = useState("");

  const start = useCallback(() => {
    for (let attempt = 0; attempt < 16; attempt++) {
      const game = randomGame(games, LEARN_PLIES + 2);
      if (!game) return;
      const built = buildLearnGame(game, LEARN_PLIES);
      if (built.length < 4) continue;
      setSteps(built);
      setLabel(gameLabel(game));
      setIndex(0);
      setPhase("memorize");
      setCountdown(MEMORIZE_SECONDS);
      setErrors(0);
      setMessage(null);
      setBoardKey((key) => key + 1);
      setStartedAt(Date.now());
      return;
    }
  }, [games]);

  useEffect(() => {
    if (!steps) start();
  }, [steps, start]);

  useEffect(() => {
    if (phase !== "memorize") return;
    if (countdown <= 0) {
      setPhase("play");
      return;
    }
    const id = window.setTimeout(() => setCountdown((value) => value - 1), 1000);
    return () => window.clearTimeout(id);
  }, [phase, countdown]);

  const step = steps?.[index] ?? null;
  const pos = useMemo(() => (step ? positionFromFen(step.fen)[0] : null), [step]);

  const handleMove = (orig: string, dest: string) => {
    if (!step) return;
    if (isExpectedLearnMove(step, `${orig}${dest}`)) {
      setMessage(null);
      if (index + 1 >= (steps?.length ?? 0)) {
        setPhase("done");
        setStats((current) => recordGameDrill(current, "learn", errors, Date.now() - startedAt));
      } else {
        setIndex(index + 1);
      }
      return;
    }
    setErrors((value) => value + 1);
    setMessage(t("Training.WrongMoveRepeat"));
    setBoardKey((key) => key + 1);
  };

  if (!steps || !step) {
    return (
      <Text size="sm" c="dimmed">
        {t("Training.NoGamesLoaded")}
      </Text>
    );
  }

  return (
    <Group align="flex-start" gap="md" wrap="nowrap">
      <BoardFrame>
        {phase === "memorize" ? (
          <HiddenBoard text={t("Training.MemorizeLine")} />
        ) : (
          <Chessground
            key={boardKey}
            fen={step.fen}
            orientation={pos?.turn ?? "white"}
            coordinates={false}
            animation={{ enabled: false }}
            turnColor={pos?.turn ?? "white"}
            check={pos?.isCheck() ?? false}
            movable={{
              free: false,
              color: phase === "play" ? (pos?.turn ?? "white") : undefined,
              dests: phase === "play" && pos ? chessgroundDests(pos) : undefined,
              events: { after: handleMove },
            }}
          />
        )}
      </BoardFrame>
      <Paper
        withBorder
        radius="xs"
        p="sm"
        style={{ flex: 1, minWidth: 0, background: "var(--ui-surface)" }}
      >
        <Stack gap="xs">
          <Group justify="space-between" wrap="nowrap">
            <Text size="xs" fw={600} truncate>
              {t("Training.LearnAGame")}
            </Text>
            <Badge size="xs" variant="light" style={{ flex: "none" }}>
              {label}
            </Badge>
          </Group>
          <StatLine stats={stats} />

          {phase === "memorize" && (
            <>
              <Text size="11px" c="dimmed">
                {t("Training.MemorizeCountdown", { seconds: countdown })}
              </Text>
              <ScrollArea h={132} offsetScrollbars scrollbarSize={6}>
                <Text size="12.5px" ff="monospace" lh={1.6}>
                  {formatLearnGame(steps)}
                </Text>
              </ScrollArea>
            </>
          )}

          {phase === "play" && (
            <>
              <Text size="11px" c="dimmed">
                {t("Training.PlayFromMemory")} · {index + 1} / {steps.length}
              </Text>
              <Group gap={4}>
                {steps.slice(0, index).map((played) => (
                  <Badge key={played.ply} size="xs" variant="light" color="teal">
                    {played.san}
                  </Badge>
                ))}
              </Group>
              {message && (
                <Text size="11px" fw={600} c="red">
                  {message}
                </Text>
              )}
              <Text size="10.5px" c="dimmed">
                {t("Training.Errors")}: {errors}
              </Text>
            </>
          )}

          {phase === "done" && (
            <>
              <Text size="xs" fw={600} c="teal">
                {t("Training.PositionSolved")}
              </Text>
              <Text size="11px" c="dimmed">
                {t("Training.Errors")}: {errors}
              </Text>
              <Button size="xs" radius="xs" onClick={start}>
                {t("Training.NextPosition")}
              </Button>
            </>
          )}
        </Stack>
      </Paper>
    </Group>
  );
}
