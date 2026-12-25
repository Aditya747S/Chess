import {
  Alert,
  Badge,
  Button,
  Group,
  Modal,
  NumberInput,
  SegmentedControl,
  Select,
  SimpleGrid,
  Stack,
  Switch,
  Text,
} from "@mantine/core";
import { notifications } from "@mantine/notifications";
import {
  IconArrowsExchange,
  IconBulb,
  IconFlag,
  IconInfoCircle,
  IconLock,
  IconLockOpen,
  IconPlayerPause,
  IconPlayerPlay,
  IconRefresh,
  IconScale,
  IconTrophy,
  IconX,
} from "@tabler/icons-react";
import { Chessground } from "@/chessground/Chessground";
import type { Key } from "@lichess-org/chessground/types";
import type { DrawShape } from "@lichess-org/chessground/draw";
import { makeUci, parseSquare, parseUci, type Move, type Role, type Square } from "chessops";
import { INITIAL_FEN, makeFen } from "chessops/fen";
import { makeSan } from "chessops/san";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState, type DragEvent } from "react";
import { useTranslation } from "react-i18next";
import { commands, events, type EngineOption, type GameConfig, type GoMode } from "@/bindings";
import { enginesAtom } from "@/state/atoms";
import {
  eloFlavourSelectedAtom,
  eloFlavoursAtom,
  eloOpponentEnginesAtom,
  eloRangesAtom,
  eloRecordAtom,
  eloSetRangeAtom,
} from "@/state/eloFlavours";
import {
  tutorGradeAtom,
  tutorProgressAtom,
  tutorRecordAtom,
  tutorRivalAtom,
  tutorSummaryAtom,
} from "@/state/tutor";
import {
  resistanceBestAtom,
  resistanceRecordAtom,
  resistanceRecordResultAtom,
} from "@/state/resistance";
import boardClasses from "@/styles/Chessboard.module.css";
import { buildCoachHint, type CoachHintResult } from "@/utils/coach";
import {
  clampRange,
  expectedScore,
  FLAVOURS,
  flavourBand,
  flavourLabel,
  flavourPool,
  formatDelta,
  formatExpectedScore,
  formatRangeLabel,
  formatRating,
  opponentBands,
  pickTarget,
  ratingDelta,
  type EloFlavour,
  type EloRange,
} from "@/utils/eloFlavours";
import {
  eloBandLevel,
  eloGameFen,
  eloGameFlavour,
  loadEloGameIndex,
  loadEloGames,
  opponentEloFor,
  opponentMovesFor,
  pickEloGame,
  type EloGameIndexEntry,
} from "@/utils/eloGames";
import { positionFromFen, squareFromBoardPoint } from "@/utils/chessops";
import {
  createResistanceState,
  DEFAULT_RESISTANCE_CONFIG,
  evaluateResistance,
  formatResistanceScore,
  normalizeScoreToUser,
  scoreToCp,
  type ResistanceState,
} from "@/utils/resistance";
import { strengthLevelFor, strengthSetupFor } from "@/utils/strengthLevels";
import {
  DEFAULT_RIVAL_ELO,
  getGradeProgress,
  gradeById,
  isRivalUnlocked,
  remainingHints,
  requiredPointsForElo,
  TUTOR_GRADES,
  type TutorGradeId,
} from "@/utils/tutorProgress";
import type { LocalEngine } from "@/utils/engines";
import { engineSupportsVariant } from "@/utils/engines";
import { catalogEntryForEngine } from "@/utils/engineCatalog";
import PromotionModal from "../boards/PromotionModal";
import PocketRail, { type PocketMaterial } from "../boards/PocketRail";
import {
  headerName,
  rulesFromVariant,
  startFenForVariant,
  type VariantKey,
  variantInfo,
} from "@/utils/variants";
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

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

interface RatedMove {
  san: string;
  uci: string;
  fen: string;
}

const TIME_PRESETS = [
  { label: "3 + 0", minutes: 3, inc: 0 },
  { label: "5 + 0", minutes: 5, inc: 0 },
  { label: "10 + 0", minutes: 10, inc: 0 },
  { label: "15 + 10", minutes: 15, inc: 10 },
];

const WEAKENING_OPTIONS = new Set(["uci_limitstrength", "uci_elo", "skill level"]);

const RESISTANCE_BAR_RANGE_CP = 400;

function resistanceBarPercent(cp: number): number {
  const clamped = Math.max(-RESISTANCE_BAR_RANGE_CP, Math.min(RESISTANCE_BAR_RANGE_CP, cp));
  return ((clamped + RESISTANCE_BAR_RANGE_CP) / (2 * RESISTANCE_BAR_RANGE_CP)) * 100;
}

function buildMaxStrengthOptions(engine: LocalEngine): EngineOption[] {
  const base = (engine.settings ?? [])
    .filter((opt) => opt.value !== null && !WEAKENING_OPTIONS.has(opt.name.trim().toLowerCase()))
    .map((opt) => ({ name: opt.name, value: String(opt.value) }));
  base.push({ name: "UCI_LimitStrength", value: "false" });
  return base;
}

function formatClock(ms: number): string {
  const safe = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(safe / 60);
  const s = safe % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

export function EloPlayWindow({
  opened,
  initialFlavour = "none",
  onClose,
}: {
  opened: boolean;
  /** "none" is max-strength play; a flavour is Elo-calibrated play. */
  initialFlavour?: EloFlavour | "none";
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const allEngines = useAtomValue(enginesAtom) ?? [];
  const localEngines = useMemo(
    () => allEngines.filter((e): e is LocalEngine => e.type === "local"),
    [allEngines],
  );

  const [fen, setFen] = useState(INITIAL_FEN);
  const [variantKey, setVariantKey] = useState<VariantKey>("standard");
  const [history, setHistory] = useState<RatedMove[]>([]);
  const [orientation, setOrientation] = useState<"white" | "black">("white");
  const [playerSide, setPlayerSide] = useState<"white" | "black">("white");
  const [opponentId, setOpponentId] = useState<string>("human");
  const [selectedPreset, setSelectedPreset] = useState(TIME_PRESETS[1]);
  const [whiteMs, setWhiteMs] = useState(TIME_PRESETS[1].minutes * 60 * 1000);
  const [blackMs, setBlackMs] = useState(TIME_PRESETS[1].minutes * 60 * 1000);
  const [running, setRunning] = useState(false);
  const [paused, setPaused] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [setupOpen, setSetupOpen] = useState<boolean>(true);
  const [draftOpponentId, setDraftOpponentId] = useState<string>("human");
  const [draftVariantKey, setDraftVariantKey] = useState<VariantKey>("standard");
  const [draftSide, setDraftSide] = useState<"white" | "black">("white");
  const [draftMinutes, setDraftMinutes] = useState<number>(TIME_PRESETS[1].minutes);
  const [draftIncrementSec, setDraftIncrementSec] = useState<number>(TIME_PRESETS[1].inc);
  const [autoFlip, setAutoFlip] = useState<boolean>(false);
  const [draftAutoFlip, setDraftAutoFlip] = useState<boolean>(false);
  const [gameId, setGameId] = useState<string | null>(null);
  const [pendingPromotion, setPendingPromotion] = useState<{ from: Square; to: Square } | null>(
    null,
  );
  const [dropRole, setDropRole] = useState<Role | null>(null);
  const [statusMsg, setStatusMsg] = useState(() => t("RatedGame.Status.Ready"));
  const [tutorEnabled, setTutorEnabled] = useState(false);
  const [tutorGrade, setTutorGrade] = useAtom(tutorGradeAtom);
  const [tutorRivalId, setTutorRivalId] = useAtom(tutorRivalAtom);
  const tutorProgress = useAtomValue(tutorProgressAtom);
  const tutorSummary = useAtomValue(tutorSummaryAtom);
  const recordTutorResult = useSetAtom(tutorRecordAtom);
  const [resistanceEnabled, setResistanceEnabled] = useState(false);
  const [resistance, setResistance] = useState<ResistanceState>(() => createResistanceState());
  const resistanceBest = useAtomValue(resistanceBestAtom);
  const resistanceRecord = useAtomValue(resistanceRecordAtom);
  const recordResistanceResult = useSetAtom(resistanceRecordResultAtom);
  const resistanceRecordedRef = useRef(false);
  const [hintsUsed, setHintsUsed] = useState(0);
  const [hint, setHint] = useState<CoachHintResult | null>(null);
  const [winner, setWinner] = useState<"white" | "black" | null>(null);
  const tutorRecordedRef = useRef(false);

  const [eloFlavour, setEloFlavour] = useAtom(eloFlavourSelectedAtom);
  const eloState = useAtomValue(eloFlavoursAtom);
  const eloRanges = useAtomValue(eloRangesAtom);
  const eloOpponentEngines = useAtomValue(eloOpponentEnginesAtom);
  const setEloRange = useSetAtom(eloSetRangeAtom);
  const recordEloResult = useSetAtom(eloRecordAtom);
  const [draftFlavour, setDraftFlavour] = useState<EloFlavour>(eloFlavour);
  const [draftRange, setDraftRange] = useState<EloRange>(eloRanges[eloFlavour]);
  /** Bumped on every setup open so the previewed opponent is redrawn. */
  const [targetNonce, setTargetNonce] = useState(0);
  const [opponentTarget, setOpponentTarget] = useState<number | null>(null);
  /** "game" answers with a recorded player's moves instead of an engine. */
  const [draftSource, setDraftSource] = useState<"engine" | "game">("engine");
  const [gameIndex, setGameIndex] = useState<EloGameIndexEntry[] | null>(null);
  const replayRef = useRef<{ moves: string[]; index: number; result: string } | null>(null);
  const [replayPlayerSide, setReplayPlayerSide] = useState<"white" | "black" | null>(null);
  const [activeFlavour, setActiveFlavour] = useState<EloFlavour | null>(null);
  const [activeOpponentElo, setActiveOpponentElo] = useState<number | null>(null);
  const [lastEloDelta, setLastEloDelta] = useState<number | null>(null);
  const eloRecordedRef = useRef(false);

  const boardAreaRef = useRef<HTMLDivElement | null>(null);
  // Teardowns are serialized so a new game never starts before the previous
  // game's abort finishes. Each game keeps its own engine scope (its game id),
  // so cleaning up one game can never kill another running game's engine.
  const teardownRef = useRef<Promise<void>>(Promise.resolve());
  const generationRef = useRef(0);
  const mountedRef = useRef(true);
  useEffect(
    () => () => {
      mountedRef.current = false;
    },
    [],
  );

  const selectedEngine = useMemo(
    () => localEngines.find((e) => e.id === opponentId) ?? null,
    [localEngines, opponentId],
  );
  const vsEngine = selectedEngine !== null;
  const gradeProgress = tutorRivalId
    ? getGradeProgress(tutorProgress, tutorRivalId, tutorGrade)
    : { whiteWon: false, blackWon: false, hintsUsed: 0, points: 0 };
  const hintsLeft = remainingHints(tutorGrade, hintsUsed);

  const abortBackendGame = useCallback(async (id: string | null) => {
    if (!IS_TAURI || !id) return;
    await commands.abortGame(id).catch(() => {});
    // Each game owns its engine scope, so only its own process is released.
    await commands.killEngines(id).catch(() => {});
  }, []);

  const queueAbort = useCallback(
    (id: string | null) => {
      const next = teardownRef.current.then(() => abortBackendGame(id));
      teardownRef.current = next;
      return next;
    },
    [abortBackendGame],
  );

  const gameIdRef = useRef<string | null>(gameId);
  gameIdRef.current = gameId;
  useEffect(
    () => () => {
      void queueAbort(gameIdRef.current);
    },
    [queueAbort],
  );

  const [pos] = useMemo(() => positionFromFen(fen, variantKey), [fen, variantKey]);
  const turn = pos?.turn ?? "white";
  const historyRef = useRef<RatedMove[]>(history);
  historyRef.current = history;
  const turnRef = useRef(turn);
  turnRef.current = turn;
  const playerSideRef = useRef(playerSide);
  playerSideRef.current = playerSide;
  const variantRules = rulesFromVariant(variantKey);
  const remainingChecks = pos
    ? (pos as unknown as { remainingChecks?: { white: number; black: number } }).remainingChecks
    : undefined;
  const variantShapes = useMemo<DrawShape[]>(() => {
    if (variantRules !== "kingofthehill") return [];
    return (["d4", "e4", "d5", "e5"] as const).map((square) => ({
      orig: square as DrawShape["orig"],
      brush: "paleBlue",
    }));
  }, [variantRules]);
  const boardShapes = useMemo<DrawShape[]>(
    () => [...variantShapes, ...(hint?.shapes ?? [])],
    [variantShapes, hint],
  );
  const pockets = useMemo(
    () => (pos ? ((pos as unknown as { pockets?: PocketMaterial }).pockets ?? null) : null),
    [pos],
  );

  useEffect(() => {
    setDropRole(null);
  }, [fen]);

  const startEngineRatedGame = useCallback(
    async (
      engine: LocalEngine,
      preset: (typeof TIME_PRESETS)[number],
      side: "white" | "black",
      variant: VariantKey,
      startFen: string,
      targetElo: number | null = null,
      generation = 0,
    ) => {
      if (!engineSupportsVariant(engine, variant)) {
        notifications.show({
          title: t("RatedGame.EngineUnsupported.Title"),
          message: `${engine.name} ${t("RatedGame.EngineUnsupported.Detail", { variant: variantInfo(variant).label })}`,
          color: "red",
        });
        setStatusMsg(
          t("RatedGame.EngineCannotPlay", {
            engine: engine.name,
            variant: variantInfo(variant).label,
          }),
        );
        return;
      }
      if (!IS_TAURI) {
        setStatusMsg(t("RatedGame.MaxStrength.Browser", { engine: engine.name }));
        return;
      }

      const newId = `rated-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      const tc = {
        initialTime: BigInt(preset.minutes * 60 * 1000),
        increment: BigInt(preset.inc * 1000),
      };
      const engineOptions = buildMaxStrengthOptions(engine);
      let engineGo: GoMode | null = null;
      if (targetElo !== null) {
        // Honest strength: the same calibrated level the training modes use.
        const entry = catalogEntryForEngine(engine);
        const supportsElo =
          (engine.settings ?? []).some(
            (option) => option.name.trim().toLowerCase() === "uci_elo",
          ) || entry?.uciElo !== undefined;
        const level = strengthLevelFor(targetElo, {
          supportsElo,
          minElo: entry?.uciElo?.min,
          maxElo: entry?.uciElo?.max,
        });
        const setup = strengthSetupFor(level, engineOptions);
        engineOptions.splice(0, engineOptions.length, ...setup.options);
        engineGo = setup.go;
      }
      const rules = rulesFromVariant(variant);
      const existing = engineOptions.findIndex((o) => o.name.toLowerCase() === "uci_variant");
      const variantOption = { name: "UCI_Variant", value: rules };
      if (existing >= 0) engineOptions[existing] = variantOption;
      else if (rules !== "chess") engineOptions.push(variantOption);
      const engineConfig = {
        type: "engine" as const,
        name: engine.name,
        id: engine.id,
        path: engine.path,
        options: engineOptions,
        go: engineGo,
      };
      const humanConfig = {
        type: "human" as const,
        name: t("RatedGame.Player"),
      };

      const config: GameConfig = {
        white: side === "white" ? humanConfig : engineConfig,
        black: side === "black" ? humanConfig : engineConfig,
        whiteTimeControl: tc,
        blackTimeControl: tc,
        initialFen: startFen,
        variant: headerName(variantInfo(variant)),
        openingBook: null,
        // Each game gets its own engine scope so simultaneous games stay independent.
        tab: newId,
      };

      // Never start before the previous game's engine scope is torn down.
      await teardownRef.current;
      if (generation !== generationRef.current || !mountedRef.current) return;

      const res = await commands.startGame(newId, config);
      if (generation !== generationRef.current || !mountedRef.current) {
        if (res.status === "ok") {
          // Abort only stops the game; the engine process it registered must
          // also be released, after the abort settles.
          void commands
            .abortGame(newId)
            .catch(() => {})
            .finally(() => commands.killEngines(newId).catch(() => {}));
        }
        return;
      }
      if (res.status === "ok") {
        setGameId(newId);
        setRunning(true);
        setPaused(false);
        setStatusMsg(
          t(
            side === "white"
              ? "RatedGame.Status.VsEngineYourMove"
              : "RatedGame.Status.VsEngineThinking",
            { engine: engine.name, timeControl: preset.label },
          ),
        );
      } else {
        notifications.show({
          title: t("RatedGame.EngineFailed.Title"),
          message: res.error,
          color: "red",
        });
        setStatusMsg(t("RatedGame.EngineError", { error: res.error }));
      }
    },
    [t],
  );

  const resetGame = useCallback(
    async (
      preset = selectedPreset,
      side = playerSide,
      nextOpponentId = opponentId,
      nextVariant: VariantKey = variantKey,
      nextFlavour: EloFlavour | null = activeFlavour,
      nextOpponentElo: number | null = activeOpponentElo,
      nextReplay: { moves: string[]; side: "white" | "black"; result: string; fen?: string } | null = null,
    ) => {
      const generation = ++generationRef.current;
      await queueAbort(gameId);
      if (generation !== generationRef.current || !mountedRef.current) return;
      const startFen = nextReplay?.fen ?? startFenForVariant(nextVariant);
      setGameId(null);
      setVariantKey(nextVariant);
      setFen(startFen);
      setHistory([]);
      setPlayerSide(side);
      setOrientation(side);
      setWhiteMs(preset.minutes * 60 * 1000);
      setBlackMs(preset.minutes * 60 * 1000);
      setRunning(false);
      setPaused(false);
      setResult(null);
      setHintsUsed(0);
      setHint(null);
      setWinner(null);
      setResistance(createResistanceState());
      resistanceRecordedRef.current = false;
      tutorRecordedRef.current = false;
      eloRecordedRef.current = false;
      setLastEloDelta(null);
      setActiveFlavour(nextFlavour);
      setActiveOpponentElo(nextFlavour ? nextOpponentElo : null);
      replayRef.current = nextReplay
        ? { moves: nextReplay.moves, index: 0, result: nextReplay.result }
        : null;
      setReplayPlayerSide(nextReplay?.side ?? null);
      setTutorRivalId(nextOpponentId === "human" ? null : nextOpponentId);

      const engine = localEngines.find((e) => e.id === nextOpponentId) ?? null;
      if (engine) {
        setStatusMsg(t("RatedGame.Status.StartingVsEngine", { engine: engine.name }));
        void startEngineRatedGame(
          engine,
          preset,
          side,
          nextVariant,
          startFen,
          nextFlavour ? nextOpponentElo : null,
          generation,
        );
      } else {
        setStatusMsg(
          t(
            side === "white"
              ? "RatedGame.Status.RatedWhiteToMove"
              : "RatedGame.Status.RatedBlackToMove",
            { variant: variantInfo(nextVariant).label, timeControl: preset.label },
          ),
        );
      }
    },
    [
      queueAbort,
      activeFlavour,
      activeOpponentElo,
      gameId,
      localEngines,
      opponentId,
      playerSide,
      selectedPreset,
      startEngineRatedGame,
      t,
      variantKey,
      setTutorRivalId,
    ],
  );

  useEffect(() => {
    // Invalidate any in-flight start and serialize the teardown behind it.
    generationRef.current += 1;
    void queueAbort(gameIdRef.current);
    setGameId(null);
    if (!opened) {
      setSetupOpen(false);
      return;
    }
    setDraftOpponentId(opponentId);
    setDraftVariantKey(variantKey);
    setDraftSide(playerSide);
    setDraftMinutes(selectedPreset.minutes);
    setDraftIncrementSec(selectedPreset.inc);
    setDraftAutoFlip(autoFlip);
    // Opening the window starts from the requested mode and its persisted range.
    setDraftFlavour(initialFlavour === "none" ? eloFlavour : initialFlavour);
    setDraftRange(eloRanges[initialFlavour === "none" ? eloFlavour : initialFlavour]);
    setTargetNonce((value) => value + 1);
    setSetupOpen(true);
    // Only a window open/close transition starts a new setup; draft deps would abort the game.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [opened, queueAbort]);

  // The user picks a pool and a range; the app picks the opponent engine.
  useEffect(() => {
    if (!opened) return;
    const auto = eloOpponentEngines[0];
    if (auto) setDraftOpponentId(auto.id);
  }, [opened, eloOpponentEngines]);

  // One opponent per setup, drawn from the selected band/range. Keeping it in
  // state makes the preview and the game that starts share the same number.
  useEffect(() => {
    setOpponentTarget(pickTarget(draftRange));
  }, [draftRange.min, draftRange.max, targetNonce]);

  // Recorded games exist per 100-point band; load the index when they are chosen.
  useEffect(() => {
    const flavour = eloGameFlavour(draftFlavour);
    const available = Boolean(flavour) && draftVariantKey === "standard";
    if (!available && draftSource === "game") setDraftSource("engine");
    if (!setupOpen || draftSource !== "game" || !flavour || !available) {
      setGameIndex(null);
      return;
    }
    let live = true;
    setGameIndex(null);
    loadEloGameIndex(flavour)
      .then((entries) => {
        if (live) setGameIndex(entries);
      })
      .catch(() => {
        if (live) setGameIndex([]);
      });
    return () => {
      live = false;
    };
  }, [setupOpen, draftSource, draftFlavour, draftVariantKey]);

  // Listen to backend engine game events in Tauri
  useEffect(() => {
    if (!IS_TAURI || !opened || !gameId) return;
    const currentId = gameId;

    const mapMoves = (moves: { san: string; uci: string; fenAfter: string }[]) =>
      moves.map((m) => ({ san: m.san, uci: m.uci, fen: m.fenAfter }));

    const unlistenMove = events.gameMoveEvent.listen(({ payload }) => {
      if (payload.gameId !== currentId) return;
      const mapped = mapMoves(payload.moves);
      setHistory(mapped);
      setHint(null);
      const lastFen = mapped[mapped.length - 1]?.fen;
      if (lastFen) setFen(lastFen);
      if (payload.whiteTime !== null) setWhiteMs(Number(payload.whiteTime));
      if (payload.blackTime !== null) setBlackMs(Number(payload.blackTime));
      const lastSan = mapped[mapped.length - 1]?.san;
      if (lastSan) {
        setStatusMsg(t("RatedGame.MovePlayed", { san: lastSan }));
      }
    });

    const unlistenClock = events.clockUpdateEvent.listen(({ payload }) => {
      if (payload.gameId !== currentId) return;
      if (payload.whiteTime !== null) setWhiteMs(Number(payload.whiteTime));
      if (payload.blackTime !== null) setBlackMs(Number(payload.blackTime));
    });

    const unlistenOver = events.gameOverEvent.listen(({ payload }) => {
      if (payload.gameId !== currentId) return;
      const mapped = mapMoves(payload.moves);
      setHistory(mapped);
      const lastFen = mapped[mapped.length - 1]?.fen;
      if (lastFen) setFen(lastFen);
      const outcome = String(payload.result);
      setResult(outcome);
      setWinner(
        payload.result.type === "whiteWins"
          ? "white"
          : payload.result.type === "blackWins"
            ? "black"
            : null,
      );
      setRunning(false);
      setStatusMsg(t("RatedGame.GameOver", { result: outcome }));
    });

    return () => {
      void unlistenMove.then((fn) => fn());
      void unlistenClock.then((fn) => fn());
      void unlistenOver.then((fn) => fn());
    };
  }, [opened, gameId, t]);

  // Resistance mode reads the rated game engine's own evaluation stream.
  useEffect(() => {
    if (!IS_TAURI || !opened || !gameId || !resistanceEnabled) return;
    const generation = generationRef.current;
    const engineId = selectedEngine?.id ?? null;
    const unlisten = events.bestMovesPayload.listen(({ payload }) => {
      // A reset or mode switch invalidates every in-flight evaluation.
      if (generation !== generationRef.current) return;
      if (payload.tab !== gameId) return;
      if (engineId && payload.engine !== engineId) return;
      const line = payload.bestLines[0];
      if (!line) return;
      const played = historyRef.current.map((m) => m.uci);
      if (payload.moves.length !== played.length) return;
      if (payload.moves.some((uci, i) => uci !== played[i])) return;
      const value = line.score.value;
      if (value.type !== "cp" && value.type !== "mate") return;
      const userScore = normalizeScoreToUser(
        { type: value.type, value: value.value },
        turnRef.current,
        playerSideRef.current,
      );
      const ply = historyRef.current.length;
      setResistance((previous) => evaluateResistance(previous, scoreToCp(userScore), ply));
    });
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, [opened, gameId, resistanceEnabled, selectedEngine?.id]);

  // Local clock tick (only when NOT driven by Tauri backend)
  useEffect(() => {
    if (gameId || !opened || !running || paused || result) return;
    const id = window.setInterval(() => {
      if (turn === "white") {
        setWhiteMs((prev) => {
          if (prev <= 200) {
            setResult(t("RatedGame.Result.WhiteLostOnTime"));
            setWinner("black");
            setRunning(false);
            setStatusMsg(t("RatedGame.Status.WhiteFlagged"));
            return 0;
          }
          return prev - 200;
        });
      } else {
        setBlackMs((prev) => {
          if (prev <= 200) {
            setResult(t("RatedGame.Result.BlackLostOnTime"));
            setWinner("white");
            setRunning(false);
            setStatusMsg(t("RatedGame.Status.BlackFlagged"));
            return 0;
          }
          return prev - 200;
        });
      }
    }, 200);
    return () => window.clearInterval(id);
  }, [gameId, opened, running, paused, result, t, turn]);

  // Record the finished game once the result is known.
  useEffect(() => {
    if (!result || tutorRecordedRef.current) return;
    tutorRecordedRef.current = true;
    if (!tutorEnabled || !tutorRivalId) return;
    recordTutorResult({
      rivalId: tutorRivalId,
      gradeId: tutorGrade,
      color: playerSide,
      won: winner === playerSide,
      hintsUsed,
    });
  }, [
    hintsUsed,
    playerSide,
    recordTutorResult,
    result,
    tutorEnabled,
    tutorGrade,
    tutorRivalId,
    winner,
  ]);

  // Record the Elo result exactly once per finished rated game.
  useEffect(() => {
    if (!result || eloRecordedRef.current) return;
    eloRecordedRef.current = true;
    if (!activeFlavour || activeOpponentElo === null) return;
    const score = winner === playerSide ? 1 : winner === null ? 0.5 : 0;
    const profile = eloState.profiles[activeFlavour];
    setLastEloDelta(ratingDelta(profile, activeOpponentElo, score));
    recordEloResult({ flavour: activeFlavour, opponentElo: activeOpponentElo, score });
  }, [activeFlavour, activeOpponentElo, eloState, playerSide, recordEloResult, result, winner]);

  // Record a finished resistance run exactly once.
  useEffect(() => {
    if (!resistanceEnabled || (!resistance.failed && !resistance.won)) return;
    if (resistanceRecordedRef.current) return;
    resistanceRecordedRef.current = true;
    recordResistanceResult({ plies: resistance.longestPlies, won: resistance.won });
  }, [recordResistanceResult, resistance, resistanceEnabled]);

  useEffect(() => {
    if (!opened) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        void queueAbort(gameId);
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [opened, onClose, queueAbort, gameId]);

  const playMove = useCallback(
    (move: Move) => {
      if (result || !pos || !pos.isLegal(move)) return;

      setHint(null);
      const uci = makeUci(move);

      if (vsEngine && IS_TAURI && gameId) {
        void commands.makeGameMove(gameId, uci).catch((err) => {
          notifications.show({
            title: t("RatedGame.MoveFailed"),
            message: String(err),
            color: "red",
          });
        });
        return;
      }

      const movingTurn = pos.turn;
      const san = makeSan(pos, move);
      pos.play(move);
      const nextFen = makeFen(pos.toSetup());
      setFen(nextFen);
      setHistory((prev) => [...prev, { san, uci, fen: nextFen }]);

      if (movingTurn === "white") {
        setWhiteMs((ms) => ms + selectedPreset.inc * 1000);
      } else {
        setBlackMs((ms) => ms + selectedPreset.inc * 1000);
      }

      if (!running) setRunning(true);
      setPaused(false);
      if (!vsEngine && autoFlip && !pos.isEnd()) {
        setOrientation(pos.turn);
      }

      if (pos.isEnd()) {
        const outcome = pos.outcome();
        setWinner(outcome?.winner ?? null);
        const score = outcome?.winner ? (outcome.winner === "white" ? "1-0" : "0-1") : null;
        const text = score
          ? t(pos.isCheckmate() ? "RatedGame.Result.Checkmate" : "RatedGame.Result.GameOver", {
              score,
            })
          : t("RatedGame.Result.Draw");
        setResult(text);
        setRunning(false);
        setStatusMsg(text);
      } else {
        setStatusMsg(
          t(
            pos.turn === "white"
              ? "RatedGame.Status.MovePlayedWhite"
              : "RatedGame.Status.MovePlayedBlack",
            { san },
          ),
        );
      }
    },
    [autoFlip, gameId, pos, result, running, selectedPreset.inc, t, vsEngine],
  );

  // Recorded opponent: answer with the next move of the source game.
  useEffect(() => {
    const replay = replayRef.current;
    if (!replay || replayPlayerSide === null || result || !pos || !opened || setupOpen) return;
    if (turn === replayPlayerSide) return;
    const expected = replay.moves[replay.index];
    if (!expected) {
      replayRef.current = null;
      setReplayPlayerSide(null);
      const winnerSide =
        replay.result === "1-0" ? "white" : replay.result === "0-1" ? "black" : null;
      setWinner(winnerSide);
      setResult(
        winnerSide
          ? t("RatedGame.Result.GameOver", { score: replay.result })
          : t("RatedGame.Result.Draw"),
      );
      setRunning(false);
      return;
    }
    const timer = window.setTimeout(() => {
      const move = parseUci(expected);
      if (!move || !pos.isLegal(move)) {
        replayRef.current = null;
        setReplayPlayerSide(null);
        setStatusMsg(t("RatedGame.ReplayEnded", "The recorded game ended here."));
        return;
      }
      replay.index += 1;
      playMove(move);
    }, 350);
    return () => window.clearTimeout(timer);
  }, [pos, turn, replayPlayerSide, result, playMove, t, opened, setupOpen]);

  const handleMove = useCallback(
    (orig: Key, dest: Key) => {
      if (result || !pos) return;
      if (vsEngine && IS_TAURI && gameId && turn !== playerSide) return;
      if (replayPlayerSide && turn !== replayPlayerSide) return;

      const fromSq = parseSquare(orig);
      const toSq = parseSquare(dest);
      if (fromSq === undefined || toSq === undefined) return;
      const piece = pos.board.get(fromSq);
      const needsPromo =
        piece?.role === "pawn" && (Math.floor(toSq / 8) === 7 || Math.floor(toSq / 8) === 0);
      if (needsPromo) {
        setPendingPromotion({ from: fromSq, to: toSq });
        return;
      }
      playMove({ from: fromSq, to: toSq });
    },
    [gameId, playerSide, playMove, pos, replayPlayerSide, result, turn, vsEngine],
  );

  const handleBoardSelect = useCallback(
    (key: Key) => {
      if (!dropRole || !pos) return;
      const square = parseSquare(key);
      if (square === undefined) return;
      playMove({ role: dropRole, to: square });
      setDropRole(null);
    },
    [dropRole, playMove, pos],
  );

  const dropPocketPiece = useCallback(
    (event: DragEvent<HTMLDivElement>) => {
      if (!pos || !boardAreaRef.current) return;
      const role = event.dataTransfer.getData("text/plain") as Role;
      if (!["queen", "rook", "bishop", "knight", "pawn"].includes(role)) return;
      event.preventDefault();
      const rect = boardAreaRef.current.getBoundingClientRect();
      const to = squareFromBoardPoint(event.clientX, event.clientY, rect, orientation);
      if (to !== undefined) playMove({ role, to });
      setDropRole(null);
    },
    [orientation, playMove, pos],
  );

  const legalDests = useMemo(() => {
    const map = new Map<Key, Key[]>();
    if (!pos || result) return map;
    if (vsEngine && IS_TAURI && gameId && turn !== playerSide) return map;
    for (const [from, dests] of pos.allDests()) {
      const fromKey = (String.fromCharCode(97 + (from % 8)) +
        String(Math.floor(from / 8) + 1)) as Key;
      const list: Key[] = [];
      for (const d of dests) {
        list.push((String.fromCharCode(97 + (d % 8)) + String(Math.floor(d / 8) + 1)) as Key);
      }
      map.set(fromKey, list);
    }
    return map;
  }, [gameId, playerSide, pos, result, turn, vsEngine]);

  const takeHint = useCallback(() => {
    if (result || hintsLeft <= 0) return;
    if (vsEngine && turn !== playerSide) return;
    // No analysis lines in a rated game, so the coach hint falls back to its heuristic.
    const next = buildCoachHint(fen, undefined, "broad", variantKey);
    if (!next) return;
    setHint(next);
    setHintsUsed((used) => used + 1);
  }, [fen, hintsLeft, playerSide, result, turn, variantKey, vsEngine]);

  const eloCompatibleEngines = useMemo(
    () => eloOpponentEngines.filter((engine) => engineSupportsVariant(engine, draftVariantKey)),
    [draftVariantKey, eloOpponentEngines],
  );

  if (!opened) return null;

  const draftEngine = localEngines.find((e) => e.id === draftOpponentId) ?? null;
  const eloPlayAvailable = eloCompatibleEngines.length > 0;
  const draftElo = draftEngine?.elo ?? DEFAULT_RIVAL_ELO;
  const tutorLocked =
    tutorEnabled && Boolean(draftEngine) && !isRivalUnlocked(draftElo, tutorSummary.points);
  const draftPool = flavourPool(draftFlavour);
  const draftProfile = eloState.profiles[draftFlavour];
  const gameFlavour = eloGameFlavour(draftFlavour);
  const gameSourceAvailable = Boolean(gameFlavour) && draftVariantKey === "standard";
  const bandOptions = opponentBands(draftFlavour, draftProfile.rating)
    .filter(
      (band) =>
        draftSource !== "game" ||
        gameIndex === null ||
        gameIndex.some((entry) => entry.level === Math.floor(band.min / 100)),
    )
    .map((band) => ({
      value: `${band.min}-${band.max}`,
      label: `${band.min}-${band.max}`,
    }));
  const bandValue = bandOptions.find((option) => option.value === `${draftRange.min}-${draftRange.max}`);
  const draftTarget = opponentTarget;
  const draftTargetElo = draftTarget ?? draftRange.min;
  const draftExpected =
    draftProfile && draftTarget !== null ? expectedScore(draftProfile.rating, draftTarget) : 0;

  const setRangeBound = (bound: "min" | "max", value: number) => {
    const pool = flavourPool(draftFlavour);
    const raw = Number.isFinite(value) ? value : pool.seed;
    const next =
      bound === "min"
        ? { min: Math.min(raw, draftRange.max), max: draftRange.max }
        : { min: draftRange.min, max: Math.max(raw, draftRange.min) };
    const nextRange = clampRange(next, draftFlavour);
    setDraftRange(nextRange);
    setEloRange({ flavour: draftFlavour, range: nextRange });
  };

  const retryResistance = () => {
    setResistance(createResistanceState());
    resistanceRecordedRef.current = false;
    void resetGame();
  };

  const confirmSetup = async () => {
    if (tutorLocked) return;
    if (draftEngine && !engineSupportsVariant(draftEngine, draftVariantKey)) {
      notifications.show({
        title: t("RatedGame.EngineUnsupported.Title"),
        message: `${draftEngine.name} ${t("RatedGame.EngineUnsupported.Detail", { variant: variantInfo(draftVariantKey).label })}`,
        color: "red",
      });
      return;
    }
    const minutes = Math.max(0.5, Math.min(180, Number(draftMinutes) || 5));
    const inc = Math.max(0, Math.min(120, Math.floor(Number(draftIncrementSec) || 0)));
    const preset = {
      label: `${minutes} + ${inc}`,
      minutes,
      inc,
    };
    const flavour = draftEngine && IS_TAURI ? draftFlavour : null;
    // A recorded game answers with a real player's moves; no engine is started.
    let replay: { moves: string[]; side: "white" | "black"; result: string; fen?: string } | null = null;
    let opponentElo: number | null = null;
    if (flavour) {
      const gameFlavour =
        draftSource === "game" && draftVariantKey === "standard" ? eloGameFlavour(flavour) : null;
      if (gameFlavour) {
        try {
          const games = await loadEloGames(gameFlavour, eloBandLevel(draftRange.min));
          const record = pickEloGame(games, draftSide);
          if (record) {
            replay = {
              moves: opponentMovesFor(record, draftSide),
              side: draftSide,
              result: record.result,
              fen: eloGameFen(record),
            };
            opponentElo = opponentEloFor(record, draftSide);
          }
        } catch {
          // Missing database file: fall back to the calibrated engine.
        }
      }
      if (!replay) opponentElo = opponentTarget ?? pickTarget(draftRange);
    }
    if (flavour) {
      setEloFlavour(flavour);
      setEloRange({ flavour, range: draftRange });
    }
    setOpponentId(draftOpponentId);
    setPlayerSide(draftSide);
    setSelectedPreset(preset);
    setAutoFlip(draftEngine ? false : draftAutoFlip);
    setSetupOpen(false);
    void resetGame(
      preset,
      draftSide,
      replay ? "human" : draftOpponentId,
      "standard",
      flavour,
      opponentElo ?? draftTargetElo,
      replay,
    );
  };
  const draftEngineUnsupported =
    Boolean(draftEngine) && !engineSupportsVariant(draftEngine, draftVariantKey);

  if (setupOpen) {
    return (
      <Modal
        opened
        onClose={() => {
          void queueAbort(gameId);
          setSetupOpen(false);
          onClose();
        }}
        title={
          <Group gap="xs">
            <IconTrophy size={18} />
            <Text fw={700}>{t("EloGame.Title", { defaultValue: "Play vs Elo" })}</Text>
          </Group>
        }
        size="md"
        centered
      >
        <Stack gap="md">
          <Select
            label={t("EloFlavours.Pool", "Rating pool")}
            data={FLAVOURS.map((flavour) => ({
              value: flavour.id,
              label: flavour.label,
            }))}
            value={draftFlavour}
            onChange={(value) => {
              const next = (value as EloFlavour | null) ?? eloFlavour;
              setDraftFlavour(next);
              setDraftRange(eloRanges[next]);
              setEloFlavour(next);
            }}
          />
          {draftProfile && (
            <Group justify="space-between" gap="xs" mt={-8}>
              <Badge size="xs" variant="light">
                {t("EloFlavours.YourRating", {
                  flavour: flavourLabel(draftFlavour),
                  rating: formatRating(draftProfile.rating),
                  defaultValue: "Your {{flavour}} rating: {{rating}}",
                })}
              </Badge>
              <Badge size="xs" variant="outline" color="gray">
                {t("EloFlavours.GamesPlayed", {
                  count: draftProfile.games,
                  defaultValue: "Games: {{count}}",
                })}
              </Badge>
            </Group>
          )}

          {draftEngine && (
            <Text size="xs" c="dimmed" mt={-8}>
              {t("EloGame.AutoOpponent", {
                engine: draftEngine.name,
                defaultValue: "Opponent: {{engine}} (chosen automatically)",
              })}
            </Text>
          )}

          <Stack gap={6}>
            <Text size="sm" fw={500}>
              {t("EloGame.Settings", { defaultValue: "Opponent strength" })}
            </Text>
              <>
                {draftProfile && draftPool && (
                  <>
                      {gameSourceAvailable && (
                        <Select
                          label={t("RatedGame.OpponentSource", "Opponent source")}
                          data={[
                            {
                              value: "engine",
                              label: t("RatedGame.OpponentSourceEngine", "Calibrated engine"),
                            },
                            {
                              value: "game",
                              label: t(
                                "RatedGame.OpponentSourceGame",
                                "Real game at this Elo",
                              ),
                            },
                          ]}
                          value={draftSource}
                          onChange={(value) =>
                            setDraftSource(value === "game" ? "game" : "engine")
                          }
                        />
                      )}
                      <Select
                        label={t("EloFlavours.OpponentBand", "Opponent Elo band")}
                        placeholder={t("EloFlavours.OpponentBandHint", "Pick a 100-point band")}
                        data={bandOptions}
                        value={bandValue?.value ?? null}
                        onChange={(value) => {
                          if (!value) return;
                          const [min, max] = value.split("-").map(Number);
                          const next = { min, max };
                          setDraftRange(next);
                          setEloRange({ flavour: draftFlavour, range: next });
                        }}
                      />
                      <Group align="flex-end" gap="xs" wrap="nowrap">
                        <NumberInput
                          label={t("EloFlavours.RangeMin", "Min Elo")}
                          min={draftPool.min}
                          max={draftRange.max}
                          step={draftPool.step}
                          value={draftRange.min}
                          onChange={(value) => setRangeBound("min", Number(value))}
                          style={{ flex: 1 }}
                        />
                        <NumberInput
                          label={t("EloFlavours.RangeMax", "Max Elo")}
                          min={draftRange.min}
                          max={draftPool.max}
                          step={draftPool.step}
                          value={draftRange.max}
                          onChange={(value) => setRangeBound("max", Number(value))}
                          style={{ flex: 1 }}
                        />
                      </Group>
                      <Group justify="space-between" gap="xs">
                        <Badge size="xs" variant="light">
                          {formatRangeLabel(draftRange, draftFlavour)}
                        </Badge>
                        <Badge size="xs" variant="outline" color="gray">
                          {t("EloFlavours.PoolBounds", {
                            min: draftPool.min,
                            max: draftPool.max,
                            defaultValue: "Pool {{min}}-{{max}}",
                          })}
                        </Badge>
                      </Group>
                      <Group justify="space-between" gap="xs">
                        <Text size="xs" fw={600}>
                          {t("EloFlavours.TargetStrength", {
                            elo: draftTargetElo,
                            band: flavourBand(draftFlavour, draftTargetElo).label,
                            defaultValue: "Target strength: {{elo}} ({{band}})",
                          })}
                        </Text>
                        <Badge size="xs" variant="outline">
                          {formatExpectedScore(draftExpected)}
                        </Badge>
                      </Group>
                      <Text size="xs" c="dimmed">
                        {t("EloFlavours.Preview", {
                          expected: formatExpectedScore(draftExpected),
                          win: formatDelta(ratingDelta(draftProfile, draftTargetElo, 1)),
                          draw: formatDelta(ratingDelta(draftProfile, draftTargetElo, 0.5)),
                          loss: formatDelta(ratingDelta(draftProfile, draftTargetElo, 0)),
                          defaultValue:
                            "Expected {{expected}} · win {{win}}, draw {{draw}}, loss {{loss}}",
                        })}
                      </Text>
                    </>
                  )}
                {!eloPlayAvailable && (
                  <Text size="xs" c="dimmed">
                    {t("RatedGame.NoCompatibleEngine", "No compatible engine detected.")}
                  </Text>
                )}
              </>
          </Stack>

          <Stack gap={6}>
            <Group justify="space-between">
              <SegmentedControl
                size="xs"
                value={resistanceEnabled ? "resistance" : tutorEnabled ? "tutor" : "normal"}
                onChange={(value) => {
                  const nextTutor = value === "tutor";
                  const nextResistance = value === "resistance";
                  if (nextTutor === tutorEnabled && nextResistance === resistanceEnabled) return;
                  setTutorEnabled(nextTutor);
                  setResistanceEnabled(nextResistance);
                  setResistance(createResistanceState());
                  resistanceRecordedRef.current = false;
                  // Never keep the previous mode's game engine alive.
                  generationRef.current += 1;
                  void queueAbort(gameId);
                  setGameId(null);
                }}
                data={[
                  { value: "normal", label: t("RatedGame.Mode.Normal", "Normal") },
                  { value: "tutor", label: t("Tutor.Mode", "Tutor") },
                  { value: "resistance", label: t("Resistance.Mode", "Resistance") },
                ]}
              />
              <Badge size="xs" variant="light">
                {t("Tutor.PointsTotal", {
                  points: tutorSummary.points,
                  defaultValue: "{{points}} points",
                })}
              </Badge>
            </Group>
            {resistanceEnabled && (
              <Alert color="blue" variant="light" icon={<IconInfoCircle size="1rem" />}>
                {t("Resistance.SetupHint", {
                  defaultValue:
                    "Keep the evaluation above {{threshold}} from your side for {{plies}} plies. {{strikes}} plies in a row below it break the run.",
                  threshold: formatResistanceScore(DEFAULT_RESISTANCE_CONFIG.thresholdCp),
                  plies: DEFAULT_RESISTANCE_CONFIG.targetPlies,
                  strikes: DEFAULT_RESISTANCE_CONFIG.strikeLimit,
                })}
              </Alert>
            )}
            {tutorEnabled && (
              <>
                <Select
                  label={t("Tutor.Grade", "Grade")}
                  data={TUTOR_GRADES.map((grade) => ({
                    value: grade.id,
                    label: `${grade.label} · ${grade.hints} ${t("Tutor.HintsShort", "hints")} · ${grade.points} ${t("Tutor.PointsShort", "pts")}`,
                  }))}
                  value={tutorGrade}
                  onChange={(value) => value && setTutorGrade(value as TutorGradeId)}
                />
                <Group gap={4} wrap="wrap">
                  {localEngines.map((engine) => {
                    const unlocked = isRivalUnlocked(
                      engine.elo ?? DEFAULT_RIVAL_ELO,
                      tutorSummary.points,
                    );
                    return (
                      <Badge
                        key={engine.id}
                        size="xs"
                        variant={unlocked ? "light" : "outline"}
                        color={unlocked ? "teal" : "gray"}
                        leftSection={unlocked ? <IconLockOpen size={10} /> : <IconLock size={10} />}
                      >
                        {engine.name}
                      </Badge>
                    );
                  })}
                </Group>
                {tutorLocked && (
                  <Alert color="yellow" variant="light" icon={<IconLock size="1rem" />}>
                    {t("Tutor.Locked", {
                      defaultValue: "This opponent unlocks at {{points}} points.",
                      points: requiredPointsForElo(draftElo),
                    })}
                  </Alert>
                )}
              </>
            )}
          </Stack>

          {draftEngineUnsupported && (
            <Alert color="red" variant="light" icon={<IconInfoCircle size="1rem" />}>
              <strong>{draftEngine?.name}</strong>{" "}
              {t("RatedGame.EngineUnsupported.AlertDetail", {
                variant: variantInfo(draftVariantKey).label,
              })}
            </Alert>
          )}

          <Stack gap={4}>
            <Text size="sm" fw={500}>
              {t("RatedGame.YourSide")}
            </Text>
            <SegmentedControl
              fullWidth
              value={draftSide}
              onChange={(val) => setDraftSide(val === "black" ? "black" : "white")}
              data={[
                { value: "white", label: t("Fen.White") },
                { value: "black", label: t("Fen.Black") },
              ]}
            />
          </Stack>

          <Stack gap={6}>
            <Text size="sm" fw={500}>
              {t("RatedGame.TimeControl")}
            </Text>
            <SegmentedControl
              fullWidth
              value={
                TIME_PRESETS.find((p) => p.minutes === draftMinutes && p.inc === draftIncrementSec)
                  ?.label ?? ""
              }
              onChange={(val) => {
                const found = TIME_PRESETS.find((p) => p.label === val);
                if (!found) return;
                setDraftMinutes(found.minutes);
                setDraftIncrementSec(found.inc);
              }}
              data={TIME_PRESETS.map((p) => ({ value: p.label, label: p.label }))}
            />
            <SimpleGrid cols={2} spacing="xs" mt={2}>
              <NumberInput
                label={t("RatedGame.Minutes")}
                min={0.5}
                max={180}
                step={1}
                decimalScale={1}
                value={draftMinutes}
                onChange={(val) => setDraftMinutes(Number(val) || 0.5)}
              />
              <NumberInput
                label={t("RatedGame.Increment")}
                min={0}
                max={120}
                step={1}
                value={draftIncrementSec}
                onChange={(val) => setDraftIncrementSec(Math.max(0, Math.floor(Number(val) || 0)))}
              />
            </SimpleGrid>
          </Stack>

          {!draftEngine && (
            <Switch
              label={t("RatedGame.AutoFlip")}
              checked={draftAutoFlip}
              onChange={(e) => setDraftAutoFlip(e.currentTarget.checked)}
            />
          )}

          <Alert icon={<IconInfoCircle size="1rem" />} variant="light" color="blue">
            {draftEngine ? (
              IS_TAURI ? (
                <>
                  <strong>{draftEngine.name}</strong>{" "}
                  {t("EloFlavours.HonestStrength", {
                    elo: draftTargetElo,
                    flavour: flavourLabel(draftFlavour),
                    band: flavourBand(draftFlavour, draftTargetElo).label,
                    defaultValue:
                      "plays at about {{elo}} Elo ({{flavour}} · {{band}}), calibrated with the training strength levels.",
                  })}
                </>
              ) : (
                <>
                  <strong>{draftEngine.name}</strong> {t("RatedGame.MaxStrength.BrowserDetail")}
                </>
              )
            ) : (
              t("EloGame.PickEngine", {
                defaultValue: "Pick an engine to play against at this Elo.",
              })
            )}
          </Alert>

          <Group justify="flex-end" gap="xs" mt="xs">
            <Button
              variant="default"
              onClick={() => {
                void queueAbort(gameId);
                setSetupOpen(false);
                onClose();
              }}
            >
              {t("Common.Cancel")}
            </Button>
            <Button
              leftSection={<IconPlayerPlay size={15} />}
              onClick={confirmSetup}
              disabled={!draftEngine || draftEngineUnsupported || tutorLocked || !eloPlayAvailable}
            >
              {t("EloGame.Start", { defaultValue: "Start game" })}
            </Button>
          </Group>
        </Stack>
      </Modal>
    );
  }

  const activeProfile = activeFlavour ? eloState.profiles[activeFlavour] : null;

  const openSetup = () => {
    generationRef.current += 1;
    void queueAbort(gameId);
    setGameId(null);
    // The app owns the opponent engine; a finished recorded game leaves
    // opponentId as "human", so always re-pick an engine here.
    setDraftOpponentId(eloOpponentEngines[0]?.id ?? opponentId);
    setDraftVariantKey(variantKey);
    setDraftSide(playerSide);
    setDraftMinutes(selectedPreset.minutes);
    setDraftIncrementSec(selectedPreset.inc);
    setDraftAutoFlip(autoFlip);
    const nextFlavour = activeFlavour ?? (initialFlavour === "none" ? eloFlavour : initialFlavour);
    setDraftFlavour(nextFlavour);
    setDraftRange(eloRanges[nextFlavour]);
    setTargetNonce((value) => value + 1);
    setSetupOpen(true);
  };

  const handleDraw = () => {
    if (result) return;
    if (gameId && IS_TAURI) {
      void commands
        .offerDraw(gameId)
        .then(() => setStatusMsg(t("RatedGame.DrawOffered")))
        .catch(() => setStatusMsg(t("RatedGame.MoveFailed")));
      return;
    }
    setResult(t("RatedGame.Result.DrawAgreed"));
    setWinner(null);
    setRunning(false);
    setStatusMsg(t("RatedGame.Status.DrawAgreed"));
  };

  const handleResign = () => {
    if (result) return;
    if (gameId && IS_TAURI) {
      void commands.resignGame(gameId, playerSide).catch(() => {});
      return;
    }
    const outcome = t("RatedGame.Result.Resignation", {
      score: turn === "white" ? "0-1" : "1-0",
    });
    setResult(outcome);
    setWinner(turn === "white" ? "black" : "white");
    setRunning(false);
    setStatusMsg(outcome);
  };

  const handleQuit = () => {
    void queueAbort(gameId);
    onClose();
  };

  return (
    <div
      role="dialog"
      aria-label={t("EloGame.Title", { defaultValue: "Play vs Elo" })}
      style={{ position: "fixed", inset: 0, zIndex: 900, background: "var(--ui-canvas)" }}
    >
      <TrainingTabLayout
        board={
          <TrainingBoard>
            <div style={{ display: "flex", alignItems: "center", width: "100%" }}>
              <div
                ref={boardAreaRef}
                style={{ position: "relative", flex: "1 1 auto", minWidth: 0 }}
                onDragOver={(event) => {
                  if (pockets) event.preventDefault();
                }}
                onDrop={dropPocketPiece}
              >
                <Chessground
                  fen={fen}
                  orientation={orientation}
                  coordinates
                  turnColor={turn}
                  events={{ select: handleBoardSelect }}
                  drawable={{ enabled: false, visible: true, autoShapes: boardShapes }}
                  movable={{
                    free: false,
                    color: result
                      ? undefined
                      : replayPlayerSide
                        ? turn === replayPlayerSide
                          ? replayPlayerSide
                          : undefined
                        : vsEngine && IS_TAURI && gameId
                          ? playerSide
                          : turn,
                    dests: legalDests,
                    events: { after: handleMove },
                  }}
                />
                {variantRules === "racingkings" && (
                  <div
                    className={boardClasses.variantGoalBand}
                    data-edge={orientation === "white" ? "top" : "bottom"}
                    aria-hidden
                  />
                )}
                <PromotionModal
                  pendingMove={pendingPromotion}
                  cancelMove={() => setPendingPromotion(null)}
                  confirmMove={(promotion) => {
                    const pending = pendingPromotion;
                    setPendingPromotion(null);
                    if (pending) playMove({ from: pending.from, to: pending.to, promotion });
                  }}
                  turn={turn}
                  orientation={orientation}
                  allowKing={rulesFromVariant(variantKey) === "antichess"}
                />
              </div>
              {pockets && (
                <PocketRail
                  pockets={pockets}
                  turn={turn}
                  orientation={orientation}
                  dropRole={dropRole}
                  onSelect={setDropRole}
                />
              )}
            </div>
          </TrainingBoard>
        }
      >
        <TrainingSection
          title={t("EloGame.Rating", { defaultValue: "Elo" })}
          action={
            activeFlavour ? (
              <TrainingTag tone="accent">{flavourLabel(activeFlavour)}</TrainingTag>
            ) : undefined
          }
        >
          <TrainingStats>
            <TrainingStat
              label={t("EloGame.YourRating", { defaultValue: "Your rating" })}
              value={activeProfile ? formatRating(activeProfile.rating) : "–"}
            />
            <TrainingStat
              label={t("EloGame.OpponentStrength", { defaultValue: "Opponent" })}
              value={activeOpponentElo !== null ? String(activeOpponentElo) : "–"}
            />
            <TrainingStat
              label={t("EloGame.Turn", { defaultValue: "Turn" })}
              value={turn === "white" ? t("Fen.White") : t("Fen.Black")}
            />
            <TrainingStat
              label={t("EloGame.Delta", { defaultValue: "Change" })}
              value={lastEloDelta !== null ? formatDelta(lastEloDelta) : "–"}
            />
          </TrainingStats>
          {activeProfile && activeOpponentElo !== null && (
            <TrainingNote>
              {t("EloFlavours.OpponentStrength", {
                elo: activeOpponentElo,
                defaultValue: "Opponent ≈ {{elo}}",
              })}
              {" · "}
              {t("EloGame.Expected", {
                expected: formatExpectedScore(
                  expectedScore(activeProfile.rating, activeOpponentElo),
                ),
                defaultValue: "expected score {{expected}}",
              })}
            </TrainingNote>
          )}
        </TrainingSection>

        <TrainingSection
          title={t("EloGame.Clocks", { defaultValue: "Clocks" })}
          action={result ? <TrainingTag tone="success">{result}</TrainingTag> : undefined}
        >
          <TrainingStats>
            <TrainingStat
              label={
                vsEngine && playerSide === "black"
                  ? t("RatedGame.WhiteEngine")
                  : t("Common.WHITE")
              }
              value={formatClock(whiteMs)}
            />
            <TrainingStat
              label={
                vsEngine && playerSide === "white"
                  ? t("RatedGame.BlackEngine")
                  : t("Common.BLACK")
              }
              value={formatClock(blackMs)}
            />
          </TrainingStats>
          {remainingChecks && (
            <TrainingNote>
              {t("RatedGame.ChecksLeft", {
                count: turn === "white" ? remainingChecks.white : remainingChecks.black,
              })}
            </TrainingNote>
          )}
        </TrainingSection>

        <TrainingSection title={t("EloGame.Status", { defaultValue: "Status" })}>
          <TrainingNote tone={result ? "success" : "muted"}>{statusMsg}</TrainingNote>
        </TrainingSection>

        {tutorEnabled && vsEngine && (
          <TrainingSection
            title={t("Tutor.Title", "Tutor")}
            action={<TrainingTag>{gradeById(tutorGrade).label}</TrainingTag>}
          >
            <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
              <TrainingTag tone={gradeProgress.whiteWon ? "success" : "neutral"}>
                {t("Fen.White")}
              </TrainingTag>
              <TrainingTag tone={gradeProgress.blackWon ? "success" : "neutral"}>
                {t("Fen.Black")}
              </TrainingTag>
              <TrainingTag>
                {t("Tutor.HintsLeft", {
                  count: hintsLeft,
                  defaultValue: "{{count}} hints left",
                })}
              </TrainingTag>
              <TrainingTag>
                {gradeProgress.points} {t("Tutor.PointsShort", "pts")}
              </TrainingTag>
            </div>
            <TrainingActions>
              <TrainingButton
                variant="soft"
                icon={<IconBulb size={14} />}
                onClick={takeHint}
                disabled={hintsLeft <= 0 || Boolean(result) || turn !== playerSide}
              >
                {t("Tutor.Hint", "Hint")}
              </TrainingButton>
            </TrainingActions>
            {hint && <TrainingNote>{hint.reason}</TrainingNote>}
          </TrainingSection>
        )}

        {resistanceEnabled && (
          <TrainingSection
            title={t("Resistance.Title", "Resistance")}
            action={
              <TrainingTag
                tone={resistance.failed ? "danger" : resistance.won ? "success" : "accent"}
              >
                {resistance.failed
                  ? t("Resistance.Failed", "Failed")
                  : resistance.won
                    ? t("Resistance.Won", "Survived")
                    : t("Resistance.Running", "Running")}
              </TrainingTag>
            }
          >
            <div
              style={{
                position: "relative",
                height: 10,
                borderRadius: 5,
                background: "var(--ui-surface)",
                overflow: "hidden",
                marginBottom: 6,
              }}
              aria-label={t("Resistance.Bar", "Resistance evaluation")}
            >
              <div
                style={{
                  position: "absolute",
                  top: 0,
                  bottom: 0,
                  left: `${resistanceBarPercent(DEFAULT_RESISTANCE_CONFIG.thresholdCp)}%`,
                  width: 1,
                  background: "var(--ui-accent)",
                }}
              />
              {resistance.currentCp !== null && (
                <div
                  style={{
                    position: "absolute",
                    top: 0,
                    bottom: 0,
                    left: `${resistanceBarPercent(resistance.currentCp)}%`,
                    width: 3,
                    background:
                      resistance.currentCp < DEFAULT_RESISTANCE_CONFIG.thresholdCp
                        ? "#b52828"
                        : "#2f9e44",
                  }}
                />
              )}
            </div>

            <TrainingStats>
              <TrainingStat
                label={t("Resistance.Evaluation", "Evaluation")}
                value={
                  resistance.currentCp === null
                    ? t("Resistance.Waiting", "Waiting for evaluation")
                    : formatResistanceScore(resistance.currentCp)
                }
              />
              <TrainingStat
                label={t("Resistance.Min", "Lowest {{value}}", {
                  value: formatResistanceScore(resistance.minCp),
                })}
                value={t("Resistance.Survival", "{{plies}}/{{target}} plies", {
                  plies: resistance.plies,
                  target: DEFAULT_RESISTANCE_CONFIG.targetPlies,
                })}
              />
              <TrainingStat
                label={t("Resistance.Strikes", "{{strikes}}/{{limit}} strikes", {
                  strikes: resistance.strikes,
                  limit: DEFAULT_RESISTANCE_CONFIG.strikeLimit,
                })}
                value={t("Resistance.Best", "Best {{plies}} plies", { plies: resistanceBest })}
              />
              {resistanceRecord.lastResult && (
                <TrainingStat
                  label={t("Resistance.LastResult", "Last run: {{result}} at {{plies}} plies", {
                    result:
                      resistanceRecord.lastResult === "won"
                        ? t("Resistance.Won", "Survived")
                        : t("Resistance.Failed", "Failed"),
                    plies: resistanceRecord.lastPlies,
                  })}
                  value={t("Resistance.Retry", "Retry")}
                />
              )}
            </TrainingStats>
            <TrainingActions>
              <TrainingButton
                variant="soft"
                icon={<IconRefresh size={14} />}
                onClick={retryResistance}
              >
                {t("Resistance.Retry", "Retry")}
              </TrainingButton>
            </TrainingActions>
          </TrainingSection>
        )}

        <TrainingSection
          title={t("EloGame.Notation", { defaultValue: "Notation" })}
          action={<TrainingTag>{history.length}</TrainingTag>}
        >
          {history.length === 0 ? (
            <TrainingNote>
              {vsEngine
                ? t("RatedGame.Notation.VsEngine", { engine: selectedEngine?.name })
                : t("RatedGame.Notation.Human")}
            </TrainingNote>
          ) : (
            <div
              style={{
                display: "flex",
                flexWrap: "wrap",
                gap: 4,
                fontFamily: "monospace",
                fontSize: 13,
                lineHeight: 1.6,
              }}
            >
              {history.map((m, i) => (
                <span key={`${i}-${m.uci}`}>
                  {i % 2 === 0 ? `${Math.floor(i / 2) + 1}. ` : ""}
                  {m.san}
                </span>
              ))}
            </div>
          )}
        </TrainingSection>

        <TrainingSection title={t("EloGame.Game", { defaultValue: "Game" })}>
          <TrainingActions>
            <TrainingButton
              variant="primary"
              icon={<IconRefresh size={14} />}
              onClick={openSetup}
            >
              {t("EloGame.New", { defaultValue: "New opponent" })}
            </TrainingButton>
            <TrainingButton
              icon={<IconArrowsExchange size={14} />}
              onClick={() => setOrientation((o) => (o === "white" ? "black" : "white"))}
            >
              {t("Menu.View.FlipBoard")}
            </TrainingButton>
            <TrainingButton
              icon={<IconScale size={14} />}
              onClick={handleDraw}
              disabled={Boolean(result)}
            >
              {t("RatedGame.OfferDraw")}
            </TrainingButton>
            <TrainingButton
              icon={<IconFlag size={14} />}
              onClick={handleResign}
              disabled={Boolean(result)}
            >
              {t("RatedGame.Resign")}
            </TrainingButton>
            <TrainingButton
              icon={
                running && !paused ? <IconPlayerPause size={14} /> : <IconPlayerPlay size={14} />
              }
              onClick={() => {
                if (!running) setRunning(true);
                else setPaused((v) => !v);
              }}
              disabled={Boolean(result) || Boolean(gameId)}
            >
              {running && !paused ? t("RatedGame.PauseClock") : t("RatedGame.StartClock")}
            </TrainingButton>
            <TrainingButton icon={<IconX size={14} />} onClick={handleQuit}>
              {t("RatedGame.Exit")}
            </TrainingButton>
          </TrainingActions>
        </TrainingSection>
      </TrainingTabLayout>
    </div>
  );
}
