import { ActionIcon, Group, Stack, Text, Tooltip } from "@mantine/core";
import { IconArrowBackUp, IconArrowsExchange, IconRefresh } from "@tabler/icons-react";
import type { NormalMove } from "chessops";
import { chessgroundDests } from "chessops/compat";
import { makeFen } from "chessops/fen";
import { useContext, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { Chessground } from "@/chessground/Chessground";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { positionFromFen } from "@/utils/chessops";
import { rulesFromVariant, variantInfo } from "@/utils/variants";
import PromotionModal from "../boards/PromotionModal";

export function AnalysisBoardDock() {
  const { t } = useTranslation();
  const tree = useContext(TreeStateContext)!;
  const variant = useStore(tree, (state) => state.headers.variant);
  const mainFen = useStore(tree, (state) => state.currentNode().fen);
  const [history, setHistory] = useState([mainFen]);
  const [orientation, setOrientation] = useState<"white" | "black">("white");
  const [pendingPromotion, setPendingPromotion] = useState<NormalMove | null>(null);

  useEffect(() => setHistory([mainFen]), [mainFen]);
  const currentFen = history.at(-1) ?? mainFen;
  const [position] = useMemo(() => positionFromFen(currentFen, variant), [currentFen, variant]);
  const dests = useMemo(
    () =>
      position
        ? chessgroundDests(position, { chess960: variantInfo(variant).key === "chess960" })
        : undefined,
    [position, variant],
  );

  const playMove = (move: NormalMove) => {
    if (!position || !position.isLegal(move)) return;
    const next = position.clone();
    next.play(move);
    setHistory((previous) => [...previous, makeFen(next.toSetup())]);
  };

  const handleMove = (orig: string, dest: string) => {
    if (!position) return;
    const from = (orig.charCodeAt(1) - 49) * 8 + orig.charCodeAt(0) - 97;
    const to = (dest.charCodeAt(1) - 49) * 8 + dest.charCodeAt(0) - 97;
    const moving = position.board.get(from);
    const rank = Math.floor(to / 8);
    if (moving?.role === "pawn" && (rank === 0 || rank === 7)) {
      setPendingPromotion({ from, to });
      return;
    }
    playMove({ from, to });
  };

  return (
    <Stack h="100%" gap={4} p={6} style={{ minHeight: 0, overflow: "hidden" }}>
      <Group justify="space-between" gap={4} wrap="nowrap">
        <Text size="xs" c="dimmed" truncate>
          {t("Workbench.ScratchpadMoves", { count: history.length - 1 })}
        </Text>
        <Group gap={2} wrap="nowrap">
          <Tooltip label={t("Workbench.UndoMove")}>
            <ActionIcon
              size="sm"
              variant="subtle"
              disabled={history.length <= 1}
              aria-label={t("Workbench.UndoMove")}
              onClick={() => setHistory((prev) => prev.slice(0, -1))}
            >
              <IconArrowBackUp size={14} />
            </ActionIcon>
          </Tooltip>
          <Tooltip label={t("Menu.View.FlipBoard")}>
            <ActionIcon
              size="sm"
              variant="subtle"
              aria-label={t("Menu.View.FlipBoard")}
              onClick={() => setOrientation((side) => (side === "white" ? "black" : "white"))}
            >
              <IconArrowsExchange size={14} />
            </ActionIcon>
          </Tooltip>
          <Tooltip label={t("Workbench.SyncWithMainBoard")}>
            <ActionIcon
              size="sm"
              variant="subtle"
              aria-label={t("Workbench.SyncMainBoard")}
              onClick={() => setHistory([mainFen])}
            >
              <IconRefresh size={14} />
            </ActionIcon>
          </Tooltip>
        </Group>
      </Group>
      <div
        style={{
          flex: 1,
          minHeight: 0,
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          overflow: "hidden",
        }}
      >
        <div
          style={{
            position: "relative",
            width: "100%",
            maxWidth: "100%",
            maxHeight: "100%",
            aspectRatio: "1",
            border: "1px solid var(--ui-border)",
            borderRadius: 4,
            overflow: "hidden",
            boxShadow: "var(--ui-shadow-board)",
          }}
        >
          <Chessground
            fen={currentFen}
            orientation={orientation}
            coordinates
            turnColor={position?.turn ?? "white"}
            movable={{
              free: false,
              color: position?.turn ?? "white",
              dests,
              events: { after: handleMove },
            }}
          />
          <PromotionModal
            pendingMove={pendingPromotion}
            cancelMove={() => setPendingPromotion(null)}
            confirmMove={(promotion) => {
              if (pendingPromotion) playMove({ ...pendingPromotion, promotion });
              setPendingPromotion(null);
            }}
            turn={position?.turn ?? "white"}
            orientation={orientation}
            allowKing={rulesFromVariant(variant) === "antichess"}
          />
        </div>
      </div>
    </Stack>
  );
}
