import { Card, CloseButton, Divider, Select, Text } from "@mantine/core";
import type { Piece } from "chessops";
import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { TreeStateContext } from "../common/TreeStateContext";
import FenInput from "../panels/info/FenInput";
import classes from "./EditingCard.module.css";
import PiecesGrid from "./PiecesGrid";
import { addPocketPiece } from "@/utils/chessops";
import { headerName, variantInfo, variantKey, VARIANTS } from "@/utils/variants";

function EditingCard({
  boardRef,
  setEditingMode,
  selectedPiece,
  setSelectedPiece,
}: {
  boardRef: React.MutableRefObject<HTMLDivElement | null>;
  setEditingMode: (editing: boolean) => void;
  selectedPiece: Piece | null;
  setSelectedPiece: (piece: Piece | null) => void;
}) {
  const { t } = useTranslation();
  const store = useContext(TreeStateContext)!;
  const fen = useStore(store, (s) => s.currentNode().fen);
  const headers = useStore(store, (s) => s.headers);
  const setFen = useStore(store, (s) => s.setFen);
  const setVariant = useStore(store, (s) => s.setVariant);
  const info = variantInfo(headers.variant);

  return (
    <Card
      shadow="md"
      style={{ position: "relative", overflow: "visible" }}
      className={classes.card}
      withBorder
    >
      <CloseButton
        style={{ position: "absolute", top: 10, right: 15 }}
        onClick={() => setEditingMode(false)}
      />
      <FenInput currentFen={fen} />
      <Select
        label={t("Board.Variant")}
        size="xs"
        radius="xs"
        mt="sm"
        data={VARIANTS.map((variant) => ({ value: variant.key, label: variant.label }))}
        value={variantKey(headers.variant)}
        onChange={(value) => {
          const variant = variantInfo(value);
          setVariant(headerName(variant));
        }}
      />
      {(info.rules === "crazyhouse" || info.rules === "3check") && (
        <Text size="xs" c="dimmed" mt={4} lh={1.4}>
          {info.rules === "crazyhouse"
            ? "Edit pieces in hand with the bracketed part of the FEN, e.g. …/8/4K3[QNq] w - - 0 1."
            : "Edit remaining checks with the +N+N fields in the FEN."}
        </Text>
      )}
      <Divider my="md" />
      <PiecesGrid
        fen={fen}
        boardRef={boardRef}
        onPut={(newFen) => {
          setFen(newFen);
        }}
        onPocketDrop={(color, role) => {
          if (role !== "king") setFen(addPocketPiece(fen, color, role));
        }}
        selectedPiece={selectedPiece}
        onSelectPiece={setSelectedPiece}
        orientation={headers.orientation}
      />
    </Card>
  );
}

export default EditingCard;
