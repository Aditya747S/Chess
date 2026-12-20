import { Box, Text } from "@mantine/core";
import { useAtomValue } from "jotai";
import { useContext } from "react";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { activeTabAtom, engineMovesFamily } from "@/state/atoms";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { getVariationLine } from "@/utils/chess";
import EvalBar from "@/components/boards/EvalBar";

export function EvalBarPanel({ engineId, engineName, side }: {
  engineId: string | null;
  engineName: string;
  side: "White" | "Black";
}) {
  const activeTab = useAtomValue(activeTabAtom);
  const store = useContext(TreeStateContext)!;
  const root = useStore(store, (state) => state.root);
  const moves = useStore(
    store,
    useShallow((state) =>
      getVariationLine(state.root, state.position, false, state.headers.variant),
    ),
  );
  const orientation = useStore(store, (state) => state.headers.orientation ?? "white");
  const variations = useAtomValue(engineMovesFamily({ engine: engineId ?? "", tab: activeTab ?? "" }));
  const score = engineId ? variations.get(`${root.fen}:${moves.join(",")}`)?.[0]?.score ?? null : null;
  const label = `${engineName} · ${side}`;

  return (
    <Box h="100%" w="100%" p={8} style={{ display: "flex", alignItems: "stretch", justifyContent: "center", gap: 8, background: "var(--ui-surface-subtle)" }}>
      <EvalBar score={score} orientation={orientation} />
      <Text size="xs" fw={600} c="dimmed" title={label} style={{ writingMode: "vertical-rl", transform: "rotate(180deg)", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis", maxHeight: "100%", alignSelf: "center" }}>
        {label}
      </Text>
    </Box>
  );
}
