import { ActionIcon, Button, Group, Tooltip } from "@mantine/core";
import {
  IconChevronLeft,
  IconChevronRight,
  IconChevronsLeft,
  IconChevronsRight,
  IconPlayerPlay,
} from "@tabler/icons-react";
import { useAtomValue, useSetAtom } from "jotai";
import { memo, useContext, useEffect, useMemo, useState } from "react";
import { useHotkeys } from "react-hotkeys-hook";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import type { BestMoves } from "@/bindings";
import { useDeleteMove } from "@/hooks/useDeleteMove";
import { activeTabAtom, engineMovesFamily, primaryKibitzerFamily } from "@/state/atoms";
import { keyMapAtom } from "@/state/keybinds";
import { coachShapeOverrideAtom, lastActionAtom } from "@/state/workbench";
import { getVariationLine } from "@/utils/chess";
import { buildCoachHint } from "@/utils/coach";
import { dispatchHotkey } from "@/utils/hotkeys";
import { TreeStateContext } from "./TreeStateContext";

function MoveControls({ readOnly }: { readOnly?: boolean }) {
  const { t } = useTranslation();
  const store = useContext(TreeStateContext)!;
  const next = useStore(store, (s) => s.goToNext);
  const previous = useStore(store, (s) => s.goToPrevious);
  const start = useStore(store, (s) => s.goToStart);
  const end = useStore(store, (s) => s.goToEnd);
  const currentNode = useStore(store, (s) => s.currentNode());
  const makeMove = useStore(store, (s) => s.makeMove);
  const deleteMove = useDeleteMove();
  const startBranch = useStore(store, (s) => s.goToBranchStart);
  const endBranch = useStore(store, (s) => s.goToBranchEnd);
  const nextBranch = useStore(store, (s) => s.nextBranch);
  const previousBranch = useStore(store, (s) => s.previousBranch);
  const nextBranching = useStore(store, (s) => s.nextBranching);
  const previousBranching = useStore(store, (s) => s.previousBranching);

  const keyMap = useAtomValue(keyMapAtom);
  const activeTab = useAtomValue(activeTabAtom);
  const variant = useStore(store, (s) => s.headers.variant);
  const primaryEngine = useAtomValue(primaryKibitzerFamily(variant));
  const setCoachShapes = useSetAtom(coachShapeOverrideAtom);
  const setLastAction = useSetAtom(lastActionAtom);
  const rootFen = useStore(store, (s) => s.root.fen);
  const variationMoves = useStore(
    store,
    useShallow((s) => getVariationLine(s.root, s.position, false, s.headers.variant)),
  );
  const engineMovesMap = useAtomValue(
    engineMovesFamily({
      tab: activeTab ?? "",
      engine: primaryEngine?.id ?? "",
    }),
  );
  const bestLines: BestMoves[] = useMemo(
    () => engineMovesMap.get(`${rootFen}:${variationMoves.join(",")}`) ?? [],
    [engineMovesMap, rootFen, variationMoves],
  );

  // Two-step engine Go button:
  // 1st click: start calculating & highlight predicted best move for side to move
  // 2nd click: play the predicted best move onto the board
  const [armedFen, setArmedFen] = useState<string | null>(null);
  const isArmed = armedFen === currentNode.fen;

  useEffect(() => {
    if (armedFen && armedFen !== currentNode.fen) {
      setArmedFen(null);
    }
  }, [armedFen, currentNode.fen]);

  const predicted = useMemo(
    () => buildCoachHint(currentNode.fen, bestLines, "broad", variant),
    [currentNode.fen, bestLines, variant],
  );

  const handleEngineGo = () => {
    if (readOnly) return;
    if (!isArmed) {
      // 1st press: trigger engine analysis for side to move and preview top move arrow
      dispatchHotkey(keyMap.TOGGLE_ALL_ENGINES.keys);
      setArmedFen(currentNode.fen);
      if (predicted) {
        setCoachShapes(predicted.shapes);
        setLastAction(
          `Go: calculating for side to move — predicted ${predicted.san} (press Go again to play)`,
        );
      } else {
        setLastAction("Go: calculating best move for side to move…");
      }
      return;
    }

    // 2nd press: play the currently predicted best move onto the board
    if (predicted?.san) {
      makeMove({ payload: predicted.san, changePosition: true });
      setCoachShapes([]);
      setArmedFen(null);
      setLastAction(`Go played: ${predicted.san}`);
    }
  };

  useHotkeys(keyMap.PREVIOUS_MOVE.keys, previous);
  useHotkeys(keyMap.NEXT_MOVE.keys, next);
  useHotkeys(keyMap.GO_TO_START.keys, start);
  useHotkeys(keyMap.GO_TO_END.keys, end);
  useHotkeys(keyMap.DELETE_MOVE.keys, readOnly ? () => {} : () => deleteMove());
  useHotkeys(keyMap.GO_TO_BRANCH_START.keys, startBranch);
  useHotkeys(keyMap.GO_TO_BRANCH_END.keys, endBranch);
  useHotkeys(keyMap.NEXT_BRANCH.keys, nextBranch);
  useHotkeys(keyMap.PREVIOUS_BRANCH.keys, previousBranch);
  useHotkeys(keyMap.NEXT_BRANCHING.keys, nextBranching);
  useHotkeys(keyMap.PREVIOUS_BRANCHING.keys, previousBranching);

  return (
    <Group gap={4} wrap="nowrap">
      <Group grow gap={4} style={{ flex: 1 }}>
        <ActionIcon variant="default" size="md" onClick={start} title={t("Board.FirstMove")}>
          <IconChevronsLeft size={16} />
        </ActionIcon>
        <ActionIcon variant="default" size="md" onClick={previous} title={t("Settings.Keybinds.Actions.PREVIOUS_MOVE")}>
          <IconChevronLeft size={16} />
        </ActionIcon>
        <ActionIcon variant="default" size="md" onClick={next} title={t("Settings.Keybinds.Actions.NEXT_MOVE")}>
          <IconChevronRight size={16} />
        </ActionIcon>
        <ActionIcon variant="default" size="md" onClick={end} title={t("Board.LastMove")}>
          <IconChevronsRight size={16} />
        </ActionIcon>
      </Group>
      {!readOnly && (
        <Tooltip
          label={
            isArmed && predicted
              ? `Click again to play ${predicted.san}`
              : "Calculate best move for side to move (press twice to play)"
          }
          openDelay={250}
        >
          <Button
            size="compact-sm"
            variant={isArmed ? "filled" : "light"}
            color={isArmed ? "green" : undefined}
            leftSection={<IconPlayerPlay size={13} />}
            onClick={handleEngineGo}
            style={{ flex: "none" }}
          >
            {isArmed && predicted ? `Go: ${predicted.san}` : "Go"}
          </Button>
        </Tooltip>
      )}
    </Group>
  );
}

export default memo(MoveControls);
