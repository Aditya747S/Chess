import type { Role } from "chessops";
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
}: {
  pockets: PocketMaterial;
  turn: "white" | "black";
  orientation: "white" | "black";
  dropRole: Role | null;
  onSelect: (role: Role | null) => void;
}) {
  const sides: Array<"white" | "black"> =
    orientation === "white" ? ["black", "white"] : ["white", "black"];

  return (
    <div className={classes.pocketRail} aria-label="Pieces in hand">
      {sides.map((color) => {
        const active = color === turn;
        const entries = POCKET_ROLES.map((role) => ({
          role,
          count: pockets[color]?.[role] ?? 0,
        })).filter((entry) => entry.count > 0);

        return (
          <div key={color} className={classes.pocketSide} data-active={active || undefined}>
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
                    disabled={!active}
                    draggable={active}
                    onDragStart={(event) => {
                      event.dataTransfer.setData("text/plain", role);
                      event.dataTransfer.effectAllowed = "move";
                    }}
                    onClick={() => active && onSelect(dropRole === role ? null : role)}
                    title={`${count} ${role} in hand${
                      active ? " — drag onto the board or click, then choose a square" : ""
                    }`}
                    aria-label={`${count} ${role} in hand`}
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
