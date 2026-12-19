import { isNormal, makeSquare } from "chessops";
import { positionFromFen } from "./chessops";
import {
  describeMove,
  getThreatenedSquares,
  listAllLegalMoves,
} from "./coach";

export type TacticalDrillMode = "attack" | "defence" | "check" | "mate";

export interface TacticalPuzzlePosition {
  id: string;
  label: string;
  fen: string;
  modes: TacticalDrillMode[];
}

export const TACTICAL_CATALOG: TacticalPuzzlePosition[] = [
  // === ATTACK TRAINING (exclusive — capture & tactical attack targets) ===
  {
    id: "atk-1",
    label: "Crossfire Captures",
    fen: "4k3/2p2r2/8/3N4/1b6/4P3/3R4/4K3 w - - 0 1",
    modes: ["attack"],
  },
  {
    id: "atk-2",
    label: "Open File Strike",
    fen: "r2q1rk1/pp2bppp/2n1pn2/3p4/3P1B2/2PB1N2/PP3PPP/R2Q1RK1 w - - 0 10",
    modes: ["attack"],
  },
  {
    id: "atk-3",
    label: "Central Piece Raid",
    fen: "r1bqkb1r/pppp1ppp/2n5/4p3/2BnP3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
    modes: ["attack"],
  },
  {
    id: "atk-4",
    label: "Skewer & Loose Pieces",
    fen: "4k3/8/8/8/4r3/8/1B3PPP/6K1 w - - 0 1",
    modes: ["attack"],
  },

  // === DEFENCE TRAINING (exclusive — identify attacked / hanging own pieces) ===
  {
    id: "def-1",
    label: "Hanging Pieces Under Fire",
    fen: "r2qk2r/ppp2ppp/2n5/3np1N1/2B5/8/PPPP1PPP/RNBQK2R b KQkq - 1 7",
    modes: ["defence"],
  },
  {
    id: "def-2",
    label: "Overloaded Defenders",
    fen: "r4rk1/1pp1qppp/p1np1n2/4p3/2B1P1b1/2NP1N2/PPP1QPPP/R4RK1 b - - 2 9",
    modes: ["defence"],
  },
  {
    id: "def-3",
    label: "Pinned & Exposed Pieces",
    fen: "r1b1kb1r/pppp1ppp/2n2q2/4N3/2B1P3/8/PPPP1PPP/RNBQK2R b KQkq - 0 5",
    modes: ["defence"],
  },
  {
    id: "def-4",
    label: "Defending the Back Rank",
    fen: "r2r2k1/pp3ppp/2p5/8/2B5/2N2Q2/PPP2PPP/4R1K1 b - - 0 1",
    modes: ["defence"],
  },

  // === CHECK TRAINING (exclusive — spot all checking moves) ===
  {
    id: "chk-1",
    label: "Queen & Bishop Checks",
    fen: "r1bq1rk1/ppp2ppp/2np4/4p3/2B1P3/5Q2/PPPP1PPP/RNB2RK1 w - - 0 7",
    modes: ["check"],
  },
  {
    id: "chk-2",
    label: "Knight & Rook Checks",
    fen: "5r1k/4N1pp/8/8/8/8/5PPP/4R1K1 w - - 0 1",
    modes: ["check"],
  },
  {
    id: "chk-3",
    label: "Long Diagonal Check",
    fen: "6k1/5ppp/8/8/2B5/8/5PPP/6K1 w - - 0 1",
    modes: ["check"],
  },
  {
    id: "chk-4",
    label: "Double Attack Checks",
    fen: "3r2k1/pp3ppp/2p5/8/2B5/2N2Q2/PPP2PPP/4R1K1 w - - 0 1",
    modes: ["check"],
  },

  // === MATE TRAINING (exclusive — crisp mate-in-one patterns) ===
  {
    id: "mat-1",
    label: "Back-Rank Mate in 1",
    fen: "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1",
    modes: ["mate"],
  },
  {
    id: "mat-2",
    label: "Smothered Mate in 1",
    fen: "6rk/6pp/3N4/8/8/8/6PP/6K1 w - - 0 1",
    modes: ["mate"],
  },
  {
    id: "mat-3",
    label: "Arabian Mate in 1",
    fen: "7k/5R2/5N2/8/8/8/6PP/6K1 w - - 0 1",
    modes: ["mate"],
  },
  {
    id: "mat-4",
    label: "Scholar's Mate in 1",
    fen: "r1bqk2r/pppp1ppp/2n2n2/2b1p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
    modes: ["mate"],
  },
];

export function computeTacticalTargets(
  fen: string,
  mode: TacticalDrillMode,
): string[] {
  const [pos] = positionFromFen(fen);
  if (!pos) return [];

  if (mode === "defence") {
    return getThreatenedSquares(fen)
      .filter(
        (t) =>
          t.color === pos.turn && (t.status === "hanging" || t.status === "attacked"),
      )
      .map((t) => t.square)
      .sort();
  }

  const legal = listAllLegalMoves(pos);
  const squares = new Set<string>();

  for (const mv of legal) {
    if (!isNormal(mv)) continue;
    const desc = describeMove(pos, mv);
    if (mode === "attack" && desc.isCapture) squares.add(makeSquare(mv.from));
    if (mode === "check" && desc.isCheck) squares.add(makeSquare(mv.from));
    if (mode === "mate" && desc.isCheckmate) squares.add(makeSquare(mv.from));
  }

  return Array.from(squares).sort();
}
