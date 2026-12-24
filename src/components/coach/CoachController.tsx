import {
  ActionIcon,
  Badge,
  Button,
  Divider,
  Group,
  Modal,
  Paper,
  SimpleGrid,
  Stack,
  Text,
} from "@mantine/core";
import { notifications } from "@mantine/notifications";
import {
  IconAlertTriangle,
  IconArrowBackUp,
  IconBulb,
  IconEye,
  IconSchool,
  IconX,
} from "@tabler/icons-react";
import { isNormal } from "chessops";
import { makeSan } from "chessops/san";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { useContext, useEffect, useMemo, useRef } from "react";
import { useTranslation } from "react-i18next";
import { useStore, type StoreApi } from "zustand";
import useSWRImmutable from "swr/immutable";
import type { BestMoves } from "@/bindings";
import { activeTabAtom, coachAtom, engineMovesFamily, primaryKibitzerFamily } from "@/state/atoms";
import type { TreeStoreState } from "@/state/store/tree";
import {
  analysisBoardOpenAtom,
  coachAlertAtom,
  coachMessageAtom,
  coachShapeOverrideAtom,
  explainMovesOpenAtom,
  fullscreenBoardModeAtom,
  lastActionAtom,
} from "@/state/workbench";
import { getOpening, getVariationLine } from "@/utils/chess";
import { positionFromFen } from "@/utils/chessops";
import { gameDerivedTrainingOpenAtom } from "@/state/gameDerivedTraining";
import {
  buildCoachHint,
  buildPlansOverlay,
  buildSpyOverlay,
  evaluateCoachWatch,
  getThreatenedSquares,
  listAllLegalMoves,
  uciToShape,
} from "@/utils/coach";
import { notifyUnavailable } from "@/utils/notifyUnavailable";
import { playSound } from "@/utils/sound";
import { rulesFromVariant } from "@/utils/variants";
import { TreeStateContext } from "../common/TreeStateContext";
import { ExplainMovesModal } from "../panels/analysis/ExplainMovesModal";
import { GameDerivedTrainingModal } from "../workbench/GameDerivedTrainingModal";
import type { CoachAction } from "./coachActions";

export function CoachController() {
  const store = useContext(TreeStateContext);
  if (!store) return null;
  return <CoachControllerInner store={store} />;
}

function CoachControllerInner({ store }: { store: StoreApi<TreeStoreState> }) {
  const { t } = useTranslation();
  const coachSettings = useAtomValue(coachAtom);
  const setCoachShapes = useSetAtom(coachShapeOverrideAtom);
  const setCoachMessage = useSetAtom(coachMessageAtom);
  const setLastAction = useSetAtom(lastActionAtom);
  const [coachAlert, setCoachAlert] = useAtom(coachAlertAtom);
  const explainOpen = useAtomValue(explainMovesOpenAtom);
  const [analysisBoardOpen, setAnalysisBoardOpen] = useAtom(analysisBoardOpenAtom);
  const fullscreenBoardMode = useAtomValue(fullscreenBoardModeAtom);
  const [gameTrainingOpen, setGameTrainingOpen] = useAtom(gameDerivedTrainingOpenAtom);

  const root = useStore(store, (s) => s.root);
  const position = useStore(store, (s) => s.position);
  const currentNode = useStore(store, (s) => s.currentNode());
  const insertNullMove = useStore(store, (s) => s.insertNullMove);
  const fen = currentNode.fen;
  const variant = useStore(store, (s) => s.headers.variant);

  const activeTab = useAtomValue(activeTabAtom);
  const primaryEngine = useAtomValue(primaryKibitzerFamily(variant));
  const engineMovesMap = useAtomValue(
    engineMovesFamily({
      tab: activeTab ?? "",
      engine: primaryEngine?.id ?? "",
    }),
  );

  const variationMoves = useMemo(
    () => getVariationLine(root, position, false, variant),
    [root, position, variant],
  );
  const parentMoves = useMemo(
    () =>
      position.length > 0 ? getVariationLine(root, position.slice(0, -1), false, variant) : [],
    [root, position, variant],
  );
  const currentEngineKey = `${root.fen}:${variationMoves.join(",")}`;
  const parentEngineKey = `${root.fen}:${parentMoves.join(",")}`;

  // Opening name for the Opening Hints toggle.
  const { data: openingName = "" } = useSWRImmutable(
    ["coach-opening", root.fen, ...variationMoves],
    () => getOpening(root, position),
    { keepPreviousData: true },
  );

  const bestLines: BestMoves[] = useMemo(() => {
    return engineMovesMap.get(currentEngineKey) ?? [];
  }, [engineMovesMap, currentEngineKey]);

  // Keep continuous overlays synced when toggled on
  useEffect(() => {
    if (explainOpen) return;
    if (coachSettings.showSpy) {
      const spy = buildSpyOverlay(fen, bestLines, variant);
      setCoachShapes(spy?.shapes ?? []);
      setCoachMessage(spy?.message ?? null);
      return;
    }
    if (coachSettings.showPlans) {
      const plans = buildPlansOverlay(fen, bestLines, variant);
      setCoachShapes(plans.shapes);
      setCoachMessage(plans.message);
      return;
    }
    if (coachSettings.dynamicHints) {
      const hint = buildCoachHint(fen, bestLines, "subtle", variant);
      setCoachShapes(hint?.shapes ?? []);
      setCoachMessage(hint?.reason ?? null);
      return;
    }
    if (coachSettings.openingHints && openingName) {
      setCoachShapes([]);
      setCoachMessage(openingName);
      return;
    }
    setCoachShapes([]);
    setCoachMessage(null);
  }, [
    fen,
    variant,
    bestLines,
    explainOpen,
    coachSettings.showSpy,
    coachSettings.showPlans,
    coachSettings.dynamicHints,
    coachSettings.openingHints,
    openingName,
    setCoachShapes,
    setCoachMessage,
  ]);

  // Listen for one-shot ribbon Coach actions (Hint / Suggestion / Spy / Plans)
  useEffect(() => {
    const onAction = (e: Event) => {
      const detail = (e as CustomEvent<{ action: CoachAction }>).detail;
      if (!detail) return;
      if (detail.action === "clear") {
        setCoachShapes([]);
        setCoachMessage(null);
        return;
      }
      if (!primaryEngine) {
        notifications.show({
          id: "coach-no-kibitzer",
          title: t("Kibitzers.NoKibitzerAvailable"),
          message: t("Coach.NoKibitzerMessage"),
          color: "orange",
        });
      }
      if (detail.action === "hint") {
        const res = buildCoachHint(fen, bestLines, "subtle", variant);
        if (res) {
          setCoachShapes(res.shapes);
          setCoachMessage(res.reason);
          setLastAction(t("Coach.HintLastAction", { reason: res.reason }));
        }
        return;
      }
      if (detail.action === "suggestion") {
        const res = buildCoachHint(fen, bestLines, "broad", variant);
        if (res) {
          setCoachShapes(res.shapes);
          setCoachMessage(res.reason);
          setLastAction(t("Coach.SuggestionLastAction", { reason: res.reason }));
        }
        return;
      }
      if (detail.action === "spy") {
        const spy = buildSpyOverlay(fen, bestLines, variant);
        if (spy) {
          setCoachShapes(spy.shapes);
          setCoachMessage(spy.message);
          setLastAction(t("Coach.SpyLastAction", { message: spy.message }));
        }
        return;
      }
      if (detail.action === "plans") {
        const plans = buildPlansOverlay(fen, bestLines, variant);
        setCoachShapes(plans.shapes);
        setCoachMessage(plans.message);
        setLastAction(plans.message);
      }
    };
    window.addEventListener("ag-coach-action", onAction);
    return () => window.removeEventListener("ag-coach-action", onAction);
  }, [fen, variant, bestLines, primaryEngine, setCoachShapes, setCoachMessage, setLastAction]);

  // Coach Is Watching: checks live engine evals AND real tactical threats (mate-in-1 / hanging pieces)
  const lastAlertKeyRef = useRef<string>("");
  useEffect(() => {
    if (!coachSettings.enabled || !coachSettings.showPopup || position.length === 0) return;
    if (!currentNode.san) return;

    // Walk to parent node
    let parent: typeof root = root;
    for (let i = 0; i < position.length - 1; i++) {
      const next = parent.children[position[i]];
      if (!next) return;
      parent = next;
    }

    const alertKey = `${parent.fen}:${currentNode.san}:${currentNode.halfMoves}`;
    if (lastAlertKeyRef.current === alertKey) return;

    const parentEngineLines = engineMovesMap.get(parentEngineKey) ?? [];
    const currentEngineLines = engineMovesMap.get(currentEngineKey) ?? [];
    const prevScore = parent.score?.value ?? parentEngineLines[0]?.score?.value ?? null;
    const nextScore = currentNode.score?.value ?? currentEngineLines[0]?.score?.value ?? null;
    const bestSanFromParent = parentEngineLines[0]?.sanMoves[0] ?? null;
    const movedColor = currentNode.halfMoves % 2 === 1 ? "white" : "black";

    // 1. Primary path: real engine evaluation delta
    if (prevScore && nextScore) {
      const result = evaluateCoachWatch(
        prevScore,
        nextScore,
        movedColor,
        currentNode.san,
        bestSanFromParent,
        coachSettings.thresholdCp ?? 50,
      );
      if (result.shouldAlert && result.severity) {
        lastAlertKeyRef.current = alertKey;
        setCoachAlert({
          severity: result.severity,
          playedSan: currentNode.san,
          bestSan: bestSanFromParent,
          cpLoss: result.cpLoss,
          message: result.message,
        });
        if (coachSettings.playSound) {
          playSound(false, result.severity === "blunder");
        }
      }
      return;
    }

    // 2. Tactical fallback when no engine eval is attached yet (works in live New Game & browser)
    // Giveaway tactics invert the usual signals (losing material is the goal), so leave
    // them to a variant-capable engine instead of raising a standard-chess alert.
    if (rulesFromVariant(variant) !== "chess") return;
    const [afterPos] = positionFromFen(currentNode.fen, variant);
    if (!afterPos || afterPos.isEnd()) return;

    // Check if the move allows an immediate mate-in-1 by the opponent
    for (const oppMove of listAllLegalMoves(afterPos, variant)) {
      if (!isNormal(oppMove)) continue;
      const test = afterPos.clone();
      const oppSan = makeSan(test, oppMove);
      test.play(oppMove);
      if (test.isCheckmate()) {
        lastAlertKeyRef.current = alertKey;
        setCoachAlert({
          severity: "blunder",
          playedSan: currentNode.san,
          bestSan: bestSanFromParent,
          cpLoss: 999,
          message: t("Coach.AllowsMate", { move: currentNode.san, reply: oppSan }),
        });
        if (coachSettings.playSound) playSound(false, true);
        return;
      }
    }

    // Check if the move leaves a queen, rook, bishop, or knight hanging
    const hanging = getThreatenedSquares(currentNode.fen, variant)
      .filter((t) => t.color === movedColor && t.status === "hanging")
      .sort((a, b) => {
        const order: Record<string, number> = { queen: 9, rook: 5, bishop: 3, knight: 3, pawn: 1 };
        return (order[b.role] ?? 0) - (order[a.role] ?? 0);
      });

    const majorHanging = hanging.find((h) => h.role !== "pawn");
    if (majorHanging) {
      const severity =
        majorHanging.role === "queen" || majorHanging.role === "rook" ? "blunder" : "mistake";
      lastAlertKeyRef.current = alertKey;
      setCoachAlert({
        severity,
        playedSan: currentNode.san,
        bestSan: bestSanFromParent,
        cpLoss: majorHanging.role === "queen" ? 900 : majorHanging.role === "rook" ? 500 : 300,
        message: t("Coach.LeavesPieceHanging", {
          move: currentNode.san,
          piece: majorHanging.role,
          square: majorHanging.square,
        }),
      });
      if (coachSettings.playSound) {
        playSound(false, severity === "blunder");
      }
    }
  }, [
    coachSettings.enabled,
    coachSettings.showPopup,
    coachSettings.thresholdCp,
    coachSettings.playSound,
    root,
    position,
    variant,
    currentNode.fen,
    currentNode.score,
    currentNode.san,
    currentNode.halfMoves,
    engineMovesMap,
    currentEngineKey,
    parentEngineKey,
    setCoachAlert,
  ]);

  // Listen for Insert Null Move ribbon action and Ctrl+Alt+A for Analysis Board
  useEffect(() => {
    const onNullMove = () => {
      const [pos] = positionFromFen(fen, variant);
      if (!pos) return;
      if (pos.isCheck()) {
        setLastAction(t("Coach.NullMoveInCheck"));
        return;
      }
      if (insertNullMove()) setLastAction(t("Coach.NullMoveInserted"));
      else setLastAction(t("Coach.NullMoveFailed"));
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.altKey && e.key.toLowerCase() === "a") {
        e.preventDefault();
        if (fullscreenBoardMode && !analysisBoardOpen) {
          notifyUnavailable(t("Workbench.AnalysisBoard"));
          return;
        }
        setAnalysisBoardOpen((v) => !v);
      }
    };
    window.addEventListener("ag-insert-null-move", onNullMove);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("ag-insert-null-move", onNullMove);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [
    fen,
    variant,
    insertNullMove,
    setLastAction,
    setAnalysisBoardOpen,
    fullscreenBoardMode,
    analysisBoardOpen,
    t,
  ]);

  return (
    <>
      <ExplainMovesModal
        fen={fen}
        engineKey={currentEngineKey}
        variant={variant}
        searchFen={root.fen}
        searchMoves={variationMoves}
      />
      <Modal
        opened={coachAlert !== null}
        onClose={() => setCoachAlert(null)}
        size="sm"
        centered
        title={
          <Group gap="xs" wrap="nowrap">
            {coachAlert?.severity === "blunder" ? (
              <IconAlertTriangle size={16} color="var(--mantine-color-red-6)" />
            ) : (
              <IconBulb size={16} color="var(--ui-accent)" />
            )}
            <Text fw={600} size="sm">
              {t("Coach.Watching")}
            </Text>
            {coachAlert && (
              <Badge
                size="xs"
                variant="light"
                color={
                  coachAlert.severity === "blunder"
                    ? "red"
                    : coachAlert.severity === "mistake"
                      ? "orange"
                      : "yellow"
                }
              >
                {coachAlert.severity === "blunder"
                  ? t("Annotate.Blunder")
                  : coachAlert.severity === "mistake"
                    ? t("Annotate.Mistake")
                    : t("Coach.Inaccuracy")}
              </Badge>
            )}
          </Group>
        }
      >
        {coachAlert && (
          <Stack gap="sm">
            <Paper withBorder p="xs" radius="sm" style={{ background: "var(--ui-surface-subtle)" }}>
              <SimpleGrid cols={coachAlert.bestSan ? 3 : 2} spacing="xs">
                <div>
                  <Text size="10px" c="dimmed" tt="uppercase" fw={600}>
                    {t("Coach.Played")}
                  </Text>
                  <Text size="sm" fw={700} ff="monospace">
                    {coachAlert.playedSan}
                  </Text>
                </div>
                <div>
                  <Text size="10px" c="dimmed" tt="uppercase" fw={600}>
                    {t("Coach.Impact")}
                  </Text>
                  <Text
                    size="sm"
                    fw={700}
                    ff="monospace"
                    c={
                      coachAlert.severity === "blunder"
                        ? "red"
                        : coachAlert.severity === "mistake"
                          ? "orange"
                          : "yellow"
                    }
                  >
                    {coachAlert.cpLoss >= 999
                      ? t("Coach.Mate")
                      : `−${(coachAlert.cpLoss / 100).toFixed(2)}`}
                  </Text>
                </div>
                {coachAlert.bestSan && (
                  <div>
                    <Text size="10px" c="dimmed" tt="uppercase" fw={600}>
                      {t("Coach.Better")}
                    </Text>
                    <Text size="sm" fw={700} ff="monospace" c="teal">
                      {coachAlert.bestSan}
                    </Text>
                  </div>
                )}
              </SimpleGrid>
            </Paper>

            <Text size="sm" lh={1.45}>
              {coachAlert.message}
            </Text>

            <Divider />

            <Group justify="flex-end" gap="xs">
              <Button
                size="xs"
                variant="default"
                leftSection={<IconX size={13} />}
                onClick={() => setCoachAlert(null)}
              >
                {t("Coach.Ignore", { defaultValue: "I don't believe that" })}
              </Button>
              {coachAlert.bestSan && (
                <Button
                  size="xs"
                  variant="light"
                  leftSection={<IconEye size={13} />}
                  onClick={() => {
                    let parent: typeof root = root;
                    for (let i = 0; i < position.length - 1; i++) {
                      const next = parent.children[position[i]];
                      if (!next) break;
                      parent = next;
                    }
                    const lines = engineMovesMap.get(parentEngineKey) ?? [];
                    const uci = lines[0]?.uciMoves[0];
                    const shape = uci ? uciToShape(uci, "green") : null;
                    if (shape) {
                      setCoachShapes([shape]);
                    }
                    setCoachAlert(null);
                  }}
                >
                  {t("Coach.ShowMove", { defaultValue: "Show best move" })}
                </Button>
              )}
              <Button
                size="xs"
                leftSection={<IconArrowBackUp size={13} />}
                onClick={() => {
                  store.getState().deleteMove();
                  setCoachShapes([]);
                  setCoachAlert(null);
                  setLastAction(t("Coach.TookBack", { move: coachAlert.playedSan, defaultValue: `Took back ${coachAlert.playedSan}` }));
                }}
              >
                {t("Coach.TakeBack", { defaultValue: "OK, take that back" })}
              </Button>
            </Group>
          </Stack>
        )}
      </Modal>
      <GameDerivedTrainingModal
        opened={gameTrainingOpen}
        onClose={() => setGameTrainingOpen(false)}
      />
      <ActionIcon
        variant="light"
        size="md"
        radius="xs"
        title={t("Training.GameDerivedTraining")}
        aria-label={t("Training.GameDerivedTraining")}
        onClick={() => setGameTrainingOpen(true)}
        style={{ position: "fixed", right: 12, bottom: 12, zIndex: 300 }}
      >
        <IconSchool size={16} />
      </ActionIcon>
    </>
  );
}
