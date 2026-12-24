import type { DrawShape } from "@lichess-org/chessground/draw";
import {
  type Chess,
  charToRole,
  type Color,
  isNormal,
  makeSquare,
  makeUci,
  type Move,
  parseSquare,
  type Role,
  type Square,
} from "chessops";
import {
  bishopAttacks,
  kingAttacks,
  knightAttacks,
  pawnAttacks,
  rookAttacks,
} from "chessops/attacks";
import { chessgroundDests } from "chessops/compat";
import { makeSan } from "chessops/san";
import type { BestMoves, ScoreValue } from "@/bindings";
import { getLegalMoves, isAntichessVariant } from "./antichess";
import { listDropMoves, positionFromFen } from "./chessops";
import { getCPLoss, getWinChance, normalizeScore } from "./score";
import { variantInfo } from "./variants";

function countAttackers(pos: Chess, sq: Square, byColor: Color): number {
  const occupied = pos.board.occupied;
  const opp: Color = byColor === "white" ? "black" : "white";
  let count = 0;
  count += pawnAttacks(opp, sq).intersect(pos.board.pieces(byColor, "pawn")).size();
  count += knightAttacks(sq).intersect(pos.board.pieces(byColor, "knight")).size();
  count += bishopAttacks(sq, occupied).intersect(pos.board.pieces(byColor, "bishop")).size();
  count += rookAttacks(sq, occupied).intersect(pos.board.pieces(byColor, "rook")).size();
  count += bishopAttacks(sq, occupied)
    .union(rookAttacks(sq, occupied))
    .intersect(pos.board.pieces(byColor, "queen"))
    .size();
  count += kingAttacks(sq).intersect(pos.board.pieces(byColor, "king")).size();
  return count;
}

export type MoveQuality =
  | "best"
  | "good"
  | "inaccuracy"
  | "mistake"
  | "blunder"
  | "sacrifice";

export type CoachLevel = "strict" | "balanced" | "relaxed";

export interface CoachSettings {
  enabled: boolean;
  level: CoachLevel;
  /** Minimum evaluation loss (centipawns) that triggers a warning. */
  thresholdCp: number;
  showPopup: boolean;
  playSound: boolean;
  dynamicHints: boolean;
  openingHints: boolean;
  showThreat: boolean;
  showThreatenedSquares: boolean;
  showSpy: boolean;
  showPlans: boolean;
}

export const DEFAULT_COACH_SETTINGS: CoachSettings = {
  enabled: false,
  level: "balanced",
  thresholdCp: 50,
  showPopup: true,
  playSound: true,
  dynamicHints: false,
  openingHints: false,
  showThreat: false,
  showThreatenedSquares: false,
  showSpy: false,
  showPlans: false,
};

export interface CoachBlunderThreshold {
  inaccuracyCp: number;
  mistakeCp: number;
  blunderCp: number;
  winChanceLoss: number;
}

export function getCoachThresholds(level: CoachLevel): CoachBlunderThreshold {
  switch (level) {
    case "strict":
      return { inaccuracyCp: 40, mistakeCp: 90, blunderCp: 180, winChanceLoss: 6 };
    case "relaxed":
      return { inaccuracyCp: 100, mistakeCp: 200, blunderCp: 350, winChanceLoss: 15 };
    case "balanced":
    default:
      return { inaccuracyCp: 60, mistakeCp: 130, blunderCp: 250, winChanceLoss: 10 };
  }
}

function thresholdsForCp(thresholdCp: number): CoachBlunderThreshold {
  const t = Math.max(1, thresholdCp);
  return { inaccuracyCp: t, mistakeCp: t * 2, blunderCp: t * 4, winChanceLoss: Math.max(5, t / 10) };
}

const PIECE_VALUES: Record<Role, number> = {
  pawn: 1,
  knight: 3,
  bishop: 3,
  rook: 5,
  queen: 9,
  king: 0,
};

export function materialBalance(pos: Chess, side: Color): number {
  let total = 0;
  for (const sq of pos.board.occupied) {
    const piece = pos.board.get(sq);
    if (!piece) continue;
    const val = PIECE_VALUES[piece.role];
    total += piece.color === side ? val : -val;
  }
  return total;
}

export interface MoveDescriptor {
  san: string;
  uci: string;
  from: string;
  to: string;
  piece: Role;
  isCapture: boolean;
  capturedRole: Role | null;
  isCheck: boolean;
  isCheckmate: boolean;
  isPromotion: boolean;
  promotionRole: Role | null;
  isCastling: boolean;
  materialDelta: number;
  /** True when the moved piece lands on a square attacked by the opponent with fewer defenders. */
  leavesPieceHanging: boolean;
  tags: string[];
  reason: string;
}

export function describeMove(pos: Chess, move: Move): MoveDescriptor {
  const san = makeSan(pos, move);
  const uci = makeUci(move);
  const from = isNormal(move) ? makeSquare(move.from) : makeSquare(move.to);
  const to = makeSquare(move.to);
  const movingPiece = isNormal(move) ? pos.board.get(move.from) : undefined;
  const targetPiece = isNormal(move) ? pos.board.get(move.to) : undefined;
  const piece: Role = isNormal(move) ? (movingPiece?.role ?? "pawn") : move.role;

  const isCastling = san.startsWith("O-O");
  const side = pos.turn;
  const opp: Color = side === "white" ? "black" : "white";
  const isOpponentPiece = Boolean(targetPiece && targetPiece.color !== side && !isCastling);
  const isEnPassant =
    piece === "pawn" && isNormal(move) && pos.epSquare === move.to && !targetPiece;
  const isCapture = isOpponentPiece || isEnPassant;
  const capturedRole: Role | null = isOpponentPiece
    ? targetPiece!.role
    : isEnPassant
      ? "pawn"
      : null;
  const isPromotion = isNormal(move) && Boolean(move.promotion);
  const promotionRole: Role | null = isNormal(move) ? (move.promotion ?? null) : null;
  const matBefore = materialBalance(pos, side);

  const next = pos.clone();
  next.play(move);

  const isCheck = next.isCheck();
  const isCheckmate = next.isCheckmate();
  const matAfter = materialBalance(next, side);
  const materialDelta = matAfter - matBefore;

  let leavesPieceHanging = false;
  let attacksAfter: string[] = [];
  if (isNormal(move) && !isCheckmate) {
    const destSq = move.to;
    const attackers = countAttackers(next, destSq, opp);
    const defenders = countAttackers(next, destSq, side);
    if (attackers > 0 && defenders === 0) {
      leavesPieceHanging = true;
    }
    // Check which higher-value or undefended enemy pieces the moved piece attacks (forks/threats)
    for (const sq of next.board
      .pieces(opp, "queen")
      .union(next.board.pieces(opp, "rook"))
      .union(next.board.pieces(opp, "bishop"))
      .union(next.board.pieces(opp, "knight"))) {
      const targetRole = next.board.get(sq)?.role;
      if (!targetRole) continue;
      if (piece === "knight" && knightAttacks(destSq).has(sq)) {
        attacksAfter.push(`${targetRole} on ${makeSquare(sq)}`);
      } else if (
        piece === "bishop" &&
        bishopAttacks(destSq, next.board.occupied).has(sq)
      ) {
        attacksAfter.push(`${targetRole} on ${makeSquare(sq)}`);
      } else if (
        piece === "rook" &&
        rookAttacks(destSq, next.board.occupied).has(sq)
      ) {
        attacksAfter.push(`${targetRole} on ${makeSquare(sq)}`);
      } else if (
        piece === "queen" &&
        bishopAttacks(destSq, next.board.occupied)
          .union(rookAttacks(destSq, next.board.occupied))
          .has(sq)
      ) {
        attacksAfter.push(`${targetRole} on ${makeSquare(sq)}`);
      }
    }
  }

  const fromRank = isNormal(move) ? Math.floor(move.from / 8) : -1;
  const toFile = isNormal(move) ? move.to % 8 : -1;
  const toRank = isNormal(move) ? Math.floor(move.to / 8) : -1;
  const backRank = side === "white" ? 0 : 7;
  const isDevelopment =
    (piece === "knight" || piece === "bishop") && fromRank === backRank && toRank !== backRank;
  const controlsCenter =
    toFile >= 2 && toFile <= 5 && toRank >= 2 && toRank <= 5;
  const isFork = attacksAfter.length >= 2;

  const tags: string[] = [];
  if (!isNormal(move)) tags.push("drop");
  if (isCheckmate) tags.push("checkmate");
  else if (isCheck) tags.push("check");
  if (isCapture) tags.push("capture");
  if (isFork) tags.push("fork");
  if (isPromotion) tags.push("promotion");
  if (isCastling) tags.push("castle");
  if (isDevelopment) tags.push("develop");
  if (controlsCenter && !isCastling) tags.push("center");
  if (leavesPieceHanging) tags.push("hanging");

  const parts: string[] = [];
  if (isCheckmate) {
    parts.push("Delivers checkmate");
  } else {
    if (isCastling) {
      parts.push(san === "O-O" ? "Castles kingside for king safety" : "Castles queenside for king safety");
    } else if (!isNormal(move)) {
      parts.push(`Drops ${piece} on ${to}`);
    } else if (isCapture && capturedRole) {
      parts.push(`Captures ${capturedRole}`);
    } else if (isDevelopment) {
      parts.push(`Develops ${piece} to ${to}`);
    } else {
      parts.push(`Moves ${piece} to ${to}`);
    }
    if (isPromotion && promotionRole) {
      parts.push(`promotes to ${promotionRole}`);
    }
    if (isCheck) {
      parts.push("gives check");
    }
    if (isFork) {
      parts.push(`forks ${attacksAfter.slice(0, 2).join(" & ")}`);
    } else if (attacksAfter.length === 1 && !isCapture) {
      parts.push(`attacks ${attacksAfter[0]}`);
    }
    if (controlsCenter && !isCastling && !isCapture && !isFork) {
      parts.push("fights for center");
    }
    if (leavesPieceHanging) {
      parts.push("leaves piece undefended");
    }
  }

  return {
    san,
    uci,
    from,
    to,
    piece,
    isCapture,
    capturedRole,
    isCheck,
    isCheckmate,
    isPromotion,
    promotionRole,
    isCastling,
    materialDelta,
    leavesPieceHanging,
    tags,
    reason: parts.join(", "),
  };
}

export function classifyMoveQuality(
  score: ScoreValue,
  bestScore: ScoreValue,
  turn: Color,
  descriptor?: Pick<MoveDescriptor, "leavesPieceHanging" | "materialDelta" | "isCapture">,
): MoveQuality {
  const bestCp = normalizeScore(bestScore, turn);
  const moveCp = normalizeScore(score, turn);
  const cpLoss = Math.max(0, bestCp - moveCp);
  const winDiff = Math.max(0, getWinChance(bestCp) - getWinChance(moveCp));

  if (
    descriptor?.leavesPieceHanging &&
    cpLoss <= 45 &&
    moveCp >= bestCp - 45 &&
    moveCp >= -100
  ) {
    return "sacrifice";
  }

  if (cpLoss <= 15 && winDiff <= 2) return "best";
  if (cpLoss <= 55 && winDiff <= 5) return "good";
  if (cpLoss <= 120 && winDiff <= 10) return "inaccuracy";
  if (cpLoss <= 250 && winDiff <= 20) return "mistake";
  return "blunder";
}

export function listAllLegalMoves(pos: Chess, variant?: string | null): Move[] {
  if (isAntichessVariant(variant)) {
    return getLegalMoves(pos);
  }
  const dests = chessgroundDests(pos, { chess960: variantInfo(variant).key === "chess960" });
  const moves: Move[] = [];
  for (const [fromStr, toList] of dests.entries()) {
    const from = (fromStr.charCodeAt(1) - 49) * 8 + (fromStr.charCodeAt(0) - 97);
    const piece = pos.board.get(from);
    if (!piece) continue;
    for (const toStr of toList) {
      const to = (toStr.charCodeAt(1) - 49) * 8 + (toStr.charCodeAt(0) - 97);
      const toRank = Math.floor(to / 8);
      if (piece.role === "pawn" && (toRank === 0 || toRank === 7)) {
        moves.push({ from, to, promotion: "queen" });
      } else {
        moves.push({ from, to });
      }
    }
  }
  return moves.concat(listDropMoves(pos));
}

export interface ThreatenedSquareInfo {
  square: string;
  role: Role;
  color: Color;
  attackers: number;
  defenders: number;
  status: "hanging" | "attacked" | "defended";
}

/**
 * Compute attacked, hanging (undefended/under-defended), and defended piece squares
 * using chessops attack maps. No engine required.
 */
export function getThreatenedSquares(
  fen: string,
  variant?: string | null,
): ThreatenedSquareInfo[] {
  const [pos] = positionFromFen(fen, variant);
  if (!pos) return [];
  const results: ThreatenedSquareInfo[] = [];

  for (const sq of pos.board.occupied) {
    const piece = pos.board.get(sq);
    if (!piece || piece.role === "king") continue;
    const opp: Color = piece.color === "white" ? "black" : "white";
    const attackers = countAttackers(pos, sq, opp);
    if (attackers === 0) continue;
    const defenders = countAttackers(pos, sq, piece.color);
    const status: ThreatenedSquareInfo["status"] =
      defenders === 0 ? "hanging" : attackers > defenders ? "attacked" : "defended";
    results.push({
      square: makeSquare(sq),
      role: piece.role,
      color: piece.color,
      attackers,
      defenders,
      status,
    });
  }
  return results;
}

export function buildThreatenedSquareShapes(fen: string, variant?: string | null): DrawShape[] {
  return getThreatenedSquares(fen, variant).map((item) => ({
    orig: item.square as DrawShape["orig"],
    brush:
      item.status === "hanging"
        ? "red"
        : item.status === "attacked"
          ? "yellow"
          : "green",
  }));
}

export interface CoachHintResult {
  kind: "subtle" | "broad";
  from: string;
  to: string;
  san: string;
  reason: string;
  shapes: DrawShape[];
  source: "engine" | "heuristic";
}

function pickHeuristicMove(
  pos: Chess,
  variant?: string | null,
): { move: Move; desc: MoveDescriptor } | null {
  const legal = listAllLegalMoves(pos, variant);
  if (legal.length === 0) return null;

  let best: { move: Move; desc: MoveDescriptor; score: number } | null = null;
  const giveaway = isAntichessVariant(variant);
  for (const move of legal) {
    const desc = describeMove(pos, move);
    let score = 0;
    if (giveaway) {
      // Giveaway: offering material is good, capturing or promoting is usually bad.
      if (desc.leavesPieceHanging) score += 50;
      if (desc.isCapture && desc.capturedRole) score -= PIECE_VALUES[desc.capturedRole] * 10;
      if (desc.isPromotion) score -= 20;
      if (desc.isCheckmate) score -= 10000;
    } else {
      if (desc.isCheckmate) score += 10000;
      if (desc.isPromotion) score += 90;
      if (desc.isCapture && desc.capturedRole) score += PIECE_VALUES[desc.capturedRole] * 12;
      if (desc.isCheck) score += 8;
      if (desc.isCastling) score += 6;
      if (desc.leavesPieceHanging) score -= PIECE_VALUES[desc.piece] * 10;
    }
    // Slight preference for central squares
    const file = desc.to.charCodeAt(0) - 97;
    const rank = desc.to.charCodeAt(1) - 49;
    if (file >= 2 && file <= 5 && rank >= 2 && rank <= 5) score += 2;

    if (!best || score > best.score) {
      best = { move, desc, score };
    }
  }
  return best ? { move: best.move, desc: best.desc } : null;
}

export function buildCoachHint(
  fen: string,
  bestMoves: BestMoves[] | undefined,
  mode: "subtle" | "broad",
  variant?: string | null,
): CoachHintResult | null {
  const [pos] = positionFromFen(fen, variant);
  if (!pos) return null;

  const top = bestMoves?.[0];
  let source: "engine" | "heuristic" = "heuristic";
  let from = "";
  let to = "";
  let san = "";
  let reason = "";

  if (top && top.uciMoves.length > 0) {
    const uci = top.uciMoves[0];
    from = uci.slice(0, 2);
    to = uci.slice(2, 4);
    const mv = parseUciLike(pos, uci);
    if (mv) {
      const desc = describeMove(pos, mv);
      san = desc.san;
      reason = desc.reason;
      source = "engine";
    }
  }

  if (!from || !to) {
    const pick = pickHeuristicMove(pos, variant);
    if (!pick) return null;
    from = pick.desc.from;
    to = pick.desc.to;
    san = pick.desc.san;
    reason = `${pick.desc.reason} (no engine loaded — heuristic)`;
  }

  const isDropHint = from === to;
  const shapes: DrawShape[] = isDropHint
    ? [{ orig: to as DrawShape["orig"], brush: source === "engine" ? "green" : "blue" }]
    : mode === "subtle"
      ? [{ orig: from as DrawShape["orig"], brush: "blue" }]
      : [
          {
            orig: from as DrawShape["orig"],
            dest: to as DrawShape["orig"],
            brush: source === "engine" ? "green" : "blue",
          },
        ];

  return {
    kind: mode,
    from,
    to,
    san,
    reason:
      mode === "subtle"
        ? isDropHint
          ? `Consider dropping a piece on ${to}.`
          : `Consider moving the piece on ${from}.`
        : `${san}: ${reason}`,
    shapes,
    source,
  };
}

function parseUciLike(pos: Chess, uci: string): Move | null {
  if (uci.length < 4) return null;
  if (uci[1] === "@") {
    const role = charToRole(uci[0]);
    const to = parseSquare(uci.slice(2, 4));
    if (!role || to === undefined) return null;
    const drop: Move = { role, to };
    return pos.isLegal(drop) ? drop : null;
  }
  const from = (uci.charCodeAt(1) - 49) * 8 + (uci.charCodeAt(0) - 97);
  const to = (uci.charCodeAt(3) - 49) * 8 + (uci.charCodeAt(2) - 97);
  const promoMap: Record<string, Role> = { q: "queen", r: "rook", b: "bishop", n: "knight" };
  const promotion = uci.length >= 5 ? promoMap[uci[4].toLowerCase()] : undefined;
  const mv: Move = promotion ? { from, to, promotion } : { from, to };
  return pos.isLegal(mv) ? mv : null;
}

/** Builds a board shape for a UCI move; drops become a circle on the target square. */
export function uciToShape(uci: string, brush: DrawShape["brush"]): DrawShape | null {
  if (uci.length < 4) return null;
  if (uci[1] === "@") {
    return { orig: uci.slice(2, 4) as DrawShape["orig"], brush };
  }
  return {
    orig: uci.slice(0, 2) as DrawShape["orig"],
    dest: uci.slice(2, 4) as DrawShape["orig"],
    brush,
  };
}

export function buildSpyOverlay(
  fen: string,
  bestMoves: BestMoves[] | undefined,
  variant?: string | null,
): { shapes: DrawShape[]; message: string } | null {
  const [pos] = positionFromFen(fen, variant);
  if (!pos) return null;

  // Flip turn temporarily to inspect the opponent's strongest reply/threat
  const oppSetup = pos.toSetup();
  oppSetup.turn = pos.turn === "white" ? "black" : "white";
  oppSetup.epSquare = undefined;

  const top = bestMoves?.[0];
  if (top && top.uciMoves.length >= 2) {
    const replyUci = top.uciMoves[1];
    const replySan = top.sanMoves[1] ?? replyUci;
    const shape = uciToShape(replyUci, "yellow");
    return {
      shapes: shape ? [shape] : [],
      message: `Expected opponent reply: ${replySan}`,
    };
  }

  // Fallback: show highest-priority hanging own piece under attack
  const hanging = getThreatenedSquares(fen, variant).filter(
    (s) => s.color === pos.turn && (s.status === "hanging" || s.status === "attacked"),
  );
  if (hanging.length > 0) {
    return {
      shapes: hanging.map((s) => ({
        orig: s.square as DrawShape["orig"],
        brush: s.status === "hanging" ? "red" : "yellow",
      })),
      message: `Opponent targets: ${hanging.map((h) => `${h.role} on ${h.square}`).join(", ")}`,
    };
  }

  return {
    shapes: [],
    message: "No immediate tactical threat detected (load an engine for deep spy PV).",
  };
}

export function buildPlansOverlay(
  fen: string,
  bestMoves: BestMoves[] | undefined,
  variant?: string | null,
): { shapes: DrawShape[]; message: string } {
  const top = bestMoves?.[0];
  if (top && top.uciMoves.length > 0) {
    const shapes: DrawShape[] = [];
    const maxArrows = Math.min(3, top.uciMoves.length);
    for (let i = 0; i < maxArrows; i++) {
      const shape = uciToShape(top.uciMoves[i], i === 0 ? "green" : i === 1 ? "blue" : "yellow");
      if (shape) shapes.push(shape);
    }
    const line = top.sanMoves.slice(0, 4).join(" ");
    return {
      shapes,
      message: `Engine plan: ${line}`,
    };
  }

  const hint = buildCoachHint(fen, undefined, "broad", variant);
  if (!hint) return { shapes: [], message: "No legal plans available." };
  return {
    shapes: hint.shapes,
    message: `Heuristic plan: ${hint.reason}`,
  };
}

export interface CoachWatchResult {
  shouldAlert: boolean;
  severity: "inaccuracy" | "mistake" | "blunder" | null;
  cpLoss: number;
  winChanceLoss: number;
  message: string;
}

export function evaluateCoachWatch(
  prevScore: ScoreValue,
  nextScore: ScoreValue,
  movedColor: Color,
  playedSan: string,
  bestSan: string | null,
  thresholdCp: number,
): CoachWatchResult {
  const thresholds = thresholdsForCp(thresholdCp);
  const cpLoss = getCPLoss(prevScore, nextScore, movedColor);
  const prevCp = normalizeScore(prevScore, movedColor);
  const nextCp = normalizeScore(nextScore, movedColor);
  const winChanceLoss = Math.max(0, getWinChance(prevCp) - getWinChance(nextCp));

  let severity: CoachWatchResult["severity"] = null;
  if (cpLoss >= thresholds.blunderCp || winChanceLoss >= thresholds.winChanceLoss * 2) {
    severity = "blunder";
  } else if (cpLoss >= thresholds.mistakeCp || winChanceLoss >= thresholds.winChanceLoss) {
    severity = "mistake";
  } else if (cpLoss >= thresholds.inaccuracyCp) {
    severity = "inaccuracy";
  }

  if (!severity) {
    return {
      shouldAlert: false,
      severity: null,
      cpLoss,
      winChanceLoss,
      message: "",
    };
  }

  const label =
    severity === "blunder" ? "Blunder" : severity === "mistake" ? "Mistake" : "Inaccuracy";
  const suggestion = bestSan && bestSan !== playedSan ? ` Better was ${bestSan}.` : "";
  return {
    shouldAlert: true,
    severity,
    cpLoss,
    winChanceLoss,
    message: `${label}: ${playedSan} loses ${(cpLoss / 100).toFixed(2)} pawns.${suggestion}`,
  };
}

export function getAttackCount(
  fen: string,
  sq: Square,
  byColor: Color,
  variant?: string | null,
): number {
  const [pos] = positionFromFen(fen, variant);
  if (!pos) return 0;
  return countAttackers(pos, sq, byColor);
}

/**
 * Assisted Calculation traffic-light evaluation for one selected piece.
 * Colors each legal destination square green (strong), yellow (playable), or red (bad/blunder).
 */
export function computeAssistedCalculation(
  fen: string,
  fromSquare: string,
  bestMoves?: BestMoves[],
  variant?: string | null,
): { dest: string; san: string; rating: "green" | "yellow" | "red"; reason: string }[] {
  const [pos] = positionFromFen(fen, variant);
  if (!pos || fromSquare.length !== 2) return [];
  const fromIdx = (fromSquare.charCodeAt(1) - 49) * 8 + (fromSquare.charCodeAt(0) - 97);
  const legal = listAllLegalMoves(pos, variant).filter((m) => isNormal(m) && m.from === fromIdx);
  if (legal.length === 0) return [];

  const giveaway = isAntichessVariant(variant);

  const engineScoreByUci = new Map<string, number>();
  let bestEngineCp = -Infinity;
  if (bestMoves && bestMoves.length > 0) {
    for (const line of bestMoves) {
      const u = line.uciMoves[0];
      if (!u) continue;
      const cp = normalizeScore(line.score.value, pos.turn);
      engineScoreByUci.set(u.slice(0, 4), cp);
      if (cp > bestEngineCp) bestEngineCp = cp;
    }
  }

  return legal.map((mv) => {
    const desc = describeMove(pos, mv);
    const key = desc.uci.slice(0, 4);
    const engineCp = engineScoreByUci.get(key);

    if (engineCp !== undefined && bestEngineCp > -Infinity) {
      const loss = bestEngineCp - engineCp;
      const rating: "green" | "yellow" | "red" =
        loss <= 45 ? "green" : loss <= 150 ? "yellow" : "red";
      return { dest: desc.to, san: desc.san, rating, reason: desc.reason };
    }

    // Honest static heuristic when no engine score exists for this destination
    if (giveaway) {
      const rating: "green" | "yellow" | "red" = desc.leavesPieceHanging
        ? "green"
        : desc.isCapture
          ? "red"
          : "yellow";
      return {
        dest: desc.to,
        san: desc.san,
        rating,
        reason: `${desc.reason} · Giveaway: offered material is good`,
      };
    }
    if (desc.isCheckmate) {
      return { dest: desc.to, san: desc.san, rating: "green" as const, reason: desc.reason };
    }
    const capturedVal = desc.capturedRole ? PIECE_VALUES[desc.capturedRole] : 0;
    const movedVal = PIECE_VALUES[desc.piece];
    if (desc.isCapture && capturedVal > movedVal) {
      return { dest: desc.to, san: desc.san, rating: "green" as const, reason: desc.reason };
    }
    if (desc.leavesPieceHanging) {
      return { dest: desc.to, san: desc.san, rating: "red" as const, reason: desc.reason };
    }
    if (
      desc.isCapture ||
      desc.isCheck ||
      desc.isCastling ||
      desc.tags.includes("fork") ||
      desc.tags.includes("develop") ||
      desc.tags.includes("center")
    ) {
      return { dest: desc.to, san: desc.san, rating: "green" as const, reason: desc.reason };
    }
    return { dest: desc.to, san: desc.san, rating: "yellow" as const, reason: desc.reason };
  });
}
