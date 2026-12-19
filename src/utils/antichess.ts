import { type Move, isNormal, type Position, type SquareName, makeUci } from "chessops";
import { chessgroundDests } from "chessops/compat";
import { parseFen } from "chessops/fen";
import { Antichess } from "chessops/variant";

export const ANTICHESS_INITIAL_FEN =
  "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w - - 0 1";

export function isAntichessVariant(variant?: string | null): boolean {
  if (!variant) return false;
  const v = variant.trim().toLowerCase();
  return v === "antichess" || v === "giveaway" || v === "giveaway chess";
}

export function antichessFromFen(fen: string): Antichess | null {
  const parsed = parseFen(fen);
  if (parsed.isErr) return null;
  const res = Antichess.fromSetup(parsed.value);
  if (res.isErr) return null;
  return res.value;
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

const PIECE_WEIGHT: Record<string, number> = {
  pawn: 1,
  knight: 3,
  bishop: 3.2,
  rook: 5,
  queen: 9,
  king: 4,
};

/**
 * Evaluate an Antichess/Giveaway position from the perspective of `sideToScore`.
 * Higher is better: having fewer pieces / lower material and fewer forced replies wins.
 */
function evaluateAntichess(pos: Antichess, sideToScore: "white" | "black"): number {
  const outcome = pos.outcome();
  if (outcome) {
    if (outcome.winner === sideToScore) return 10000;
    if (outcome.winner === undefined) return 0;
    return -10000;
  }

  let ownScore = 0;
  let oppScore = 0;
  for (const sq of pos.board.occupied) {
    const piece = pos.board.get(sq);
    if (!piece) continue;
    const w = PIECE_WEIGHT[piece.role] ?? 1;
    if (piece.color === sideToScore) ownScore += w;
    else oppScore += w;
  }

  // Fewer own pieces + more opponent pieces is desirable in Giveaway Chess
  let score = (oppScore - ownScore) * 10;

  // Prefer having fewer pieces count overall
  const ownCount = pos.board[sideToScore].size();
  const oppCount = pos.board[sideToScore === "white" ? "black" : "white"].size();
  score += (oppCount - ownCount) * 8;

  // Slight bonus if opponent has fewer safe options / must capture
  const oppMoves = getLegalMoves(pos);
  if (pos.turn !== sideToScore) {
    score -= oppMoves.length * 0.25;
  } else {
    score += oppMoves.length * 0.25;
  }

  return score;
}

/**
 * Built-in Giveaway Chess (Antichess) engine using depth-2 alpha-beta search.
 * Picks legal moves (mandatory captures, king captures, king promotions) so the
 * engine can play Giveaway Chess immediately in both desktop and browser builds.
 */
export function chooseBestAntichessMove(fen: string): Move | null {
  const pos = antichessFromFen(fen);
  if (!pos || pos.isEnd()) return null;

  const side = pos.turn;
  const moves = getLegalMoves(pos);
  if (moves.length === 0) return null;
  if (moves.length === 1) return moves[0];

  let bestScore = -Infinity;
  let bestMoves: Move[] = [];

  for (const move of moves) {
    const next = pos.clone();
    if (!next.isLegal(move)) continue;
    next.play(move);

    const score = negamax(next, 1, -Infinity, Infinity, side);
    // Small tie-breaker favoring moves that don't expose extra material traps
    const adj =
      score + (isNormal(move) && move.promotion === "king" ? 0.5 : 0);

    if (adj > bestScore + 1e-6) {
      bestScore = adj;
      bestMoves = [move];
    } else if (Math.abs(adj - bestScore) <= 1e-6) {
      bestMoves.push(move);
    }
  }

  if (bestMoves.length === 0) return moves[0];
  return bestMoves[Math.floor(Math.random() * bestMoves.length)];
}

function negamax(
  pos: Antichess,
  depth: number,
  alpha: number,
  beta: number,
  rootSide: "white" | "black",
): number {
  const outcome = pos.outcome();
  if (outcome || depth <= 0) {
    return evaluateAntichess(pos, rootSide);
  }

  const moves = getLegalMoves(pos);
  if (moves.length === 0) {
    return evaluateAntichess(pos, rootSide);
  }

  const maximizing = pos.turn === rootSide;
  let best = maximizing ? -Infinity : Infinity;

  // Cap branching slightly to keep UI snappy on wide tactical trees
  const limit = moves.length > 28 ? 28 : moves.length;
  for (let i = 0; i < limit; i++) {
    const move = moves[i];
    if (!pos.isLegal(move)) continue;
    const next = pos.clone();
    next.play(move);
    const val = negamax(next, depth - 1, alpha, beta, rootSide);
    if (maximizing) {
      if (val > best) best = val;
      if (val > alpha) alpha = val;
    } else {
      if (val < best) best = val;
      if (val < beta) beta = val;
    }
    if (beta <= alpha) break;
  }

  return best === Infinity || best === -Infinity ? evaluateAntichess(pos, rootSide) : best;
}

export function formatAntichessMoveUci(move: Move): string {
  return makeUci(move);
}
