import { Input } from "@mantine/core";
import { useContext, useState } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { parseKeyboardMove } from "@/utils/chess";
import type { TreeNode } from "@/utils/treeReducer";
import { TreeStateContext } from "../common/TreeStateContext";

export default function MoveInput({ currentNode }: { currentNode: TreeNode }) {
  const { t } = useTranslation();
  const store = useContext(TreeStateContext)!;
  const makeMove = useStore(store, (s) => s.makeMove);
  const variant = useStore(store, (s) => s.headers.variant);
  const [move, setMove] = useState("");
  const [error, setError] = useState("");

  return (
    <Input
      placeholder={t("Board.EnterMove")}
      size="xs"
      onChange={(e) => {
        setMove(e.currentTarget.value);
        setError("");
      }}
      error={error}
      value={move}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          const m = move.trim();
          if (m.length > 0) {
            const parsed = parseKeyboardMove(m, currentNode.fen, variant);
            if (parsed) {
              makeMove({ payload: parsed });
              setMove("");
            } else {
              setError("Invalid move");
            }
          }
        }
      }}
    />
  );
}
