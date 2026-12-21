import { Badge, Button, Paper, ScrollArea, Stack, Text } from "@mantine/core";
import { notifications } from "@mantine/notifications";
import {
  IconArrowBackUp,
  IconArrowLeft,
  IconArrowRight,
  IconCheck,
  IconChevronsLeft,
  IconCopy,
  IconEye,
  IconEyeOff,
  IconRefresh,
  IconX,
} from "@tabler/icons-react";
import { Chessground } from "@/chessground/Chessground";
import type { Key } from "@lichess-org/chessground/types";
import { makeUci, parseSquare, type Move, type NormalMove, type Role } from "chessops";
import { INITIAL_FEN, makeFen } from "chessops/fen";
import { makeSan } from "chessops/san";
import { useCallback, useEffect, useMemo, useRef, useState, type DragEvent } from "react";
import { positionFromFen, squareFromBoardPoint } from "@/utils/chessops";
import PromotionModal from "../boards/PromotionModal";
import { PocketRail, type PocketMaterial } from "../boards/PocketRail";
import classes from "../Workbench.module.css";
import calcClasses from "./CalculationTrainingWindow.module.css";

interface CalcMoveEntry {
  from: string;
  to: string;
  uci: string;
  san: string;
  legal: boolean;
  error?: string;
  resultingFen: string;
}

type RawMove = { from: string; to: string; promotion?: Role; role?: Role };

function evaluateCalculatedLine(startFen: string, rawMoves: RawMove[], variant?: string | null) {
  const [pos, err] = positionFromFen(startFen, variant);
  if (!pos || err) {
    return {
      entries: [] as CalcMoveEntry[],
      finalFen: startFen,
      allLegal: false,
      illegalCount: 0,
      turn: "white" as "white" | "black",
    };
  }

  const entries: CalcMoveEntry[] = [];
  let broken = false;
  let illegalCount = 0;

  for (const raw of rawMoves) {
    const toSq = parseSquare(raw.to);
    const currentFen = makeFen(pos.toSetup());
    if (toSq === undefined || broken) {
      illegalCount += 1;
      entries.push({
        from: raw.from,
        to: raw.to,
        uci: `${raw.from}${raw.to}`,
        san: `${raw.from}${raw.to}`,
        legal: false,
        error: broken ? "Earlier move in line was illegal" : "Invalid square",
        resultingFen: currentFen,
      });
      continue;
    }

    let move: Move;
    if (raw.role) {
      move = { role: raw.role, to: toSq };
    } else {
      const fromSq = parseSquare(raw.from);
      if (fromSq === undefined) {
        illegalCount += 1;
        entries.push({
          from: raw.from,
          to: raw.to,
          uci: `${raw.from}${raw.to}`,
          san: `${raw.from}${raw.to}`,
          legal: false,
          error: "Invalid square",
          resultingFen: currentFen,
        });
        continue;
      }
      const piece = pos.board.get(fromSq);
      const needsPromo =
        piece?.role === "pawn" && (Math.floor(toSq / 8) === 7 || Math.floor(toSq / 8) === 0);
      move = {
        from: fromSq,
        to: toSq,
        ...(needsPromo ? { promotion: raw.promotion ?? "queen" } : {}),
      };
    }

    if (!pos.isLegal(move)) {
      broken = true;
      illegalCount += 1;
      entries.push({
        from: raw.from,
        to: raw.to,
        uci: makeUci(move),
        san: `${raw.from}-${raw.to}?`,
        legal: false,
        error: "Illegal move from visualized position",
        resultingFen: currentFen,
      });
      continue;
    }

    const san = makeSan(pos, move);
    pos.play(move);
    entries.push({
      from: raw.from,
      to: raw.to,
      uci: makeUci(move),
      san,
      legal: true,
      resultingFen: makeFen(pos.toSetup()),
    });
  }

  return {
    entries,
    finalFen: makeFen(pos.toSetup()),
    allLegal: illegalCount === 0,
    illegalCount,
    turn: pos.turn,
  };
}

export function CalculationTrainingWindow({
  opened,
  initialFen,
  variant,
  onClose,
}: {
  opened: boolean;
  initialFen?: string;
  variant?: string | null;
  onClose: () => void;
}) {
  const startFen = initialFen || INITIAL_FEN;
  const [rawMoves, setRawMoves] = useState<RawMove[]>([]);
  const [cursor, setCursor] = useState<number>(0);
  const [checked, setChecked] = useState<boolean>(false);
  const [peekBoard, setPeekBoard] = useState<boolean>(false);
  const [collapsed, setCollapsed] = useState<boolean>(false);
  const [dropRole, setDropRole] = useState<Role | null>(null);
  const [pendingPromotion, setPendingPromotion] = useState<NormalMove | null>(null);
  const [statusMsg, setStatusMsg] = useState(
    "Ready — pieces move mentally while board stays frozen (use Peek Result to reveal)",
  );
  const boardSlotRef = useRef<HTMLDivElement | null>(null);
  const boardAreaRef = useRef<HTMLDivElement | null>(null);
  const [boardSize, setBoardSize] = useState<number>(520);

  useEffect(() => {
    if (!opened) return;
    const el = boardSlotRef.current;
    if (!el) return;
    const update = () => {
      const rect = el.getBoundingClientRect();
      const next = Math.max(240, Math.floor(Math.min(rect.width, rect.height)));
      setBoardSize(next);
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, [opened, collapsed]);

  useEffect(() => {
    if (!opened) return;
    setRawMoves([]);
    setCursor(0);
    setChecked(false);
    setPeekBoard(false);
    setDropRole(null);
    setPendingPromotion(null);
    setStatusMsg("Ready — pieces move mentally while board stays frozen (use Peek Result to reveal)");
  }, [opened, startFen]);

  const evaluated = useMemo(
    () => evaluateCalculatedLine(startFen, rawMoves, variant),
    [startFen, rawMoves, variant],
  );

  // The REAL underlying position at the current cursor (advances with every move!).
  const currentRealFen = useMemo(() => {
    if (cursor <= 0) return startFen;
    return evaluated.entries[cursor - 1]?.resultingFen ?? startFen;
  }, [cursor, evaluated.entries, startFen]);

  const [currentPos] = useMemo(
    () => positionFromFen(currentRealFen, variant),
    [currentRealFen, variant],
  );
  const currentTurn = currentPos?.turn ?? "white";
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

  const legalDests = useMemo(() => {
    const map = new Map<Key, Key[]>();
    if (!currentPos) return map;
    for (const [from, dests] of currentPos.allDests()) {
      const fromKey = (String.fromCharCode(97 + (from % 8)) + String(Math.floor(from / 8) + 1)) as Key;
      const list: Key[] = [];
      for (const d of dests) {
        list.push((String.fromCharCode(97 + (d % 8)) + String(Math.floor(d / 8) + 1)) as Key);
      }
      map.set(fromKey, list);
    }
    return map;
  }, [currentPos]);

  const pushRawMove = useCallback(
    (move: RawMove) => {
      setRawMoves((prev) => {
        const truncated = prev.slice(0, cursor);
        const next = [...truncated, move];
        setCursor(next.length);
        return next;
      });
      setChecked(false);
    },
    [cursor],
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
      const key =
        to === undefined
          ? undefined
          : ((String.fromCharCode(97 + (to % 8)) + String(Math.floor(to / 8) + 1)) as Key);
      if (to !== undefined && key && currentPos.isLegal({ role, to })) {
        pushRawMove({ from: `@${role}`, to: key, role });
        setDropRole(null);
      }
    },
    [currentPos, pushRawMove],
  );

  const handleStepBack = useCallback(() => {
    setCursor((c) => Math.max(0, c - 1));
  }, []);

  const handleStepForward = useCallback(() => {
    setCursor((c) => Math.min(rawMoves.length, c + 1));
  }, [rawMoves.length]);

  const handleFirst = useCallback(() => {
    setCursor(0);
  }, []);

  const handleRemoveLast = useCallback(() => {
    setRawMoves((prev) => {
      const next = prev.slice(0, Math.max(0, cursor - 1));
      setCursor(next.length);
      return next;
    });
    setChecked(false);
    setStatusMsg("Move retracted");
  }, [cursor]);

  const handleReset = useCallback(() => {
    setRawMoves([]);
    setCursor(0);
    setChecked(false);
    setPeekBoard(false);
    setStatusMsg("Calculation cleared");
  }, []);

  const handleCheckLegality = useCallback(() => {
    setChecked(true);
    if (rawMoves.length === 0) {
      setStatusMsg("Enter moves first before checking legality");
      return;
    }
    if (evaluated.allLegal) {
      setStatusMsg(`All ${rawMoves.length} calculated moves are legal`);
      notifications.show({
        title: "Calculation legal",
        message: `All ${rawMoves.length} calculated move${rawMoves.length === 1 ? "" : "s"} are legal.`,
        color: "green",
      });
    } else {
      setStatusMsg(`${evaluated.illegalCount} illegal move(s) found`);
      notifications.show({
        title: "Illegal move found",
        message: `${evaluated.illegalCount} move${evaluated.illegalCount === 1 ? "" : "s"} could not be played legally.`,
        color: "red",
      });
    }
  }, [evaluated.allLegal, evaluated.illegalCount, rawMoves.length]);

  const handleCopyLine = useCallback(() => {
    const text = evaluated.entries
      .map((m, idx) => {
        const moveNum = Math.floor(idx / 2) + 1;
        return idx % 2 === 0 ? `${moveNum}. ${m.san}` : m.san;
      })
      .join(" ");
    void navigator.clipboard.writeText(text).then(() => {
      setStatusMsg("Calculated line copied to clipboard");
      notifications.show({ title: "Copied", message: text || "Empty line copied.", color: "teal" });
    });
  }, [evaluated.entries]);

  useEffect(() => {
    if (!opened) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        e.stopPropagation();
        handleStepBack();
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        e.stopPropagation();
        handleStepForward();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [opened, onClose, handleStepBack, handleStepForward]);

  if (!opened) return null;

  const autoShapes =
    cursor > 0 && rawMoves[cursor - 1]
      ? [
          {
            orig: rawMoves[cursor - 1].from as Key,
            dest: rawMoves[cursor - 1].to as Key,
            brush: checked && !evaluated.entries[cursor - 1]?.legal ? "red" : "blue",
          },
        ]
      : [];

  return (
    <div
      className={classes.workbench}
      role="dialog"
      aria-label="Calculation Training"
      style={{ position: "fixed", inset: 0, zIndex: 900 }}
    >
      {/* Exact Main-Window Style Single Ribbon */}
      <section className={classes.ribbon} aria-label="Calculation Training Ribbon">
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
            Calculation Training
          </button>
          <div className={classes.ribbonTabsSpacer} />
          <button
            type="button"
            className={classes.ribbonStyleBtn}
            onClick={onClose}
            title="Quit Calculation Training (Esc)"
          >
            <IconX size={12} /> Close
          </button>
        </div>

        {!collapsed && (
          <div className={classes.ribbonPanel}>
            {/* Navigation */}
            <div className={classes.ribbonGroup}>
              <div className={classes.ribbonGroupBody}>
                <button
                  type="button"
                  className={classes.ribbonBig}
                  disabled={cursor === 0}
                  onClick={handleStepBack}
                >
                  <span className={classes.ribbonBigIcon} data-flat="true">
                    <IconArrowLeft size={26} stroke={1.8} />
                  </span>
                  <span className={classes.ribbonBigLabel}>Back</span>
                </button>
                <button
                  type="button"
                  className={classes.ribbonBig}
                  disabled={cursor >= rawMoves.length}
                  onClick={handleStepForward}
                >
                  <span className={classes.ribbonBigIcon} data-flat="true">
                    <IconArrowRight size={26} stroke={1.8} />
                  </span>
                  <span className={classes.ribbonBigLabel}>Forward</span>
                </button>
                <div className={classes.ribbonSmallList}>
                  <button
                    type="button"
                    className={classes.ribbonSmall}
                    disabled={cursor === 0}
                    onClick={handleFirst}
                  >
                    <span className={classes.ribbonSmallIcon}>
                      <IconChevronsLeft size={14} />
                    </span>
                    <span>Start</span>
                  </button>
                  <button
                    type="button"
                    className={classes.ribbonSmall}
                    disabled={cursor === 0}
                    onClick={handleRemoveLast}
                  >
                    <span className={classes.ribbonSmallIcon}>
                      <IconArrowBackUp size={14} />
                    </span>
                    <span>Retract Move</span>
                  </button>
                </div>
              </div>
              <div className={classes.ribbonGroupLabel}>Navigation</div>
            </div>

            {/* Verify */}
            <div className={classes.ribbonGroup}>
              <div className={classes.ribbonGroupBody}>
                <button
                  type="button"
                  className={classes.ribbonBig}
                  onClick={handleCheckLegality}
                >
                  <span
                    className={classes.ribbonBigIcon}
                    data-flat="true"
                    style={{ ["--icon-accent" as string]: "#1f7a38" }}
                  >
                    <IconCheck size={28} stroke={2} />
                  </span>
                  <span className={classes.ribbonBigLabel}>Check Legality</span>
                </button>
                <button
                  type="button"
                  className={classes.ribbonBig}
                  data-active={peekBoard ? "true" : undefined}
                  onClick={() => setPeekBoard((v) => !v)}
                >
                  <span className={classes.ribbonBigIcon} data-flat="true">
                    {peekBoard ? (
                      <IconEyeOff size={26} stroke={1.8} />
                    ) : (
                      <IconEye size={26} stroke={1.8} />
                    )}
                  </span>
                  <span className={classes.ribbonBigLabel}>
                    {peekBoard ? "Hide Result" : "Peek Result"}
                  </span>
                </button>
                <div className={classes.ribbonSmallList}>
                  <button
                    type="button"
                    className={classes.ribbonSmall}
                    disabled={rawMoves.length === 0}
                    onClick={handleCopyLine}
                  >
                    <span className={classes.ribbonSmallIcon}>
                      <IconCopy size={14} />
                    </span>
                    <span>Copy Line</span>
                  </button>
                </div>
              </div>
              <div className={classes.ribbonGroupLabel}>Verification</div>
            </div>

            {/* Session */}
            <div className={classes.ribbonGroup}>
              <div className={classes.ribbonGroupBody}>
                <button type="button" className={classes.ribbonBig} onClick={handleReset}>
                  <span className={classes.ribbonBigIcon} data-flat="true">
                    <IconRefresh size={26} stroke={1.8} />
                  </span>
                  <span className={classes.ribbonBigLabel}>New Calculation</span>
                </button>
                <button type="button" className={classes.ribbonBig} onClick={onClose}>
                  <span
                    className={classes.ribbonBigIcon}
                    data-flat="true"
                    style={{ ["--icon-accent" as string]: "#b52828" }}
                  >
                    <IconX size={26} stroke={2} />
                  </span>
                  <span className={classes.ribbonBigLabel}>Quit Training</span>
                </button>
              </div>
              <div className={classes.ribbonGroupLabel}>Session</div>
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
            <div
              ref={boardAreaRef}
              className={calcClasses.boardStack}
              style={{ width: boardSize, height: boardSize }}
              onDragOver={(event) => {
                if (currentPos?.pockets) event.preventDefault();
              }}
              onDrop={dropPocketPiece}
            >
              {/* Visual frozen layer: ALWAYS shows startFen unless user toggles Peek Result */}
              {!peekBoard && (
                <div className={calcClasses.frozenVisualLayer}>
                  <Chessground
                    fen={startFen}
                    coordinates
                    viewOnly
                    highlight={{ lastMove: false, check: false }}
                    drawable={{ enabled: false }}
                  />
                </div>
              )}

              {/* Real interactive layer: tracks REAL position (captures, e.p., castling, promo)
                  with pieces visually hidden until Peek Result is turned on */}
              <div
                className={`${calcClasses.interactiveLayer} ${
                  peekBoard ? "" : calcClasses.blindInputLayer
                }`}
              >
                <Chessground
                  fen={currentRealFen}
                  coordinates={peekBoard}
                  turnColor={currentTurn}
                  highlight={{ lastMove: peekBoard, check: peekBoard }}
                  drawable={{ enabled: true, autoShapes }}
                  movable={{
                    free: false,
                    color: currentTurn,
                    dests: legalDests,
                    showDests: peekBoard,
                    events: {
                      after: (orig, dest) => {
                        const from = parseSquare(orig);
                        const to = parseSquare(dest);
                        if (from !== undefined && to !== undefined) {
                          const piece = currentPos?.board.get(from);
                          if (
                            piece?.role === "pawn" &&
                            (Math.floor(to / 8) === 7 || Math.floor(to / 8) === 0)
                          ) {
                            setPendingPromotion({ from, to });
                            return;
                          }
                        }
                        pushRawMove({ from: orig, to: dest });
                        setStatusMsg(
                          peekBoard
                            ? `Played ${orig}-${dest}`
                            : `Played ${orig}-${dest} (visualization frozen — click Peek Result to reveal)`,
                        );
                      },
                    },
                  }}
                  events={{
                    select: (key) => {
                      if (!dropRole) return;
                      const square = parseSquare(key);
                      if (square !== undefined && currentPos?.isLegal({ role: dropRole, to: square })) {
                        pushRawMove({ from: `@${dropRole}`, to: key, role: dropRole });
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
                  pushRawMove({
                    from: String.fromCharCode(97 + (pendingPromotion.from % 8)) +
                      String(Math.floor(pendingPromotion.from / 8) + 1),
                    to: String.fromCharCode(97 + (pendingPromotion.to % 8)) +
                      String(Math.floor(pendingPromotion.to / 8) + 1),
                    promotion: role,
                  });
                  setPendingPromotion(null);
                }}
                turn={currentTurn}
                orientation="white"
              />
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

          <Paper
            withBorder
            radius="sm"
            style={{
              width: 320,
              maxWidth: "34vw",
              flex: "none",
              display: "flex",
              flexDirection: "column",
              overflow: "hidden",
              background: "var(--ui-surface)",
            }}
          >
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
                Calculation Notation
              </Text>
              <Badge size="xs" variant="light">
                {rawMoves.length} {rawMoves.length === 1 ? "ply" : "plies"}
              </Badge>
            </div>
            <ScrollArea style={{ flex: 1, minHeight: 0 }} p="xs">
              <Stack gap={6}>
                {evaluated.entries.length === 0 ? (
                  <Text size="xs" c="dimmed" py="md" ta="center">
                    Move pieces on the board normally — they move in the real position while the
                    board stays visually frozen until you click Peek Result.
                  </Text>
                ) : (
                  <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
                    {evaluated.entries.map((entry, idx) => {
                      const moveNum = Math.floor(idx / 2) + 1;
                      const isActive = cursor === idx + 1;
                      const isIllegal = checked && !entry.legal;
                      return (
                        <Button
                          key={`${idx}-${entry.uci}`}
                          size="compact-xs"
                          variant={isActive || isIllegal ? "filled" : "light"}
                          color={isIllegal ? "red" : isActive ? "blue" : "gray"}
                          onClick={() => setCursor(idx + 1)}
                          title={entry.error ?? entry.uci}
                        >
                          {idx % 2 === 0 ? `${moveNum}. ` : ""}
                          {entry.san}
                        </Button>
                      );
                    })}
                  </div>
                )}
              </Stack>
            </ScrollArea>
          </Paper>
        </div>
      </div>

      {/* Exact Main-Window Style Status Bar */}
      <footer className={classes.statusBar}>
        <span className={classes.statusItem}>{statusMsg}</span>
        <span className={classes.statusSpacer} />
        <span className={classes.statusItem}>
          {currentTurn === "white" ? "White to move" : "Black to move"}
        </span>
        <span className={classes.statusItem}>
          {peekBoard ? "Peeking at Result" : "Visualization Frozen"}
        </span>
        <span className={classes.statusItem}>{rawMoves.length} ply</span>
      </footer>
    </div>
  );
}
