import type { DrawShape } from "@lichess-org/chessground/draw";
import type { Key } from "@lichess-org/chessground/types";
import {
  Alert,
  Badge,
  Button,
  Divider,
  Group,
  Modal,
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
  IconCopy,
  IconEye,
  IconEyeOff,
  IconRefresh,
  IconTargetArrow,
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
import { makeFen } from "chessops/fen";
import { makeSan } from "chessops/san";
import { useAtom, useAtomValue } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState, type DragEvent } from "react";
import { type BestMoves, events } from "@/bindings";
import { Chessground } from "@/chessground/Chessground";
import {
  activeTabAtom,
  engineMovesFamily,
  enginesAtom,
  primaryKibitzerFamily,
} from "@/state/atoms";
import { positionFromFen, squareFromBoardPoint } from "@/utils/chessops";
import { getBestMoves } from "@/utils/engines";
import { rulesFromVariant, variantInfo } from "@/utils/variants";
import PromotionModal from "../boards/PromotionModal";
import { PocketRail, type PocketMaterial } from "../boards/PocketRail";
import calcClasses from "./CalculationTrainingWindow.module.css";
import classes from "./AssistedCalculationModal.module.css";

type MoveRating = "green" | "yellow" | "red";
type HintLevel = "none" | "square" | "move";

const RATING_META: Record<MoveRating, { label: string; color: string }> = {
  green: { label: "Strong", color: "teal" },
  yellow: { label: "Playable", color: "yellow" },
  red: { label: "Risky", color: "red" },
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
  from: string;
  dest: string;
  san: string;
  rating: MoveRating;
  reason: string;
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

export function AssistedCalculationModal({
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
  const activeTab = useAtomValue(activeTabAtom);
  const engines = useAtomValue(enginesAtom);
  const [nodes, setNodes] = useState<Record<number, CalcNode>>(() => ({ 0: rootNode(fen) }));
  const [currentId, setCurrentId] = useState(0);
  const [peek, setPeek] = useState(false);
  const [hintLevel, setHintLevel] = useState<HintLevel>("none");
  const [dropRole, setDropRole] = useState<Role | null>(null);
  const [pendingPromotion, setPendingPromotion] = useState<NormalMove | null>(null);
  const [engineError, setEngineError] = useState<string | null>(null);
  const nextId = useRef(1);
  const boardAreaRef = useRef<HTMLDivElement | null>(null);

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
  const engineMissingReason = useMemo(() => {
    if (variantEngine) return null;
    if (localEngines.length === 0) {
      return "No chess engine is installed. Install one from the Engines page to use engine-based candidate hints.";
    }
    if (!localEngines.some((engine) => engine.loaded)) {
      return "No engine is loaded. Load an engine in the Engines panel to use engine-based candidate hints.";
    }
    return `No loaded kibitzer is compatible with ${variantInfo(variant).label}. Load a variant-capable engine such as Fairy-Stockfish, or free the playing engine by loading another kibitzer.`;
  }, [localEngines, variant, variantEngine]);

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
        .filter((setting) => !["uci_variant", "multipv"].includes(setting.name.toLowerCase()))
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
        if (cancelled || !result) return;
        const [, lines] = result;
        setEngineMoves((prev) => {
          const next = new Map(prev);
          next.set(`${current.fen}:`, lines);
          return next;
        });
      })
      .catch((err) => {
        if (!cancelled) setEngineError(err instanceof Error ? err.message : String(err));
      });
    return () => {
      cancelled = true;
    };
  }, [engineTab, current.fen, engineOptions, opened, setEngineMoves, variantEngine]);

  useEffect(() => {
    if (!opened || !variantEngine) return;
    return () => {
      // Hand the shared engine session back to the game position.
      void getBestMoves(
        variantEngine,
        engineTab,
        { t: "Time", c: 800 },
        {
          fen,
          moves: [],
          extraOptions: engineOptions,
        },
      ).catch(() => {});
    };
  }, [engineOptions, engineTab, fen, opened, variantEngine]);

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

  const [startPos] = useMemo(() => positionFromFen(fen, variant), [fen, variant]);
  const startTurn = startPos?.turn ?? "white";
  const startFullmove = startPos?.fullmoves ?? 1;
  const plyOffset = startTurn === "black" ? 1 : 0;

  const legalDests = useMemo(() => {
    const map = new Map<Key, Key[]>();
    if (!currentPos) return map;
    for (const [from, dests] of currentPos.allDests()) {
      map.set(
        squareName(from) as Key,
        [...dests].map((dest) => squareName(dest) as Key),
      );
    }
    return map;
  }, [currentPos]);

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
      const from = uci.slice(0, 2);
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
          reason: index === 0 ? "Engine best move" : `Engine line ${index + 1}`,
        },
      ];
    });
  }, [bestLines]);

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
      return [...new Set(strongCandidates.map((candidate) => candidate.from))].map((from) => ({
        orig: from as DrawShape["orig"],
        brush: "blue",
      }));
    }
    return target
      ? [
          {
            orig: target.from as DrawShape["orig"],
            dest: target.dest as DrawShape["orig"],
            brush: "green",
          },
        ]
      : [];
  }, [hintLevel, strongCandidates, unexploredStrong]);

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
      const uci = `${orig}${dest}`;
      const lineIndex = bestLines.findIndex((line) => line.uciMoves[0]?.slice(0, 4) === uci);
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
          ? "No engine evaluation"
          : lineIndex === 0
            ? "Engine best move"
            : lineIndex > 0
              ? `Engine line ${lineIndex + 1}`
              : "Not in the engine's top lines";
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
    [bestLines, currentId, nodes, variant],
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
          rating: "yellow",
          reason: "Dropped from hand",
          children: [],
        },
      }));
      setCurrentId(id);
    },
    [currentId, nodes, variant],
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

  const hasEngineLines = bestLines.length > 0;

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      classNames={{
        content: classes.modalContent,
        header: classes.modalHeader,
        title: classes.modalTitle,
        body: classes.modalBody,
      }}
      title={
        <div className={classes.titleGroup}>
          <span className={classes.titleIcon} aria-hidden="true">
            <IconTargetArrow size={17} stroke={1.8} />
          </span>
          <div className={classes.titleCopy}>
            <span className={classes.titleText}>Assisted Calculation</span>
            <span className={classes.titleSubtitle}>
              Enter moves blindly. The board stays frozen; right-click to peek at the position.
            </span>
          </div>
        </div>
      }
      size={760}
      centered
      padding="lg"
    >
      {(engineMissingReason || engineError) && (
        <Alert
          color="yellow"
          icon={<IconAlertCircle size={16} />}
          title={engineMissingReason ? "Engine unavailable" : "Engine error"}
          mx="md"
          mt="md"
          mb={0}
        >
          {engineMissingReason ?? engineError}
        </Alert>
      )}

      <div className={classes.layout}>
        <section className={classes.boardColumn} aria-label="Position board">
          <div
            ref={boardAreaRef}
            className={classes.boardFrame}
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

          <div className={classes.legend} aria-label="Move quality legend">
            {(["green", "yellow", "red"] as const).map((rating) => (
              <span key={rating} className={classes.legendItem} data-rating={rating}>
                <span className={classes.legendSwatch} aria-hidden="true" />
                {RATING_META[rating].label}
              </span>
            ))}
          </div>

          <Group gap="xs" grow>
            <Button
              size="compact-sm"
              variant="default"
              leftSection={<IconArrowLeft size={15} />}
              disabled={current.parentId === null}
              onClick={stepBack}
            >
              Back
            </Button>
            <Button
              size="compact-sm"
              variant="default"
              rightSection={<IconArrowRight size={15} />}
              disabled={current.children.length === 0}
              onClick={stepForward}
            >
              Forward
            </Button>
          </Group>
        </section>

        <section className={classes.sidePanel} aria-label="Calculation notation">
          <div className={classes.panelHeader}>
            <div className={classes.panelHeading}>
              <span className={classes.panelTitle}>Calculation notation</span>
              <span className={classes.panelMeta}>
                {currentTurn === "white" ? "White" : "Black"} to move · {lines.length}{" "}
                {lines.length === 1 ? "line" : "lines"}
              </span>
            </div>
            <span
              className={classes.sourceChip}
              data-engine={hasEngineLines || undefined}
              title={
                hasEngineLines
                  ? `${variantEngine?.name ?? "Engine"} analysis guides the candidate helper`
                  : (engineMissingReason ?? "Waiting for engine analysis")
              }
            >
              {hasEngineLines ? "Engine hints" : variantEngine ? "Waiting for engine" : "No engine"}
            </span>
          </div>

          <ScrollArea className={classes.scrollArea} offsetScrollbars scrollbarSize={6}>
            <Stack gap="sm" p="xs">
              {lines.length === 0 ? (
                <div className={classes.emptyState}>
                  <span className={classes.emptyIcon} aria-hidden="true">
                    <IconTargetArrow size={20} stroke={1.6} />
                  </span>
                  <span className={classes.emptyTitle}>Start calculating</span>
                  <span className={classes.emptyText}>
                    Move pieces on the board. The moves appear here, but the board stays on the
                    starting position so you have to visualise the result.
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
                                title={`${node.uci} · ${node.reason || RATING_META[node.rating].label}`}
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
                    Candidate helper
                  </Text>
                  <Badge size="xs" variant="light">
                    {strongCandidates.length} strong
                  </Badge>
                </Group>
                <Text size="xs" c="dimmed">
                  {engineMissingReason
                    ? "Install a compatible engine to get candidate hints."
                    : !currentPos
                      ? "This position cannot be evaluated."
                      : bestLines.length === 0
                        ? "Waiting for the engine to analyse this position…"
                        : candidates.length === 0
                          ? "The engine has no candidate moves here."
                          : unexploredStrong.length > 0
                            ? `${unexploredStrong.length} strong candidate${
                                unexploredStrong.length === 1 ? "" : "s"
                              } not explored yet from this position.`
                            : "No strong candidates left unexplored here."}
                </Text>
                <Group gap="xs" mt={6}>
                  <Button
                    size="compact-xs"
                    variant="light"
                    leftSection={<IconBulb size={13} />}
                    disabled={strongCandidates.length === 0}
                    onClick={() =>
                      setHintLevel((level) =>
                        level === "none" ? "square" : level === "square" ? "move" : "none",
                      )
                    }
                  >
                    {hintLevel === "none"
                      ? "Hint"
                      : hintLevel === "square"
                        ? "Hint: piece"
                        : "Hint: move"}
                  </Button>
                  <Text size="xs" c="dimmed">
                    {hintLevel === "none"
                      ? "Hints cycle piece → move → off."
                      : hintLevel === "square"
                        ? "A candidate piece is marked in blue."
                        : "A candidate move is shown in green."}
                  </Text>
                </Group>
              </div>

              {current.parentId !== null && (
                <>
                  <Divider />
                  <Paper withBorder p="xs" radius="xs">
                    <Group gap="xs" mb={3}>
                      <Badge size="xs" variant="light" color={RATING_META[current.rating].color}>
                        {current.san} · {RATING_META[current.rating].label}
                      </Badge>
                      <Text size="xs" c="dimmed">
                        {current.uci}
                      </Text>
                    </Group>
                    <Text size="xs" c="dimmed">
                      {current.reason || "No detailed assessment for this move."}
                    </Text>
                  </Paper>
                </>
              )}
            </Stack>
          </ScrollArea>
        </section>
      </div>

      <div className={classes.footer}>
        <span className={classes.footerHint}>
          Right-click the board to peek. Arrow keys move through the line.
        </span>
        <Group gap="xs">
          <Button
            variant="default"
            size="xs"
            leftSection={<IconRefresh size={14} />}
            onClick={reset}
          >
            New
          </Button>
          <Button
            variant="default"
            size="xs"
            leftSection={<IconCopy size={14} />}
            disabled={current.parentId === null}
            onClick={copyLine}
          >
            Copy line
          </Button>
          <Button
            variant="default"
            size="xs"
            leftSection={peek ? <IconEyeOff size={14} /> : <IconEye size={14} />}
            onClick={() => setPeek((value) => !value)}
          >
            {peek ? "Hide" : "Peek"}
          </Button>
          <Button variant="default" size="xs" radius="xs" onClick={onClose}>
            Close
          </Button>
        </Group>
      </div>
    </Modal>
  );
}
