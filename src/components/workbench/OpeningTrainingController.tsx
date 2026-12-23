import { Badge, Button, Group, Modal, Stack, Text } from "@mantine/core";
import { Chess } from "chessops";
import { parseSan } from "chessops/san";
import { useAtom, useAtomValue } from "jotai";
import { useContext, useEffect, useMemo, useRef, useCallback } from "react";
import { Trans, useTranslation } from "react-i18next";
import { useStore, type StoreApi } from "zustand";
import { commands } from "@/bindings";
import { activeTabAtom, currentGameIdAtom, currentPlayersAtom } from "@/state/atoms";
import type { TreeStoreState } from "@/state/store/tree";
import { openingTrainingSessionAtom } from "@/state/workbench";
import {
  bookCandidates,
  chooseBookMove,
  isStrictMoveAcceptable,
  OPENING_TRAINING_BOOK,
  openingTrainingOptionsAtom,
  topBookMove,
} from "@/utils/openingTraining";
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
  const players = useAtomValue(currentPlayersAtom);
  const gameEngineIds = useMemo(() => {
    const ids: string[] = [];
    for (const player of [players.white, players.black]) {
      if (player.type === "engine" && player.engine) ids.push(player.engine.id);
    }
    return ids;
  }, [players]);

  // Release only the engines the game in this tab started; analysis engines the
  // user still has enabled are left alone.
  const releaseTrainingGame = useCallback(async () => {
    if (!IS_TAURI || !gameId) return;
    const tab = activeTab;
    await commands.abortGame(gameId).catch(() => {});
    setGameId(null);
    if (!tab) return;
    await Promise.all(gameEngineIds.map((id) => commands.killEngine(id, tab).catch(() => {})));
  }, [activeTab, gameEngineIds, gameId, setGameId]);

  const abortBackendIfRunning = () => {
    void releaseTrainingGame();
  };

  // The session was switched off (or replaced) in this tab: stop its game too.
  const previousSession = useRef(session);
  useEffect(() => {
    const previous = previousSession.current;
    previousSession.current = session;
    if (!previous || session || previous.tabId !== activeTab) return;
    void releaseTrainingGame();
  }, [session, activeTab, releaseTrainingGame]);

  // Leaving the tab (or unmounting) must not leave the training game running
  // when this session no longer owns the game in the visible tab.
  const sessionRef = useRef(session);
  sessionRef.current = session;
  const activeTabRef = useRef(activeTab);
  activeTabRef.current = activeTab;
  useEffect(() => {
    return () => {
      if (sessionRef.current?.tabId === activeTabRef.current) return;
      void releaseTrainingGame();
    };
    // releaseTrainingGame's cleanup runs for the game/tab that effect started
    // with, while the refs say whether that session still owns the tab now.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [releaseTrainingGame]);

  const root = useStore(store, (s) => s.root);
  const headers = useStore(store, (s) => s.headers);
  const appendMove = useStore(store, (s) => s.appendMove);
  const setFen = useStore(store, (s) => s.setFen);
  const setHeaders = useStore(store, (s) => s.setHeaders);

  const playedSans = useMemo(() => getMainLineSans(root), [root]);

  const isLearnActive =
    Boolean(session) && session?.tabId === activeTab && session.learnMoves && !session.ignored;

  const isTrainingTab = Boolean(session) && session?.tabId === activeTab;

  // The start dialog writes its choices to an options atom because the tab is
  // created by Workbench; copy them into the session once per tab.
  const trainingOptions = useAtomValue(openingTrainingOptionsAtom);
  const optionsAppliedToTab = useRef<string | null>(null);
  useEffect(() => {
    if (!session || session.tabId !== activeTab) return;
    if (optionsAppliedToTab.current === session.tabId) return;
    optionsAppliedToTab.current = session.tabId;
    setSession((prev) =>
      prev
        ? {
            ...prev,
            bookId: prev.bookId ?? trainingOptions.bookId,
            opponentMode: prev.opponentMode ?? trainingOptions.opponentMode,
            strictTopMove: prev.strictTopMove ?? trainingOptions.strictTopMove,
            mandatoryPlies: prev.mandatoryPlies ?? trainingOptions.mandatoryPlies,
          }
        : null,
    );
  }, [session, activeTab, trainingOptions, setSession]);

  // Match prefix against target opening line
  const matchInfo = useMemo(() => {
    if (!session) return { matched: 0, firstMismatchIdx: -1 };
    const target = session.sans;
    let i = 0;
    while (i < playedSans.length && i < target.length && playedSans[i] === target[i]) {
      i++;
    }
    const firstMismatchIdx = i < playedSans.length && i < target.length ? i : -1;
    return { matched: i, firstMismatchIdx };
  }, [playedSans, session]);

  // Keep session progress and coach state synced with played moves
  useEffect(() => {
    if (!isLearnActive || !session) return;

    const clearAutoMove = () => {
      if (autoMoveTimerRef.current) {
        window.clearTimeout(autoMoveTimerRef.current);
        autoMoveTimerRef.current = null;
      }
    };
    const scheduleMove = (mv: NonNullable<ReturnType<typeof parseSan>>) => {
      clearAutoMove();
      autoMoveTimerRef.current = window.setTimeout(() => {
        appendMove({ payload: mv });
        autoMoveTimerRef.current = null;
      }, 380);
    };

    // Forced opening plies: replay the line for both sides before training starts.
    const mandatory = Math.min(session.mandatoryPlies ?? 0, session.sans.length);
    if (mandatory > 0 && playedSans.length < mandatory) {
      const mismatchIdx = playedSans.findIndex((san, i) => session.sans[i] !== san);
      if (mismatchIdx !== -1) {
        const wrong = playedSans[mismatchIdx];
        if (session.wrongMove !== wrong || session.step !== mismatchIdx) {
          setSession((prev) =>
            prev
              ? {
                  ...prev,
                  step: mismatchIdx,
                  wrongMove: wrong,
                  revealedMove: null,
                  completed: false,
                }
              : null,
          );
        }
        return;
      }
      const nextSan = session.sans[playedSans.length];
      const mv = nextSan ? parseSan(positionAfterSans(playedSans), nextSan) : null;
      if (mv) scheduleMove(mv);
      return clearAutoMove;
    }

    const opponentMode = session.opponentMode ?? "line";
    const bookDriven = opponentMode !== "line" || Boolean(session.strictTopMove);

    if (bookDriven) {
      // Coach is open: wait for the user to take back, show the move or ignore.
      if (session.wrongMove) return clearAutoMove;

      // Check the player's last move against the selected book policy.
      const lastIndex = playedSans.length - 1;
      if (lastIndex >= mandatory) {
        const positionBefore = positionAfterSans(playedSans.slice(0, lastIndex));
        if (positionBefore.turn === session.userSide) {
          const candidates = bookCandidates(
            OPENING_TRAINING_BOOK,
            playedSans.slice(0, lastIndex),
            session.bookId ?? null,
          );
          const lineSan = session.sans[lastIndex] ?? null;
          const played = playedSans[lastIndex];
          const acceptable = session.strictTopMove
            ? isStrictMoveAcceptable(played, candidates, lineSan)
            : played === lineSan || candidates.some((candidate) => candidate.san === played);
          if (!acceptable) {
            setSession((prev) =>
              prev
                ? {
                    ...prev,
                    step: lastIndex,
                    wrongMove: played,
                    revealedMove: null,
                    completed: false,
                  }
                : null,
            );
            return clearAutoMove;
          }
        }
      }

      // The drill reached the length of the selected line.
      if (playedSans.length >= session.sans.length) {
        if (
          !session.completed ||
          session.step !== session.sans.length ||
          session.revealedMove !== null
        ) {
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
        return clearAutoMove;
      }

      if (session.step !== playedSans.length || session.completed) {
        setSession((prev) =>
          prev
            ? {
                ...prev,
                step: playedSans.length,
                wrongMove: null,
                completed: false,
                revealedMove: null,
              }
            : null,
        );
        return clearAutoMove;
      }

      // Opponent's turn: draw a reply from the book according to the policy.
      const pos = positionAfterSans(playedSans);
      if (pos.turn !== session.userSide) {
        const candidates = bookCandidates(
          OPENING_TRAINING_BOOK,
          playedSans,
          session.bookId ?? null,
        );
        const lineSan = session.sans[playedSans.length] ?? null;
        const nextSan =
          opponentMode === "line"
            ? lineSan
            : (chooseBookMove(candidates, opponentMode, Math.random) ?? lineSan);
        let mv = nextSan ? parseSan(pos, nextSan) : null;
        // A line SAN can be illegal once a book mode took the game elsewhere.
        if (!mv) {
          const fallback = chooseBookMove(candidates, "top", Math.random);
          mv = fallback ? parseSan(pos, fallback) : null;
        }
        if (mv) scheduleMove(mv);
      }
      return clearAutoMove;
    }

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
      if (
        !session.completed ||
        session.step !== session.sans.length ||
        session.revealedMove !== null
      ) {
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

    return clearAutoMove;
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
    // `step` is the wrong-move index when the coach is open; in book mode the
    // played line can legitimately differ from `session.sans`, so slice the
    // moves actually on the board.
    const cut = session.wrongMove ? session.step : playedSans.length;
    const validPrefix = playedSans.slice(0, cut);
    setFen(root.fen);
    const replay = Chess.default();
    for (const san of validPrefix) {
      const mv = parseSan(replay, san);
      if (!mv) break;
      replay.play(mv);
      appendMove({ payload: mv });
    }
  };

  const expectedMoveAt = (idx: number): string | null => {
    const lineSan = session.sans[idx] ?? null;
    if (!session.strictTopMove && (session.opponentMode ?? "line") === "line") return lineSan;
    const candidates = bookCandidates(
      OPENING_TRAINING_BOOK,
      playedSans.slice(0, idx),
      session.bookId ?? null,
    );
    const top = topBookMove(candidates);
    if (session.strictTopMove) return top ?? lineSan;
    return candidates.some((candidate) => candidate.san === lineSan) ? lineSan : (top ?? lineSan);
  };

  const handleTakeBack = () => {
    takeBackToMatched();
    setSession((prev) => (prev ? { ...prev, wrongMove: null, revealedMove: null } : null));
  };

  const handleShowMove = () => {
    const idx =
      session.wrongMove !== null
        ? session.step
        : matchInfo.firstMismatchIdx >= 0
          ? matchInfo.firstMismatchIdx
          : session.step;
    const expected = expectedMoveAt(idx);
    if (matchInfo.firstMismatchIdx >= 0 || session.wrongMove !== null) {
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
