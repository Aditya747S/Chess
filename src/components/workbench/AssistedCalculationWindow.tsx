import type { DrawShape } from "@lichess-org/chessground/draw";
import type { Key } from "@lichess-org/chessground/types";
import {
  Alert,
  Badge,
  Button,
  Divider,
  Group,
  Paper,
  ScrollArea,
  Stack,
  Text,
} from "@mantine/core";
import {
  IconAlertCircle,
  IconArrowLeft,
  IconArrowRight,
  IconBulb,
  IconChevronsLeft,
  IconCopy,
  IconEye,
  IconEyeOff,
  IconRefresh,
  IconTargetArrow,
  IconX,
} from "@tabler/icons-react";
import {
  isNormal,
  makeUci,
  parseSquare,
  type DropMove,
  type Move,
  type NormalMove,
  type Role,
  type Square,
} from "chessops";
import { chessgroundDests } from "chessops/compat";
import { makeFen } from "chessops/fen";
import { makeSan } from "chessops/san";
import { useAtom, useAtomValue } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState, type DragEvent } from "react";
import { useTranslation } from "react-i18next";
import { type BestMoves, events } from "@/bindings";
import { Chessground } from "@/chessground/Chessground";
import {
  activeTabAtom,
  currentGameStateAtom,
  engineMovesFamily,
  enginesAtom,
  playingEngineIdsAtom,
  primaryKibitzerFamily,
  tabEngineSettingsFamily,
} from "@/state/atoms";
import { explainEngineOwnerAtom, kibitzerNeededAtom } from "@/state/workbench";
import { positionFromFen, squareFromBoardPoint } from "@/utils/chessops";
import { getBestMoves, killEngine } from "@/utils/engines";
import { rulesFromVariant, variantInfo } from "@/utils/variants";
import PromotionModal from "../boards/PromotionModal";
import { ResizableSplit } from "../common/ResizableSplit";
import { PocketRail, type PocketMaterial } from "../boards/PocketRail";
import wbClasses from "../Workbench.module.css";
import calcClasses from "./CalculationTrainingWindow.module.css";
import classes from "./AssistedCalculationWindow.module.css";

type MoveRating = "green" | "yellow" | "red";
type HintLevel = "none" | "square" | "move";

const RATING_META: Record<MoveRating, { labelKey: string; color: string }> = {
  green: { labelKey: "Calculation.Rating.Strong", color: "teal" },
  yellow: { labelKey: "Calculation.Rating.Playable", color: "yellow" },
  red: { labelKey: "Calculation.Rating.Risky", color: "red" },
};

const ROLE_BY_UCI: Record<string, Role> = {
  p: "pawn",
  n: "knight",
  b: "bishop",
  r: "rook",
  q: "queen",
  k: "king",
};

const UCI_BY_ROLE: Record<Role, string> = {
  pawn: "P",
  knight: "N",
  bishop: "B",
  rook: "R",
  queen: "Q",
  king: "K",
};

interface CalcNode {
  id: number;
  parentId: number | null;
  from: string;
  to: string;
  uci: string;
  san: string;
  fen: string;
  legal: boolean;
  rating: MoveRating;
  reason: string;
  children: number[];
}

interface Candidate {
  /** Square, or `@role` for a drop (matching the notation node). */
  from: string;
  dest: string;
  san: string;
  rating: MoveRating;
  reason: string;
  dropRole?: Role;
}

const rootNode = (fen: string): CalcNode => ({
  id: 0,
  parentId: null,
  from: "",
  to: "",
  uci: "",
  san: "",
  fen,
  legal: true,
  rating: "yellow",
  reason: "",
  children: [],
});

const squareName = (square: number) =>
  String.fromCharCode(97 + (square % 8)) + String(Math.floor(square / 8) + 1);

export function AssistedCalculationWindow({
  opened,
  fen,
  variant,
  onClose,
}: {
  opened: boolean;
  fen: string;
  variant?: string | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const activeTab = useAtomValue(activeTabAtom);
  const engines = useAtomValue(enginesAtom);
  const [nodes, setNodes] = useState<Record<number, CalcNode>>(() => ({ 0: rootNode(fen) }));
  const [currentId, setCurrentId] = useState(0);
  const [peek, setPeek] = useState(false);
  const [hintLevel, setHintLevel] = useState<HintLevel>("none");
  const [collapsed, setCollapsed] = useState(false);
  const [boardSize, setBoardSize] = useState(320);
  const [dropRole, setDropRole] = useState<Role | null>(null);
  const [pendingPromotion, setPendingPromotion] = useState<NormalMove | null>(null);
  const [engineError, setEngineError] = useState<string | null>(null);
  const nextId = useRef(1);
  // Invalidates queued engine requests when this window closes or changes scope.
  const searchGeneration = useRef(0);
  const boardAreaRef = useRef<HTMLDivElement | null>(null);
  const boardSlotRef = useRef<HTMLDivElement | null>(null);

  const current = nodes[currentId] ?? nodes[0];
  // Reuse the game's engine session instead of starting a second engine process.
  const engineTab = activeTab ?? "assisted-calculation";
  const localEngines = useMemo(
    () => (engines ?? []).filter((engine) => engine.type === "local"),
    [engines],
  );
  const kibitzerEngine = useAtomValue(primaryKibitzerFamily(variant));
  // The Analysis panel reorders loaded engines; that array order is the priority order.
  const variantEngine = kibitzerEngine?.type === "local" ? kibitzerEngine : null;
  const [engineSettings] = useAtom(
    tabEngineSettingsFamily({
      engineId: variantEngine?.id ?? "",
      tab: engineTab,
      defaultSettings: variantEngine?.settings ?? undefined,
      defaultGo: variantEngine?.go ?? undefined,
      defaultEnabled: false,
    }),
  );
  const enabled = engineSettings.enabled;
  const kibitzerNeeded = useAtomValue(kibitzerNeededAtom);
  const gameState = useAtomValue(currentGameStateAtom);
  const playingIds = useAtomValue(playingEngineIdsAtom);
  const explainEngineOwner = useAtomValue(explainEngineOwnerAtom);
  const isExplainOwned =
    Boolean(variantEngine) &&
    explainEngineOwner?.tab === engineTab &&
    explainEngineOwner.engines.includes(variantEngine!.id);
  const isPlayingEngine = Boolean(variantEngine) && playingIds.has(variantEngine!.id);
  const engineMissingReason = useMemo(() => {
    if (variantEngine) return null;
    if (localEngines.length === 0) {
      return t("Calculation.EngineMissing.NoneInstalled");
    }
    if (!localEngines.some((engine) => engine.loaded)) {
      return t("Calculation.EngineMissing.NotLoaded");
    }
    return t("Calculation.EngineMissing.Incompatible", {
      variant: variantInfo(variant).label,
    });
  }, [localEngines, t, variant, variantEngine]);

  const [engineMovesMap, setEngineMoves] = useAtom(
    engineMovesFamily({
      tab: engineTab,
      engine: variantEngine?.id ?? "",
    }),
  );

  const bestLines: BestMoves[] = useMemo(
    () => engineMovesMap.get(`${current.fen}:`) ?? [],
    [engineMovesMap, current.fen],
  );

  const engineOptions = useMemo(() => {
    if (!variantEngine) return [];
    const rules = rulesFromVariant(variant);
    return [
      ...(variantEngine.settings ?? [])
        .filter(
          (setting) =>
            !["uci_variant", "uci_chess960", "multipv"].includes(setting.name.toLowerCase()),
        )
        .map((setting) => ({
          name: setting.name,
          value: setting.value?.toString() ?? "",
        })),
      ...(rules === "chess" ? [] : [{ name: "UCI_Variant", value: rules }]),
      { name: "MultiPV", value: "3" },
    ];
  }, [variant, variantEngine]);

  useEffect(() => {
    if (!opened || !variantEngine) return;
    const unlisten = events.bestMovesPayload.listen(({ payload }) => {
      if (
        payload.tab !== engineTab ||
        payload.engine !== variantEngine.id ||
        payload.moves.length > 0 ||
        payload.bestLines.length === 0
      ) {
        return;
      }
      setEngineMoves((prev) => {
        const next = new Map(prev);
        next.set(`${payload.fen}:`, payload.bestLines);
        return next;
      });
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [engineTab, opened, setEngineMoves, variantEngine]);

  useEffect(() => {
    if (!opened || !variantEngine) return;
    const generation = ++searchGeneration.current;
    let cancelled = false;
    setEngineError(null);
    void getBestMoves(
      variantEngine,
      engineTab,
      { t: "Time", c: 1200 },
      {
        fen: current.fen,
        moves: [],
        extraOptions: engineOptions,
      },
    )
      .then((result) => {
        if (cancelled || generation !== searchGeneration.current || !result) return;
        const [, lines] = result;
        setEngineMoves((prev) => {
          const next = new Map(prev);
          next.set(`${current.fen}:`, lines);
          return next;
        });
      })
      .catch((err) => {
        if (!cancelled && generation === searchGeneration.current) {
          setEngineError(err instanceof Error ? err.message : String(err));
        }
      });
    return () => {
      cancelled = true;
      searchGeneration.current++;
    };
  }, [engineTab, current.fen, engineOptions, opened, setEngineMoves, variantEngine]);

  // Cleanup reads the latest committed values so a stale closure never kills an
  // engine another feature still owns.
  const live = useRef({
    variantEngine,
    engineTab,
    kibitzerNeeded,
    gameState,
    enabled,
    isExplainOwned,
    isPlayingEngine,
    fen,
    engineOptions,
  });
  live.current = {
    variantEngine,
    engineTab,
    kibitzerNeeded,
    gameState,
    enabled,
    isExplainOwned,
    isPlayingEngine,
    fen,
    engineOptions,
  };

  useEffect(() => {
    if (!opened) return;
    // Capture the scope this session started on: a tab switch must release the
    // old tab, not the one the live refs already point at.
    const startedEngine = variantEngine;
    const startedTab = engineTab;
    const startedFen = fen;
    const startedOptions = engineOptions;
    return () => {
      // Invalidate queued requests so a restart cannot complete after close.
      searchGeneration.current++;
      const state = live.current;
      if (!startedEngine) return;
      const sameTab = state.engineTab === startedTab;
      if (sameTab && state.gameState === "playing" && state.kibitzerNeeded) {
        // Hand the shared engine session back to the game position while
        // another coach feature still needs it in this tab.
        const generation = ++searchGeneration.current;
        void getBestMoves(
          startedEngine,
          startedTab,
          { t: "Time", c: 800 },
          {
            fen: startedFen,
            moves: [],
            extraOptions: startedOptions,
          },
        )
          .then(() => {
            // A newer session owns the engine now; nothing to hand back.
            if (generation !== searchGeneration.current) return;
          })
          .catch(() => {});
        return;
      }
      // Another coach feature, an analysis engine or Explain Moves still owns it.
      if (state.enabled || state.isExplainOwned || state.isPlayingEngine) return;
      if (sameTab && state.kibitzerNeeded) return;
      // Never leave an on-demand kibitzer running in a hidden or closed tab.
      void killEngine(startedEngine, startedTab).catch(() => {});
    };
  }, [opened, engineTab, variantEngine]);

  useEffect(() => {
    if (!opened) return;
    setNodes({ 0: rootNode(fen) });
    setCurrentId(0);
    setPeek(false);
    setHintLevel("none");
    setDropRole(null);
    setPendingPromotion(null);
    nextId.current = 1;
  }, [fen, opened]);

  useEffect(() => {
    setHintLevel("none");
  }, [currentId]);

  const [currentPos] = useMemo(() => positionFromFen(current.fen, variant), [current.fen, variant]);
  const currentTurn = currentPos?.turn ?? "white";
  const hasPockets = Boolean(currentPos?.pockets);

  // Fit the board to its pane, which is resized by the splitter and the ribbon.
  useEffect(() => {
    if (!opened) return;
    const el = boardSlotRef.current;
    if (!el) return;
    const update = () => {
      const rect = el.getBoundingClientRect();
      const rail = hasPockets ? 102 : 0;
      setBoardSize(Math.max(240, Math.floor(Math.min(rect.width - rail, rect.height))));
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  }, [opened, hasPockets]);

  const [startPos] = useMemo(() => positionFromFen(fen, variant), [fen, variant]);
  const startTurn = startPos?.turn ?? "white";
  const startFullmove = startPos?.fullmoves ?? 1;
  const plyOffset = startTurn === "black" ? 1 : 0;

  const legalDests = useMemo(() => {
    if (!currentPos) return new Map<Key, Key[]>();
    // Chessground needs the standard king-target castling squares too.
    return chessgroundDests(currentPos, {
      chess960: variantInfo(variant).key === "chess960",
    }) as Map<Key, Key[]>;
  }, [currentPos, variant]);

  const pocketPieces = useMemo<PocketMaterial>(() => {
    const result: PocketMaterial = {};
    if (!currentPos?.pockets) return result;
    for (const color of ["white", "black"] as const) {
      const side = currentPos.pockets[color];
      const entries: Record<string, number> = {};
      for (const role of ["queen", "rook", "bishop", "knight", "pawn"] as const) {
        if (side[role] > 0) entries[role] = side[role];
      }
      result[color] = entries;
    }
    return result;
  }, [currentPos]);

  const candidates = useMemo<Candidate[]>(() => {
    const seen = new Set<string>();
    return bestLines.slice(0, 3).flatMap((line, index) => {
      const uci = line.uciMoves[0];
      if (!uci || uci.length < 4) return [];
      // Drops are `P@e4`; keep the same `@role` form the notation nodes use.
      const dropRole = uci[1] === "@" ? ROLE_BY_UCI[uci[0].toLowerCase()] : undefined;
      const from = dropRole ? `@${dropRole}` : uci.slice(0, 2);
      const dest = uci.slice(2, 4);
      const key = `${from}${dest}`;
      if (seen.has(key)) return [];
      seen.add(key);
      return [
        {
          from,
          dest,
          san: line.sanMoves[0] ?? uci,
          rating: index === 0 ? ("green" as const) : ("yellow" as const),
          reason:
            index === 0
              ? t("Calculation.Reason.EngineBestMove")
              : t("Calculation.Reason.EngineLine", { number: index + 1 }),
          dropRole,
        },
      ];
    });
  }, [bestLines, t]);

  const strongCandidates = useMemo(
    () => candidates.filter((candidate) => candidate.rating !== "red"),
    [candidates],
  );

  const unexploredStrong = useMemo(
    () =>
      strongCandidates.filter(
        (candidate) =>
          !current.children.some((id) => {
            const child = nodes[id];
            return child?.from === candidate.from && child.to === candidate.dest;
          }),
      ),
    [current.children, nodes, strongCandidates],
  );

  const lines = useMemo(() => {
    const leaves = Object.values(nodes)
      .filter((node) => node.parentId !== null && node.children.length === 0)
      .map((node) => node.id)
      .sort((a, b) => a - b);
    return leaves.map((leaf) => {
      const path: CalcNode[] = [];
      let id: number | null = leaf;
      while (id !== null) {
        const node: CalcNode | undefined = nodes[id];
        if (!node) break;
        path.push(node);
        id = node.parentId;
      }
      return path.reverse();
    });
  }, [nodes]);

  const hintShapes = useMemo<DrawShape[]>(() => {
    if (hintLevel === "none") return [];
    const target = unexploredStrong[0] ?? strongCandidates[0];
    if (hintLevel === "square") {
      const squares = new Set(
        strongCandidates.map((candidate) => (candidate.dropRole ? candidate.dest : candidate.from)),
      );
      return [...squares].map((square) => ({
        orig: square as DrawShape["orig"],
        brush: "blue",
      }));
    }
    if (!target) return [];
    if (target.dropRole) {
      // A drop has no origin square, so show a ghost piece on its target.
      return [
        {
          orig: target.dest as DrawShape["orig"],
          piece: { role: target.dropRole, color: currentTurn, scale: 0.85 },
        },
      ];
    }
    return [
      {
        orig: target.from as DrawShape["orig"],
        dest: target.dest as DrawShape["orig"],
        brush: "green",
      },
    ];
  }, [hintLevel, strongCandidates, unexploredStrong, currentTurn]);

  const rateEngineMove = useCallback(
    (uci: string): { rating: MoveRating; reason: string } => {
      const lineIndex = bestLines.findIndex(
        (line) => line.uciMoves[0]?.slice(0, 4) === uci.slice(0, 4),
      );
      const rating: MoveRating =
        lineIndex === 0
          ? "green"
          : lineIndex > 0
            ? "yellow"
            : bestLines.length > 0
              ? "red"
              : "yellow";
      const reason =
        bestLines.length === 0
          ? t("Calculation.Reason.NoEvaluation")
          : lineIndex === 0
            ? t("Calculation.Reason.EngineBestMove")
            : lineIndex > 0
              ? t("Calculation.Reason.EngineLine", { number: lineIndex + 1 })
              : t("Calculation.Reason.NotTopLine");
      return { rating, reason };
    },
    [bestLines, t],
  );

  const commitMove = useCallback(
    (orig: Key, dest: Key, promotion?: Role) => {
      const parent = nodes[currentId];
      if (!parent) return;
      const existing = parent.children.find((id) => {
        const child = nodes[id];
        return child?.from === orig && child.to === dest;
      });
      if (existing !== undefined) {
        setCurrentId(existing);
        return;
      }
      const [pos] = positionFromFen(parent.fen, variant);
      if (!pos) return;
      const from = parseSquare(orig);
      const to = parseSquare(dest);
      if (from === undefined || to === undefined) return;

      const piece = pos.board.get(from);
      const promotes =
        piece?.role === "pawn" && (Math.floor(to / 8) === 7 || Math.floor(to / 8) === 0);
      const move: Move = promotes ? { from, to, promotion: promotion ?? "queen" } : { from, to };
      if (!isNormal(move) || !pos.isLegal(move)) return;

      const san = makeSan(pos, move);
      const next = pos.clone();
      next.play(move);
      const nextFen = makeFen(next.toSetup());
      const { rating, reason } = rateEngineMove(`${orig}${dest}`);
      const id = nextId.current++;

      setNodes((prev) => ({
        ...prev,
        [currentId]: {
          ...prev[currentId],
          children: [...prev[currentId].children, id],
        },
        [id]: {
          id,
          parentId: currentId,
          from: orig,
          to: dest,
          uci: makeUci(move),
          san,
          fen: nextFen,
          legal: true,
          rating,
          reason,
          children: [],
        },
      }));
      setCurrentId(id);
    },
    [currentId, nodes, rateEngineMove, variant],
  );

  const addMove = useCallback(
    (orig: Key, dest: Key) => {
      const parent = nodes[currentId];
      if (!parent) return;
      const [pos] = positionFromFen(parent.fen, variant);
      if (!pos) return;
      const from = parseSquare(orig);
      const to = parseSquare(dest);
      if (from === undefined || to === undefined) return;
      const piece = pos.board.get(from);
      if (piece?.role === "pawn" && (Math.floor(to / 8) === 7 || Math.floor(to / 8) === 0)) {
        setPendingPromotion({ from, to });
        return;
      }
      commitMove(orig, dest);
    },
    [commitMove, currentId, nodes, variant],
  );

  const addDrop = useCallback(
    (role: Role, to: Square) => {
      const parent = nodes[currentId];
      if (!parent) return;
      const [pos] = positionFromFen(parent.fen, variant);
      if (!pos) return;
      const move: DropMove = { role, to };
      if (!pos.isLegal(move)) return;
      const key = squareName(to) as Key;
      const existing = parent.children.find((id) => {
        const child = nodes[id];
        return child?.from === `@${role}` && child.to === key;
      });
      if (existing !== undefined) {
        setCurrentId(existing);
        return;
      }
      const san = makeSan(pos, move);
      const next = pos.clone();
      next.play(move);
      const { rating, reason } = rateEngineMove(`${UCI_BY_ROLE[role]}@${key}`);
      const id = nextId.current++;
      setNodes((prev) => ({
        ...prev,
        [currentId]: {
          ...prev[currentId],
          children: [...prev[currentId].children, id],
        },
        [id]: {
          id,
          parentId: currentId,
          from: `@${role}`,
          to: key,
          uci: makeUci(move),
          san,
          fen: makeFen(next.toSetup()),
          legal: true,
          rating,
          reason,
          children: [],
        },
      }));
      setCurrentId(id);
    },
    [currentId, nodes, rateEngineMove, variant],
  );

  const dropPocketPiece = useCallback(
    (event: DragEvent<HTMLDivElement>) => {
      if (!currentPos) return;
      const role = event.dataTransfer.getData("text/plain") as Role;
      if (!["queen", "rook", "bishop", "knight", "pawn"].includes(role)) return;
      event.preventDefault();
      if (!boardAreaRef.current) return;
      const rect = boardAreaRef.current.getBoundingClientRect();
      const to = squareFromBoardPoint(event.clientX, event.clientY, rect, "white");
      if (to !== undefined) {
        addDrop(role, to);
        setDropRole(null);
      }
    },
    [addDrop, currentPos],
  );

  const stepBack = useCallback(() => {
    const parent = nodes[currentId]?.parentId;
    if (parent !== null && parent !== undefined) setCurrentId(parent);
  }, [currentId, nodes]);

  const stepForward = useCallback(() => {
    const child = nodes[currentId]?.children[0];
    if (child !== undefined) setCurrentId(child);
  }, [currentId, nodes]);

  const reset = useCallback(() => {
    setNodes({ 0: rootNode(fen) });
    setCurrentId(0);
    setHintLevel("none");
    nextId.current = 1;
  }, [fen]);

  const cycleHint = useCallback(() => {
    setHintLevel((level) => (level === "none" ? "square" : level === "square" ? "move" : "none"));
  }, []);

  const copyLine = useCallback(() => {
    const path: CalcNode[] = [];
    let id: number | null = currentId;
    while (id !== null) {
      const node: CalcNode | undefined = nodes[id];
      if (!node) break;
      path.push(node);
      id = node.parentId;
    }
    const line = path
      .reverse()
      .filter((node) => node.parentId !== null)
      .map((node, index) => {
        const ply = index + plyOffset;
        const moveNo = startFullmove + Math.floor(ply / 2);
        return ply % 2 === 0 ? `${moveNo}. ${node.san}` : node.san;
      })
      .join(" ");
    void navigator.clipboard.writeText(line);
  }, [currentId, nodes, plyOffset, startFullmove]);

  useEffect(() => {
    if (!opened) return;
    const onKeyDown = (event: KeyboardEvent) => {
      // The split divider handles its own arrow keys.
      if (event.defaultPrevented) return;
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      } else if (event.key === "ArrowLeft") {
        event.preventDefault();
        stepBack();
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        stepForward();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [opened, onClose, stepBack, stepForward]);

  if (!opened) return null;

  const hasEngineLines = bestLines.length > 0;

  return (
    <div
      className={wbClasses.workbench}
      role="dialog"
      aria-label={t("Calculation.Assisted.Title")}
      style={{ position: "fixed", inset: 0, zIndex: 900 }}
    >
      <section className={wbClasses.ribbon} aria-label={t("Calculation.Assisted.Ribbon")}>
        <div className={wbClasses.ribbonTabs}>
          <button
            type="button"
            className={wbClasses.ribbonTab}
            data-active="true"
            onClick={() => setCollapsed(false)}
            onDoubleClick={() => setCollapsed((value) => !value)}
            title={t("Calculation.Ribbon.ToggleCollapsed")}
          >
            {t("Calculation.Assisted.Title")}
          </button>
          <div className={wbClasses.ribbonTabsSpacer} />
          <button
            type="button"
            className={wbClasses.ribbonStyleBtn}
            onClick={onClose}
            title={t("Calculation.Assisted.CloseHint")}
          >
            <IconX size={12} /> {t("Calculation.Close")}
          </button>
        </div>

        {!collapsed && (
          <div className={wbClasses.ribbonPanel}>
            {/* Navigation */}
            <div className={wbClasses.ribbonGroup}>
              <div className={wbClasses.ribbonGroupBody}>
                <button
                  type="button"
                  className={wbClasses.ribbonBig}
                  disabled={current.parentId === null}
                  onClick={stepBack}
                >
                  <span className={wbClasses.ribbonBigIcon} data-flat="true">
                    <IconArrowLeft size={26} stroke={1.8} />
                  </span>
                  <span className={wbClasses.ribbonBigLabel}>{t("Calculation.Back")}</span>
                </button>
                <button
                  type="button"
                  className={wbClasses.ribbonBig}
                  disabled={current.children.length === 0}
                  onClick={stepForward}
                >
                  <span className={wbClasses.ribbonBigIcon} data-flat="true">
                    <IconArrowRight size={26} stroke={1.8} />
                  </span>
                  <span className={wbClasses.ribbonBigLabel}>{t("Calculation.Forward")}</span>
                </button>
                <div className={wbClasses.ribbonSmallList}>
                  <button
                    type="button"
                    className={wbClasses.ribbonSmall}
                    disabled={currentId === 0}
                    onClick={() => setCurrentId(0)}
                  >
                    <span className={wbClasses.ribbonSmallIcon}>
                      <IconChevronsLeft size={14} />
                    </span>
                    <span>{t("Calculation.Start")}</span>
                  </button>
                  <button
                    type="button"
                    className={wbClasses.ribbonSmall}
                    disabled={current.parentId === null}
                    onClick={copyLine}
                  >
                    <span className={wbClasses.ribbonSmallIcon}>
                      <IconCopy size={14} />
                    </span>
                    <span>{t("Calculation.CopyLine")}</span>
                  </button>
                </div>
              </div>
              <div className={wbClasses.ribbonGroupLabel}>{t("Calculation.Navigation")}</div>
            </div>

            {/* View */}
            <div className={wbClasses.ribbonGroup}>
              <div className={wbClasses.ribbonGroupBody}>
                <button
                  type="button"
                  className={wbClasses.ribbonBig}
                  data-active={peek ? "true" : undefined}
                  onClick={() => setPeek((value) => !value)}
                >
                  <span className={wbClasses.ribbonBigIcon} data-flat="true">
                    {peek ? (
                      <IconEyeOff size={26} stroke={1.8} />
                    ) : (
                      <IconEye size={26} stroke={1.8} />
                    )}
                  </span>
                  <span className={wbClasses.ribbonBigLabel}>
                    {peek ? t("Calculation.HidePosition") : t("Calculation.PeekPosition")}
                  </span>
                </button>
                <button
                  type="button"
                  className={wbClasses.ribbonBig}
                  disabled={strongCandidates.length === 0}
                  onClick={cycleHint}
                >
                  <span className={wbClasses.ribbonBigIcon} data-flat="true">
                    <IconBulb size={26} stroke={1.8} />
                  </span>
                  <span className={wbClasses.ribbonBigLabel}>
                    {hintLevel === "none"
                      ? t("Calculation.Hint")
                      : hintLevel === "square"
                        ? t("Calculation.Hint.Piece")
                        : t("Calculation.Hint.Move")}
                  </span>
                </button>
              </div>
              <div className={wbClasses.ribbonGroupLabel}>{t("Calculation.View")}</div>
            </div>

            {/* Session */}
            <div className={wbClasses.ribbonGroup}>
              <div className={wbClasses.ribbonGroupBody}>
                <button type="button" className={wbClasses.ribbonBig} onClick={reset}>
                  <span className={wbClasses.ribbonBigIcon} data-flat="true">
                    <IconRefresh size={26} stroke={1.8} />
                  </span>
                  <span className={wbClasses.ribbonBigLabel}>
                    {t("Calculation.NewCalculation")}
                  </span>
                </button>
                <button type="button" className={wbClasses.ribbonBig} onClick={onClose}>
                  <span
                    className={wbClasses.ribbonBigIcon}
                    data-flat="true"
                    style={{ ["--icon-accent" as string]: "#b52828" }}
                  >
                    <IconX size={26} stroke={2} />
                  </span>
                  <span className={wbClasses.ribbonBigLabel}>{t("Calculation.Quit")}</span>
                </button>
              </div>
              <div className={wbClasses.ribbonGroupLabel}>{t("Calculation.Session")}</div>
            </div>
          </div>
        )}
      </section>

      <div className={wbClasses.workspace}>
        <ResizableSplit
          storageKey="assisted-calculation"
          defaultPercent={50}
          minPercent={25}
          maxPercent={75}
          style={{ flex: 1, minHeight: 0, padding: 12 }}
        >
          <section className={classes.boardColumn} aria-label={t("Calculation.PositionBoard")}>
            <div ref={boardSlotRef} className={classes.boardSlot}>
              <div className={classes.boardRow}>
                <div
                  ref={boardAreaRef}
                  className={classes.boardFrame}
                  style={{ width: boardSize, height: boardSize }}
                  onDragOver={(event) => {
                    if (currentPos?.pockets) event.preventDefault();
                  }}
                  onDrop={dropPocketPiece}
                  onPointerDown={(event) => {
                    if (event.button === 2) setPeek(true);
                  }}
                  onPointerUp={() => setPeek(false)}
                  onPointerLeave={() => setPeek(false)}
                  onContextMenu={(event) => event.preventDefault()}
                >
                  <div className={calcClasses.boardStack} style={{ width: "100%", height: "100%" }}>
                    {!peek && (
                      <div className={calcClasses.frozenVisualLayer}>
                        <Chessground
                          fen={fen}
                          coordinates
                          viewOnly
                          highlight={{ lastMove: false, check: false }}
                          drawable={{ enabled: false }}
                        />
                      </div>
                    )}
                    <div
                      className={`${calcClasses.interactiveLayer} ${
                        peek ? "" : calcClasses.blindInputLayer
                      }`}
                    >
                      <Chessground
                        fen={current.fen}
                        coordinates={peek}
                        turnColor={currentTurn}
                        highlight={{ lastMove: peek, check: peek }}
                        drawable={{ enabled: false, visible: true, autoShapes: hintShapes }}
                        movable={{
                          free: false,
                          color: currentTurn,
                          dests: legalDests,
                          showDests: peek,
                          events: { after: addMove },
                        }}
                        events={{
                          select: (key) => {
                            if (!dropRole) return;
                            const square = parseSquare(key);
                            if (
                              square !== undefined &&
                              currentPos?.isLegal({ role: dropRole, to: square })
                            ) {
                              addDrop(dropRole, square);
                              setDropRole(null);
                            }
                          },
                        }}
                      />
                    </div>
                    <PromotionModal
                      pendingMove={pendingPromotion}
                      cancelMove={() => setPendingPromotion(null)}
                      confirmMove={(role) => {
                        if (!pendingPromotion) return;
                        commitMove(
                          squareName(pendingPromotion.from) as Key,
                          squareName(pendingPromotion.to) as Key,
                          role,
                        );
                        setPendingPromotion(null);
                      }}
                      turn={currentTurn}
                      orientation="white"
                      allowKing={rulesFromVariant(variant) === "antichess"}
                    />
                  </div>
                </div>

                {currentPos?.pockets && (
                  <PocketRail
                    pockets={pocketPieces}
                    turn={currentTurn}
                    orientation="white"
                    dropRole={dropRole}
                    onSelect={setDropRole}
                  />
                )}
              </div>
            </div>

            <div className={classes.legend} aria-label={t("Calculation.MoveQualityLegend")}>
              {(["green", "yellow", "red"] as const).map((rating) => (
                <span key={rating} className={classes.legendItem} data-rating={rating}>
                  <span className={classes.legendSwatch} aria-hidden="true" />
                  {t(RATING_META[rating].labelKey)}
                </span>
              ))}
            </div>
          </section>

          <section className={classes.sidePanel} aria-label={t("Calculation.Notation")}>
            {(engineMissingReason || engineError) && (
              <Alert
                color="yellow"
                icon={<IconAlertCircle size={16} />}
                title={
                  engineMissingReason
                    ? t("Calculation.EngineUnavailable")
                    : t("Calculation.EngineError")
                }
                m="xs"
                mb={0}
              >
                {engineMissingReason ?? engineError}
              </Alert>
            )}
            <div className={classes.panelHeader}>
              <div className={classes.panelHeading}>
                <span className={classes.panelTitle}>{t("Calculation.Notation")}</span>
                <span className={classes.panelMeta}>
                  {currentTurn === "white" ? t("Fen.WhiteToMove") : t("Fen.BlackToMove")} ·{" "}
                  {t("Calculation.LineCount", { count: lines.length })}
                </span>
              </div>
              <span
                className={classes.sourceChip}
                data-engine={hasEngineLines || undefined}
                title={
                  hasEngineLines
                    ? t("Calculation.EngineGuides", {
                        engine: variantEngine?.name ?? t("Common.Engine"),
                      })
                    : (engineMissingReason ?? t("Calculation.WaitingForAnalysis"))
                }
              >
                {hasEngineLines
                  ? t("Calculation.EngineHints")
                  : variantEngine
                    ? t("Calculation.WaitingForEngine")
                    : t("Calculation.NoEngine")}
              </span>
            </div>

            <ScrollArea className={classes.scrollArea} offsetScrollbars scrollbarSize={6}>
              <Stack gap="sm" p="xs">
                {lines.length === 0 ? (
                  <div className={classes.emptyState}>
                    <span className={classes.emptyIcon} aria-hidden="true">
                      <IconTargetArrow size={20} stroke={1.6} />
                    </span>
                    <span className={classes.emptyTitle}>{t("Calculation.StartCalculating")}</span>
                    <span className={classes.emptyText}>
                      {t("Calculation.StartCalculatingHint")}
                    </span>
                  </div>
                ) : (
                  <Stack gap={5}>
                    {lines.map((line, lineIndex) => {
                      const active = line.some((node) => node.id === currentId);
                      return (
                        <Paper
                          key={`${lineIndex}-${line[line.length - 1]?.id}`}
                          withBorder
                          p={6}
                          radius="xs"
                          bg={active ? "var(--ui-accent-soft)" : undefined}
                        >
                          <Group gap={3}>
                            {line.map((node, index) => {
                              const ply = index + plyOffset;
                              const moveNo = startFullmove + Math.floor(ply / 2);
                              return (
                                <Button
                                  key={node.id}
                                  size="compact-xs"
                                  variant={node.id === currentId ? "filled" : "light"}
                                  color={RATING_META[node.rating].color}
                                  onClick={() => setCurrentId(node.id)}
                                  title={`${node.uci} · ${node.reason || t(RATING_META[node.rating].labelKey)}`}
                                >
                                  {ply % 2 === 0 ? `${moveNo}. ` : ""}
                                  {node.san}
                                </Button>
                              );
                            })}
                          </Group>
                        </Paper>
                      );
                    })}
                  </Stack>
                )}

                <Divider />

                <div>
                  <Group justify="space-between" mb={4}>
                    <Text size="xs" fw={600}>
                      {t("Calculation.CandidateHelper")}
                    </Text>
                    <Badge size="xs" variant="light">
                      {t("Calculation.StrongCount", { count: strongCandidates.length })}
                    </Badge>
                  </Group>
                  <Text size="xs" c="dimmed">
                    {engineMissingReason
                      ? t("Calculation.Candidate.InstallEngine")
                      : !currentPos
                        ? t("Calculation.Candidate.InvalidPosition")
                        : bestLines.length === 0
                          ? t("Calculation.Candidate.Waiting")
                          : candidates.length === 0
                            ? t("Calculation.Candidate.None")
                            : unexploredStrong.length > 0
                              ? t("Calculation.Candidate.NotExplored", {
                                  count: unexploredStrong.length,
                                })
                              : t("Calculation.Candidate.NoneLeft")}
                  </Text>
                  <Group gap="xs" mt={6}>
                    <Button
                      size="compact-xs"
                      variant="light"
                      leftSection={<IconBulb size={13} />}
                      disabled={strongCandidates.length === 0}
                      onClick={cycleHint}
                    >
                      {hintLevel === "none"
                        ? t("Calculation.Hint")
                        : hintLevel === "square"
                          ? t("Calculation.Hint.Piece")
                          : t("Calculation.Hint.Move")}
                    </Button>
                    <Text size="xs" c="dimmed">
                      {hintLevel === "none"
                        ? t("Calculation.Hint.Cycle")
                        : hintLevel === "square"
                          ? t("Calculation.Hint.PieceMarked")
                          : t("Calculation.Hint.MoveMarked")}
                    </Text>
                  </Group>
                </div>

                {current.parentId !== null && (
                  <>
                    <Divider />
                    <Paper withBorder p="xs" radius="xs">
                      <Group gap="xs" mb={3}>
                        <Badge size="xs" variant="light" color={RATING_META[current.rating].color}>
                          {current.san} · {t(RATING_META[current.rating].labelKey)}
                        </Badge>
                        <Text size="xs" c="dimmed">
                          {current.uci}
                        </Text>
                      </Group>
                      <Text size="xs" c="dimmed">
                        {current.reason || t("Calculation.NoAssessment")}
                      </Text>
                    </Paper>
                  </>
                )}
              </Stack>
            </ScrollArea>
          </section>
        </ResizableSplit>
      </div>

      <footer className={wbClasses.statusBar}>
        <span className={wbClasses.statusItem}>{t("Calculation.Status.PeekHint")}</span>
        <span className={wbClasses.statusSpacer} />
        <span className={wbClasses.statusItem}>
          {currentTurn === "white" ? t("Fen.WhiteToMove") : t("Fen.BlackToMove")}
        </span>
        <span className={wbClasses.statusItem}>
          {peek ? t("Calculation.PositionRevealed") : t("Calculation.BlindInput")}
        </span>
        <span className={wbClasses.statusItem}>
          {t("Calculation.LineCount", { count: lines.length })}
        </span>
      </footer>
    </div>
  );
}
