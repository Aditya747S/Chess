import type { DrawBrushes, DrawShape } from "@lichess-org/chessground/draw";
import { Box, Group, Text, useMantineTheme } from "@mantine/core";
import { useElementSize } from "@mantine/hooks";
import { notifications } from "@mantine/notifications";
import {
  isDrop,
  isNormal,
  makeSquare,
  makeUci,
  type NormalMove,
  type Piece,
  parseSquare,
  parseUci,
  type Role,
  type Square,
  type SquareName,
} from "chessops";
import { chessgroundDests, chessgroundMove } from "chessops/compat";
import { makeFen, parseFen } from "chessops/fen";
import { makeSan } from "chessops/san";
import { useAtom, useAtomValue } from "jotai";
import { memo, useCallback, useContext, useEffect, useMemo, useState, type DragEvent } from "react";
import { useHotkeys } from "react-hotkeys-hook";
import { useTranslation } from "react-i18next";
import { match } from "ts-pattern";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { Chessground, type ChessgroundRef } from "@/chessground/Chessground";
import {
  autoPromoteAtom,
  bestMovesFamily,
  currentThreatAtom,
  threatMovesFamily,
  coachAtom,
  currentEvalOpenAtom,
  currentShowCommentsAtom,
  currentTabAtom,
  deckAtomFamily,
  enableBoardScrollAtom,
  eraseDrawablesOnClickAtom,
  forcedEnPassantAtom,
  is3dAtom,
  moveHighlightAtom,
  moveInputAtom,
  practiceCardStartTimeAtom,
  practiceSessionStatsAtom,
  practiceStateAtom,
  showArrowsAtom,
  showConsecutiveArrowsAtom,
  showCoordinatesAtom,
  showDestsAtom,
  showVariationArrowsAtom,
  snapArrowsAtom,
  soundCollectionAtom,
} from "@/state/atoms";
import { keyMapAtom } from "@/state/keybinds";
import classes from "@/styles/Chessboard.module.css";
import { ANNOTATION_INFO, isBasicAnnotation } from "@/utils/annotation";
import { isAntichessVariant } from "@/utils/antichess";import { getMoveDestination, getVariationLine } from "@/utils/chess";
import { coachShapeOverrideAtom } from "@/state/workbench";
import {
  addPocketPiece,
  atomicExplosionSquares,
  chessopsError,
  forceEnPassant,
  positionFromFen,
  removePocketPiece,
  squareFromBoardPoint,
} from "@/utils/chessops";
import { buildThreatenedSquareShapes } from "@/utils/coach";
import { preloadSounds } from "@/utils/sound";
import { getTabFile, getTabGameNumber } from "@/utils/tabs";
import { variantInfo } from "@/utils/variants";
import { TreeStateContext } from "../common/TreeStateContext";
import { isAnswerCorrect, updateCardPerformance } from "../files/opening";
import { arrowColors } from "../panels/analysis/BestMoves";
import AnnotationHint from "./AnnotationHint";
import { BoardBar } from "./BoardBar";
import MoveInput from "./MoveInput";
import PocketRail from "./PocketRail";
import PromotionModal from "./PromotionModal";

const LARGE_BRUSH = 11;
const MEDIUM_BRUSH = 7.5;
const SMALL_BRUSH = 4;
const BAR_HEIGHT = "1.9rem";

interface ChessboardProps {
  editingMode: boolean;
  viewOnly?: boolean;
  disableVariations?: boolean;
  movable?: "both" | "white" | "black" | "turn" | "none";
  boardRef: React.MutableRefObject<HTMLDivElement | null>;
  getClock?: (turn: "white" | "black") => number | undefined;
  practicing?: boolean;
  selectedPiece?: Piece | null;
  onMove?: (uci: string) => void;
  cgRef?: React.Ref<ChessgroundRef>;
  enablePremoves?: boolean;
}

function Board({
  editingMode,
  viewOnly,
  disableVariations,
  movable = "turn",
  boardRef,
  getClock,
  practicing,
  selectedPiece,
  onMove,
  cgRef,
  enablePremoves = false,
}: ChessboardProps) {
  const { t } = useTranslation();

  const is3d = useAtomValue(is3dAtom);

  const store = useContext(TreeStateContext)!;

  const root = useStore(store, (s) => s.root);
  const rootFen = useStore(store, (s) => s.root.fen);
  const moves = useStore(
    store,
    useShallow((s) => getVariationLine(s.root, s.position, false, s.headers.variant)),
  );
  const headers = useStore(store, (s) => s.headers);
  const isAntichess = isAntichessVariant(headers.variant);
  const currentNode = useStore(store, (s) => s.currentNode());

  const arrows = useAtomValue(
    bestMovesFamily({
      fen: rootFen,
      gameMoves: moves,
      variant: headers.variant,
    }),
  );
  const threat = useAtomValue(currentThreatAtom);
  const threatArrows = useAtomValue(
    threatMovesFamily({
      fen: rootFen,
      gameMoves: moves,
      variant: headers.variant,
    }),
  );

  const goToNext = useStore(store, (s) => s.goToNext);
  const goToPrevious = useStore(store, (s) => s.goToPrevious);
  const storeMakeMove = useStore(store, (s) => s.makeMove);
  const setHeaders = useStore(store, (s) => s.setHeaders);
  const clearShapes = useStore(store, (s) => s.clearShapes);
  const setShapes = useStore(store, (s) => s.setShapes);
  const setFen = useStore(store, (s) => s.setFen);

  const [pos, error] = positionFromFen(currentNode.fen, headers.variant);

  const moveInput = useAtomValue(moveInputAtom);
  const showDests = useAtomValue(showDestsAtom);
  const moveHighlight = useAtomValue(moveHighlightAtom);
  const showArrows = useAtomValue(showArrowsAtom);
  const showVariationArrows = useAtomValue(showVariationArrowsAtom);
  const showConsecutiveArrows = useAtomValue(showConsecutiveArrowsAtom);
  const eraseDrawablesOnClick = useAtomValue(eraseDrawablesOnClickAtom);
  const autoPromote = useAtomValue(autoPromoteAtom);
  const forcedEP = useAtomValue(forcedEnPassantAtom);
  const showCoordinates = useAtomValue(showCoordinatesAtom);
  const coachSettings = useAtomValue(coachAtom);
  const coachShapeOverride = useAtomValue(coachShapeOverrideAtom);
  const soundCollection = useAtomValue(soundCollectionAtom);

  useEffect(() => {
    preloadSounds();
  }, [soundCollection]);

  const variantDetails = variantInfo(headers.variant);
  const isChess960 = variantDetails.key === "chess960";
  const isCrazyhouse = variantDetails.rules === "crazyhouse";
  const isAtomic = variantDetails.rules === "atomic";

  let dests: Map<SquareName, SquareName[]> = pos
    ? chessgroundDests(pos, { chess960: isChess960 })
    : new Map();
  if (forcedEP && pos) {
    dests = forceEnPassant(dests, pos);
  }

  const [pendingMove, setPendingMove] = useState<NormalMove | null>(null);
  const [dropRole, setDropRole] = useState<Role | null>(null);

  const turn = pos?.turn || "white";

  useEffect(() => {
    setDropRole(null);
  }, [currentNode.fen]);

  const pocketPieces = useMemo(() => {
    if (!isCrazyhouse || !pos) return null;
    return (
      pos as unknown as {
        pockets?: { white?: Record<string, number>; black?: Record<string, number> };
      }
    ).pockets ?? null;
  }, [isCrazyhouse, pos]);

  const dropPocketPiece = (event: DragEvent<HTMLDivElement>) => {
    if (!isCrazyhouse || !pos || !boardRef.current) return;
    const role = event.dataTransfer.getData("text/plain") as Role;
    if (!["queen", "rook", "bishop", "knight", "pawn"].includes(role)) return;
    event.preventDefault();

    const rect = boardRef.current.getBoundingClientRect();
    const to = squareFromBoardPoint(event.clientX, event.clientY, rect, orientation);
    if (to !== undefined && pos.isLegal({ role, to })) {
      storeMakeMove({ payload: { role, to } });
      setDropRole(null);
      onMove?.(makeUci({ role, to }));
    }
  };
  /** Atomic captures blast the 3x3 around the target square. */
  const explodeIfCapture = (from: Square, to: Square) => {
    if (!isAtomic || !pos) return;
    const capture =
      pos.board.get(to) !== undefined ||
      (pos.board.get(from)?.role === "pawn" && to === pos.epSquare);
    if (!capture) return;
    const cg = cgRef as React.RefObject<ChessgroundRef> | undefined;
    cg?.current?.explode(atomicExplosionSquares(to).map((sq) => makeSquare(sq)!));
  };

  const orientation = headers.orientation || "white";
  const toggleOrientation = () =>
    setHeaders({
      ...headers,
      fen: root.fen,
      orientation: orientation === "black" ? "white" : "black",
    });

  const keyMap = useAtomValue(keyMapAtom);
  useHotkeys(keyMap.SWAP_ORIENTATION.keys, () => toggleOrientation());
  const currentTab = useAtomValue(currentTabAtom);
  const tabFile = getTabFile(currentTab);
  const [evalOpen, setEvalOpen] = useAtom(currentEvalOpenAtom);

  const [deck, setDeck] = useAtom(
    deckAtomFamily({
      file: tabFile?.path || "",
      game: getTabGameNumber(currentTab),
    }),
  );

  const [practiceState, setPracticeState] = useAtom(practiceStateAtom);
  const [sessionStats, setSessionStats] = useAtom(practiceSessionStatsAtom);
  const cardStartTime = useAtomValue(practiceCardStartTimeAtom);

  async function makeMove(move: NormalMove) {
    if (!pos) return;
    const san = makeSan(pos, move);
    if (practicing) {
      const c = deck.positions.find((c) => c.fen === currentNode.fen);
      if (!c) {
        return;
      }

      const i = deck.positions.indexOf(c);
      const timeTaken = Date.now() - cardStartTime;

      if (!isAnswerCorrect(c, san)) {
        if (sessionStats.mode !== "full") {
          updateCardPerformance(setDeck, i, c.card, 1);
        }
        const expected = c.answers?.join(" or ") ?? c.answer;
        setPracticeState({
          phase: "incorrect",
          currentFen: c.fen,
          answer: expected,
          playedMove: san,
          positionIndex: i,
          timeTaken,
        });
        setSessionStats((prev) => ({
          ...prev,
          incorrect: prev.incorrect + 1,
          streak: 0,
        }));
        notifications.show({
          title: t("Common.Incorrect"),
          message: t("Board.Practice.CorrectMoveWas", { move: expected }),
          color: "red",
        });
        await new Promise((resolve) => setTimeout(resolve, 500));
        goToNext();
      } else {
        storeMakeMove({
          payload: move,
        });
        setPendingMove(null);
        setPracticeState({
          phase: "correct",
          currentFen: c.fen,
          answer: c.answer,
          positionIndex: i,
          timeTaken,
        });
      }
    } else {
      storeMakeMove({
        payload: move,
        clock: getClock?.(pos.turn),
      });
      setPendingMove(null);

      if (onMove) {
        onMove(makeUci(move));
      }
    }
  }

  const variantGoalShapes = useMemo<DrawShape[]>(() => {
    const rules = variantInfo(headers.variant).rules;
    if (rules === "kingofthehill") {
      return (["d4", "e4", "d5", "e5"] as const).map((square) => ({
        orig: square as DrawShape["orig"],
        brush: "paleBlue",
      }));
    }
    return [];
  }, [headers.variant]);

  let shapes: DrawShape[] = [];
  if (showArrows && evalOpen && arrows.size > 0 && pos) {
    const entries = Array.from(arrows.entries()).sort((a, b) => a[0] - b[0]);
    for (const [i, moves] of entries) {
      if (i < 4) {
        const bestWinChance = moves[0].winChance;
        for (const [j, { pv, winChance }] of moves.entries()) {
          const posClone = pos.clone();
          let prevSquare = null;
          for (const [ii, uci] of pv.entries()) {
            const m = parseUci(uci);
            if (!m) break;
            if (!isNormal(m)) {
              const to = makeSquare(m.to)!;
              // Drops have no origin square, so an arrow can't show them.
              // Render a translucent ghost piece on the target square instead.
              if (
                ii === 0 &&
                !shapes.find((s) => s.orig === to && s.piece?.role === m.role)
              ) {
                shapes.push({
                  orig: to,
                  piece: { role: m.role, color: posClone.turn, scale: 0.85 },
                });
              }
              break;
            }

            posClone.play(m);
            const from = makeSquare(m.from)!;
            const to = makeSquare(m.to)!;
            if (prevSquare === null) {
              prevSquare = from;
            }
            const brushSize = match(bestWinChance - winChance)
              .when(
                (d) => d < 2.5,
                () => LARGE_BRUSH,
              )
              .when(
                (d) => d < 5,
                () => MEDIUM_BRUSH,
              )
              .otherwise(() => SMALL_BRUSH);

            if (ii === 0 || (showConsecutiveArrows && j === 0 && ii % 2 === 0)) {
              if (
                ii < 5 && // max 3 arrows
                !shapes.find((s) => s.orig === from && s.dest === to) &&
                prevSquare === from
              ) {
                shapes.push({
                  orig: from,
                  dest: to,
                  brush: j === 0 ? arrowColors[i].strong : arrowColors[i].pale,
                  modifiers: {
                    lineWidth: brushSize,
                  },
                });
                prevSquare = to;
              } else {
                break;
              }
            }
          }
        }
      }
    }
  }

  // Threat arrows: show opponent's top threat(s) in red alongside recommendation arrows
  if (showArrows && evalOpen && threat && threatArrows.size > 0 && pos) {
    const entries = Array.from(threatArrows.entries()).sort((a, b) => a[0] - b[0]);
    for (const [i, moves] of entries) {
      if (i < 4 && moves.length > 0) {
        const uci = moves[0].pv[0];
        if (!uci) continue;
        const m = parseUci(uci);
        if (!m) continue;
        if (!isNormal(m)) {
          shapes.push({
            orig: makeSquare(m.to)!,
            brush: "red",
            modifiers: { lineWidth: MEDIUM_BRUSH },
          });
          continue;
        }
        const from = makeSquare(m.from);
        const to = makeSquare(m.to);
        if (from && to) {
          shapes.push({
            orig: from,
            dest: to,
            brush: "red",
            modifiers: {
              lineWidth: MEDIUM_BRUSH,
            },
          });
        }
      }
    }
  }

  // Variation arrows: show all children moves when there are alternatives
  if (showVariationArrows && !practicing && currentNode.children.length > 1) {
    for (const child of currentNode.children) {
      if (!child.move) continue;
      if (!isNormal(child.move)) {
        const to = makeSquare(child.move.to)!;
        if (!shapes.find((s) => s.orig === to && s.dest === undefined)) {
          shapes.push({ orig: to, brush: "variation" });
        }
        continue;
      }
      const m = child.move;
      const from = makeSquare(m.from);
      const to = makeSquare(m.to);
      if (from && to && !shapes.find((s) => s.orig === from && s.dest === to)) {
        shapes.push({
          orig: from,
          dest: to,
          brush: "variation",
          modifiers: {
            lineWidth: MEDIUM_BRUSH,
          },
        });
      }
    }
  }

  const awaitingMove = practicing && practiceState.phase === "waiting";
  if (!awaitingMove && currentNode.shapes.length > 0) {
    shapes = shapes.concat(currentNode.shapes);
  }
  if (!editingMode && coachSettings.showThreatenedSquares) {
    shapes = shapes.concat(buildThreatenedSquareShapes(currentNode.fen, headers.variant));
  }
  if (!editingMode && coachShapeOverride.length > 0) {
    shapes = shapes.concat(coachShapeOverride);
  }
  if (!editingMode && variantGoalShapes.length > 0) {
    shapes = shapes.concat(variantGoalShapes);
  }

  const practiceLock = !!practicing && !deck.positions.find((c) => c.fen === currentNode.fen);

  const movableColor: "white" | "black" | "both" | undefined = useMemo(() => {
    return practiceLock
      ? undefined
      : editingMode
        ? "both"
        : match(movable)
            .with("white", () => "white" as const)
            .with("black", () => "black" as const)
            .with("turn", () => turn)
            .with("both", () => "both" as const)
            .with("none", () => undefined)
            .exhaustive();
  }, [practiceLock, editingMode, movable, turn]);

  const theme = useMantineTheme();
  const color = ANNOTATION_INFO[currentNode.annotations[0]]?.color || "gray";
  const lightColor = theme.colors[color][6];
  const darkColor = theme.colors[color][8];

  const [enableBoardScroll] = useAtom(enableBoardScrollAtom);
  const [snapArrows] = useAtom(snapArrowsAtom);
  const showComments = useAtomValue(currentShowCommentsAtom);
  const visualAnnotation = showComments ? currentNode.annotations[0] : "";

  const setBoardFen = useCallback(
    (fen: string) => {
      if (!fen || !editingMode) {
        return;
      }
      const newFen = `${fen} ${currentNode.fen.split(" ").slice(1).join(" ")}`;

      if (newFen !== currentNode.fen) {
        setFen(newFen);
      }
    },
    [editingMode, currentNode, setFen],
  );

  useHotkeys(keyMap.TOGGLE_EVAL_BAR.keys, () => setEvalOpen((e) => !e));

  const square = getMoveDestination(currentNode);

  const lastMove =
    currentNode.move && square !== undefined
      ? isDrop(currentNode.move)
        ? [makeSquare(currentNode.move.to)!]
        : [chessgroundMove(currentNode.move)[0], makeSquare(square)!]
      : undefined;

  const variantLine = useMemo(() => {
    const info = variantInfo(headers.variant);
    if (info.rules === "chess") return null;
    if (info.rules === "3check" && pos) {
      const checks = (pos as unknown as { remainingChecks?: { white: number; black: number } })
        .remainingChecks;
      if (checks) return `${info.label} · checks left ${checks.white}–${checks.black}`;
    }
    if (info.rules === "crazyhouse") return null;
    return info.label;
  }, [headers.variant, pos]);

  const hasBottomBar = !!error || moveInput || Boolean(variantLine);
  const { ref: containerRef, height: containerHeight } = useElementSize();
  const showPocketRail = isCrazyhouse && (pocketPieces || editingMode);

  return (
    <>
      <Box
        w="100%"
        h="100%"
        ref={containerRef}
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <Box
          style={{
            display: "flex",
            flexDirection: "column",
            justifyContent: "center",
            width: "100%",
            height: "100%",
            gap: hasBottomBar ? "0.35rem" : 0,
            flexWrap: "nowrap",
            // 3D piece artwork extends outside its square (especially on the
            // back rank). Keep the board wrapper from clipping those pieces.
            overflow: is3d ? "visible" : "hidden",
            margin: "0 auto",
            // Board is square, so cap the row at the available height. The
            // pocket rail sits beside the board and takes 88px + 14px margin,
            // so add that back or the rail stretches taller than the board.
            maxWidth:
              containerHeight > 0
                ? `calc(${containerHeight}px${
                    hasBottomBar ? ` - ${BAR_HEIGHT} - 0.35rem` : ""
                  }${showPocketRail ? " + 102px" : ""})`
                : undefined,
          }}
        >
          <Group
            style={{
              position: "relative",
              flexWrap: "nowrap",
              flex: 1,
              minHeight: 0,
              justifyContent: "center",
              alignItems: "center",
            }}
            gap={0}
          >
            {showComments &&
              currentNode.annotations.length > 0 &&
              currentNode.move &&
              square !== undefined && (
                <Box w="100%" h="100%" pos="absolute">
                  <Box pos="relative" w="100%" h="100%">
                    <AnnotationHint
                      orientation={orientation}
                      square={square}
                      annotation={currentNode.annotations[0]}
                    />
                  </Box>
                </Box>
              )}
            <Box
              style={
                isBasicAnnotation(visualAnnotation)
                  ? {
                      "--light-color": lightColor,
                      "--dark-color": darkColor,
                    }
                  : undefined
              }
              className={`${classes.chessboard} ${is3d ? "is3d" : ""}`}
              ref={boardRef}
              onDragOver={(event) => {
                if (isCrazyhouse && pos) event.preventDefault();
              }}
              onDrop={dropPocketPiece}
              onClick={() => {
                if (eraseDrawablesOnClick) clearShapes();
              }}
              onWheel={(e) => {
                if (enableBoardScroll) {
                  if (e.deltaY > 0) {
                    goToNext();
                  } else {
                    goToPrevious();
                  }
                }
              }}
            >
              <PromotionModal
                pendingMove={pendingMove}
                cancelMove={() => setPendingMove(null)}
                confirmMove={(p) => {
                  if (pendingMove) {
                    explodeIfCapture(pendingMove.from, pendingMove.to);
                    makeMove({
                      from: pendingMove.from,
                      to: pendingMove.to,
                      promotion: p,
                    });
                  }
                }}
                turn={turn}
                orientation={orientation}
                allowKing={isAntichess}
              />

              <Chessground
                key={showCoordinates}
                ref={cgRef}
                setBoardFen={setBoardFen}
                orientation={orientation}
                fen={currentNode.fen}
                animation={{ enabled: !editingMode }}
                coordinates={showCoordinates !== "no"}
                coordinatesOnSquares={showCoordinates === "all"}
                movable={{
                  free: editingMode,
                  color: movableColor,
                  dests:
                    editingMode || viewOnly
                      ? undefined
                      : disableVariations && currentNode.children.length > 0
                        ? undefined
                        : dests,
                  showDests,
                  events: {
                    after(orig, dest, metadata) {
                      if (!editingMode) {
                        const from = parseSquare(orig)!;
                        const to = parseSquare(dest)!;

                        if (pos) {
                          if (
                            pos.board.get(from)?.role === "pawn" &&
                            ((dest[1] === "8" && turn === "white") ||
                              (dest[1] === "1" && turn === "black"))
                          ) {
                            if (autoPromote && !metadata.ctrlKey && !isAntichess) {
                              explodeIfCapture(from, to);
                              makeMove({
                                from,
                                to,
                                promotion: "queen",
                              });
                            } else {
                              setPendingMove({
                                from,
                                to,
                              });
                            }
                          } else {
                            explodeIfCapture(from, to);
                            makeMove({
                              from,
                              to,
                            });
                          }
                        }
                      }
                    },
                  },
                }}
                events={{
                  select: (key) => {
                    if (isCrazyhouse && dropRole) {
                      const square = parseSquare(key);
                      if (square !== undefined && pos?.isLegal({ role: dropRole, to: square })) {
                        storeMakeMove({ payload: { role: dropRole, to: square } });
                        setDropRole(null);
                        onMove?.(makeUci({ role: dropRole, to: square }));
                        return;
                      }
                    }
                    if (editingMode && selectedPiece) {
                      const square = parseSquare(key);
                      if (square) {
                        const setup = parseFen(currentNode.fen).unwrap();
                        setup.board.set(square, selectedPiece);
                        setFen(makeFen(setup));
                      }
                    }
                  },
                }}
                turnColor={turn}
                check={moveHighlight && !isAntichess && pos?.isCheck()}
                lastMove={moveHighlight && !editingMode ? lastMove : undefined}
                premovable={{
                  enabled: enablePremoves && !editingMode && !viewOnly,
                }}
                draggable={{
                  enabled: true,
                  // Crazyhouse setup handles off-board drops itself (pocket rail).
                  deleteOnDropOff: editingMode && !isCrazyhouse,
                }}
                drawable={{
                  enabled: true,
                  visible: true,
                  defaultSnapToValidMove: snapArrows,
                  autoShapes: shapes,
                  brushes: {
                    variation: {
                      key: "v",
                      color: "#9b59b6",
                      opacity: 0.8,
                      lineWidth: 10,
                    },
                  } as unknown as DrawBrushes,
                  onChange: (shapes) => {
                    setShapes(shapes);
                  },
                }}
              />
              {variantDetails.rules === "racingkings" && (
                <div
                  className={classes.variantGoalBand}
                  data-edge={orientation === "white" ? "top" : "bottom"}
                  aria-hidden
                />
              )}
            </Box>
            {showPocketRail && (
              <PocketRail
                pockets={pocketPieces ?? {}}
                turn={turn}
                orientation={orientation}
                dropRole={dropRole}
                onSelect={setDropRole}
                onDropFromBoard={
                  editingMode
                    ? (color, role, from) => {
                        const square = parseSquare(from);
                        if (square !== undefined) {
                          setFen(addPocketPiece(currentNode.fen, color, role, square));
                        }
                      }
                    : undefined
                }
                onRemove={
                  editingMode
                    ? (color, role) => setFen(removePocketPiece(currentNode.fen, color, role))
                    : undefined
                }
              />
            )}
          </Group>
          {hasBottomBar && (
            <BoardBar height={BAR_HEIGHT}>
              {error && (
                <Text ta="center" c="red">
                  {t(chessopsError(error))}
                </Text>
              )}
              {moveInput && <MoveInput currentNode={currentNode} />}
              {!error && !moveInput && variantLine && (
                <Text
                  size="xs"
                  c="dimmed"
                  ta="center"
                  style={{ fontVariantNumeric: "tabular-nums" }}
                >
                  {variantLine}
                </Text>
              )}
            </BoardBar>
          )}
        </Box>
      </Box>
    </>
  );
}

export default memo(Board);
