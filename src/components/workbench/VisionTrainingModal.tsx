import type { DrawShape } from "@lichess-org/chessground/draw";
import type { Key } from "@lichess-org/chessground/types";
import {
  Badge,
  Box,
  Button,
  Divider,
  Group,
  Modal,
  Paper,
  Progress,
  SegmentedControl,
  Stack,
  Text,
  TextInput,
} from "@mantine/core";
import {
  IconArrowRight,
  IconBrain,
  IconBulb,
  IconEyeOff,
  IconPlayerPlay,
  IconRefresh,
  IconTarget,
  IconWriting,
} from "@tabler/icons-react";
import { useAtom } from "jotai";
import {
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { Chessground } from "@/chessground/Chessground";
import { visionBestScoresAtom } from "@/state/visionTraining";
import { parseFns, type FnsEntry } from "@/utils/trainingFormats";
import {
  applyMoveInput,
  BETWEEN_START_FEN,
  buildGlanceQuestions,
  buildMoveRecallLine,
  checkPlacement,
  COORDINATE_ROUND_SECONDS,
  countPieces,
  EMPTY_BOARD_FEN,
  FILES,
  fenFromPieces,
  formatClock,
  type GlanceQuestion,
  glanceAnswerIsCorrect,
  glanceDisplaySeconds,
  isFenLike,
  knightHint,
  knightMoves,
  knightRoundMinimum,
  listMoveTargets,
  makeKnightRound,
  makeMoveSequence,
  memoryDisplaySeconds,
  parseBoardAtAGlanceVis,
  parseFindAllMovesDkv,
  parseGamesMfn,
  pickFindMovesPosition,
  pickGameWindow,
  pickGlancePosition,
  type PlacementCheck,
  randomSquare,
  type RecallStep,
  remainingTargets,
  samePosition,
  sideToMove,
  updateBestScore,
  updateBestTime,
  type VisionDrillId,
} from "@/utils/visionTraining";
import { TrainingBoard, TrainingTabLayout } from "./TrainingTabLayout";

const FIND_MOVES_URL = "/training/vision/find-all-moves.dkv";
const GLANCE_URL = "/training/vision/board-at-a-glance.vis";
const GAMES_URL = "/training/games/positions-games.mfn";

/** A few representative tactic collections; the files stay in their native format. */
const MEMORY_FNS_URLS = [
  "/training/library/Trainings/Checkmates in GM games/Mate in 1.fns",
  "/training/library/Trainings/Checkmates in GM games/Mate in 2.fns",
  "/training/library/Tactics/Tactics by Uwe Auerswald/Pin_0.fns",
  "/training/library/Tactics/Tactics by Uwe Auerswald/Decoy_0.fns",
  "/training/library/Tactics/Tactics by Uwe Auerswald/Removal_0.fns",
  "/training/library/Tactics/Tactics by Uwe Auerswald/Interference_0.fns",
];

const MEMORY_FALLBACK_FEN = "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4";
const RECALL_START_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const RECALL_PLIES = 12;
const RECALL_FALLBACK_MOVES = [
  "e2e4",
  "e7e5",
  "g1f3",
  "b8c6",
  "f1b5",
  "a7a6",
  "b5a4",
  "g8f6",
  "e1g1",
  "f8e7",
  "d2d3",
  "d7d6",
];

const MEMORY_PIECE_ORDER = ["K", "Q", "R", "B", "N", "P", "k", "q", "r", "b", "n", "p"];
const MEMORY_PIECE_GLYPHS: Record<string, string> = {
  K: "♔",
  Q: "♕",
  R: "♖",
  B: "♗",
  N: "♘",
  P: "♙",
  k: "♚",
  q: "♛",
  r: "♜",
  b: "♝",
  n: "♞",
  p: "♟",
};

const trainingTextCache = new Map<string, Promise<string>>();
let findMovesLevelsCache: string[][] | null = null;
let glanceEntriesCache: ReturnType<typeof parseBoardAtAGlanceVis> | null = null;
let gameRecordsCache: ReturnType<typeof parseGamesMfn> | null = null;
let memoryEntriesCache: FnsEntry[] | null = null;

function loadTrainingText(url: string): Promise<string> {
  const cached = trainingTextCache.get(url);
  if (cached) return cached;
  const request = fetch(url).then((response) => {
    if (!response.ok) throw new Error(String(response.status));
    return response.text();
  });
  trainingTextCache.set(url, request);
  request.catch(() => trainingTextCache.delete(url));
  return request;
}

/** Loads a bundled collection once per session; null until it arrives or on failure. */
function useTrainingText(url: string): string | null {
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    loadTrainingText(url)
      .then((value) => {
        if (!cancelled) setText(value);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [url]);
  return text;
}

/** Loads the tactic collections once per session; empty until they arrive or on failure. */
function useMemoryEntries(): FnsEntry[] {
  const [entries, setEntries] = useState<FnsEntry[]>(() => memoryEntriesCache ?? []);
  useEffect(() => {
    if (memoryEntriesCache) {
      setEntries(memoryEntriesCache);
      return;
    }
    let cancelled = false;
    Promise.all(
      MEMORY_FNS_URLS.map((url) => loadTrainingText(encodeURI(url)).catch(() => "")),
    ).then((texts) => {
      const parsed = texts
        .flatMap((text) => parseFns(text))
        .filter((entry) => isFenLike(entry.fen));
      memoryEntriesCache = parsed;
      if (!cancelled) setEntries(parsed);
    });
    return () => {
      cancelled = true;
    };
  }, []);
  return entries;
}

/** Mid-sized positions are hard enough to remember without being a wall of pieces. */
function pickMemoryFen(entries: FnsEntry[]): string {
  const candidates = entries.filter((entry) => {
    const pieces = countPieces(entry.fen);
    return pieces >= 6 && pieces <= 24;
  });
  const pool = candidates.length > 0 ? candidates : entries;
  if (pool.length === 0) return MEMORY_FALLBACK_FEN;
  return pool[Math.floor(Math.random() * pool.length)].fen;
}

function pickRecallLine(games: ReturnType<typeof parseGamesMfn>): RecallStep[] {
  for (let attempt = 0; attempt < 8 && games.length > 0; attempt++) {
    const game = games[Math.floor(Math.random() * games.length)];
    const line = buildMoveRecallLine(game, RECALL_PLIES);
    if (line.length >= 6) return line;
  }
  return buildMoveRecallLine({ moves: RECALL_FALLBACK_MOVES }, RECALL_PLIES);
}

function useElapsed(running: boolean) {
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    if (!running) return;
    const id = window.setInterval(() => setSeconds((value) => value + 1), 1000);
    return () => window.clearInterval(id);
  }, [running]);
  return { seconds, reset: () => setSeconds(0) };
}

function BoardBox({
  onContextMenu,
  children,
}: {
  onContextMenu?: (event: ReactMouseEvent<HTMLDivElement>) => void;
  children: ReactNode;
}) {
  return <TrainingBoard onContextMenu={onContextMenu}>{children}</TrainingBoard>;
}

function DrillLayout({
  board,
  secondaryBoard,
  children,
}: {
  board: ReactNode;
  secondaryBoard?: ReactNode;
  children: ReactNode;
}) {
  return (
    <TrainingTabLayout board={board} secondaryBoard={secondaryBoard}>
      <Stack gap="sm">{children}</Stack>
    </TrainingTabLayout>
  );
}

function StatGrid({ items }: { items: { label: string; value: ReactNode }[] }) {
  return (
    <div
      style={{
        display: "grid",
        gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
        gap: 6,
      }}
    >
      {items.map((item) => (
        <Paper
          key={item.label}
          withBorder
          radius="xs"
          p={6}
          style={{ background: "var(--ui-surface-subtle)" }}
        >
          <Text size="10px" c="dimmed" tt="uppercase" fw={600}>
            {item.label}
          </Text>
          <Text size="sm" fw={700} ff="monospace">
            {item.value}
          </Text>
        </Paper>
      ))}
    </div>
  );
}

function DrillActions({ onRestart, onNext }: { onRestart: () => void; onNext: () => void }) {
  const { t } = useTranslation();
  return (
    <Group gap="xs" mt="auto">
      <Button
        size="xs"
        radius="xs"
        variant="default"
        leftSection={<IconRefresh size={13} />}
        onClick={onRestart}
      >
        {t("Training.Restart")}
      </Button>
      <Button size="xs" radius="xs" rightSection={<IconArrowRight size={13} />} onClick={onNext}>
        {t("Training.Next")}
      </Button>
    </Group>
  );
}

// ------------------------------------------------------------------ coordinates

function CoordinateDrill() {
  const { t } = useTranslation();
  const [bestScores, setBestScores] = useAtom(visionBestScoresAtom);
  const [prompt, setPrompt] = useState(() => randomSquare(Math.random));
  const [score, setScore] = useState(0);
  const [errors, setErrors] = useState(0);
  const [secondsLeft, setSecondsLeft] = useState(COORDINATE_ROUND_SECONDS);
  const [running, setRunning] = useState(true);
  const [lastClick, setLastClick] = useState<string | null>(null);

  const restart = () => {
    setPrompt(randomSquare(Math.random));
    setScore(0);
    setErrors(0);
    setSecondsLeft(COORDINATE_ROUND_SECONDS);
    setRunning(true);
    setLastClick(null);
  };

  useEffect(() => {
    if (!running) return;
    if (secondsLeft <= 0) {
      setRunning(false);
      return;
    }
    const id = window.setTimeout(() => setSecondsLeft((value) => value - 1), 1000);
    return () => window.clearTimeout(id);
  }, [running, secondsLeft]);

  useEffect(() => {
    if (running) return;
    setBestScores((previous) => updateBestScore(previous, "coordinates", score));
  }, [running, score, setBestScores]);

  const onSelect = (square: string) => {
    if (!running) return;
    setLastClick(square);
    if (square === prompt) {
      setScore((value) => value + 1);
      setPrompt(randomSquare(Math.random));
    } else {
      setErrors((value) => value + 1);
      setRunning(false);
    }
  };

  return (
    <DrillLayout
      board={
        <BoardBox>
          <Chessground
            fen={EMPTY_BOARD_FEN}
            coordinates={false}
            movable={{ free: false }}
            events={{ select: onSelect }}
            drawable={{ enabled: false }}
          />
        </BoardBox>
      }
    >
      <Stack gap={4}>
        <Text size="xs" c="dimmed">
          {t("Training.ClickNamedSquare")}
        </Text>
        <Text size="32px" fw={700} ff="monospace" lh={1.1}>
          {prompt}
        </Text>
      </Stack>

      <StatGrid
        items={[
          { label: t("Training.Score"), value: score },
          { label: t("Training.Errors"), value: errors },
          { label: t("Training.Time"), value: formatClock(secondsLeft) },
          { label: t("Training.Best"), value: bestScores.coordinates ?? 0 },
        ]}
      />

      <Divider color="var(--ui-border-subtle)" />

      {!running && (
        <Text size="xs" c={errors > 0 ? "red" : "dimmed"}>
          {errors > 0
            ? t("Training.WrongSquare", { clicked: lastClick, expected: prompt })
            : t("Training.TimeUp")}
        </Text>
      )}

      <DrillActions onRestart={restart} onNext={restart} />
    </DrillLayout>
  );
}

// ------------------------------------------------------------------ find moves

function FindMovesDrill() {
  const { t } = useTranslation();
  const [fen, setFen] = useState(() => pickFindMovesPosition(Math.random));
  const targets = useMemo(() => listMoveTargets(fen), [fen]);
  const [found, setFound] = useState<string[]>([]);
  const [errors, setErrors] = useState(0);
  const [done, setDone] = useState(false);
  const [flash, setFlash] = useState<{ from: string; to: string; ok: boolean } | null>(null);
  const { seconds, reset } = useElapsed(!done);
  const dkvText = useTrainingText(FIND_MOVES_URL);
  const levels = useMemo(() => {
    if (!dkvText) return [];
    findMovesLevelsCache ??= parseFindAllMovesDkv(dkvText);
    return findMovesLevelsCache;
  }, [dkvText]);

  const remaining = remainingTargets(targets, found);

  useEffect(() => {
    if (targets.length > 0 && found.length >= targets.length) setDone(true);
  }, [found, targets]);

  const dests = useMemo(() => {
    const map = new Map<Key, Key[]>();
    for (const target of targets) {
      const from = target.from as Key;
      const list = map.get(from) ?? [];
      if (!list.includes(target.to as Key)) list.push(target.to as Key);
      map.set(from, list);
    }
    return map;
  }, [targets]);

  const shapes: DrawShape[] = [];
  for (const key of found) {
    const target = targets.find((item) => item.key === key);
    if (target) {
      shapes.push({
        orig: target.from as DrawShape["orig"],
        dest: target.to as DrawShape["orig"],
        brush: "green",
      });
    }
  }
  if (flash && !flash.ok) {
    shapes.push({
      orig: flash.from as DrawShape["orig"],
      dest: flash.to as DrawShape["orig"],
      brush: "red",
    });
  }

  const pickPosition = () => {
    for (let attempt = 0; attempt < 6 && levels.length > 0; attempt++) {
      const level = levels[Math.floor(Math.random() * levels.length)];
      if (!level || level.length === 0) continue;
      const candidate = level[Math.floor(Math.random() * level.length)];
      if (listMoveTargets(candidate).length > 0) return candidate;
    }
    return pickFindMovesPosition(Math.random);
  };

  const restart = (position = pickPosition()) => {
    setFen(position);
    setFound([]);
    setErrors(0);
    setDone(false);
    setFlash(null);
    reset();
  };

  const appliedData = useRef(false);
  useEffect(() => {
    if (appliedData.current || levels.length === 0) return;
    appliedData.current = true;
    restart();
  }, [levels]);

  const after = (from: string, to: string) => {
    if (done) return;
    const key = `${from}${to}`;
    const target = targets.find((item) => item.key === key);
    if (!target || found.includes(key)) {
      setErrors((value) => value + 1);
      setFlash({ from, to, ok: false });
      return;
    }
    setFlash({ from, to, ok: true });
    setFound((previous) => [...previous, key]);
  };

  return (
    <DrillLayout
      board={
        <BoardBox>
          <Chessground
            fen={fen}
            coordinates
            turnColor={sideToMove(fen)}
            movable={{
              free: false,
              color: sideToMove(fen),
              dests,
              events: { after },
            }}
            drawable={{ enabled: true, autoShapes: shapes }}
            highlight={{ lastMove: false, check: false }}
          />
        </BoardBox>
      }
    >
      <Stack gap={4}>
        <Text size="xs" c="dimmed">
          {t("Training.PlayEveryLegalMove")}
        </Text>
        <Text size="28px" fw={700} ff="monospace" lh={1.1}>
          {remaining.length}
        </Text>
        <Text size="11px" c="dimmed">
          {t("Training.RemainingMoves")}
        </Text>
      </Stack>

      <StatGrid
        items={[
          {
            label: t("Training.Found"),
            value: `${found.length}/${targets.length}`,
          },
          { label: t("Training.Errors"), value: errors },
          { label: t("Training.Time"), value: formatClock(seconds, true) },
          {
            label: t("Training.LastMove"),
            value: flash ? `${flash.from}${flash.to}` : "–",
          },
        ]}
      />

      <Progress
        size="xs"
        radius="xs"
        value={targets.length === 0 ? 0 : (found.length / targets.length) * 100}
      />

      <Text size="11px" c="dimmed" ff="monospace" style={{ wordBreak: "break-word" }}>
        {found.length > 0
          ? found.map((key) => targets.find((item) => item.key === key)?.san ?? key).join(" ")
          : t("Training.NoMovesFoundYet")}
      </Text>

      {done && (
        <Text size="xs" fw={600} c="green">
          {t("Training.AllMovesFound")}
        </Text>
      )}

      <DrillActions onRestart={() => restart()} onNext={() => restart()} />
    </DrillLayout>
  );
}

// ------------------------------------------------------------------ knight tamer

function KnightDrill() {
  const { t } = useTranslation();
  const [round, setRound] = useState(() => makeKnightRound(Math.random));
  const [square, setSquare] = useState(round.start);
  const [targetIndex, setTargetIndex] = useState(0);
  const [moves, setMoves] = useState(0);
  const [hints, setHints] = useState(0);
  const [hint, setHint] = useState<string | null>(null);
  const [done, setDone] = useState(false);

  const target = round.targets[targetIndex];
  const minimum = useMemo(() => knightRoundMinimum(round), [round]);
  const fen = useMemo(() => fenFromPieces({ [square]: "N" }), [square]);
  const dests = useMemo(
    () => new Map<Key, Key[]>([[square as Key, knightMoves(square) as Key[]]]),
    [square],
  );
  const shapes: DrawShape[] = hint
    ? [{ orig: square as DrawShape["orig"], dest: hint as DrawShape["orig"], brush: "blue" }]
    : [];

  const restart = () => {
    const next = makeKnightRound(Math.random);
    setRound(next);
    setSquare(next.start);
    setTargetIndex(0);
    setMoves(0);
    setHints(0);
    setHint(null);
    setDone(false);
  };

  const after = (from: string, to: string) => {
    if (done || from !== square) return;
    setSquare(to);
    setMoves((value) => value + 1);
    setHint(null);
    if (to === target) {
      if (targetIndex + 1 >= round.targets.length) setDone(true);
      else setTargetIndex((value) => value + 1);
    }
  };

  const showHint = () => {
    const next = knightHint(square, target);
    if (!next) return;
    setHint(next);
    setHints((value) => value + 1);
  };

  return (
    <DrillLayout
      board={
        <BoardBox>
          <Chessground
            fen={fen}
            coordinates
            turnColor="white"
            movable={{ free: false, color: "white", dests, events: { after } }}
            drawable={{ enabled: true, autoShapes: shapes }}
          />
        </BoardBox>
      }
    >
      <Stack gap={4}>
        <Text size="xs" c="dimmed">
          {t("Training.KnightReachTarget")}
        </Text>
        <Text size="28px" fw={700} ff="monospace" lh={1.1}>
          {done ? "✓" : target}
        </Text>
        <Text size="11px" c="dimmed">
          {t("Training.TargetProgress", {
            current: Math.min(targetIndex + (done ? 1 : 0), round.targets.length),
            total: round.targets.length,
          })}
        </Text>
      </Stack>

      <StatGrid
        items={[
          { label: t("Training.Moves"), value: moves },
          { label: t("Training.Minimum"), value: minimum },
          { label: t("Training.Hints"), value: hints },
          { label: t("Training.Square"), value: square },
        ]}
      />

      <Text size="11px" c="dimmed" ff="monospace" style={{ wordBreak: "break-word" }}>
        {round.targets.join(" → ")}
      </Text>

      <Group gap="xs">
        <Button
          size="xs"
          radius="xs"
          variant="light"
          leftSection={<IconBulb size={13} />}
          onClick={showHint}
          disabled={done}
        >
          {t("Training.Hint")}
        </Button>
        {done && (
          <Badge size="xs" color="green" variant="light">
            {t("Training.TargetReached")}
          </Badge>
        )}
      </Group>

      <DrillActions onRestart={restart} onNext={restart} />
    </DrillLayout>
  );
}

// ------------------------------------------------------------------ glance

function glanceQuestionText(
  t: (key: string, options?: Record<string, unknown>) => string,
  question: GlanceQuestion,
): string {
  if (question.kind === "color") {
    return t("Training.GlanceColorQuestion", { square: question.square });
  }
  if (question.kind === "attacked") {
    const color = question.by === "white" ? t("Fen.White") : t("Fen.Black");
    return t("Training.GlanceAttackedQuestion", { square: question.square, color });
  }
  return t("Training.GlanceDefendedQuestion", { square: question.square });
}

function GlanceDrill() {
  const { t } = useTranslation();
  const [position, setPosition] = useState(() => pickGlancePosition(Math.random));
  const [phase, setPhase] = useState<"show" | "quiz" | "done">("show");
  const [showSeconds, setShowSeconds] = useState(() => glanceDisplaySeconds(countPieces(position)));
  const [questions, setQuestions] = useState<GlanceQuestion[]>([]);
  const [index, setIndex] = useState(0);
  const [correct, setCorrect] = useState(0);
  const [wrong, setWrong] = useState(0);
  const [lastAnswer, setLastAnswer] = useState<"correct" | "wrong" | null>(null);
  const visText = useTrainingText(GLANCE_URL);
  const entries = useMemo(() => {
    if (!visText) return [];
    glanceEntriesCache ??= parseBoardAtAGlanceVis(visText);
    return glanceEntriesCache;
  }, [visText]);

  useEffect(() => {
    if (phase !== "show") return;
    if (showSeconds <= 0) {
      setQuestions(buildGlanceQuestions(position, Math.random));
      setPhase("quiz");
      return;
    }
    const id = window.setTimeout(() => setShowSeconds((value) => value - 1), 1000);
    return () => window.clearTimeout(id);
  }, [phase, showSeconds, position]);

  const begin = (next: string) => {
    setPosition(next);
    setPhase("show");
    setShowSeconds(glanceDisplaySeconds(countPieces(next)));
    setQuestions([]);
    setIndex(0);
    setCorrect(0);
    setWrong(0);
    setLastAnswer(null);
  };

  const restart = () => {
    let next: string | null = null;
    if (entries.length > 0) {
      const entry = entries[Math.floor(Math.random() * entries.length)];
      const candidate = entry.fens[Math.floor(Math.random() * entry.fens.length)];
      if (candidate && buildGlanceQuestions(candidate, Math.random, 1).length > 0) {
        next = candidate;
      }
    }
    begin(next ?? pickGlancePosition(Math.random));
  };

  const appliedData = useRef(false);
  useEffect(() => {
    if (appliedData.current || entries.length === 0) return;
    appliedData.current = true;
    restart();
  }, [entries]);

  const answer = (value: string | boolean) => {
    const question = questions[index];
    if (!question) return;
    const ok = glanceAnswerIsCorrect(question, value);
    setLastAnswer(ok ? "correct" : "wrong");
    if (ok) setCorrect((count) => count + 1);
    else setWrong((count) => count + 1);
    if (index + 1 >= questions.length) setPhase("done");
    else setIndex((value) => value + 1);
  };

  const question = questions[index];

  return (
    <DrillLayout
      board={
        <BoardBox>
          {phase === "show" ? (
            <Chessground
              fen={position}
              coordinates={false}
              viewOnly
              drawable={{ enabled: false }}
            />
          ) : (
            <Stack
              align="center"
              justify="center"
              gap={6}
              style={{ width: "100%", height: "100%", opacity: 0.7 }}
            >
              <IconEyeOff size={40} />
              <Text size="xs" c="dimmed">
                {t("Training.BoardHidden")}
              </Text>
            </Stack>
          )}
        </BoardBox>
      }
    >
      {phase === "show" && (
        <>
          <Text size="xs" c="dimmed">
            {t("Training.MemorizePosition")}
          </Text>
          <Text size="40px" fw={700} ff="monospace" lh={1.1}>
            {showSeconds}
          </Text>
          <Text size="11px" c="dimmed">
            {t("Training.GlanceShowHint")}
          </Text>
        </>
      )}

      {phase === "quiz" && question && (
        <>
          <Text size="11px" c="dimmed" ff="monospace">
            {index + 1} / {questions.length}
          </Text>
          <Text size="sm" fw={600} lh={1.35}>
            {glanceQuestionText(t, question)}
          </Text>

          {question.kind === "color" ? (
            <Group grow gap="xs">
              <Button size="xs" radius="xs" variant="default" onClick={() => answer("light")}>
                {t("Common.Light")}
              </Button>
              <Button size="xs" radius="xs" onClick={() => answer("dark")}>
                {t("Common.Dark")}
              </Button>
            </Group>
          ) : (
            <Group grow gap="xs">
              <Button size="xs" radius="xs" onClick={() => answer(true)}>
                {t("Training.Yes")}
              </Button>
              <Button size="xs" radius="xs" variant="default" onClick={() => answer(false)}>
                {t("Training.No")}
              </Button>
            </Group>
          )}

          {lastAnswer && (
            <Text size="xs" fw={600} c={lastAnswer === "correct" ? "green" : "red"}>
              {lastAnswer === "correct" ? t("Training.CorrectAnswer") : t("Training.WrongAnswer")}
            </Text>
          )}
        </>
      )}

      {phase === "done" && (
        <Text size="sm" fw={600}>
          {t("Training.GlanceResult", { correct, wrong })}
        </Text>
      )}

      <StatGrid
        items={[
          { label: t("Training.Correct"), value: correct },
          { label: t("Training.Wrong"), value: wrong },
          { label: t("Training.Score"), value: correct },
          { label: t("Training.Questions"), value: questions.length },
        ]}
      />

      <DrillActions onRestart={restart} onNext={restart} />
    </DrillLayout>
  );
}

// ------------------------------------------------------------------ between

function MovesBetweenDrill() {
  const { t } = useTranslation();
  const [bestScores, setBestScores] = useAtom(visionBestScoresAtom);
  const [puzzle, setPuzzle] = useState(() => makeMoveSequence(BETWEEN_START_FEN, Math.random, 3));
  const [fen, setFen] = useState(puzzle?.startFen ?? BETWEEN_START_FEN);
  const [sans, setSans] = useState<string[]>([]);
  const [input, setInput] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [errors, setErrors] = useState(0);
  const [solved, setSolved] = useState(false);
  const { seconds, reset } = useElapsed(!solved);
  const mfnText = useTrainingText(GAMES_URL);
  const games = useMemo(() => {
    if (!mfnText) return [];
    gameRecordsCache ??= parseGamesMfn(mfnText);
    return gameRecordsCache;
  }, [mfnText]);

  useEffect(() => {
    if (!solved) return;
    setBestScores((previous) => updateBestTime(previous, "between", seconds));
  }, [solved, seconds, setBestScores]);

  const pickPuzzle = () => {
    for (let attempt = 0; attempt < 8 && games.length > 0; attempt++) {
      const game = games[Math.floor(Math.random() * games.length)];
      const window = pickGameWindow(game, Math.random, 10);
      if (window) {
        return { startFen: window.startFen, targetFen: window.targetFen, solution: window.moves };
      }
    }
    return makeMoveSequence(BETWEEN_START_FEN, Math.random, 3);
  };

  const restart = () => {
    const next = pickPuzzle();
    setPuzzle(next);
    setFen(next?.startFen ?? BETWEEN_START_FEN);
    setSans([]);
    setInput("");
    setMessage(null);
    setErrors(0);
    setSolved(false);
    reset();
  };

  const appliedData = useRef(false);
  useEffect(() => {
    if (appliedData.current || games.length === 0) return;
    appliedData.current = true;
    // Do not replace a puzzle the player already started while the file loaded.
    if (sans.length > 0 || solved) return;
    restart();
  }, [games]);

  const submit = () => {
    if (!puzzle || solved) return;
    const applied = applyMoveInput(fen, input);
    if (!applied) {
      setErrors((value) => value + 1);
      setMessage(t("Training.InvalidMove"));
      return;
    }
    setFen(applied.fen);
    setSans((previous) => [...previous, applied.san]);
    setInput("");
    setMessage(null);
    if (samePosition(applied.fen, puzzle.targetFen)) setSolved(true);
  };

  return (
    <DrillLayout
      board={
        <BoardBox>
          <Chessground fen={fen} coordinates viewOnly drawable={{ enabled: false }} />
        </BoardBox>
      }
      secondaryBoard={
        <Chessground
          fen={puzzle?.targetFen ?? BETWEEN_START_FEN}
          coordinates={false}
          viewOnly
          drawable={{ enabled: false }}
        />
      }
    >
      <Stack gap={2}>
        <Text size="xs" fw={600}>
          {t("Training.TargetPosition")}
        </Text>
        <Text size="10px" c="dimmed">
          {t("Training.ReachTargetHint")}
        </Text>
      </Stack>

      <TextInput
        size="xs"
        radius="xs"
        label={t("Training.TypeMovesLabel")}
        placeholder="Nf3 · g1f3 · g1 f3"
        value={input}
        disabled={solved}
        onChange={(event) => setInput(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter") submit();
        }}
      />

      <Group gap="xs">
        <Button size="xs" radius="xs" onClick={submit} disabled={solved || !input.trim()}>
          {t("Training.SubmitMove")}
        </Button>
        {solved && (
          <Badge size="xs" color="green" variant="light">
            {t("Training.Solved")}
          </Badge>
        )}
      </Group>

      <StatGrid
        items={[
          { label: t("Training.Moves"), value: sans.length },
          { label: t("Training.Errors"), value: errors },
          { label: t("Training.Time"), value: formatClock(seconds, true) },
          {
            label: t("Training.Best"),
            value: bestScores.between === undefined ? "–" : formatClock(bestScores.between),
          },
        ]}
      />

      <Text size="11px" c="dimmed" ff="monospace" style={{ wordBreak: "break-word" }}>
        {sans.length > 0 ? sans.join(" ") : t("Training.NoMovesYet")}
      </Text>

      {message && (
        <Text size="xs" c="red">
          {message}
        </Text>
      )}

      <DrillActions onRestart={restart} onNext={restart} />
    </DrillLayout>
  );
}

// ------------------------------------------------------------------ memory board

function squareFromPoint(event: ReactMouseEvent<HTMLDivElement>): string | null {
  const rect = event.currentTarget.getBoundingClientRect();
  const file = Math.floor(((event.clientX - rect.left) / rect.width) * 8);
  const row = Math.floor(((event.clientY - rect.top) / rect.height) * 8);
  if (file < 0 || file > 7 || row < 0 || row > 7) return null;
  return `${FILES[file]}${8 - row}`;
}

function MemoryDrill() {
  const { t } = useTranslation();
  const [bestScores, setBestScores] = useAtom(visionBestScoresAtom);
  const entries = useMemoryEntries();
  const [target, setTarget] = useState(MEMORY_FALLBACK_FEN);
  const [phase, setPhase] = useState<"show" | "rebuild">("show");
  const [showSeconds, setShowSeconds] = useState(() =>
    memoryDisplaySeconds(countPieces(MEMORY_FALLBACK_FEN)),
  );
  const [placed, setPlaced] = useState<Record<string, string>>({});
  const [selectedSquare, setSelectedSquare] = useState<string | null>(null);
  const [selectedPiece, setSelectedPiece] = useState<string | null>(null);
  const [check, setCheck] = useState<PlacementCheck | null>(null);
  const [done, setDone] = useState(false);
  const { seconds, reset } = useElapsed(phase === "rebuild" && !done);

  const startRound = (fen: string = pickMemoryFen(entries)) => {
    setTarget(fen);
    setPhase("show");
    setShowSeconds(memoryDisplaySeconds(countPieces(fen)));
    setPlaced({});
    setSelectedSquare(null);
    setSelectedPiece(null);
    setCheck(null);
    setDone(false);
    reset();
  };

  useEffect(() => {
    if (phase !== "show") return;
    if (showSeconds <= 0) {
      setPhase("rebuild");
      return;
    }
    const id = window.setTimeout(() => setShowSeconds((value) => value - 1), 1000);
    return () => window.clearTimeout(id);
  }, [phase, showSeconds]);

  const appliedData = useRef(false);
  useEffect(() => {
    if (appliedData.current || entries.length === 0) return;
    appliedData.current = true;
    startRound(pickMemoryFen(entries));
  }, [entries]);

  const place = (square: string, piece: string) => {
    setPlaced((previous) => ({ ...previous, [square]: piece }));
    setCheck(null);
    setDone(false);
  };

  const onSelect = (square: string) => {
    if (selectedPiece && !placed[square]) {
      place(square, selectedPiece);
      return;
    }
    setSelectedSquare(square);
  };

  const onPalette = (piece: string) => {
    setSelectedPiece(piece);
    if (!selectedSquare) return;
    place(selectedSquare, piece);
    setSelectedSquare(null);
  };

  const onRightClick = (event: ReactMouseEvent<HTMLDivElement>) => {
    event.preventDefault();
    const square = squareFromPoint(event);
    if (!square) return;
    setPlaced((previous) => {
      if (!(square in previous)) return previous;
      const next = { ...previous };
      delete next[square];
      return next;
    });
    setSelectedSquare(square);
    setSelectedPiece(null);
    setCheck(null);
    setDone(false);
  };

  const runCheck = () => {
    const result = checkPlacement(target, placed);
    setCheck(result);
    setBestScores((previous) => updateBestScore(previous, "memory", result.correct.length));
    if (result.wrong.length === 0) setDone(true);
  };

  const shapes: DrawShape[] = check
    ? [
        ...check.correct.map((square) => ({
          orig: square as DrawShape["orig"],
          dest: square as DrawShape["orig"],
          brush: "green",
        })),
        ...check.wrong.map((square) => ({
          orig: square as DrawShape["orig"],
          dest: square as DrawShape["orig"],
          brush: "red",
        })),
      ]
    : [];

  return (
    <DrillLayout
      board={
        <BoardBox onContextMenu={phase === "rebuild" ? onRightClick : undefined}>
          {phase === "show" ? (
            <Chessground fen={target} coordinates viewOnly drawable={{ enabled: false }} />
          ) : (
            <Chessground
              fen={fenFromPieces(placed)}
              coordinates
              selectable={{ enabled: true }}
              movable={{ free: false }}
              events={{ select: onSelect }}
              drawable={{ enabled: check !== null, autoShapes: shapes }}
            />
          )}
        </BoardBox>
      }
    >
      {phase === "show" ? (
        <>
          <Text size="xs" c="dimmed">
            {t("Training.MemorizePosition")}
          </Text>
          <Text size="40px" fw={700} ff="monospace" lh={1.1}>
            {showSeconds}
          </Text>
          <Text size="11px" c="dimmed">
            {t("Training.GlanceShowHint")}
          </Text>
        </>
      ) : (
        <>
          <Text size="xs" c="dimmed">
            {t(
              "Training.MemoryRebuildHint",
              "Click a square, then a piece. Right-click clears a square.",
            )}
          </Text>
          <Text size="11px" c="dimmed" ff="monospace">
            {selectedSquare ?? "–"} {selectedPiece ? MEMORY_PIECE_GLYPHS[selectedPiece] : ""}
          </Text>
          <Group gap={4} wrap="wrap">
            {MEMORY_PIECE_ORDER.map((piece) => (
              <Button
                key={piece}
                size="compact-xs"
                radius="xs"
                px={6}
                variant={selectedPiece === piece ? "light" : "default"}
                aria-label={`${t(
                  piece === piece.toUpperCase() ? "Common.White" : "Common.Black",
                )} ${MEMORY_PIECE_GLYPHS[piece]}`}
                onClick={() => onPalette(piece)}
              >
                <Text size="lg" lh={1}>
                  {MEMORY_PIECE_GLYPHS[piece]}
                </Text>
              </Button>
            ))}
          </Group>
          <Group gap="xs">
            <Button
              size="xs"
              radius="xs"
              onClick={runCheck}
              disabled={done || Object.keys(placed).length === 0}
            >
              {t("Training.Check")}
            </Button>
            {done && (
              <Badge size="xs" color="green" variant="light">
                {t("Training.Solved")}
              </Badge>
            )}
          </Group>
        </>
      )}

      <StatGrid
        items={[
          { label: t("Training.Correct"), value: check?.correct.length ?? 0 },
          { label: t("Training.Wrong"), value: check?.wrong.length ?? 0 },
          { label: t("Training.Time"), value: formatClock(seconds, true) },
          { label: t("Training.Best"), value: bestScores.memory ?? "–" },
        ]}
      />

      <DrillActions onRestart={() => startRound()} onNext={() => startRound()} />
    </DrillLayout>
  );
}

// ------------------------------------------------------------------ write moves

function MoveRecallDrill() {
  const { t } = useTranslation();
  const [bestScores, setBestScores] = useAtom(visionBestScoresAtom);
  const [line, setLine] = useState<RecallStep[]>(() =>
    buildMoveRecallLine({ moves: RECALL_FALLBACK_MOVES }, RECALL_PLIES),
  );
  const [index, setIndex] = useState(0);
  const [input, setInput] = useState("");
  const [errors, setErrors] = useState(0);
  const [hints, setHints] = useState(0);
  const [hint, setHint] = useState<string | null>(null);
  const [message, setMessage] = useState<"correct" | "wrong" | null>(null);
  const [done, setDone] = useState(false);
  const { seconds, reset } = useElapsed(!done);
  const mfnText = useTrainingText(GAMES_URL);
  const games = useMemo(() => {
    if (!mfnText) return [];
    gameRecordsCache ??= parseGamesMfn(mfnText);
    return gameRecordsCache;
  }, [mfnText]);

  const step = line[index];
  const solved = done ? line.length : index;
  const boardFen = step?.fenAfter ?? line.at(-1)?.fenAfter ?? RECALL_START_FEN;
  const lastMove = step?.uci.match(/^([a-h][1-8])([a-h][1-8])/)?.slice(1, 3) as Key[] | undefined;

  useEffect(() => {
    if (!done) return;
    setBestScores((previous) => updateBestTime(previous, "recall", seconds));
  }, [done, seconds, setBestScores]);

  const restart = () => {
    const next = pickRecallLine(games);
    setLine(next);
    setIndex(0);
    setInput("");
    setErrors(0);
    setHints(0);
    setHint(null);
    setMessage(null);
    setDone(false);
    reset();
  };

  const appliedData = useRef(false);
  useEffect(() => {
    if (appliedData.current || games.length === 0) return;
    appliedData.current = true;
    // Do not replace a game the player already started while the file loaded.
    if (index > 0 || done || input) return;
    restart();
  }, [games]);

  const submit = () => {
    if (!step || done) return;
    const applied = applyMoveInput(step.fen, input);
    if (!applied || !samePosition(applied.fen, step.fenAfter)) {
      setErrors((value) => value + 1);
      setMessage("wrong");
      return;
    }
    setInput("");
    setHint(null);
    setMessage("correct");
    if (index + 1 >= line.length) setDone(true);
    else setIndex((value) => value + 1);
  };

  const showHint = () => {
    if (!step) return;
    setHint(step.san);
    setHints((value) => value + 1);
  };

  return (
    <DrillLayout
      board={
        <BoardBox>
          <Chessground
            fen={boardFen}
            coordinates
            viewOnly
            lastMove={lastMove}
            animation={{ enabled: false }}
            drawable={{ enabled: false }}
          />
        </BoardBox>
      }
    >
      <Stack gap={4}>
        <Text size="xs" c="dimmed">
          {t("Training.MoveRecallPrompt", "Write the SAN of the move just played.")}
        </Text>
        <Text size="11px" c="dimmed" ff="monospace">
          {t("Training.MoveRecallProgress", {
            current: Math.min(index + 1, line.length),
            total: line.length,
            defaultValue: "Move {{current}} / {{total}}",
          })}
        </Text>
      </Stack>

      <TextInput
        size="xs"
        radius="xs"
        label={t("Training.TypeMovesLabel")}
        placeholder="Nf3"
        value={input}
        disabled={done}
        onChange={(event) => {
          setInput(event.currentTarget.value);
          setMessage(null);
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") submit();
        }}
      />

      <Group gap="xs">
        <Button size="xs" radius="xs" onClick={submit} disabled={done || !input.trim()}>
          {t("Training.SubmitMove")}
        </Button>
        <Button
          size="xs"
          radius="xs"
          variant="light"
          leftSection={<IconBulb size={13} />}
          onClick={showHint}
          disabled={done || !step}
        >
          {t("Training.Hint")}
        </Button>
        {done && (
          <Badge size="xs" color="green" variant="light">
            {t("Training.Solved")}
          </Badge>
        )}
      </Group>

      {hint && !done && (
        <Text size="xs" c="blue">
          {t("Training.MoveRecallHint", { san: hint, defaultValue: "Hint: {{san}}" })}
        </Text>
      )}

      {message && !done && (
        <Text size="xs" fw={600} c={message === "correct" ? "green" : "red"}>
          {message === "correct" ? t("Training.CorrectAnswer") : t("Training.WrongAnswer")}
        </Text>
      )}

      <StatGrid
        items={[
          { label: t("Training.Moves"), value: `${solved}/${line.length}` },
          { label: t("Training.Errors"), value: errors },
          { label: t("Training.Hints"), value: hints },
          { label: t("Training.Time"), value: formatClock(seconds, true) },
          {
            label: t("Training.Best"),
            value: bestScores.recall === undefined ? "–" : formatClock(bestScores.recall),
          },
        ]}
      />

      <Text size="11px" c="dimmed" ff="monospace" style={{ wordBreak: "break-word" }}>
        {solved > 0
          ? line
              .slice(0, solved)
              .map((item) => item.san)
              .join(" ")
          : t("Training.NoMovesYet")}
      </Text>

      {done && (
        <Text size="xs" fw={600} c="green">
          {t("Training.MoveRecallSummary", {
            moves: line.length,
            errors,
            hints,
            time: formatClock(seconds),
            defaultValue: "Done: {{moves}} moves · {{errors}} errors · {{hints}} hints · {{time}}",
          })}
        </Text>
      )}

      <DrillActions onRestart={restart} onNext={restart} />
    </DrillLayout>
  );
}

// ------------------------------------------------------------------ modal

const DRILL_KEYS: Record<VisionDrillId, string> = {
  coordinates: "Training.CoordinateTraining",
  findMoves: "Training.FindAllMoves",
  knight: "Training.KnightTamer",
  glance: "Training.BoardAtAGlance",
  between: "Training.MovesBetweenPositions",
  memory: "Training.MemoryDrill",
  recall: "Training.MoveRecall",
};

/** English fallbacks for drill titles not yet in the translation files. */
const DRILL_FALLBACKS: Partial<Record<VisionDrillId, string>> = {
  memory: "Memory board",
  recall: "Write moves",
};

const DRILL_ICONS: Record<VisionDrillId, ReactNode> = {
  coordinates: <IconTarget size={13} />,
  findMoves: <IconPlayerPlay size={13} />,
  knight: <IconBulb size={13} />,
  glance: <IconEyeOff size={13} />,
  between: <IconArrowRight size={13} />,
  memory: <IconBrain size={13} />,
  recall: <IconWriting size={13} />,
};

/** The drill picker and drills themselves, usable inside a tab or a modal. */
export function VisionTrainingPanel() {
  const { t } = useTranslation();
  const [drill, setDrill] = useState<VisionDrillId>("coordinates");

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        width: "100%",
        height: "100%",
        minWidth: 0,
        minHeight: 0,
        gap: 8,
      }}
    >
      <div style={{ flex: "none", minWidth: 0, overflowX: "auto" }}>
        <SegmentedControl
          fullWidth
          size="xs"
          radius="xs"
          value={drill}
          onChange={(value) => setDrill(value as VisionDrillId)}
          style={{ minWidth: 560 }}
          data={(Object.keys(DRILL_KEYS) as VisionDrillId[]).map((id) => ({
            value: id,
            label: (
              <Group gap={5} wrap="nowrap" justify="center">
                {DRILL_ICONS[id]}
                <Text size="xs">
                  {DRILL_FALLBACKS[id] ? t(DRILL_KEYS[id], DRILL_FALLBACKS[id]) : t(DRILL_KEYS[id])}
                </Text>
              </Group>
            ),
          }))}
        />
      </div>

      <Box style={{ flex: "1 1 0", minWidth: 0, minHeight: 0 }}>
        {drill === "coordinates" && <CoordinateDrill />}
        {drill === "findMoves" && <FindMovesDrill />}
        {drill === "knight" && <KnightDrill />}
        {drill === "glance" && <GlanceDrill />}
        {drill === "between" && <MovesBetweenDrill />}
        {drill === "memory" && <MemoryDrill />}
        {drill === "recall" && <MoveRecallDrill />}
      </Box>
    </div>
  );
}

/** Popup entry kept for callers that still open board vision as a modal. */
export function VisionTrainingModal({ opened, onClose }: { opened: boolean; onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <Text fw={600} size="sm" lts={0.2}>
          {t("Training.BoardVision")}
        </Text>
      }
      size={760}
      radius="xs"
      centered
      padding="md"
    >
      <Stack gap="sm">
        <Box h="70vh">
          <VisionTrainingPanel />
        </Box>
        <Group justify="flex-end">
          <Button size="xs" radius="xs" variant="default" onClick={onClose}>
            {t("Training.Close")}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
