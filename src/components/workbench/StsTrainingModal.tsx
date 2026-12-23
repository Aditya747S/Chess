import type { Key } from "@lichess-org/chessground/types";
import { Select } from "@mantine/core";
import { makeUci, parseSquare, parseUci, type Move, type NormalMove } from "chessops";
import { chessgroundDests } from "chessops/compat";
import { makeSan } from "chessops/san";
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
  TrainingTabLayout,
  TrainingTag,
} from "./TrainingTabLayout";
import { positionFromFen } from "@/utils/chessops";
import {
  createStsSession,
  currentStsAnswer,
  currentStsPosition,
  isStsSessionComplete,
  loadStsBestScores,
  nextStsPosition,
  parseStsIni,
  recordStsAnswer,
  recordStsBestScore,
  saveStsBestScores,
  stsBlockProgress,
  type StsBestScores,
  type StsSession,
  type StsTheme,
} from "@/utils/sts";

export const STS_INI_URL = "/training/library/IntFiles/STS.ini";

function moveFromSquares(fen: string, orig: string, dest: string): NormalMove | null {
  const [pos] = positionFromFen(fen);
  const from = parseSquare(orig);
  const to = parseSquare(dest);
  if (!pos || from === undefined || to === undefined) return null;
  const move: NormalMove = { from, to };
  return pos.isLegal(move) ? move : null;
}

function sanForUci(fen: string, uci: string): string {
  const [pos] = positionFromFen(fen);
  const move = parseUci(uci);
  if (!pos || !move) return uci;
  return makeSan(pos, move);
}

export function StsTrainingBody({
  opened = true,
  onClose,
}: {
  opened?: boolean;
  onClose?: () => void;
}) {
  const { t } = useTranslation();
  const [themes, setThemes] = useState<StsTheme[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [themeId, setThemeId] = useState<string | null>(null);
  const [session, setSession] = useState<StsSession | null>(null);
  const [bestScores, setBestScores] = useState<StsBestScores>({});
  const [pendingMove, setPendingMove] = useState<NormalMove | null>(null);
  const [lastMove, setLastMove] = useState<Key[] | undefined>(undefined);

  useEffect(() => {
    if (!opened) return;
    let live = true;
    setThemes(null);
    setFailed(false);
    setSession(null);
    fetch(STS_INI_URL)
      .then((response) => {
        if (!response.ok) throw new Error(String(response.status));
        return response.text();
      })
      .then((text) => {
        if (!live) return;
        const parsed = parseStsIni(text);
        setThemes(parsed);
        setThemeId((previous) =>
          previous && parsed.some((theme) => theme.id === previous)
            ? previous
            : (parsed.find((theme) => theme.positions.length > 0)?.id ?? null),
        );
      })
      .catch(() => {
        if (live) setFailed(true);
      });
    return () => {
      live = false;
    };
  }, [opened]);

  useEffect(() => {
    if (!opened || typeof localStorage === "undefined") return;
    setBestScores(loadStsBestScores(localStorage));
  }, [opened]);

  const theme = useMemo(
    () => themes?.find((item) => item.id === themeId) ?? null,
    [themes, themeId],
  );

  useEffect(() => {
    setPendingMove(null);
    setLastMove(undefined);
    setSession(theme && theme.positions.length > 0 ? createStsSession(theme) : null);
  }, [theme]);

  const position = session ? currentStsPosition(session) : null;
  const answer = session ? currentStsAnswer(session) : null;
  const pos = useMemo(
    () => (position ? positionFromFen(position.fen)[0] : null),
    [position],
  );
  const turn = pos?.turn ?? "white";
  const dests = useMemo(() => (pos ? chessgroundDests(pos) : new Map()), [pos]);
  const complete = session ? isStsSessionComplete(session) : false;
  const block = session ? stsBlockProgress(session) : null;

  const answerMove = (uci: string) => {
    if (!session || !position || answer) return;
    const result = recordStsAnswer(session, uci);
    setSession(result.session);
    if (theme) {
      const updated = recordStsBestScore(bestScores, theme.id, result.session.total);
      if (updated !== bestScores) {
        setBestScores(updated);
        if (typeof localStorage !== "undefined") saveStsBestScores(localStorage, updated);
      }
    }
  };

  const handleMove = (move: Move) => {
    if (answer) return;
    const uci = makeUci(move);
    setLastMove([uci.slice(0, 2) as Key, uci.slice(2, 4) as Key]);
    answerMove(uci);
  };

  const next = () => {
    if (!session) return;
    setSession(nextStsPosition(session));
    setLastMove(undefined);
  };

  const restart = () => {
    if (!theme) return;
    setSession(createStsSession(theme));
    setPendingMove(null);
    setLastMove(undefined);
  };

  return (
    <TrainingTabLayout
      board={
        <TrainingBoard>
          {position && (
            <>
              <Chessground
                fen={position.fen}
                orientation={turn}
                coordinates
                turnColor={turn}
                check={pos?.isCheck()}
                lastMove={lastMove}
                movable={{
                  free: false,
                  color: !answer ? turn : undefined,
                  dests,
                  events: {
                    after: (orig, dest) => {
                      if (answer) return;
                      const move = moveFromSquares(position.fen, orig, dest);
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
                orientation={turn}
              />
            </>
          )}
        </TrainingBoard>
      }
    >
      <TrainingSection
        title={
          theme
            ? `${theme.id}. ${theme.name}`
            : t("Training.StsTheme", { defaultValue: "Theme" })
        }
        action={
          block ? (
            <TrainingTag>
              {block.position} / {block.size}
            </TrainingTag>
          ) : undefined
        }
      >
        <Select
          size="xs"
          radius="xs"
          label={t("Training.StsTheme", { defaultValue: "Theme" })}
          placeholder={t("Training.LoadingGames")}
          value={themeId}
          onChange={setThemeId}
          disabled={!themes}
          data={(themes ?? []).map((item) => ({
            value: item.id,
            label: `${item.id}. ${item.name}`,
          }))}
        />
        {block && (
          <TrainingNote>
            {t("Training.StsBlock", {
              defaultValue: "Block {{block}} / {{blocks}} · {{position}} / {{size}}",
              block: block.block,
              blocks: block.blocks,
              position: block.position,
              size: block.size,
            })}
          </TrainingNote>
        )}
      </TrainingSection>

      {failed ? (
        <TrainingSection title={t("Training.Status", { defaultValue: "Status" })}>
          <TrainingNote tone="danger">
            {t("Training.StsLoadFailed", { defaultValue: "Could not load the STS suite." })}
          </TrainingNote>
        </TrainingSection>
      ) : !themes ? (
        <TrainingSection title={t("Training.Status", { defaultValue: "Status" })}>
          <TrainingNote>{t("Training.LoadingGames")}</TrainingNote>
        </TrainingSection>
      ) : !session || !position || !block ? (
        <TrainingSection title={t("Training.Status", { defaultValue: "Status" })}>
          <TrainingNote>
            {t("Training.StsNoPositions", {
              defaultValue: "No playable positions in this theme.",
            })}
          </TrainingNote>
        </TrainingSection>
      ) : (
        <>
          <TrainingSection
            title={t("Training.YourMove")}
            action={
              <TrainingTag>{turn === "white" ? t("Common.White") : t("Common.Black")}</TrainingTag>
            }
          >
            <TrainingStats>
              <TrainingStat
                label={t("Training.Score")}
                value={`${session.total} / ${session.max}`}
              />
              <TrainingStat
                label={t("Training.StsBestScore", { defaultValue: "Best score" })}
                value={bestScores[theme?.id ?? ""] ?? 0}
              />
            </TrainingStats>

            {answer && (
              <>
                <TrainingNote tone={answer.correct ? "success" : "warn"}>
                  {t("Training.StsEarned", {
                    defaultValue: "Earned {{earned}} / {{best}} points",
                    earned: answer.earned,
                    best: answer.best,
                  })}
                </TrainingNote>
                <TrainingNote tone={answer.correct ? "success" : "muted"}>
                  {answer.correct
                    ? t("Training.Correct")
                    : t("Training.StsBestMove", {
                        defaultValue: "Best move: {{move}}",
                        move: sanForUci(position.fen, position.bestMove),
                      })}
                </TrainingNote>
                {complete && (
                  <TrainingNote>
                    {t("Training.StsComplete", { defaultValue: "Block complete." })}
                  </TrainingNote>
                )}
              </>
            )}
          </TrainingSection>

          <TrainingSection title={t("Training.Next")}>
            <TrainingActions>
              <TrainingButton variant="primary" onClick={next} disabled={!answer || complete}>
                {t("Training.Next")}
              </TrainingButton>
              <TrainingButton variant="default" onClick={restart}>
                {t("Training.Restart")}
              </TrainingButton>
              {onClose && (
                <TrainingButton variant="default" onClick={onClose}>
                  {t("Training.Close")}
                </TrainingButton>
              )}
            </TrainingActions>
          </TrainingSection>
        </>
      )}
    </TrainingTabLayout>
  );
}
