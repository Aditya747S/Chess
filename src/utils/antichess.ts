import { type Move, type Position, type SquareName } from "chessops";
import { chessgroundDests } from "chessops/compat";

export function isAntichessVariant(variant?: string | null): boolean {
  if (!variant) return false;
  const v = variant.trim().toLowerCase();
  return v === "antichess" || v === "giveaway" || v === "giveaway chess";
}

export function getLegalMoves(pos: Position): Move[] {
  const dests = chessgroundDests(pos);
  const moves: Move[] = [];
  for (const [fromStr, toList] of dests.entries()) {
    const from = squareIndex(fromStr);
    const piece = pos.board.get(from);
    if (!piece) continue;
    const isPawn = piece.role === "pawn";
    for (const toStr of toList) {
      const to = squareIndex(toStr);
      const toRank = Math.floor(to / 8);
      if (isPawn && (toRank === 0 || toRank === 7)) {
        // In Giveaway/Antichess, pawns may promote to queen, rook, bishop, knight, or king
        for (const promotion of ["queen", "rook", "bishop", "knight", "king"] as const) {
          moves.push({ from, to, promotion });
        }
      } else {
        moves.push({ from, to });
      }
    }
  }
  return moves;
}

function squareIndex(name: SquareName): number {
  const file = name.charCodeAt(0) - 97;
  const rank = name.charCodeAt(1) - 49;
  return rank * 8 + file;
}
