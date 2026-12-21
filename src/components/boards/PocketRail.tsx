import type { Role } from "chessops";
import { useTranslation } from "react-i18next";
import PieceComponent from "../common/Piece";
import classes from "./PocketRail.module.css";

export interface PocketMaterial {
  white?: Record<string, number>;
  black?: Record<string, number>;
}

const POCKET_ROLES: Role[] = ["queen", "rook", "bishop", "knight", "pawn"];

/** Crazyhouse pieces in hand for both sides, oriented with the board. */
export function PocketRail({
  pockets,
  turn,
  orientation,
  dropRole,
  onSelect,
  onDropFromBoard,
  onRemove,
}: {
  pockets: PocketMaterial;
  turn: "white" | "black";
  orientation: "white" | "black";
  dropRole: Role | null;
  onSelect: (role: Role | null) => void;
  /** Position setup: a board piece was dragged onto a pocket side. */
  onDropFromBoard?: (color: "white" | "black", role: Role, from: string) => void;
  /** Position setup: clicking a hand piece removes one (for mistaken drops). */
  onRemove?: (color: "white" | "black", role: Role) => void;
}) {
  const { t } = useTranslation();
  const sides: Array<"white" | "black"> =
    orientation === "white" ? ["black", "white"] : ["white", "black"];

  return (
    <div className={classes.pocketRail} aria-label={t("Appearance.PiecesInHand")}>
      {sides.map((color) => {
        const active = color === turn;
        const entries = POCKET_ROLES.map((role) => ({
          role,
          count: pockets[color]?.[role] ?? 0,
        })).filter((entry) => entry.count > 0);

        return (
          <div
            key={color}
            className={classes.pocketSide}
            data-active={active || undefined}
            data-pocket-color={color}
            onPointerUp={() => {
              if (!onDropFromBoard) return;
              const dragging = document.querySelector<HTMLElement>("piece.dragging");
              if (!dragging) return;
              const role = POCKET_ROLES.find((item) => dragging.classList.contains(item));
              const from = (dragging as HTMLElement & { cgKey?: string }).cgKey;
              if (role && from) onDropFromBoard(color, role, from);
            }}
          >
            <span className={classes.pocketSideLabel}>{color === "white" ? "W" : "B"}</span>
            <div className={classes.pocketPieces}>
              {entries.length === 0 ? (
                <span className={classes.pocketEmpty}>–</span>
              ) : (
                entries.map(({ role, count }) => (
                  <button
                    key={role}
                    type="button"
                    className={classes.pocketPiece}
                    data-droppable={active || undefined}
                    data-selected={(active && dropRole === role) || undefined}
                    disabled={!active && !onRemove}
                    draggable={active}
                    onDragStart={(event) => {
                      event.dataTransfer.setData("text/plain", role);
                      event.dataTransfer.effectAllowed = "move";
                    }}
                    onClick={() => {
                      if (onRemove) {
                        onRemove(color, role);
                        return;
                      }
                      if (active) onSelect(dropRole === role ? null : role);
                    }}
                    title={
                      onRemove
                        ? t("Appearance.PieceInHandRemove", { count, piece: role })
                        : active
                          ? t("Appearance.PieceInHandActive", { count, piece: role })
                          : t("Appearance.PieceInHand", { count, piece: role })
                    }
                    aria-label={t("Appearance.PieceInHand", { count, piece: role })}
                  >
                    <PieceComponent piece={{ role, color }} size={46} />
                    <span className={classes.pocketCount}>{count}</span>
                  </button>
                ))
              )}
            </div>
          </div>
        );
      })}
    </div>
  );
}

export default PocketRail;
