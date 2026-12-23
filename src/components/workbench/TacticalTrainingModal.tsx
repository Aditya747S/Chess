import type { DrawShape } from "@lichess-org/chessground/draw";
import type { Key } from "@lichess-org/chessground/types";
import { Select } from "@mantine/core";
import { makeUci, parseSquare, type Move, type NormalMove } from "chessops";
import { chessgroundDests } from "chessops/compat";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import PromotionModal from "@/components/boards/PromotionModal";
import { Chessground } from "@/chessground/Chessground";
import {
  TrainingActions,
  TrainingBoard,
  TrainingButton,
  TrainingNote,
  TrainingSection,
  TrainingSegmented,
  TrainingStat,
  TrainingStats,
  TrainingTabLayout,
  TrainingTag,
} from "./TrainingTabLayout";
import { positionFromFen } from "@/utils/chessops";
import { playUci, uciLineToSan } from "@/utils/pathTo2000";
import {
  advanceTactical,
  createTacticalRepetition,
  currentTacticalId,
  errorTotal,
  loadTacticalRepetition,
  saveTacticalRepetition,
  type TacticalDrillMode,
  type TacticalRepetitionPhase,
  type TacticalRepetitionState,
} from "@/utils/tacticalTraining";
import {
  loadLibraryCollections,
  loadTacticsCollection,
  TACTICS_COLLECTIONS,
  type TacticsCollection,
  type TacticPuzzle,
} from "@/utils/tacticsLibrary";

const PHASE_LABELS: Record<TacticalRepetitionPhase, string> = {
  main: "Training.PhaseMain",
  "repeat-original": "Training.PhaseRepeatOriginal",
  "repeat-random": "Training.PhaseRepeatRandom",
  reinforcement: "Training.PhaseReinforcement",
};

/** The old ribbon modes pick a starting collection; the picker then takes over. */
const MODE_COLLECTION: Record<TacticalDrillMode, string> = {
  attack: "pin",
  defence: "removal-of-defence",
  check: "mate-1",
  mate: "mate-1",
};

const REPLY_DELAY_MS = 350;

function collectionOptions(collections: TacticsCollection[]) {
  return collections.map((collection) => ({
    value: collection.id,
    label: collection.mateIn
      ? collection.label
      : `${collection.label}${collection.files.length > 1 ? ` (${collection.files.length} files)` : ""}`,
  }));
}

function moveFromSquares(fen: string, orig: string, dest: string): NormalMove | null {
  const [pos] = positionFromFen(fen);
  const from = parseSquare(orig);
  const to = parseSquare(dest);
  if (!pos || from === undefined || to === undefined) return null;
  const move: NormalMove = { from, to };
  return pos.isLegal(move) ? move : null;
}

type SolveOutcome = { correct: boolean; errors: number };

/**
 * Plays one stored solution line against the user.
 *
 * The user owns the side to move in the starting FEN; when a solution ply
 * belongs to the other side it is answered automatically. A wrong try keeps
 * the position, counts an error and, from the second error on, reveals more.
 */
function TacticSolver({
  puzzle,
  onSolved,
  header,
  footer,
}: {
  puzzle: TacticPuzzle;
  onSolved: (outcome: SolveOutcome) => void;
  header?: ReactNode;
  footer?: ReactNode;
}) {
  const { t } = useTranslation();
  const [fen, setFen] = useState(puzzle.fen);
  const [index, setIndex] = useState(0);
  const [errors, setErrors] = useState(0);
  const [message, setMessage] = useState<string | null>(null);
  const [finished, setFinished] = useState(false);
  const [hint, setHint] = useState<string | null>(null);
  const [lastMove, setLastMove] = useState<Key[] | undefined>(undefined);
  const [pendingMove, setPendingMove] = useState<NormalMove | null>(null);
  const replyTimer = useRef<number | null>(null);
  const reported = useRef(false);

  const startPos = useMemo(() => positionFromFen(puzzle.fen)[0], [puzzle.fen]);
  const userSide = startPos?.turn ?? "white";
  const pos = useMemo(() => positionFromFen(fen)[0], [fen]);
  const turn = pos?.turn ?? "white";
  const orientation = userSide;
  const dests = useMemo(() => (pos ? chessgroundDests(pos) : new Map()), [pos]);

  useEffect(
    () => () => {
      if (replyTimer.current !== null) window.clearTimeout(replyTimer.current);
    },
    [],
  );

  const report = (outcome: SolveOutcome) => {
    if (reported.current) return;
    reported.current = true;
    onSolved(outcome);
  };

  const finish = (board: string, totalErrors: number) => {
    setFen(board);
    setIndex(puzzle.solution.length);
    setFinished(true);
    setMessage(
      totalErrors === 0
        ? t("Training.Solved")
        : t("Training.SolvedWithErrors", {
            defaultValue: "Solved with {{errors}} errors.",
            errors: totalErrors,
          }),
    );
    report({ correct: totalErrors === 0, errors: totalErrors });
  };

  /** Plays every opponent ply until it is the user's turn again. */
  const advance = (board: string, next: number, totalErrors: number) => {
    let current = board;
    let cursor = next;
    let last: Key[] | undefined;
    while (cursor < puzzle.solution.length) {
      const [currentPos] = positionFromFen(current);
      if (!currentPos || currentPos.turn === userSide) break;
      const uci = puzzle.solution[cursor];
      const after = playUci(current, uci);
      if (!after) break;
      current = after;
      cursor += 1;
      last = [uci.slice(0, 2) as Key, uci.slice(2, 4) as Key];
    }
    if (last) setLastMove(last);
    setFen(current);
    setIndex(cursor);
    if (cursor >= puzzle.solution.length) finish(current, totalErrors);
  };

  const handleMove = (move: Move) => {
    if (finished) return;
    const expected = puzzle.solution[index];
    const uci = makeUci(move);
    if (expected !== uci) {
      const nextErrors = errors + 1;
      setErrors(nextErrors);
      setMessage(t("Training.WrongAnswer"));
      if (nextErrors >= 2) setHint(expected);
      return;
    }
    const after = playUci(fen, uci);
    if (!after) return;
    setMessage(null);
    setHint(null);
    setLastMove([uci.slice(0, 2) as Key, uci.slice(2, 4) as Key]);
    const nextIndex = index + 1;
    setFen(after);
    setIndex(nextIndex);
    const [afterPos] = positionFromFen(after);
    if (afterPos?.isCheckmate() || nextIndex >= puzzle.solution.length) {
      finish(after, errors);
      return;
    }
    if (afterPos && afterPos.turn !== userSide) {
      replyTimer.current = window.setTimeout(() => {
        replyTimer.current = null;
        advance(after, nextIndex, errors);
      }, REPLY_DELAY_MS);
    }
  };

  const showHint = () => {
    if (finished) return;
    setHint(puzzle.solution[index] ?? null);
    setErrors((value) => value + 1);
    setMessage(t("Training.HelpAddsError"));
  };

  const showSolution = () => {
    if (finished) return;
    const san = uciLineToSan(fen, puzzle.solution.slice(index)).join(" ");
    setHint(puzzle.solution[index] ?? null);
    setFinished(true);
    setMessage(
      t("Training.SolutionIs", { defaultValue: "Solution: {{moves}}", moves: san || "—" }),
    );
    report({ correct: false, errors: errors + 1 });
  };

  const restart = () => {
    if (replyTimer.current !== null) window.clearTimeout(replyTimer.current);
    replyTimer.current = null;
    reported.current = false;
    setFen(puzzle.fen);
    setIndex(0);
    setErrors(0);
    setMessage(null);
    setFinished(false);
    setHint(null);
    setLastMove(undefined);
    setPendingMove(null);
  };

  const autoShapes: DrawShape[] = hint
    ? [{ orig: hint.slice(0, 2) as Key, dest: hint.slice(2, 4) as Key, brush: "green" }]
    : [];

  return (
    <TrainingTabLayout
      board={
        <TrainingBoard>

        <PromotionModal
          pendingMove={pendingMove}
          cancelMove={() => setPendingMove(null)}
          confirmMove={(promotion) => {
            if (pendingMove) {
              handleMove({ ...pendingMove, promotion });
              setPendingMove(null);
            }
          }}
          turn={turn}
          orientation={orientation}
        />
        <Chessground
          fen={fen}
          orientation={orientation}
          coordinates
          turnColor={turn}
          check={pos?.isCheck()}
          lastMove={lastMove}
          drawable={{ enabled: false, visible: true, autoShapes }}
          movable={{
            free: false,
            color: !finished && turn === userSide ? turn : undefined,
            dests,
            events: {
              after: (orig, dest) => {
                const move = moveFromSquares(fen, orig, dest);
                if (!move) return;
                const piece = pos?.board.get(move.from);
                const lastRank = pos?.turn === "white" ? 7 : 0;
                if (piece?.role === "pawn" && Math.floor(move.to / 8) === lastRank) {
                  setPendingMove(move);
                } else {
                  handleMove(move);
                }
              },
            },
          }}
        />
        </TrainingBoard>
      }
    >
      {header}
      <TrainingSection
        title={t("Training.TacticalTraining")}
        action={
          <TrainingTag>{turn === "white" ? t("Common.White") : t("Common.Black")}</TrainingTag>
        }
      >
        <TrainingTag tone={finished ? "neutral" : turn === userSide ? "success" : "neutral"}>
          {finished ? t("Training.Solved") : t("Training.YourMove")}
        </TrainingTag>
        <TrainingNote>{puzzle.label}</TrainingNote>
        <TrainingStats>
          <TrainingStat
            label={t("Training.Moves")}
            value={`${Math.min(index, puzzle.solution.length)} / ${puzzle.solution.length}`}
          />
          <TrainingStat label={t("Training.Errors")} value={errors} />
        </TrainingStats>
        {message && (
          <TrainingNote tone={finished ? (errors === 0 ? "success" : "warn") : "warn"}>
            {message}
          </TrainingNote>
        )}
        <TrainingActions>
          <TrainingButton onClick={showHint} disabled={finished}>
            {t("Training.Hint")}
          </TrainingButton>
          <TrainingButton onClick={showSolution} disabled={finished}>
            {t("Training.ShowSolution", { defaultValue: "Show solution" })}
          </TrainingButton>
          <TrainingButton onClick={restart}>{t("Training.Restart")}</TrainingButton>
        </TrainingActions>
      </TrainingSection>
      {footer}
    </TrainingTabLayout>
  );
}

function DrillPanel({
  collection,
  header,
}: {
  collection: TacticsCollection;
  header?: ReactNode;
}) {
  const { t } = useTranslation();
  const [puzzles, setPuzzles] = useState<TacticPuzzle[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [positionIndex, setPositionIndex] = useState(0);

  useEffect(() => {
    let live = true;
    setPuzzles(null);
    setFailed(false);
    setPositionIndex(0);
    loadTacticsCollection(collection)
      .then((loaded) => {
        if (live) setPuzzles(loaded);
      })
      .catch(() => {
        if (live) setFailed(true);
      });
    return () => {
      live = false;
    };
  }, [collection]);

  const puzzle = puzzles?.[positionIndex] ?? null;
  const total = puzzles?.length ?? 0;

  if (failed) {
    return (
      <TrainingTabLayout board={<TrainingBoard>{null}</TrainingBoard>}>
        {header}
        <TrainingNote tone="danger">
          {t("Training.TacticsLoadFailed", {
            defaultValue: "Could not load the tactics collection.",
          })}
        </TrainingNote>
      </TrainingTabLayout>
    );
  }
  if (!puzzles) {
    return (
      <TrainingTabLayout board={<TrainingBoard>{null}</TrainingBoard>}>
        {header}
        <TrainingNote>{t("Training.LoadingGames")}</TrainingNote>
      </TrainingTabLayout>
    );
  }
  if (total === 0 || !puzzle) {
    return (
      <TrainingTabLayout board={<TrainingBoard>{null}</TrainingBoard>}>
        {header}
        <TrainingNote>
          {t("Training.NoTactics", { defaultValue: "No playable positions in this collection." })}
        </TrainingNote>
      </TrainingTabLayout>
    );
  }

  return (
    <TacticSolver
      key={puzzle.id}
      puzzle={puzzle}
      header={
        <>
          {header}
          {collection.sample ? (
            <TrainingNote>
              {t("Training.SampledCollection", {
                count: collection.sample,
                defaultValue:
                  "Showing a sample of {{count}} positions from this large collection.",
              })}
            </TrainingNote>
          ) : null}
          <TrainingSection title={t("Training.Position")}>
            <TrainingStats>
              <TrainingStat
                label={t("Training.Position")}
                value={t("Training.PositionOf", { index: positionIndex + 1, total })}
              />
            </TrainingStats>
            <TrainingActions>
              <TrainingButton
                disabled={positionIndex === 0}
                onClick={() => setPositionIndex((value) => Math.max(0, value - 1))}
              >
                ‹
              </TrainingButton>
              <TrainingButton
                disabled={positionIndex >= total - 1}
                onClick={() => setPositionIndex((value) => Math.min(total - 1, value + 1))}
              >
                ›
              </TrainingButton>
              <TrainingButton
                onClick={() => setPositionIndex(Math.floor(Math.random() * total))}
              >
                {t("Training.Random")}
              </TrainingButton>
            </TrainingActions>
          </TrainingSection>
        </>
      }
      onSolved={() => {
        /* the drill keeps the line on the board for study */
      }}
    />
  );
}

function RepetitionPanel({
  puzzles,
  header,
}: {
  puzzles: TacticPuzzle[] | null;
  header?: ReactNode;
}) {
  const { t } = useTranslation();
  const [repetition, setRepetition] = useState<TacticalRepetitionState | null>(null);

  useEffect(() => {
    if (!puzzles || puzzles.length === 0) {
      setRepetition(null);
      return;
    }
    const ids = puzzles.map((puzzle) => puzzle.id);
    const storage = typeof localStorage === "undefined" ? null : localStorage;
    setRepetition(
      storage ? loadTacticalRepetition(storage, ids) : createTacticalRepetition(ids),
    );
  }, [puzzles]);

  useEffect(() => {
    if (repetition && typeof localStorage !== "undefined") {
      saveTacticalRepetition(localStorage, repetition);
    }
  }, [repetition]);

  const repeatId = repetition ? currentTacticalId(repetition) : null;
  const repeatPuzzle = puzzles?.find((puzzle) => puzzle.id === repeatId) ?? null;

  const reset = () => {
    if (!puzzles) return;
    setRepetition(createTacticalRepetition(puzzles.map((puzzle) => puzzle.id)));
  };

  if (!puzzles) {
    return (
      <TrainingTabLayout board={<TrainingBoard>{null}</TrainingBoard>}>
        {header}
        <TrainingNote>{t("Training.LoadingGames")}</TrainingNote>
      </TrainingTabLayout>
    );
  }
  if (!repetition || !repeatPuzzle) {
    return (
      <TrainingTabLayout board={<TrainingBoard>{null}</TrainingBoard>}>
        {header}
        <TrainingNote>
          {t("Training.NoTactics", { defaultValue: "No playable positions in this collection." })}
        </TrainingNote>
      </TrainingTabLayout>
    );
  }

  return (
    <TacticSolver
      key={`${repeatPuzzle.id}:${repetition.cursor}:${repetition.repeatCursor}:${repetition.reinforcement?.cursor ?? -1}:${errorTotal(repetition)}`}
      puzzle={repeatPuzzle}
      header={
        <>
          {header}
          <TrainingSection
            title={t("Training.Phase")}
            action={<TrainingTag tone="accent">{t(PHASE_LABELS[repetition.phase])}</TrainingTag>}
          >
            <TrainingStats>
              <TrainingStat
                label={t("Training.Seen")}
                value={`${repetition.visited.length}/${repetition.order.length}`}
              />
              <TrainingStat label={t("Training.Errors")} value={errorTotal(repetition)} />
              <TrainingStat
                label={t("Training.ErroredPositions")}
                value={repetition.errored.length}
              />
            </TrainingStats>
          </TrainingSection>
          {repetition.reinforcement && (
            <TrainingSection
              title={t("Training.Reinforcement")}
              action={
                <TrainingTag tone="accent">
                  {repetition.reinforcement.clean}/{repetition.reinforcement.ids.length}
                </TrainingTag>
              }
            >
              <TrainingStats>
                <TrainingStat
                  label={t("Training.Reinforcement")}
                  value={t("Training.CycleProgress", {
                    cycle: repetition.reinforcement.cycle,
                    clean: repetition.reinforcement.clean,
                    total: repetition.reinforcement.ids.length,
                  })}
                />
              </TrainingStats>
            </TrainingSection>
          )}
        </>
      }
      footer={
        <TrainingActions>
          <TrainingButton onClick={reset}>{t("Training.ResetProgress")}</TrainingButton>
        </TrainingActions>
      }
      onSolved={(outcome) => {
        setRepetition((previous) =>
          previous ? advanceTactical(previous, outcome.correct) : previous,
        );
      }}
    />
  );
}

export function TacticalTrainingBody({
  initialMode = "attack",
  onClose,
}: {
  initialMode?: TacticalDrillMode;
  onClose?: () => void;
}) {
  const { t } = useTranslation();
  const [view, setView] = useState<"drill" | "repetition">("drill");
  const [collectionId, setCollectionId] = useState(() => MODE_COLLECTION[initialMode]);
  const [library, setLibrary] = useState<TacticsCollection[]>([]);
  const collections = useMemo(() => [...TACTICS_COLLECTIONS, ...library], [library]);
  const collection = collections.find((item) => item.id === collectionId) ?? TACTICS_COLLECTIONS[0];

  useEffect(() => {
    setCollectionId(MODE_COLLECTION[initialMode]);
  }, [initialMode]);

  // The Lucas training library is indexed by a manifest; load it once per mount.
  useEffect(() => {
    let live = true;
    loadLibraryCollections().then((items) => {
      if (live) setLibrary(items);
    });
    return () => {
      live = false;
    };
  }, []);

  // Repetition works on the same collection as the drill, so the ids stay stable.
  const [repetitionPuzzles, setRepetitionPuzzles] = useState<TacticPuzzle[] | null>(null);
  useEffect(() => {
    let live = true;
    setRepetitionPuzzles(null);
    loadTacticsCollection(collection)
      .then((loaded) => {
        if (live) setRepetitionPuzzles(loaded);
      })
      .catch(() => {
        if (live) setRepetitionPuzzles(null);
      });
    return () => {
      live = false;
    };
  }, [collection]);

  const header = (
    <>
      <TrainingSection title={t("Training.Collection", { defaultValue: "Collection" })}>
        <Select
          size="xs"
          radius="xs"
          value={collection.id}
          onChange={(value) => value && setCollectionId(value)}
          data={collectionOptions(collections)}
        />
      </TrainingSection>

      <TrainingSection title={t("Training.TacticalTraining")}>
        <TrainingSegmented
          value={view}
          onChange={(value) => setView(value as "drill" | "repetition")}
          ariaLabel={t("Training.TacticalTraining")}
          options={[
            { value: "drill", label: t("Training.Drill") },
            { value: "repetition", label: t("Training.Repetition") },
          ]}
        />
      </TrainingSection>

      {onClose && (
        <TrainingActions>
          <TrainingButton onClick={onClose}>{t("Training.Close")}</TrainingButton>
        </TrainingActions>
      )}
    </>
  );

  return view === "drill" ? (
    <DrillPanel collection={collection} header={header} />
  ) : (
    <RepetitionPanel puzzles={repetitionPuzzles} header={header} />
  );
}
