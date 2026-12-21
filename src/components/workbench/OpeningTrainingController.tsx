import { Badge, Button, Group, Modal, Stack, Text } from "@mantine/core";
import { Chess } from "chessops";
import { parseSan } from "chessops/san";
import { useAtom, useAtomValue } from "jotai";
import { useContext, useEffect, useMemo, useRef } from "react";
import { Trans, useTranslation } from "react-i18next";
import { useStore, type StoreApi } from "zustand";
import { commands } from "@/bindings";
import { activeTabAtom, currentGameIdAtom } from "@/state/atoms";
import type { TreeStoreState } from "@/state/store/tree";
import { openingTrainingSessionAtom } from "@/state/workbench";
import { TreeStateContext } from "../common/TreeStateContext";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function getMainLineSans(root: {
  san: string | null;
  children: Array<{ san: string | null; children: any[] }>;
}): string[] {
  const out: string[] = [];
  let node: any = root;
  while (node.children && node.children.length > 0) {
    node = node.children[0];
    if (node.san) out.push(node.san);
  }
  return out;
}

function positionAfterSans(sans: string[]): Chess {
  const pos = Chess.default();
  for (const s of sans) {
    const mv = parseSan(pos, s);
    if (!mv) break;
    pos.play(mv);
  }
  return pos;
}

export function OpeningTrainingController() {
  const store = useContext(TreeStateContext);
  if (!store) return null;
  return <OpeningTrainingInner store={store} />;
}

function OpeningTrainingInner({ store }: { store: StoreApi<TreeStoreState> }) {
  const { t } = useTranslation();
  const activeTab = useAtomValue(activeTabAtom);
  const [gameId, setGameId] = useAtom(currentGameIdAtom);
  const [session, setSession] = useAtom(openingTrainingSessionAtom);
  const autoMoveTimerRef = useRef<number | null>(null);

  const abortBackendIfRunning = () => {
    if (IS_TAURI && gameId) {
      void commands.abortGame(gameId).catch(() => {});
      setGameId(null);
    }
  };

  const root = useStore(store, (s) => s.root);
  const headers = useStore(store, (s) => s.headers);
  const appendMove = useStore(store, (s) => s.appendMove);
  const setFen = useStore(store, (s) => s.setFen);
  const setHeaders = useStore(store, (s) => s.setHeaders);

  const playedSans = useMemo(() => getMainLineSans(root), [root]);

  const isLearnActive =
    Boolean(session) &&
    session?.tabId === activeTab &&
    session.learnMoves &&
    !session.ignored;

  const isTrainingTab = Boolean(session) && session?.tabId === activeTab;

  // Match prefix against target opening line
  const matchInfo = useMemo(() => {
    if (!session) return { matched: 0, firstMismatchIdx: -1 };
    const target = session.sans;
    let i = 0;
    while (i < playedSans.length && i < target.length && playedSans[i] === target[i]) {
      i++;
    }
    const firstMismatchIdx =
      i < playedSans.length && i < target.length ? i : -1;
    return { matched: i, firstMismatchIdx };
  }, [playedSans, session]);

  // Keep session progress and coach state synced with played moves
  useEffect(() => {
    if (!isLearnActive || !session) return;

    // 1. Any deviation from the opening line -> cancel auto-reply & trigger Coach
    if (matchInfo.firstMismatchIdx !== -1) {
      if (autoMoveTimerRef.current) {
        window.clearTimeout(autoMoveTimerRef.current);
        autoMoveTimerRef.current = null;
      }
      const idx = matchInfo.firstMismatchIdx;
      const wrong = playedSans[idx];
      if (session.wrongMove !== wrong || session.step !== idx) {
        setSession((prev) =>
          prev
            ? {
                ...prev,
                step: idx,
                wrongMove: wrong,
                revealedMove: null,
                completed: false,
              }
            : null,
        );
      }
      return;
    }

    // 2. All moves of the opening line matched!
    if (playedSans.length >= session.sans.length && session.sans.length > 0) {
      if (!session.completed || session.step !== session.sans.length || session.revealedMove !== null) {
        setSession((prev) =>
          prev
            ? {
                ...prev,
                step: session.sans.length,
                completed: true,
                wrongMove: null,
                revealedMove: null,
              }
            : null,
        );
      }
      return;
    }

    // 3. Still in progress — update step count, clear stale wrongMove and consumed revealedMove
    const stepChanged = session.step !== playedSans.length;
    if (stepChanged || session.wrongMove !== null || session.completed) {
      setSession((prev) =>
        prev
          ? {
              ...prev,
              step: playedSans.length,
              wrongMove: null,
              completed: false,
              revealedMove: stepChanged ? null : prev.revealedMove,
            }
          : null,
      );
      return;
    }

    // 4. Opponent's turn in the opening line -> play the book reply automatically
    const pos = positionAfterSans(playedSans);
    if (pos.turn !== session.userSide && playedSans.length < session.sans.length) {
      const nextSan = session.sans[playedSans.length];
      const mv = parseSan(pos, nextSan);
      if (mv) {
        if (autoMoveTimerRef.current) window.clearTimeout(autoMoveTimerRef.current);
        autoMoveTimerRef.current = window.setTimeout(() => {
          appendMove({ payload: mv });
          autoMoveTimerRef.current = null;
        }, 380);
      }
    }

    return () => {
      if (autoMoveTimerRef.current) {
        window.clearTimeout(autoMoveTimerRef.current);
        autoMoveTimerRef.current = null;
      }
    };
  }, [isLearnActive, session, playedSans, matchInfo, appendMove, setSession]);

  // Ctrl+N reloads the same training opening
  // (and switches sides if "Change sides" is checked) until training is turned off.
  useEffect(() => {
    if (!isTrainingTab || !session) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "n") {
        e.preventDefault();
        abortBackendIfRunning();
        const nextSide: "white" | "black" = session.changeSides
          ? session.userSide === "white"
            ? "black"
            : "white"
          : session.userSide;
        setFen(root.fen);
        if (!session.learnMoves) {
          const replay = Chess.default();
          for (const san of session.sans) {
            const mv = parseSan(replay, san);
            if (!mv) break;
            replay.play(mv);
            appendMove({ payload: mv });
          }
        }
        setHeaders({ ...headers, orientation: nextSide });
        setSession((prev) =>
          prev
            ? {
                ...prev,
                userSide: nextSide,
                step: prev.learnMoves ? 0 : prev.sans.length,
                completed: false,
                ignored: false,
                wrongMove: null,
                revealedMove: null,
              }
            : null,
        );
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isTrainingTab, session, root.fen, setFen, appendMove, setHeaders, headers, setSession]);

  if (!isLearnActive || !session) {
    return null;
  }

  const takeBackToMatched = () => {
    const validPrefix = session.sans.slice(
      0,
      matchInfo.firstMismatchIdx === -1 ? playedSans.length : matchInfo.firstMismatchIdx,
    );
    setFen(root.fen);
    const replay = Chess.default();
    for (const san of validPrefix) {
      const mv = parseSan(replay, san);
      if (!mv) break;
      replay.play(mv);
      appendMove({ payload: mv });
    }
  };

  const handleTakeBack = () => {
    takeBackToMatched();
    setSession((prev) =>
      prev ? { ...prev, wrongMove: null, revealedMove: null } : null,
    );
  };

  const handleShowMove = () => {
    const idx = matchInfo.firstMismatchIdx >= 0 ? matchInfo.firstMismatchIdx : session.step;
    const expected = session.sans[idx] ?? null;
    if (matchInfo.firstMismatchIdx >= 0) {
      takeBackToMatched();
    }
    setSession((prev) =>
      prev
        ? {
            ...prev,
            wrongMove: null,
            revealedMove: expected,
            hintVisible: true,
          }
        : null,
    );
  };

  const handleIgnore = () => {
    setSession((prev) =>
      prev ? { ...prev, ignored: true, wrongMove: null, revealedMove: null } : null,
    );
  };

  const handleRestart = () => {
    abortBackendIfRunning();
    const nextSide: "white" | "black" = session.changeSides
      ? session.userSide === "white"
        ? "black"
        : "white"
      : session.userSide;
    setFen(root.fen);
    setHeaders({ ...headers, orientation: nextSide });
    setSession((prev) =>
      prev
        ? {
            ...prev,
            userSide: nextSide,
            step: 0,
            completed: false,
            ignored: false,
            wrongMove: null,
            revealedMove: null,
          }
        : null,
    );
  };

  return (
    <>
      {/* Coach interruption modal when player deviates from the opening line */}
      <Modal
        opened={Boolean(session.wrongMove)}
        onClose={handleTakeBack}
        title={
          <Group gap="xs">
            <Text fw={700} size="sm">
              {t("OpeningTraining.CoachTitle")}
            </Text>
            <Badge size="xs" variant="light">
              {session.eco}
            </Badge>
          </Group>
        }
        size={420}
        centered
        closeOnClickOutside={false}
      >
        <Stack gap="md">
          <Text size="sm">
            <Trans
              i18nKey="OpeningTraining.Deviation"
              values={{ move: session.wrongMove, name: session.name }}
              components={{
                move: <Text span fw={700} ff="monospace" />,
                name: <Text span fw={600} />,
              }}
            />
          </Text>
          <Text size="xs" c="dimmed">
            {t("OpeningTraining.WhatToDo")}
          </Text>
          <Group justify="flex-end" gap="xs">
            <Button variant="default" size="xs" onClick={handleIgnore}>
              {t("OpeningTraining.Ignore")}
            </Button>
            <Button variant="light" size="xs" onClick={handleShowMove}>
              {t("OpeningTraining.ShowMove")}
            </Button>
            <Button size="xs" onClick={handleTakeBack}>
              {t("OpeningTraining.TakeBack")}
            </Button>
          </Group>
        </Stack>
      </Modal>

      {/* Completion dialog when the full opening line is played cleanly */}
      <Modal
        opened={session.completed && !session.wrongMove}
        onClose={handleIgnore}
        title={
          <Group gap="xs">
            <Text fw={700} size="sm">
              {t("OpeningTraining.CompleteTitle")}
            </Text>
            <Badge size="xs" color="green" variant="light">
              {session.eco}
            </Badge>
          </Group>
        }
        size={400}
        centered
      >
        <Stack gap="md">
          <Text size="sm">
            <Trans
              i18nKey="OpeningTraining.Completed"
              values={{
                name: session.name,
                pgn: session.pgn,
                side: session.userSide === "white" ? t("Fen.White") : t("Fen.Black"),
              }}
              components={{ name: <Text span fw={700} />, side: <Text span fw={600} /> }}
            />
          </Text>
          <Group justify="flex-end" gap="xs">
            <Button variant="default" size="xs" onClick={handleIgnore}>
              {t("OpeningTraining.KeepPlaying")}
            </Button>
            <Button size="xs" onClick={handleRestart}>
              {session.changeSides
                ? t("OpeningTraining.PracticeAs", {
                    side: session.userSide === "white" ? t("Fen.Black") : t("Fen.White"),
                  })
                : t("OpeningTraining.PracticeAgain")}
            </Button>
          </Group>
        </Stack>
      </Modal>
    </>
  );
}
