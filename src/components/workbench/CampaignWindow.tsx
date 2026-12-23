import type { DrawShape } from "@lichess-org/chessground/draw";
import type { Key } from "@lichess-org/chessground/types";
import {
  IconAlertTriangle,
  IconBulb,
  IconCheck,
  IconChevronRight,
  IconLock,
  IconRefresh,
} from "@tabler/icons-react";
import { makeUci, parseSquare } from "chessops";
import { chessgroundDests } from "chessops/compat";
import { useAtom, useAtomValue } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type ScoreValue } from "@/bindings";
import { Chessground } from "@/chessground/Chessground";
import { enginesAtom } from "@/state/atoms";
import { campaignProgressAtom, washQueueAtom } from "@/state/campaigns";
import { campaignTabConfigAtom, useTrainingTabConfig } from "@/state/trainingTabs";
import {
  ENGINE_FOLLOW_TOLERANCE_CP,
  enqueueWash,
  findCampaignNode,
  isCampaignComplete,
  loadCampaigns,
  nextCampaignNode,
  recordCampaignAttempt,
  recordWashCycle,
  type CampaignId,
  type CampaignNode,
  type CampaignSet,
} from "@/utils/campaigns";
import { positionFromFen } from "@/utils/chessops";
import { getBestMoves, killEngine, type LocalEngine, stopEngine } from "@/utils/engines";
import { playUci } from "@/utils/pathTo2000";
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

const KIND_LABELS: Record<CampaignNode["task"]["kind"], string> = {
  puzzle: "Tactics",
  ending: "Endgame",
  opening: "Opening",
  engineFollow: "Follow the engine",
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

function scoreToCp(value: ScoreValue): number {
  if (value.type === "cp") return value.value;
  if (value.type === "mate") return value.value > 0 ? 10000 - value.value : -10000 - value.value;
  return 0;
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

// ---------------------------------------------------------------------- runner

function TaskRunner({
  node,
  engineScope,
  onResult,
  onExit,
  onNext,
}: {
  node: CampaignNode;
  engineScope: string;
  onResult: (clean: boolean, errors: number) => void;
  onExit: () => void;
  onNext: () => void;
}) {
  const { t } = useTranslation();
  const task = node.task;
  const kind = task.kind;
  const solution = task.solution;

  const [fen, setFen] = useState(task.fen);
  const [index, setIndex] = useState(0);
  const [lastMove, setLastMove] = useState<string | null>(null);
  const [errors, setErrors] = useState(0);
  const [solved, setSolved] = useState(false);
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [hint, setHint] = useState<string | null>(null);
  const [triesLeft, setTriesLeft] = useState(task.maxTries ?? 0);

  const generation = useRef(0);
  const replyTimer = useRef<number | null>(null);
  const reported = useRef(false);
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
  const orientation = useMemo(() => positionFromFen(task.fen)[0]?.turn ?? "white", [task.fen]);
  const dests = useMemo(() => (pos ? chessgroundDests(pos) : undefined), [pos]);

  const clearTimer = useCallback(() => {
    if (replyTimer.current !== null) {
      window.clearTimeout(replyTimer.current);
      replyTimer.current = null;
    }
  }, []);

  /**
   * Stops then kills the dedicated engine process. Called on segment change,
   * panel close and unmount; the last killEngines is a belt-and-braces sweep of
   * the whole scope in case a stop raced with a new search.
   */
  const teardown = useCallback(() => {
    generation.current += 1;
    const current = engine;
    if (!current) {
      void commands.killEngines(engineScope).catch(() => {});
      return;
    }
    void stopEngine(current, engineScope)
      .catch(() => {})
      .finally(() => {
        void killEngine(current, engineScope)
          .catch(() => {})
          .finally(() => {
            void commands.killEngines(engineScope).catch(() => {});
          });
      });
  }, [engine, engineScope]);

  useEffect(() => {
    return () => teardown();
  }, [teardown]);

  useEffect(() => {
    return () => {
      generation.current += 1;
      clearTimer();
    };
  }, [clearTimer]);

  const askEngine = useCallback(
    async (boardFen: string): Promise<{ uci: string; cp: number } | null> => {
      if (!engine) return null;
      const gen = generation.current;
      setBusy(true);
      const pending = getBestMoves(
        engine,
        engineScope,
        { t: "Time", c: 400 },
        { fen: boardFen, moves: [], extraOptions: engineOptionsFor(engine) },
      )
        .then((result) => {
          if (gen !== generation.current) return null;
          const line = result?.[1]?.[0];
          const uci = line?.uciMoves?.[0];
          if (!line || !uci) return null;
          return { uci, cp: scoreToCp(line.score.value) };
        })
        .catch(() => null)
        .finally(() => {
          if (search.current !== pending) return;
          search.current = null;
          if (gen === generation.current) {
            setBusy(false);
            return;
          }
          // Teardown's final sweep can run before a late ensure_engine_process;
          // sweep again after the search settles.
          void commands.killEngines(engineScope).catch(() => {});
        });
      search.current = pending;
      return pending;
    },
    [engine, engineScope],
  );

  const report = (clean: boolean, totalErrors: number) => {
    if (reported.current) return;
    reported.current = true;
    onResult(clean, totalErrors);
  };

  const finish = (totalErrors: number) => {
    setSolved(true);
    setMessage(t("Campaign.Solved", { defaultValue: "Solved. Well played." }));
    report(totalErrors === 0, totalErrors);
  };

  const scheduleReply = (boardFen: string, nextIndex: number) => {
    const reply = solution[nextIndex];
    if (!reply) {
      finish(errors);
      return;
    }
    replyTimer.current = window.setTimeout(() => {
      const next = playUci(boardFen, reply);
      if (!next) return;
      setFen(next);
      setIndex(nextIndex + 1);
      setLastMove(reply);
      if (nextIndex + 1 >= solution.length) finish(errors);
    }, 320);
  };

  const handleEngineFollow = async (uci: string) => {
    const gen = generation.current;
    const best = await askEngine(fen);
    if (gen !== generation.current) return;
    let accepted = false;
    if (best) {
      const child = playUci(fen, uci);
      const after = child ? await askEngine(child) : null;
      if (gen !== generation.current) return;
      // The child score is from the opponent's side; negate it.
      if (after) accepted = best.cp - -after.cp <= (task.toleranceCp ?? ENGINE_FOLLOW_TOLERANCE_CP);
    } else {
      accepted = uci === solution[index];
    }
    if (!accepted) {
      const nextErrors = errors + 1;
      const left = Math.max(0, triesLeft - 1);
      setErrors(nextErrors);
      setTriesLeft(left);
      setMessage(
        t("Campaign.WrongTry", {
          defaultValue: "Too far from the best move. Step back and try again.",
        }),
      );
      // Wrong tries step back to the start of the segment.
      setFen(task.fen);
      setIndex(0);
      setLastMove(null);
      if (left === 0) {
        setFailed(true);
        setMessage(t("Campaign.OutOfTries", { defaultValue: "Out of tries for this segment." }));
        report(false, nextErrors);
      }
      return;
    }
    const next = playUci(fen, uci);
    if (!next) return;
    setMessage(null);
    setHint(null);
    setFen(next);
    setLastMove(uci);
    const nextIndex = index + 1;
    setIndex(nextIndex);
    if (nextIndex >= solution.length) finish(errors);
  };

  const handleMove = (orig: string, dest: string) => {
    if (solved || failed || busy) return;
    const uci = moveFromSquares(fen, orig, dest);
    if (!uci) return;
    if (kind === "engineFollow") {
      void handleEngineFollow(uci);
      return;
    }
    const expected = solution[index];
    if (expected && uci !== expected) {
      const nextErrors = errors + 1;
      setErrors(nextErrors);
      setMessage(t("Campaign.WrongMove", { defaultValue: "Not the move. Try again." }));
      if (nextErrors >= 2) setHint(expected);
      return;
    }
    const next = playUci(fen, uci);
    if (!next) return;
    setMessage(null);
    setHint(null);
    setLastMove(uci);
    const nextIndex = index + 1;
    setFen(next);
    setIndex(nextIndex);
    if (nextIndex >= solution.length) {
      finish(errors);
      return;
    }
    scheduleReply(next, nextIndex);
  };

  const retry = () => {
    generation.current += 1;
    clearTimer();
    reported.current = false;
    setFen(task.fen);
    setIndex(0);
    setLastMove(null);
    setSolved(false);
    setFailed(false);
    setMessage(null);
    setHint(null);
    setTriesLeft(task.maxTries ?? 0);
  };

  const canUserMove =
    !solved &&
    !failed &&
    !busy &&
    (kind === "engineFollow" || (index % 2 === 0 && index < solution.length));

  const shapes: DrawShape[] = hint
    ? [{ orig: hint.slice(0, 2) as Key, dest: hint.slice(2, 4) as Key, brush: "green" }]
    : [];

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
              color: canUserMove ? (pos?.turn ?? "white") : undefined,
              dests,
              events: { after: handleMove },
            }}
          />
        </TrainingBoard>
      }
    >
      <TrainingSection
        title={node.task.label}
        action={
          <TrainingTag>
            {t(`Campaign.Kind.${kind}`, { defaultValue: KIND_LABELS[kind] })}
          </TrainingTag>
        }
      >
        {node.caption && <TrainingNote>{node.caption}</TrainingNote>}
        <TrainingActions>
          {kind === "engineFollow" && (
            <TrainingTag>
              {t("Campaign.Tries", { defaultValue: "Tries" })}: {triesLeft}
            </TrainingTag>
          )}
          <TrainingTag>
            {t("Campaign.Mistakes", { defaultValue: "Mistakes" })}: {errors}
          </TrainingTag>
          <TrainingButton icon={<IconChevronRight size={13} />} onClick={onExit}>
            {t("Campaign.Next", { defaultValue: "Next" })}
          </TrainingButton>
        </TrainingActions>
        <TrainingNote>
          {kind === "engineFollow"
            ? t("Campaign.EnginePrompt", {
                defaultValue:
                  "Play the best continuation. Each move is checked by the engine within {{cp}} centipawns.",
                cp: task.toleranceCp ?? ENGINE_FOLLOW_TOLERANCE_CP,
              })
            : t("Campaign.SolutionPrompt", {
                defaultValue: "Find the right continuation for the side to move.",
              })}
        </TrainingNote>

        <TrainingTag tone={solved ? "success" : canUserMove ? "accent" : "neutral"}>
          {solved
            ? t("Campaign.Solved", { defaultValue: "Solved. Well played." })
            : canUserMove
              ? t("Training.YourMove", "Your move")
              : t("Training.OpponentMove", "Opponent is answering…")}
        </TrainingTag>

        {busy && (
          <TrainingNote>
            {t("Campaign.Thinking", { defaultValue: "Checking with the engine..." })}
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
            onClick={() => setHint(solution[index] ?? solution[0] ?? null)}
            disabled={solved}
          >
            {t("Campaign.Hint", { defaultValue: "Hint" })}
          </TrainingButton>
          <TrainingButton icon={<IconRefresh size={12} />} onClick={retry}>
            {t("Campaign.Retry", { defaultValue: "Retry" })}
          </TrainingButton>
          {solved && (
            <TrainingButton
              variant="primary"
              icon={<IconChevronRight size={12} />}
              onClick={onNext}
            >
              {t("Campaign.Next", { defaultValue: "Next" })}
            </TrainingButton>
          )}
        </TrainingActions>

        <TrainingNote>
          {t("Campaign.MoveCount", {
            defaultValue: "Line: {{done}} / {{total}} moves",
            done: index,
            total: solution.length,
          })}
        </TrainingNote>
      </TrainingSection>
    </TrainingTabLayout>
  );
}

// --------------------------------------------------------------------- window

/** The campaign runner. `tabId` scopes the Everest engine process. */
export function CampaignPanel({ tabId, active = true }: { tabId: string; active?: boolean }) {
  const { t } = useTranslation();
  const [config, setConfig] = useTrainingTabConfig(campaignTabConfigAtom, tabId);
  const [campaigns, setCampaigns] = useState<CampaignSet | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useAtom(campaignProgressAtom);
  const [, setWash] = useAtom(washQueueAtom);

  useEffect(() => {
    if (!active || campaigns) return;
    let cancelled = false;
    loadCampaigns()
      .then((value) => {
        if (!cancelled) setCampaigns(value);
      })
      .catch((reason: unknown) => {
        if (!cancelled) setError(reason instanceof Error ? reason.message : String(reason));
      });
    return () => {
      cancelled = true;
    };
  }, [active, campaigns]);

  if (!config) return <TrainingConfigMissing icon={<IconChevronRight size={18} />} />;

  const campaign = campaigns?.[config.campaignId as CampaignId] ?? null;
  const selectedNode =
    campaigns && config.nodeId ? (findCampaignNode(campaigns, config.nodeId)?.node ?? null) : null;

  const setNode = (nodeId: string | null) =>
    setConfig((current) => (current ? { ...current, nodeId } : current));

  const nextAfter = (node: CampaignNode) => {
    if (!campaigns) return;
    const owner = findCampaignNode(campaigns, node.id)?.campaign;
    if (owner) {
      const next = nextCampaignNode(owner, progress);
      if (next && next.id !== node.id) {
        setNode(next.id);
        return;
      }
    }
    setNode(null);
  };

  const handleResult = (node: CampaignNode, clean: boolean, errors: number) => {
    setProgress((current) => recordCampaignAttempt(current, node.id, clean, errors));
    setWash((current) => {
      if (clean) return recordWashCycle(current, node.id, true);
      const queued = enqueueWash(current, {
        nodeId: node.id,
        campaign: node.campaign,
        label: node.task.label,
      });
      return recordWashCycle(queued, node.id, false);
    });
  };

  if (error) {
    return (
      <TrainingPage>
        <TrainingEmpty
          icon={<IconAlertTriangle size={18} />}
          title={t("Campaign.LoadError", { defaultValue: "Could not load the campaigns" })}
        >
          {error}
        </TrainingEmpty>
      </TrainingPage>
    );
  }

  if (!campaigns) {
    return (
      <TrainingPage>
        <TrainingSkeleton
          rows={6}
          label={t("Campaign.WindowTitle", { defaultValue: "Campaigns" })}
        />
      </TrainingPage>
    );
  }

  if (!campaign) {
    return (
      <TrainingPage>
        <TrainingEmpty
          icon={<IconAlertTriangle size={18} />}
          title={t("Campaign.Missing", { defaultValue: "This campaign is not available" })}
        />
      </TrainingPage>
    );
  }

  if (!selectedNode) {
    return (
      <TrainingPage>
        <TrainingEmpty
          icon={
            isCampaignComplete(campaign, progress) ? (
              <IconCheck size={18} />
            ) : (
              <IconLock size={18} />
            )
          }
          title={
            isCampaignComplete(campaign, progress)
              ? t("Campaign.Complete", { defaultValue: "Campaign complete" })
              : t("Training.OpenFromTraining", "Open from Training to choose a drill")
          }
        />
      </TrainingPage>
    );
  }

  return (
    <TaskRunner
      key={selectedNode.id}
      node={selectedNode}
      engineScope={`${tabId}-everest`}
      onResult={(clean, errors) => handleResult(selectedNode, clean, errors)}
      onExit={() => nextAfter(selectedNode)}
      onNext={() => nextAfter(selectedNode)}
    />
  );
}

/** Popup entry: opens the shared setup popup for campaigns. */
export function CampaignWindow({ opened, onClose }: { opened: boolean; onClose: () => void }) {
  return <TrainingSetupModal kind={opened ? "campaign" : null} onClose={onClose} />;
}

export default CampaignWindow;
