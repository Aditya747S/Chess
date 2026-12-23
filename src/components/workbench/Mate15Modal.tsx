import type { Key } from "@lichess-org/chessground/types";
import { Text } from "@mantine/core";
import { makeUci, parseSquare, type Move, type NormalMove } from "chessops";
import { chessgroundDests } from "chessops/compat";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import PromotionModal from "@/components/boards/PromotionModal";
import { Chessground } from "@/chessground/Chessground";
import {
  TrainingActions,
  TrainingBoard,
  TrainingButton,
  TrainingNote,
  TrainingSection,
  TrainingStat,
  TrainingStats,
  TrainingTag,
  TrainingTabLayout,
} from "./TrainingTabLayout";
import { positionFromFen } from "@/utils/chessops";
import {
  createMate15Session,
  expireMate15,
  MATE15_TIME_BUDGET_MS,
  mate15AverageMs,
  mate15HintSan,
  mate15Remaining,
  nextMate15Position,
  parseMate15,
  playMate15Move,
  type Mate15Record,
  type Mate15Session,
} from "@/utils/mate15";

const MATE15_URL = "/training/library/IntFiles/mate.15";

function formatSeconds(ms: number): string {
  return (ms / 1000).toFixed(1);
}

export function Mate15Body() {
  const { t } = useTranslation();
  const [records, setRecords] = useState<Mate15Record[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [session, setSession] = useState<Mate15Session | null>(null);
  const [pendingMove, setPendingMove] = useState<NormalMove | null>(null);
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    let live = true;
    setRecords(null);
    setFailed(false);
    setSession(null);
    fetch(MATE15_URL)
      .then((response) => {
        if (!response.ok) throw new Error(`${response.status} ${MATE15_URL}`);
        return response.text();
      })
      .then((text) => {
        if (!live) return;
        const parsed = parseMate15(text);
        setRecords(parsed);
        const startedAt = Date.now();
        setNow(startedAt);
        setSession(createMate15Session(parsed, { now: startedAt, seed: startedAt }));
      })
      .catch(() => {
        if (live) setFailed(true);
      });
    return () => {
      live = false;
    };
  }, []);

  const active = session?.phase === "key" || session?.phase === "answer";

  useEffect(() => {
    if (!active) return;
    const id = window.setInterval(() => setNow(Date.now()), 100);
    return () => window.clearInterval(id);
  }, [active]);

  useEffect(() => {
    if (!session || !active) return;
    if (mate15Remaining(session, now) > 0) return;
    setSession(expireMate15(session, now));
  }, [session, active, now]);

  const fen = session?.fen ?? "";
  const pos = useMemo(() => (fen ? positionFromFen(fen)[0] : null), [fen]);
  const dests = useMemo(() => (pos ? chessgroundDests(pos) : new Map()), [pos]);
  const record = session ? session.records[session.index] : null;
  const orientation = useMemo(() => {
    if (!record) return "white" as const;
    const [start] = positionFromFen(record.fen);
    return start?.turn ?? ("white" as const);
  }, [record]);
  const info = useMemo(() => {
    if (!record) return null;
    const [event = "", year = "", ...rest] = record.info.split(",");
    return { event: event.trim(), year: year.trim(), player: rest.join(",").trim() };
  }, [record]);

  const turn = pos?.turn ?? "white";
  const remaining = session ? mate15Remaining(session, now) : MATE15_TIME_BUDGET_MS;
  const hint = session && session.tries >= 2 ? mate15HintSan(session) : null;

  const handleMove = (move: Move) => {
    if (!session) return;
    setSession(playMate15Move(session, makeUci(move), Date.now()));
  };

  const restart = () => {
    if (!records) return;
    const startedAt = Date.now();
    setNow(startedAt);
    setSession(createMate15Session(records, { now: startedAt, seed: startedAt }));
  };

  const next = () => {
    if (!session) return;
    const startedAt = Date.now();
    setNow(startedAt);
    setSession(nextMate15Position(session, startedAt));
  };

  const status = (() => {
    if (!session) return null;
    if (session.phase === "key") {
      return t("Training.Mate15FindKey", { defaultValue: "Find the mating move." });
    }
    if (session.phase === "answer") {
      return t("Training.Mate15Answer", {
        defaultValue: "Defense played. Deliver mate.",
      });
    }
    if (session.phase === "failed") {
      return t("Training.Mate15Timeout", { defaultValue: "Time is up." });
    }
    return session.withinBudget
      ? t("Training.Mate15Solved", { defaultValue: "Solved!" })
      : t("Training.Mate15SolvedLate", {
          defaultValue: "Solved after the time budget.",
        });
  })();

  const lastMove: Key[] | undefined = session?.lastMove
    ? [session.lastMove.slice(0, 2) as Key, session.lastMove.slice(2, 4) as Key]
    : undefined;

  const average = session ? mate15AverageMs(session.stats) : 0;

  return (
    <TrainingTabLayout
      board={
        <TrainingBoard>
          {session && (
            <>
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
                fen={session.fen}
                orientation={orientation}
                coordinates
                turnColor={turn}
                check={pos?.isCheck()}
                lastMove={lastMove}
                movable={{
                  free: false,
                  color: active && turn === orientation ? turn : undefined,
                  dests,
                  events: {
                    after: (orig, dest) => {
                      if (!pos) return;
                      const from = parseSquare(orig);
                      const to = parseSquare(dest);
                      if (from === undefined || to === undefined) return;
                      const move: NormalMove = { from, to };
                      if (!pos.isLegal(move)) return;
                      const piece = pos.board.get(from);
                      const lastRank = pos.turn === "white" ? 7 : 0;
                      if (piece?.role === "pawn" && Math.floor(to / 8) === lastRank) {
                        setPendingMove(move);
                      } else {
                        handleMove(move);
                      }
                    },
                  },
                }}
              />
            </>
          )}
        </TrainingBoard>
      }
    >
      <TrainingSection
        title={t("Training.Mate15Title", { defaultValue: "Mate 15 training" })}
        action={
          session ? (
            <TrainingTag>
              {t("Training.Mate15PositionOf", {
                defaultValue: "Position {{index}} / {{total}}",
                index: session.index + 1,
                total: session.records.length,
              })}
            </TrainingTag>
          ) : undefined
        }
      >
        {session && (
          <TrainingTag tone={remaining <= 5000 ? "danger" : "accent"}>
            {t("Training.Mate15SecondsLeft", {
              defaultValue: "{{seconds}} s",
              seconds: formatSeconds(remaining),
            })}
          </TrainingTag>
        )}
        {info && (
          <Text size="xs" c="dimmed" lh={1.45} lineClamp={2}>
            {[info.event, info.year, info.player].filter(Boolean).join(" · ")}
          </Text>
        )}
      </TrainingSection>

      {failed ? (
        <TrainingSection title={t("Training.Status", { defaultValue: "Status" })}>
          <TrainingNote tone="danger">
            {t("Training.Mate15LoadFailed", { defaultValue: "Could not load mate.15." })}
          </TrainingNote>
        </TrainingSection>
      ) : !records ? (
        <TrainingSection title={t("Training.Status", { defaultValue: "Status" })}>
          <TrainingNote>
            {t("Training.Mate15Loading", { defaultValue: "Loading mate.15…" })}
          </TrainingNote>
        </TrainingSection>
      ) : records.length === 0 ? (
        <TrainingSection title={t("Training.Status", { defaultValue: "Status" })}>
          <TrainingNote>
            {t("Training.Mate15Empty", { defaultValue: "No playable positions in mate.15." })}
          </TrainingNote>
        </TrainingSection>
      ) : !session ? (
        <TrainingSection title={t("Training.Status", { defaultValue: "Status" })}>
          <TrainingNote>
            {t("Training.Mate15Finished", { defaultValue: "Every position is done." })}
          </TrainingNote>
          <TrainingActions>
            <TrainingButton variant="default" onClick={restart}>
              {t("Training.Mate15Restart", { defaultValue: "Restart" })}
            </TrainingButton>
          </TrainingActions>
        </TrainingSection>
      ) : (
        <>
          <TrainingSection title={t("Training.Status", { defaultValue: "Status" })}>
            <TrainingNote
              tone={
                session.phase === "failed"
                  ? "danger"
                  : session.phase === "solved"
                    ? session.withinBudget
                      ? "success"
                      : "warn"
                    : "muted"
              }
            >
              {status}
            </TrainingNote>
            {hint && (
              <TrainingNote>
                {t("Training.Mate15Hint", { defaultValue: "Hint: {{move}}", move: hint })}
              </TrainingNote>
            )}
          </TrainingSection>

          <TrainingSection title={t("Training.Result", { defaultValue: "Result" })}>
            <TrainingStats>
              <TrainingStat
                label={t("Training.Time", { defaultValue: "Time" })}
                value={`${formatSeconds(remaining)} s`}
              />
              <TrainingStat
                label={t("Training.Mate15Attempts", { defaultValue: "Attempts" })}
                value={session.tries}
              />
              <TrainingStat
                label={t("Training.Mate15SolvedCount", { defaultValue: "Solved" })}
                value={`${session.stats.solved} / ${session.records.length}`}
              />
              <TrainingStat
                label={t("Training.Mate15AverageTime", { defaultValue: "Average time" })}
                value={`${formatSeconds(average)} s`}
              />
            </TrainingStats>
          </TrainingSection>

          <TrainingSection title={t("Training.Next", { defaultValue: "Next" })}>
            <TrainingActions>
              <TrainingButton variant="primary" onClick={next} disabled={active}>
                {t("Training.Mate15Next", { defaultValue: "Next position" })}
              </TrainingButton>
              <TrainingButton variant="default" onClick={restart}>
                {t("Training.Mate15Restart", { defaultValue: "Restart" })}
              </TrainingButton>
            </TrainingActions>
          </TrainingSection>
        </>
      )}
    </TrainingTabLayout>
  );
}
