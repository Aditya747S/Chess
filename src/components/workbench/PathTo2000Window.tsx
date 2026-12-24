import type { DrawShape } from "@lichess-org/chessground/draw";
import type { Key } from "@lichess-org/chessground/types";
import {
  IconAlertTriangle,
  IconBulb,
  IconCheck,
  IconChevronRight,
  IconRefresh,
} from "@tabler/icons-react";
import { makeUci, parseSquare } from "chessops";
import { chessgroundDests } from "chessops/compat";
import { useAtom, useAtomValue } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Chessground } from "@/chessground/Chessground";
import { enginesAtom } from "@/state/atoms";
import { pathTo2000ProgressAtom } from "@/state/pathTo2000";
import { pathTabConfigAtom, useTrainingTabConfig } from "@/state/trainingTabs";
import { positionFromFen } from "@/utils/chessops";
import { getBestMoves, killEngine, type LocalEngine, stopEngine } from "@/utils/engines";
import {
  addCredits,
  canAffordMove,
  consumeMove,
  isLegalTransportMove,
  loadPathTo2000,
  nextUnfinishedTask,
  pickDefenderMove,
  playUci,
  recordAttempt,
  transportDestinations,
  type PathCampaign,
  type PathPlayer,
  type PathTask,
  type PathTaskKind,
  type TransportState,
} from "@/utils/pathTo2000";
import {
  TrainingActions,
  TrainingBoard,
  TrainingButton,
  TrainingConfigMissing,
  TrainingEmpty,
  TrainingNote,
  TrainingPage,
  TrainingSection,
  TrainingSkeleton,
  TrainingTabLayout,
  TrainingTag,
} from "./TrainingTabLayout";
import { TrainingSetupModal } from "./TrainingSetupModal";
import classes from "./PathTo2000Window.module.css";

const TASK_KIND_LABELS: Record<PathTaskKind, { key: string; fallback: string }> = {
  opening: { key: "PathTo2000.Kind.Opening", fallback: "Opening line" },
  puzzle: { key: "PathTo2000.Kind.Puzzle", fallback: "Tactics" },
  ending: { key: "PathTo2000.Kind.Ending", fallback: "Endgame" },
  play: { key: "PathTo2000.Kind.Play", fallback: "Play" },
  replay: { key: "PathTo2000.Kind.Replay", fallback: "Replay" },
  tamer: { key: "PathTo2000.Kind.Tamer", fallback: "Tamer" },
  miniature: { key: "PathTo2000.Kind.Miniature", fallback: "Miniature" },
  coordinates: { key: "PathTo2000.Kind.Coordinates", fallback: "Coordinates" },
  writing: { key: "PathTo2000.Kind.Writing", fallback: "Writing down" },
  unscramble: { key: "PathTo2000.Kind.Unscramble", fallback: "Unscramble moves" },
  lights: { key: "PathTo2000.Kind.Lights", fallback: "Turn on lights" },
  exit: { key: "PathTo2000.Kind.Exit", fallback: "Exit" },
};

function translationKey(kind: PathTaskKind) {
  return TASK_KIND_LABELS[kind];
}

function engineOptionsFor(engine: LocalEngine) {
  return [
    ...(engine.settings ?? [])
      .filter(
        (setting) =>
          !["multipv", "uci_variant", "uci_chess960"].includes(setting.name.toLowerCase()),
      )
      .map((setting) => ({
        name: setting.name,
        value: setting.value?.toString() ?? "",
      })),
    { name: "MultiPV", value: "1" },
  ];
}

function moveFromSquares(fen: string, orig: string, dest: string): string | null {
  const [pos] = positionFromFen(fen);
  const from = parseSquare(orig);
  const to = parseSquare(dest);
  if (!pos || from === undefined || to === undefined) return null;
  const piece = pos.board.get(from);
  if (!piece) return null;
  const promotion =
    piece.role === "pawn" && Math.floor(to / 8) === (pos.turn === "white" ? 7 : 0)
      ? ("queen" as const)
      : undefined;
  const move = promotion ? { from, to, promotion } : { from, to };
  if (!pos.isLegal(move)) return null;
  return makeUci(move);
}

function initialBoard(task: PathTask): { fen: string; index: number } {
  let fen = task.startFen;
  let index = 0;
  for (const uci of task.prefix) {
    const next = playUci(fen, uci);
    if (!next) break;
    fen = next;
    index++;
  }
  return { fen, index };
}

// ---------------------------------------------------------------------- runner

function TaskRunner({
  task,
  sparring,
  engineScope,
  onSolved,
  onAttempt,
  onExit,
  onNext,
}: {
  task: PathTask;
  sparring: PathPlayer;
  engineScope: string;
  onSolved: (taskId: string, errors: number) => void;
  onAttempt: (taskId: string, correct: boolean, errors: number) => void;
  onExit: () => void;
  onNext: () => void;
}) {
  const { t } = useTranslation();
  const initial = useMemo(() => initialBoard(task), [task]);
  const [fen, setFen] = useState(initial.fen);
  const [index, setIndex] = useState(initial.index);
  const [lastMove, setLastMove] = useState<string | null>(
    () => task.prefix[task.prefix.length - 1] ?? null,
  );
  const [errors, setErrors] = useState(0);
  const [solved, setSolved] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [hint, setHint] = useState<string | null>(null);
  const [engineThinking, setEngineThinking] = useState(false);

  const replyTimer = useRef<number | null>(null);
  const generation = useRef(0);
  const search = useRef<Promise<unknown> | null>(null);

  const engines = useAtomValue(enginesAtom);
  const engine = useMemo(
    () =>
      (engines ?? []).find(
        (candidate): candidate is LocalEngine =>
          candidate.type === "local" && Boolean(candidate.loaded),
      ),
    [engines],
  );

  const [pos] = useMemo(() => positionFromFen(fen), [fen]);
  const userColor = useMemo(() => positionFromFen(task.startFen)[0]?.turn ?? "white", [task]);
  const orientation = useMemo(
    () => positionFromFen(initial.fen)[0]?.turn ?? "white",
    [initial.fen],
  );

  const dests = useMemo(() => (pos ? chessgroundDests(pos) : undefined), [pos]);

  const clearTimer = useCallback(() => {
    if (replyTimer.current !== null) {
      window.clearTimeout(replyTimer.current);
      replyTimer.current = null;
    }
  }, []);

  // The engine process belongs to this runner: stop and kill it on exit.
  useEffect(() => {
    if (!engine) return;
    return () => {
      void stopEngine(engine, engineScope)
        .catch(() => {})
        .finally(() => {
          void killEngine(engine, engineScope).catch(() => {});
        });
    };
  }, [engine, engineScope]);

  useEffect(() => {
    return () => {
      generation.current++;
      clearTimer();
    };
  }, [clearTimer]);

  const askEngine = useCallback(
    async (boardFen: string): Promise<string | null> => {
      if (!engine) return null;
      const gen = generation.current;
      setEngineThinking(true);
      const pending = getBestMoves(
        engine,
        engineScope,
        { t: "Time", c: 500 },
        {
          fen: boardFen,
          moves: [],
          extraOptions: engineOptionsFor(engine),
        },
      )
        .then((result) => {
          if (gen !== generation.current) return null;
          return result?.[1]?.[0]?.uciMoves?.[0] ?? null;
        })
        .catch(() => null)
        .finally(() => {
          if (search.current !== pending) return;
          search.current = null;
          if (gen === generation.current) {
            setEngineThinking(false);
            return;
          }
          // Teardown stopped and killed while this search was in flight; sweep
          // the scope again now that it settled so it cannot leave a process.
          void killEngine(engine, engineScope).catch(() => {});
        });
      search.current = pending;
      return pending;
    },
    [engine, engineScope],
  );

  const isLineTask = ["opening", "play", "replay", "miniature", "unscramble", "writing"].includes(task.kind);
  const isPuzzleTask = ["puzzle", "tamer"].includes(task.kind);
  const isCoordTask = ["coordinates", "lights"].includes(task.kind);

  const expectedMove = (): string | undefined => {
    if (isCoordTask) return task.solution[index];
    if (isLineTask) return task.solution[index];
    if (index % 2 !== 0) return undefined;
    return task.solution[index];
  };

  const canUserMove = (): boolean => {
    if (solved) return false;
    if (isCoordTask) return index < task.solution.length;
    if (isLineTask) return index < task.solution.length;
    if (isPuzzleTask) return index < task.solution.length && index % 2 === 0;
    return pos?.turn === userColor;
  };

  const finish = () => {
    setSolved(true);
    setMessage(t("PathTo2000.Solved", { defaultValue: "Solved. Well played." }));
    onSolved(task.id, errors);
  };

  const applyPosition = (nextFen: string, uci: string) => {
    setFen(nextFen);
    setIndex((value) => value + 1);
    setLastMove(uci);
  };

  const scheduleDefense = (boardFen: string) => {
    const gen = generation.current;
    if (engine) {
      void askEngine(boardFen).then((uci) => {
        if (gen !== generation.current) return;
        const reply = uci ?? pickDefenderMove(boardFen);
        if (!reply) return;
        const next = playUci(boardFen, reply);
        if (!next) return;
        applyPosition(next, reply);
        const [child] = positionFromFen(next);
        if (child?.isCheckmate()) {
          setMessage(
            t("PathTo2000.Mated", {
              defaultValue: "The opponent mated you. Retry the position.",
            }),
          );
        } else if (child?.isStalemate()) {
          setMessage(t("PathTo2000.Stalemate", { defaultValue: "Stalemate. Retry." }));
        }
      });
      return;
    }
    const uci = pickDefenderMove(boardFen);
    if (!uci) return;
    replyTimer.current = window.setTimeout(() => {
      if (gen !== generation.current) return;
      const next = playUci(boardFen, uci);
      if (next) applyPosition(next, uci);
    }, 350);
  };

  const scheduleSolutionReply = (boardFen: string, nextIndex: number) => {
    const uci = task.solution[nextIndex];
    if (!uci) return;
    replyTimer.current = window.setTimeout(() => {
      const next = playUci(boardFen, uci);
      if (!next) return;
      setFen(next);
      setIndex(nextIndex + 1);
      setLastMove(uci);
      const [child] = positionFromFen(next);
      if (child?.isCheckmate()) {
        setMessage(
          t("PathTo2000.Mated", { defaultValue: "The opponent mated you. Retry the position." }),
        );
      } else if (nextIndex + 1 >= task.solution.length) {
        finish();
      }
    }, 350);
  };

  const handleMove = (orig: string, dest: string) => {
    if (!canUserMove()) return;
    if (isCoordTask) {
      const picked = dest.toLowerCase();
      const expectedSq = (task.solution[index] ?? "").toLowerCase();
      if (picked !== expectedSq) {
        const nextErrors = errors + 1;
        setErrors(nextErrors);
        onAttempt(task.id, false, nextErrors);
        setMessage(t("PathTo2000.WrongMove", { defaultValue: "Not the move. Try again." }));
        return;
      }
      const nextIndex = index + 1;
      setIndex(nextIndex);
      setLastMove(picked);
      setMessage(null);
      if (nextIndex >= task.solution.length) finish();
      return;
    }
    const uci = moveFromSquares(fen, orig, dest);
    if (!uci) return;
    const strict = (isLineTask || isPuzzleTask) || (task.kind === "ending" && task.solution.length > 0 && engine === undefined);
    const expected = expectedMove();
    if (strict && expected && uci !== expected) {
      const nextErrors = errors + 1;
      setErrors(nextErrors);
      onAttempt(task.id, false, nextErrors);
      setMessage(t("PathTo2000.WrongMove", { defaultValue: "Not the move. Try again." }));
      if (nextErrors >= 2) setHint(expected);
      return;
    }
    const nextFen = playUci(fen, uci);
    if (!nextFen) return;
    const [child] = positionFromFen(nextFen);
    if (!child) return;
    setMessage(null);
    setHint(null);
    setLastMove(uci);
    const nextIndex = index + 1;
    if (child.isCheckmate()) {
      setFen(nextFen);
      setIndex(nextIndex);
      finish();
      return;
    }
    if (child.isStalemate()) {
      setMessage(t("PathTo2000.Stalemate", { defaultValue: "Stalemate. Retry." }));
      return;
    }
    setFen(nextFen);
    setIndex(nextIndex);
    if (isLineTask) {
      // For line/replay/writing/unscramble/play/miniature, user must play every move in order.
      if (nextIndex >= task.solution.length) { finish(); return; }
      // Auto-play opponent side for play/miniature when it's not user's move in solution.
      return;
    }
    if (task.kind === "ending" && engine) {
      scheduleDefense(nextFen);
      return;
    }
    if (task.solution.length > 0) {
      if (nextIndex >= task.solution.length) { finish(); return; }
      scheduleSolutionReply(nextFen, nextIndex);
      return;
    }
    if (task.kind === "ending") scheduleDefense(nextFen);
  };

  const retry = () => {
    generation.current++;
    clearTimer();
    setFen(initial.fen);
    setIndex(initial.index);
    setLastMove(task.prefix[task.prefix.length - 1] ?? null);
    setErrors(0);
    setSolved(false);
    setMessage(null);
    setHint(null);
  };

  const showHint = () => {
    const expected = expectedMove();
    if (expected) {
      setHint(expected);
      return;
    }
    if (task.kind === "ending" && engine) {
      void askEngine(fen).then((uci) => {
        if (uci) setHint(uci);
      });
      return;
    }
    setMessage(
      task.hint ?? t("PathTo2000.HintFallback", { defaultValue: "Look for forcing moves." }),
    );
  };

  const shapes: DrawShape[] = hint
    ? [
        {
          orig: hint.slice(0, 2) as Key,
          dest: hint.slice(2, 4) as Key,
          brush: "green",
        },
      ]
    : [];

  const movableColor = canUserMove() ? (pos?.turn ?? "white") : undefined;

  return (
    <TrainingTabLayout
      board={
        <TrainingBoard>
          <Chessground
            fen={fen}
            orientation={orientation}
            coordinates
            turnColor={pos?.turn ?? "white"}
            lastMove={
              lastMove ? [lastMove.slice(0, 2) as Key, lastMove.slice(2, 4) as Key] : undefined
            }
            drawable={{ enabled: false, visible: true, autoShapes: shapes }}
            movable={{
              free: false,
              color: movableColor,
              dests,
              events: { after: handleMove },
            }}
          />
        </TrainingBoard>
      }
    >
      <TrainingSection
        title={task.label}
        action={
          <>
            <TrainingTag>
              {t(translationKey(task.kind).key, {
                defaultValue: translationKey(task.kind).fallback,
              })}
            </TrainingTag>
            <TrainingTag>
              {t("PathTo2000.Level", { defaultValue: "Level" })} {task.level}
            </TrainingTag>
          </>
        }
      >
        <TrainingActions>
          <TrainingTag>
            {t("PathTo2000.Mistakes", { defaultValue: "Mistakes" })}: {errors}
          </TrainingTag>
          <TrainingButton icon={<IconChevronRight size={13} />} onClick={onExit}>
            {t("PathTo2000.NextTask", { defaultValue: "Next task" })}
          </TrainingButton>
        </TrainingActions>
        <TrainingNote>
          {task.prompt ?? (
            <>
              {task.kind === "opening" &&
                t("PathTo2000.OpeningPrompt", {
                  defaultValue: "Replay the line in your head, then play the next move.",
                })}
              {["puzzle", "tamer"].includes(task.kind) &&
                t("PathTo2000.PuzzlePrompt", {
                  defaultValue: "Find the best continuation for the side to move.",
                })}
              {task.kind === "ending" &&
                engine &&
                t("PathTo2000.EndingEnginePrompt", {
                  defaultValue: "Win the position against {{name}}.",
                  name: sparring.name,
                })}
              {task.kind === "ending" &&
                !engine &&
                t("PathTo2000.EndingPrompt", {
                  defaultValue: "Play the winning side. Deliver mate to finish.",
                })}
              {["play", "replay", "miniature", "unscramble", "writing"].includes(task.kind) &&
                t("PathTo2000.LinePrompt", {
                  defaultValue: "Play the moves in the correct order.",
                })}
              {["coordinates", "lights"].includes(task.kind) &&
                t("PathTo2000.TargetPrompt", {
                  defaultValue: "Move a piece to the target square.",
                })}
            </>
          )}
        </TrainingNote>

        <TrainingTag tone={solved ? "success" : canUserMove() ? "accent" : "neutral"}>
          {solved
            ? t("PathTo2000.Solved", { defaultValue: "Solved. Well played." })
            : canUserMove()
              ? t("Training.YourMove", "Your move")
              : t("Training.OpponentMove", "Opponent is answering…")}
        </TrainingTag>

        {engineThinking && (
          <TrainingNote>
            {t("PathTo2000.EngineThinking", { defaultValue: "Opponent is thinking..." })}
          </TrainingNote>
        )}

        {message && (
          <TrainingNote
            tone={solved ? "success" : "danger"}
            icon={solved ? <IconCheck size={13} /> : undefined}
          >
            {message}
          </TrainingNote>
        )}

        {hint && <TrainingTag tone="accent">{hint}</TrainingTag>}

        <TrainingActions>
          <TrainingButton
            variant="soft"
            icon={<IconBulb size={12} />}
            onClick={showHint}
            disabled={solved}
          >
            {t("PathTo2000.Hint", { defaultValue: "Hint" })}
          </TrainingButton>
          <TrainingButton icon={<IconRefresh size={12} />} onClick={retry}>
            {t("PathTo2000.Retry", { defaultValue: "Retry" })}
          </TrainingButton>
          {solved && (
            <TrainingButton
              variant="primary"
              icon={<IconChevronRight size={12} />}
              onClick={onNext}
            >
              {t("PathTo2000.NextTask", { defaultValue: "Next task" })}
            </TrainingButton>
          )}
        </TrainingActions>

        {task.kind === "ending" && (
          <TrainingNote>
            {engine
              ? t("PathTo2000.SparringAgainst", {
                  defaultValue: "Sparring against {{name}} ({{rating}}).",
                  name: sparring.name,
                  rating: sparring.rating,
                })
              : t("PathTo2000.NoEngine", {
                  defaultValue: "No local engine loaded - play the winning side and deliver mate.",
                })}
          </TrainingNote>
        )}
      </TrainingSection>
    </TrainingTabLayout>
  );
}

function BoardView({
  level,
  progress,
  onSelectTask,
}: {
  level: { number: number; name: string; tasks: PathTask[]; cells: { cellId: number; task: PathTask | null; status: string }[]; exits: { white: number; black: number } };
  progress: Record<string, { done: boolean }>;
  onSelectTask: (id: string) => void;
}) {
  const { t } = useTranslation();
  const storageKey = `path2000-board-v1-${level.number}`;
  const [boardState, setBoardState] = useState<{ activeCell: number; transport: TransportState }>(() => {
    if (typeof localStorage === "undefined") return { activeCell: 3, transport: { credits: 10, active: "horse" } };
    try {
      const raw = localStorage.getItem(storageKey);
      if (raw) return JSON.parse(raw);
    } catch {}
    return { activeCell: 3, transport: { credits: 10, active: "horse" } };
  });
  useEffect(() => {
    if (typeof localStorage !== "undefined") localStorage.setItem(storageKey, JSON.stringify(boardState));
  }, [boardState, storageKey]);

  const cells = level.cells.map((cell) => {
    const done = cell.task ? Boolean(progress[cell.task.id]?.done) : cell.status === "open";
    return { ...cell, done };
  });
  const active = boardState.activeCell;
  const destinations = new Set(transportDestinations(boardState.transport.active, active));

  const moveTo = (cellId: number) => {
    const cell = cells[cellId];
    if (!cell?.task) return;
    if (cellId === active) { onSelectTask(cell.task.id); return; }
    if (!destinations.has(cellId)) return;
    if (!isLegalTransportMove(boardState.transport.active, active, cellId)) return;
    if (!canAffordMove(boardState.transport)) return;
    setBoardState((s) => ({ ...s, activeCell: cellId, transport: consumeMove(s.transport) }));
    onSelectTask(cell.task.id);
  };

  const doneCount = level.tasks.filter((task) => progress[task.id]?.done).length;
  return (
    <TrainingPage>
      <TrainingSection title={`Path to 2000 — Level ${level.number}: ${level.name}`}>
        <TrainingActions>
          <TrainingTag>{t("PathTo2000.Credits", { defaultValue: "Credits" })}: {boardState.transport.credits}</TrainingTag>
          <TrainingTag>{t("PathTo2000.Transport", { defaultValue: "Transport" })}: {boardState.transport.active}</TrainingTag>
          <TrainingTag>{doneCount}/{level.tasks.length}</TrainingTag>
        </TrainingActions>
        <TrainingActions>
          {(["horse","bishop","rook"] as const).map((kind) => (
            <TrainingButton key={kind} variant={boardState.transport.active===kind?"primary":"soft"} onClick={() => setBoardState((s)=>({...s, transport:{...s.transport, active:kind}}))}>
              {kind} ({kind==="horse"?3:kind==="bishop"?4:5})
            </TrainingButton>
          ))}
          <TrainingButton onClick={() => setBoardState((s)=>({...s, transport:addCredits(s.transport, 5)}))}>
            {t("PathTo2000.GasStation", { defaultValue: "Gas station (+5)" })}
          </TrainingButton>
        </TrainingActions>
        <div className={classes.boardGrid}>
          {Array.from({ length: 64 }, (_, i) => 56 - Math.floor(i / 8) * 8 + (i % 8)).map((cellId) => {
            const cell = cells[cellId];
            const isActive = cellId === active;
            const isDest = destinations.has(cellId);
            const done = cell?.done;
            const isExit = cell?.task?.kind === "exit";
            const label = isExit ? "Exit" : cell?.task ? cell.task.kind.slice(0, 4) : "";
            const sq = "abcdefgh"[cellId % 8] + String(Math.floor(cellId / 8) + 1);
            return (
              <button
                key={cellId}
                type="button"
                className={classes.cell}
                data-active={isActive || undefined}
                data-dest={isDest || undefined}
                data-done={done || undefined}
                data-exit={isExit || undefined}
                onClick={() => moveTo(cellId)}
                title={cell?.task?.label ?? sq}
              >
                <span className={classes.cellLabel}>{label}</span>
                <span className={classes.cellId}>{sq}</span>
              </button>
            );
          })}
        </div>
        <TrainingNote>
          {t("PathTo2000.BoardHelp", { defaultValue: "Pick a transport, move to a reachable cell (costs credits), and solve its task. Exits: e1/e8. Gas station gives credits." })}
        </TrainingNote>
      </TrainingSection>
    </TrainingPage>
  );
}

// ----------------------------------------------------------------------- window

/** The Path to 2000 runner. `tabId` scopes its engine so closing the tab kills it. */
export function PathTo2000Panel({ tabId, active = true }: { tabId: string; active?: boolean }) {
  const { t } = useTranslation();
  const [config, setConfig] = useTrainingTabConfig(pathTabConfigAtom, tabId);
  const [campaign, setCampaign] = useState<PathCampaign | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useAtom(pathTo2000ProgressAtom);

  useEffect(() => {
    if (!active || campaign) return;
    let cancelled = false;
    loadPathTo2000()
      .then((value) => {
        if (!cancelled) setCampaign(value);
      })
      .catch((reason: unknown) => {
        if (!cancelled) setError(reason instanceof Error ? reason.message : String(reason));
      });
    return () => {
      cancelled = true;
    };
  }, [active, campaign]);

  if (!config) {
    return <TrainingConfigMissing icon={<IconChevronRight size={18} />} />;
  }

  const level = campaign?.levels.find((entry) => entry.number === config.level) ?? null;
  const task = level?.tasks.find((entry) => entry.id === config.taskId) ?? null;

  const setTask = (taskId: string | null) =>
    setConfig((current) => (current ? { ...current, taskId } : current));

  const nextTask = () => {
    if (!level) {
      setTask(null);
      return;
    }
    const current = level.tasks.findIndex((entry) => entry.id === config.taskId);
    const after = level.tasks.slice(current + 1).find((entry) => !progress[entry.id]?.done);
    const next = after ?? nextUnfinishedTask(level, progress);
    setTask(next?.id ?? null);
  };

  const skipTask = () => {
    if (!level) {
      setTask(null);
      return;
    }
    const current = level.tasks.findIndex((entry) => entry.id === config.taskId);
    setTask(level.tasks[current + 1]?.id ?? null);
  };

  if (error) {
    return (
      <TrainingPage>
        <TrainingEmpty
          icon={<IconAlertTriangle size={18} />}
          title={t("PathTo2000.LoadError", { defaultValue: "Could not load the campaign" })}
        >
          {error}
        </TrainingEmpty>
      </TrainingPage>
    );
  }

  if (!campaign) {
    return (
      <TrainingPage>
        <TrainingSkeleton
          rows={6}
          label={t("PathTo2000.Title", { defaultValue: "Path to 2000" })}
        />
      </TrainingPage>
    );
  }

  if (!level) {
    return (
      <TrainingPage>
        <TrainingEmpty
          icon={<IconAlertTriangle size={18} />}
          title={t("PathTo2000.LevelMissing", { defaultValue: "This level is not available" })}
        />
      </TrainingPage>
    );
  }

  if (!task) {
    return (
      <BoardView
        level={level}
        progress={progress}
        onSelectTask={(taskId) => setTask(taskId)}
      />
    );
  }

  return (
    <TaskRunner
      key={task.id}
      task={task}
      sparring={level.sparring}
      engineScope={tabId}
      onSolved={(id, errors) => setProgress((current) => recordAttempt(current, id, true, errors))}
      onAttempt={(id, correct, errors) =>
        setProgress((current) => recordAttempt(current, id, correct, errors))
      }
      onExit={skipTask}
      onNext={nextTask}
    />
  );
}

/** Popup entry: opens the shared setup popup for Path to 2000. */
export function PathTo2000Window({ opened, onClose }: { opened: boolean; onClose: () => void }) {
  return <TrainingSetupModal kind={opened ? "path" : null} onClose={onClose} />;
}

export default PathTo2000Window;
