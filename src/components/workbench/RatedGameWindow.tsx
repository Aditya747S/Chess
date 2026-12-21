import {
  Alert,
  Badge,
  Button,
  Group,
  Modal,
  NumberInput,
  Paper,
  ScrollArea,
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
  IconCpu,
  IconFlag,
  IconInfoCircle,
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
import { makeUci, parseSquare, type Move, type Role, type Square } from "chessops";
import { INITIAL_FEN, makeFen } from "chessops/fen";
import { makeSan } from "chessops/san";
import { useAtomValue } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState, type DragEvent } from "react";
import { commands, events, type EngineOption, type GameConfig } from "@/bindings";
import { enginesAtom } from "@/state/atoms";
import boardClasses from "@/styles/Chessboard.module.css";
import { positionFromFen, squareFromBoardPoint } from "@/utils/chessops";
import type { LocalEngine } from "@/utils/engines";
import { engineSupportsVariant } from "@/utils/engines";
import PromotionModal from "../boards/PromotionModal";
import PocketRail, { type PocketMaterial } from "../boards/PocketRail";
import {
  headerName,
  rulesFromVariant,
  startFenForVariant,
  type VariantKey,
  variantInfo,
  VARIANTS,
} from "@/utils/variants";
import classes from "../Workbench.module.css";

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

export function RatedGameWindow({
  opened,
  onClose,
}: {
  opened: boolean;
  onClose: () => void;
}) {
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
  const [collapsed, setCollapsed] = useState<boolean>(false);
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
  const [statusMsg, setStatusMsg] = useState("Ready — configure your rated game to begin");

  const boardSlotRef = useRef<HTMLDivElement | null>(null);
  const boardAreaRef = useRef<HTMLDivElement | null>(null);
  const [boardSize, setBoardSize] = useState<number>(520);

  const selectedEngine = useMemo(
    () => localEngines.find((e) => e.path === opponentId) ?? null,
    [localEngines, opponentId],
  );
  const vsEngine = selectedEngine !== null;

  useEffect(() => {
    if (!opened) return;
    const el = boardSlotRef.current;
    if (!el) return;
    const update = () => {
      const rect = el.getBoundingClientRect();
      const railSpace = variantKey === "crazyhouse" ? 102 : 0;
      const next = Math.max(200, Math.floor(Math.min(rect.width - railSpace, rect.height)));
      setBoardSize(next);
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, [opened, collapsed, variantKey]);

  const abortBackendGame = useCallback((id: string | null) => {
    if (IS_TAURI && id) {
      void commands.abortGame(id).catch(() => {});
    }
  }, []);

  const [pos] = useMemo(() => positionFromFen(fen, variantKey), [fen, variantKey]);
  const turn = pos?.turn ?? "white";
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
  const pockets = useMemo(
    () =>
      pos
        ? ((pos as unknown as { pockets?: PocketMaterial }).pockets ?? null)
        : null,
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
    ) => {
      if (!engineSupportsVariant(engine, variant)) {
        notifications.show({
          title: "Engine does not support this variant",
          message: `${engine.name} only supports standard chess and Chess960. Install Fairy-Stockfish to play ${variantInfo(variant).label}.`,
          color: "red",
        });
        setStatusMsg(`${engine.name} cannot play ${variantInfo(variant).label}`);
        return;
      }
      if (!IS_TAURI) {
        setStatusMsg(
          `Max-strength engine (${engine.name}) runs in the desktop app — playing local mode in browser.`,
        );
        return;
      }

      const newId = `rated-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      const tc = {
        initialTime: BigInt(preset.minutes * 60 * 1000),
        increment: BigInt(preset.inc * 1000),
      };
      const engineOptions = buildMaxStrengthOptions(engine);
      const rules = rulesFromVariant(variant);
      const existing = engineOptions.findIndex(
        (o) => o.name.toLowerCase() === "uci_variant",
      );
      const variantOption = { name: "UCI_Variant", value: rules };
      if (existing >= 0) engineOptions[existing] = variantOption;
      else if (rules !== "chess") engineOptions.push(variantOption);
      const engineConfig = {
        type: "engine" as const,
        name: engine.name,
        id: engine.id,
        path: engine.path,
        options: engineOptions,
        go: null,
      };
      const humanConfig = {
        type: "human" as const,
        name: "Player",
      };

      const config: GameConfig = {
        white: side === "white" ? humanConfig : engineConfig,
        black: side === "black" ? humanConfig : engineConfig,
        whiteTimeControl: tc,
        blackTimeControl: tc,
        initialFen: startFen,
        variant: headerName(variantInfo(variant)),
        openingBook: null,
        // Rated games are their own engine scope so they never fight a tab game for the process.
        tab: "rated-game",
      };

      const res = await commands.startGame(newId, config);
      if (res.status === "ok") {
        setGameId(newId);
        setRunning(true);
        setPaused(false);
        setStatusMsg(
          `Rated vs ${engine.name} (Max Strength · ${preset.label}) — ${side === "white" ? "Your move" : "Engine thinking…"}`,
        );
      } else {
        notifications.show({
          title: "Engine failed to start",
          message: res.error,
          color: "red",
        });
        setStatusMsg(`Engine error: ${res.error}`);
      }
    },
    [],
  );

  const resetGame = useCallback(
    (
      preset = selectedPreset,
      side = playerSide,
      nextOpponentId = opponentId,
      nextVariant: VariantKey = variantKey,
    ) => {
      abortBackendGame(gameId);
      const startFen = startFenForVariant(nextVariant);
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

      const engine = localEngines.find((e) => e.path === nextOpponentId) ?? null;
      if (engine) {
        setStatusMsg(`Starting rated game vs ${engine.name} (Max Strength)…`);
        void startEngineRatedGame(engine, preset, side, nextVariant, startFen);
      } else {
        setStatusMsg(
          `Rated ${variantInfo(nextVariant).label} (${preset.label}) — ${side === "white" ? "White" : "Black"} to move`,
        );
      }
    },
    [
      abortBackendGame,
      gameId,
      localEngines,
      opponentId,
      playerSide,
      selectedPreset,
      startEngineRatedGame,
      variantKey,
    ],
  );

  useEffect(() => {
    if (!opened) {
      abortBackendGame(gameId);
      setGameId(null);
      setSetupOpen(false);
      return;
    }
    abortBackendGame(gameId);
    setGameId(null);
    setDraftOpponentId(opponentId);
    setDraftVariantKey(variantKey);
    setDraftSide(playerSide);
    setDraftMinutes(selectedPreset.minutes);
    setDraftIncrementSec(selectedPreset.inc);
    setDraftAutoFlip(autoFlip);
    setSetupOpen(true);
  }, [opened]);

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
      const lastFen = mapped[mapped.length - 1]?.fen;
      if (lastFen) setFen(lastFen);
      if (payload.whiteTime !== null) setWhiteMs(Number(payload.whiteTime));
      if (payload.blackTime !== null) setBlackMs(Number(payload.blackTime));
      const lastSan = mapped[mapped.length - 1]?.san;
      if (lastSan) {
        setStatusMsg(`${lastSan} played`);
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
      setRunning(false);
      setStatusMsg(`Game over — ${outcome}`);
    });

    return () => {
      void unlistenMove.then((fn) => fn());
      void unlistenClock.then((fn) => fn());
      void unlistenOver.then((fn) => fn());
    };
  }, [opened, gameId]);

  // Local clock tick (only when NOT driven by Tauri backend)
  useEffect(() => {
    if (gameId || !opened || !running || paused || result) return;
    const id = window.setInterval(() => {
      if (turn === "white") {
        setWhiteMs((prev) => {
          if (prev <= 200) {
            setResult("0-1 (White lost on time)");
            setRunning(false);
            setStatusMsg("0-1 — White flagged");
            return 0;
          }
          return prev - 200;
        });
      } else {
        setBlackMs((prev) => {
          if (prev <= 200) {
            setResult("1-0 (Black lost on time)");
            setRunning(false);
            setStatusMsg("1-0 — Black flagged");
            return 0;
          }
          return prev - 200;
        });
      }
    }, 200);
    return () => window.clearInterval(id);
  }, [gameId, opened, running, paused, result, turn]);

  useEffect(() => {
    if (!opened) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        abortBackendGame(gameId);
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [opened, onClose, abortBackendGame, gameId]);

  const playMove = useCallback(
    (move: Move) => {
      if (result || !pos || !pos.isLegal(move)) return;

      const uci = makeUci(move);

      if (vsEngine && IS_TAURI && gameId) {
        void commands.makeGameMove(gameId, uci).catch((err) => {
          notifications.show({ title: "Move failed", message: String(err), color: "red" });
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
        const text = outcome?.winner
          ? `${outcome.winner === "white" ? "1-0" : "0-1"} (${
              pos.isCheckmate() ? "Checkmate" : "Game over"
            })`
          : "1/2-1/2 (Draw)";
        setResult(text);
        setRunning(false);
        setStatusMsg(text);
      } else {
        setStatusMsg(`${san} played — ${pos.turn === "white" ? "White" : "Black"} to move`);
      }
    },
    [
      autoFlip,
      gameId,
      pos,
      result,
      running,
      selectedPreset.inc,
      vsEngine,
    ],
  );

  const handleMove = useCallback(
    (orig: Key, dest: Key) => {
      if (result || !pos) return;
      if (vsEngine && IS_TAURI && gameId && turn !== playerSide) return;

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
    [gameId, playerSide, playMove, pos, result, turn, vsEngine],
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
      const fromKey = (String.fromCharCode(97 + (from % 8)) + String(Math.floor(from / 8) + 1)) as Key;
      const list: Key[] = [];
      for (const d of dests) {
        list.push((String.fromCharCode(97 + (d % 8)) + String(Math.floor(d / 8) + 1)) as Key);
      }
      map.set(fromKey, list);
    }
    return map;
  }, [gameId, playerSide, pos, result, turn, vsEngine]);

  if (!opened) return null;

  const opponentData = [
    { value: "human", label: "Human (Local)" },
    ...localEngines.map((e) => ({ value: e.path, label: `${e.name} (Max Strength)` })),
  ];

  const draftEngine = localEngines.find((e) => e.path === draftOpponentId) ?? null;

  const confirmSetup = () => {
    if (draftEngine && !engineSupportsVariant(draftEngine, draftVariantKey)) {
      notifications.show({
        title: "Engine does not support this variant",
        message: `${draftEngine.name} only supports standard chess and Chess960. Install Fairy-Stockfish to play ${variantInfo(draftVariantKey).label}.`,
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
    setOpponentId(draftOpponentId);
    setPlayerSide(draftSide);
    setSelectedPreset(preset);
    setAutoFlip(draftEngine ? false : draftAutoFlip);
    setSetupOpen(false);
    resetGame(preset, draftSide, draftOpponentId, draftVariantKey);
  };
  const draftEngineUnsupported =
    Boolean(draftEngine) && !engineSupportsVariant(draftEngine, draftVariantKey);

  if (setupOpen) {
    return (
      <Modal
        opened
        onClose={() => {
          abortBackendGame(gameId);
          setSetupOpen(false);
          onClose();
        }}
        title={
          <Group gap="xs">
            <IconTrophy size={18} />
            <Text fw={700}>Rated Game Setup</Text>
          </Group>
        }
        size="md"
        centered
      >
        <Stack gap="md">
          <Select
            label="Opponent"
            data={opponentData}
            value={draftOpponentId}
            leftSection={draftEngine ? <IconCpu size={14} /> : undefined}
            onChange={(val) => setDraftOpponentId(val ?? "human")}
          />

          <Select
            label="Variant"
            data={VARIANTS.map((variant) => ({ value: variant.key, label: variant.label }))}
            value={draftVariantKey}
            onChange={(value) =>
              setDraftVariantKey((value as VariantKey | null) ?? "standard")
            }
          />
          <Text size="xs" c="dimmed" mt={-8}>
            {variantInfo(draftVariantKey).summary}
          </Text>

          {draftEngineUnsupported && (
            <Alert color="red" variant="light" icon={<IconInfoCircle size="1rem" />}>
              <strong>{draftEngine?.name}</strong> only supports standard chess and Chess960.
              Install Fairy-Stockfish from the Engines page to play{" "}
              {variantInfo(draftVariantKey).label}.
            </Alert>
          )}

          <Stack gap={4}>
            <Text size="sm" fw={500}>
              Your Side
            </Text>
            <SegmentedControl
              fullWidth
              value={draftSide}
              onChange={(val) => setDraftSide(val === "black" ? "black" : "white")}
              data={[
                { value: "white", label: "White" },
                { value: "black", label: "Black" },
              ]}
            />
          </Stack>

          <Stack gap={6}>
            <Text size="sm" fw={500}>
              Time Control (same for both sides)
            </Text>
            <SegmentedControl
              fullWidth
              value={
                TIME_PRESETS.find(
                  (p) => p.minutes === draftMinutes && p.inc === draftIncrementSec,
                )?.label ?? ""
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
                label="Minutes"
                min={0.5}
                max={180}
                step={1}
                decimalScale={1}
                value={draftMinutes}
                onChange={(val) => setDraftMinutes(Number(val) || 0.5)}
              />
              <NumberInput
                label="Bonus / move (sec)"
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
              label="Automatically flip board on each turn"
              checked={draftAutoFlip}
              onChange={(e) => setDraftAutoFlip(e.currentTarget.checked)}
            />
          )}

          <Alert icon={<IconInfoCircle size="1rem" />} variant="light" color="blue">
            {draftEngine ? (
              IS_TAURI ? (
                <>
                  <strong>{draftEngine.name}</strong> plays at maximum tournament strength with
                  weakening options disabled and no takebacks.
                </>
              ) : (
                <>
                  <strong>{draftEngine.name}</strong> max-strength play runs in the desktop app. In
                  this browser preview, local play will be used.
                </>
              )
            ) : (
              "Rated rules apply: strict clock, no takebacks, and no hints."
            )}
          </Alert>

          <Group justify="flex-end" gap="xs" mt="xs">
            <Button
              variant="default"
              onClick={() => {
                abortBackendGame(gameId);
                setSetupOpen(false);
                onClose();
              }}
            >
              Cancel
            </Button>
            <Button
              leftSection={<IconPlayerPlay size={15} />}
              onClick={confirmSetup}
              disabled={draftEngineUnsupported}
            >
              Start Rated Game
            </Button>
          </Group>
        </Stack>
      </Modal>
    );
  }

  const whiteActive = turn === "white" && !result;
  const blackActive = turn === "black" && !result;

  return (
    <div
      className={classes.workbench}
      role="dialog"
      aria-label="Rated Game"
      style={{ position: "fixed", inset: 0, zIndex: 900 }}
    >
      {/* Exact Main-Window Style Single Ribbon */}
      <section className={classes.ribbon} aria-label="Rated Game Ribbon">
        <div className={classes.ribbonTabs}>
          <button
            type="button"
            className={classes.ribbonTab}
            data-active="true"
            onClick={() => {
              if (collapsed) setCollapsed(false);
            }}
            onDoubleClick={() => setCollapsed((v) => !v)}
            title="Double-click to collapse or expand ribbon"
          >
            Rated Game
          </button>
          <div className={classes.ribbonTabsSpacer} />
          <button
            type="button"
            className={classes.ribbonStyleBtn}
            onClick={() => {
              abortBackendGame(gameId);
              onClose();
            }}
            title="Exit Rated Game (Esc)"
          >
            <IconX size={12} /> Close
          </button>
        </div>

        {!collapsed && (
        <div className={classes.ribbonPanel}>
          {/* Game */}
          <div className={classes.ribbonGroup}>
            <div className={classes.ribbonGroupBody}>
              <button
                type="button"
                className={classes.ribbonBig}
                onClick={() => {
                  abortBackendGame(gameId);
                  setGameId(null);
                  setDraftOpponentId(opponentId);
                  setDraftVariantKey(variantKey);
                  setDraftSide(playerSide);
                  setDraftMinutes(selectedPreset.minutes);
                  setDraftIncrementSec(selectedPreset.inc);
                  setDraftAutoFlip(autoFlip);
                  setSetupOpen(true);
                }}
              >
                <span className={classes.ribbonBigIcon} data-flat="true">
                  <IconRefresh size={26} stroke={1.8} />
                </span>
                <span className={classes.ribbonBigLabel}>New Rated Game</span>
              </button>
              <button
                type="button"
                className={classes.ribbonBig}
                disabled={Boolean(result) || Boolean(gameId)}
                onClick={() => {
                  if (!running) setRunning(true);
                  else setPaused((v) => !v);
                }}
              >
                <span className={classes.ribbonBigIcon} data-flat="true">
                  {running && !paused ? (
                    <IconPlayerPause size={26} stroke={1.8} />
                  ) : (
                    <IconPlayerPlay size={26} stroke={1.8} />
                  )}
                </span>
                <span className={classes.ribbonBigLabel}>
                  {running && !paused ? "Pause Clock" : "Start Clock"}
                </span>
              </button>
              <div className={classes.ribbonSmallList}>
                <button
                  type="button"
                  className={classes.ribbonSmall}
                  disabled={Boolean(result)}
                  onClick={() => {
                    if (gameId && IS_TAURI) {
                      void commands.offerDraw(gameId).catch(() => {});
                      setStatusMsg("Draw offered to engine");
                      return;
                    }
                    setResult("1/2-1/2 (Draw agreed)");
                    setRunning(false);
                    setStatusMsg("1/2-1/2 — Draw agreed");
                  }}
                >
                  <span className={classes.ribbonSmallIcon}>
                    <IconScale size={14} />
                  </span>
                  <span>Offer Draw</span>
                </button>
                <button
                  type="button"
                  className={classes.ribbonSmall}
                  disabled={Boolean(result)}
                  onClick={() => {
                    if (gameId && IS_TAURI) {
                      void commands.resignGame(gameId, playerSide).catch(() => {});
                      return;
                    }
                    const outcome = turn === "white" ? "0-1 (Resignation)" : "1-0 (Resignation)";
                    setResult(outcome);
                    setRunning(false);
                    setStatusMsg(outcome);
                  }}
                >
                  <span className={classes.ribbonSmallIcon} style={{ ["--icon-accent" as string]: "#b52828" }}>
                    <IconFlag size={14} />
                  </span>
                  <span>Resign</span>
                </button>
              </div>
            </div>
            <div className={classes.ribbonGroupLabel}>Game</div>
          </div>

          {/* Board */}
          <div className={classes.ribbonGroup}>
            <div className={classes.ribbonGroupBody} style={{ gap: 8, alignItems: "center" }}>
              <button
                type="button"
                className={classes.ribbonBig}
                onClick={() => setOrientation((o) => (o === "white" ? "black" : "white"))}
              >
                <span className={classes.ribbonBigIcon} data-flat="true">
                  <IconArrowsExchange size={26} stroke={1.8} />
                </span>
                <span className={classes.ribbonBigLabel}>Flip Board</span>
              </button>
            </div>
            <div className={classes.ribbonGroupLabel}>Board</div>
          </div>

          {/* Exit */}
          <div className={classes.ribbonGroup}>
            <div className={classes.ribbonGroupBody}>
              <button
                type="button"
                className={classes.ribbonBig}
                onClick={() => {
                  abortBackendGame(gameId);
                  onClose();
                }}
              >
                <span
                  className={classes.ribbonBigIcon}
                  data-flat="true"
                  style={{ ["--icon-accent" as string]: "#b52828" }}
                >
                  <IconX size={26} stroke={2} />
                </span>
                <span className={classes.ribbonBigLabel}>Exit Window</span>
              </button>
            </div>
            <div className={classes.ribbonGroupLabel}>Window</div>
          </div>
        </div>
        )}
      </section>

      {/* Main Workspace Area Matching Main Window */}
      <div className={classes.workspace}>
        <div
          className={classes.boardPane}
          style={{
            display: "flex",
            gap: 12,
            padding: 12,
            alignItems: "stretch",
            justifyContent: "center",
          }}
        >
          <div
            ref={boardSlotRef}
            style={{
              flex: "1 1 auto",
              minWidth: 0,
              minHeight: 0,
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <div style={{ display: "flex", height: boardSize, flex: "none" }}>
              <div
                ref={boardAreaRef}
                style={{ width: boardSize, height: boardSize, flex: "none", position: "relative" }}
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
                  drawable={{ enabled: false, visible: true, autoShapes: variantShapes }}
                  movable={{
                    free: false,
                    color: result
                      ? undefined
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
                    if (pending)
                      playMove({ from: pending.from, to: pending.to, promotion });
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
          </div>

          <Paper
            withBorder
            radius="sm"
            style={{
              width: 300,
              maxWidth: "34vw",
              flex: "none",
              display: "flex",
              flexDirection: "column",
              overflow: "hidden",
              background: "var(--ui-surface)",
            }}
          >
            {/* Minimal Clocks */}
            <div
              style={{
                padding: 10,
                borderBottom: "1px solid var(--ui-border-subtle)",
                display: "grid",
                gridTemplateColumns: "1fr 1fr",
                gap: 8,
              }}
            >
              <Paper
                withBorder
                p="xs"
                radius="xs"
                ta="center"
                style={
                  whiteActive
                    ? { borderColor: "var(--ui-accent)", background: "var(--ui-accent-soft)" }
                    : undefined
                }
              >
                <Text size="10px" c={whiteActive ? undefined : "dimmed"} fw={600}>
                  WHITE{vsEngine && playerSide === "black" ? " · ENGINE" : ""}
                </Text>
                <Text size="lg" fw={700} ff="monospace">
                  {formatClock(whiteMs)}
                </Text>
                {remainingChecks && (
                  <Text size="10px" c="dimmed" ff="monospace">
                    {remainingChecks.white} checks left
                  </Text>
                )}
              </Paper>
              <Paper
                withBorder
                p="xs"
                radius="xs"
                ta="center"
                style={
                  blackActive
                    ? { borderColor: "var(--ui-accent)", background: "var(--ui-accent-soft)" }
                    : undefined
                }
              >
                <Text size="10px" c={blackActive ? undefined : "dimmed"} fw={600}>
                  BLACK{vsEngine && playerSide === "white" ? " · ENGINE" : ""}
                </Text>
                <Text size="lg" fw={700} ff="monospace">
                  {formatClock(blackMs)}
                </Text>
                {remainingChecks && (
                  <Text size="10px" c="dimmed" ff="monospace">
                    {remainingChecks.black} checks left
                  </Text>
                )}
              </Paper>
            </div>

            <div
              style={{
                padding: "6px 10px",
                borderBottom: "1px solid var(--ui-border-subtle)",
                background: "var(--ui-chrome)",
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
              }}
            >
              <Text fw={600} size="xs">
                Rated Game Notation
              </Text>
              {result && (
                <Badge size="xs" color="teal">
                  {result}
                </Badge>
              )}
            </div>

            <ScrollArea style={{ flex: 1, minHeight: 0 }} p="xs">
              <Stack gap={4}>
                {history.length === 0 ? (
                  <Text size="xs" c="dimmed" ta="center" py="md">
                    {vsEngine
                      ? `Tournament mode vs ${selectedEngine?.name} at maximum strength.`
                      : "Make a move on the board to start the rated clock."}
                  </Text>
                ) : (
                  <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
                    {history.map((m, i) => (
                      <Text key={`${i}-${m.uci}`} size="xs" ff="monospace">
                        {i % 2 === 0 ? `${Math.floor(i / 2) + 1}. ` : ""}
                        {m.san}
                      </Text>
                    ))}
                  </div>
                )}
              </Stack>
            </ScrollArea>

            <div
              style={{
                padding: "6px 10px",
                borderTop: "1px solid var(--ui-border-subtle)",
                background: "var(--ui-surface-subtle)",
                textAlign: "center",
              }}
            >
              <Text size="11px" c="dimmed">
                {vsEngine
                  ? `Max strength · no takebacks · ${selectedPreset.label}`
                  : `Rated rules: takebacks disabled · ${selectedPreset.label}`}
              </Text>
            </div>
          </Paper>
        </div>
      </div>

      {/* Exact Main-Window Style Status Bar */}
      <footer className={classes.statusBar}>
        <span className={classes.statusItem}>{statusMsg}</span>
        <span className={classes.statusSpacer} />
        <span className={classes.statusItem}>
          {vsEngine ? `${selectedEngine?.name} (Max)` : "Human"}
        </span>
        <span className={classes.statusItem}>{selectedPreset.label}</span>
        <span className={classes.statusItem}>{history.length} ply</span>
      </footer>
    </div>
  );
}
