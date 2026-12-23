import type { Chess, Color } from "chessops";
import { INITIAL_FEN } from "chessops/fen";
import { parseSan } from "chessops/san";
import type { ScoreValue } from "@/bindings";
import { ANNOTATION_INFO } from "./annotation";
import { formatAnnotationScore, scoreToCp } from "./autoAnalysis";
import { describeMove } from "./coach";
import { positionFromFen } from "./chessops";
import { formatScore } from "./score";

/** An engine line, compatible with the app's `BestMoves` (score from the side to move). */
export type AnnotatedLine = {
  score: ScoreValue;
  uciMoves?: string[];
  sanMoves?: string[];
};

/** One played move with the engine lines of the position before it. */
export type AnnotatedPly = {
  san: string;
  uci?: string;
  /** Engine lines at the position before the move, best first. */
  lines?: AnnotatedLine[] | null;
  /** Evaluation of the position after the move (opponent to move). */
  scoreAfter?: ScoreValue | null;
  /** Existing comment, preserved in the exported PGN. */
  comment?: string;
  /** Existing NAGs, preserved in the exported PGN. */
  nags?: number[];
};

export type AnnotatedGameInput = {
  headers?: Record<string, string>;
  startFen?: string;
  plies: AnnotatedPly[];
  thresholds?: {
    inaccuracy?: number;
    mistake?: number;
    blunder?: number;
    critical?: number;
  };
  /** Detect sacrifices for the `!!` annotation. Defaults to true. */
  sacrifices?: boolean;
};

export type MoveClassification =
  | "brilliant"
  | "good"
  | "best"
  | "ok"
  | "inaccuracy"
  | "mistake"
  | "blunder"
  | "unrated";

export type AnnotatedMove = {
  index: number;
  moveNumber: number;
  color: Color;
  san: string;
  bestSan: string | null;
  classification: MoveClassification;
  /** Annotation NAG for this move, if any. */
  nag: number | null;
  /** All NAGs to write, existing ones included. */
  nags: number[];
  cpLoss: number | null;
  /** Evaluation before the move, from White's perspective. */
  evalBefore: ScoreValue | null;
  /** Evaluation after the move, from White's perspective. */
  evalAfter: ScoreValue | null;
  critical: boolean;
  comment: string;
};

export type AnnotatedGame = {
  moves: AnnotatedMove[];
  criticalMoves: AnnotatedMove[];
  counts: Record<MoveClassification, number>;
  pgn: string;
};

const DEFAULT_THRESHOLDS = {
  inaccuracy: 50,
  mistake: 100,
  blunder: 200,
  critical: 150,
};

const CLASSIFICATION_NAG: Record<MoveClassification, number | null> = {
  brilliant: ANNOTATION_INFO["!!"].nag ?? null,
  good: ANNOTATION_INFO["!"].nag ?? null,
  best: null,
  ok: null,
  inaccuracy: ANNOTATION_INFO["?!"].nag ?? null,
  mistake: ANNOTATION_INFO["?"].nag ?? null,
  blunder: ANNOTATION_INFO["??"].nag ?? null,
  unrated: null,
};

const CLASSIFICATION_LABEL: Record<MoveClassification, string> = {
  brilliant: "Brilliant sacrifice.",
  good: "Good move.",
  best: "",
  ok: "",
  inaccuracy: "Inaccuracy.",
  mistake: "Mistake.",
  blunder: "Blunder.",
  unrated: "",
};

const PIECE_WEIGHT = { pawn: 1, knight: 3, bishop: 3, rook: 5, queen: 9, king: 0 } as const;

function negateScore(score: ScoreValue): ScoreValue {
  return { ...score, value: -score.value };
}

/** Converts a side-to-move score into White's perspective. */
function toWhiteScore(score: ScoreValue, turn: Color): ScoreValue {
  return turn === "white" ? score : negateScore(score);
}

function matchesLine(line: AnnotatedLine, ply: AnnotatedPly): boolean {
  const uci = ply.uci?.slice(0, 4);
  if (uci && line.uciMoves?.[0]?.slice(0, 4) === uci) return true;
  return Boolean(ply.san && line.sanMoves?.[0] === ply.san);
}

function evalTag(score: ScoreValue | null): string | null {
  if (!score) return null;
  if (score.type === "cp") return `[%eval ${(score.value / 100).toFixed(2)}]`;
  if (score.type === "mate") return `[%eval #${score.value}]`;
  return null;
}

function escapeHeader(value: string): string {
  return value
    .replace(/\\/g, "\\\\")
    .replace(/"/g, '\\"')
    .replace(/[\r\n]+/g, " ");
}

function escapeComment(value: string): string {
  return value
    .replace(/\{/g, "(")
    .replace(/\}/g, ")")
    .replace(/[\r\n]+/g, " ")
    .trim();
}

function classify(
  cpLoss: number | null,
  isBest: boolean,
  sharp: boolean,
  sacrificial: boolean,
  thresholds: Required<NonNullable<AnnotatedGameInput["thresholds"]>>,
): MoveClassification {
  if (cpLoss === null) return "unrated";
  if (sacrificial && isBest) return "brilliant";
  if (cpLoss >= thresholds.blunder) return "blunder";
  if (cpLoss >= thresholds.mistake) return "mistake";
  if (cpLoss >= thresholds.inaccuracy) return "inaccuracy";
  if (isBest && sharp) return "good";
  if (isBest) return "best";
  return "ok";
}

function buildComment(
  move: Omit<AnnotatedMove, "comment">,
  descriptorReason: string | null,
  existing: string | undefined,
  inaccuracyCp: number,
): string {
  const parts: string[] = [];
  const label = CLASSIFICATION_LABEL[move.classification];
  if (label) parts.push(label);
  if (move.bestSan && move.bestSan !== move.san) parts.push(`Best was ${move.bestSan}.`);
  if (move.evalBefore && move.evalAfter) {
    parts.push(`Eval ${formatScore(move.evalBefore)} → ${formatScore(move.evalAfter)}.`);
  }
  if (move.cpLoss !== null && move.cpLoss >= inaccuracyCp) {
    parts.push(`${formatAnnotationScore(-move.cpLoss)} (${(move.cpLoss / 100).toFixed(2)}).`);
  }
  if (descriptorReason && ["inaccuracy", "mistake", "blunder"].includes(move.classification)) {
    parts.push(`${descriptorReason}.`);
  }
  if (existing) parts.push(existing);
  return parts.join(" ").trim();
}

export function toAnnotatedPgn(input: AnnotatedGameInput, moves: AnnotatedMove[]): string {
  const headers = { ...input.headers };
  const result = headers.Result ?? "*";
  headers.Result = result;
  if (input.startFen && input.startFen !== INITIAL_FEN) {
    headers.SetUp ??= "1";
    headers.FEN ??= input.startFen;
  }

  let pgn = "";
  for (const [tag, value] of Object.entries(headers)) {
    pgn += `[${tag} "${escapeHeader(value)}"]\n`;
  }
  pgn += "\n";

  const tokens: string[] = [];
  for (const move of moves) {
    if (move.color === "white") {
      tokens.push(`${move.moveNumber}.`);
    } else if (move.index === 0) {
      tokens.push(`${move.moveNumber}...`);
    }
    tokens.push(move.san);

    for (const nag of move.nags) tokens.push(`$${nag}`);

    const tag = move.comment.includes("[%eval") ? null : evalTag(move.evalAfter);
    const body = escapeComment(move.comment);
    const comment = [tag, body].filter(Boolean).join(" ");
    if (comment) tokens.push(`{${comment}}`);
  }

  pgn += tokens.join(" ");
  if (tokens.length > 0) pgn += ` ${result}`;
  return pgn.trim();
}

export function annotateGame(input: AnnotatedGameInput): AnnotatedGame {
  const thresholds = { ...DEFAULT_THRESHOLDS, ...input.thresholds };
  const detectSacrifices = input.sacrifices !== false;
  const startFen = input.startFen ?? INITIAL_FEN;
  const [start] = positionFromFen(startFen);
  let pos: Chess | null = start;
  let moveNumber = start?.fullmoves ?? 1;

  const bestScores = input.plies.map((ply) => {
    const best = ply.lines?.[0];
    return best ? scoreToCp(best.score) : null;
  });

  const moves: AnnotatedMove[] = [];
  const counts = Object.fromEntries(
    Object.keys(CLASSIFICATION_NAG).map((key) => [key, 0]),
  ) as Record<MoveClassification, number>;

  for (let i = 0; i < input.plies.length; i++) {
    const ply = input.plies[i];
    const color: Color = pos?.turn ?? (i % 2 === 0 ? "white" : "black");
    const bestLine = ply.lines?.[0] ?? null;
    const bestCp = bestScores[i];
    const nextBest = bestScores[i + 1];

    let playedCp: number | null = null;
    let playedScore: ScoreValue | null = null;
    const matching = ply.lines?.find((line) => matchesLine(line, ply));
    if (matching) {
      playedScore = matching.score;
      playedCp = scoreToCp(matching.score);
    } else if (ply.scoreAfter) {
      playedScore = negateScore(ply.scoreAfter);
      playedCp = -scoreToCp(ply.scoreAfter);
    } else if (nextBest !== null && nextBest !== undefined) {
      const reply = input.plies[i + 1]?.lines?.[0];
      if (reply) {
        playedScore = negateScore(reply.score);
        playedCp = -nextBest;
      }
    }

    const cpLoss =
      bestCp !== null && playedCp !== null ? Math.max(0, Math.round(bestCp - playedCp)) : null;

    let descriptorReason: string | null = null;
    let leavesPieceHanging = false;
    let movedPieceWorth = 0;
    if (pos) {
      const move = ply.san === "NULL" ? null : parseSan(pos, ply.san);
      if (move) {
        const descriptor = describeMove(pos, move);
        descriptorReason = descriptor.reason;
        leavesPieceHanging = descriptor.leavesPieceHanging;
        movedPieceWorth = PIECE_WEIGHT[descriptor.piece];
        pos.play(move);
      } else {
        pos = null;
      }
    }

    const secondCp = ply.lines?.[1] ? scoreToCp(ply.lines[1].score) : null;
    const sharp = bestCp !== null && secondCp !== null && bestCp - secondCp >= 150;
    const isBest = cpLoss !== null && cpLoss <= 15;
    const sacrificial = detectSacrifices && isBest && leavesPieceHanging && movedPieceWorth >= 3;

    const classification = classify(cpLoss, isBest, sharp, sacrificial, thresholds);
    const nag = CLASSIFICATION_NAG[classification];
    const nags = [...new Set(ply.nags ?? [])];
    if (nag !== null && !nags.includes(nag)) nags.push(nag);

    const evalBefore = bestLine ? toWhiteScore(bestLine.score, color) : null;
    const evalAfter = playedScore ? toWhiteScore(playedScore, color) : null;

    const base: Omit<AnnotatedMove, "comment"> = {
      index: i,
      moveNumber,
      color,
      san: ply.san,
      bestSan: bestLine?.sanMoves?.[0] ?? null,
      classification,
      nag,
      nags,
      cpLoss,
      evalBefore,
      evalAfter,
      critical: cpLoss !== null && cpLoss >= thresholds.critical,
    };

    moves.push({
      ...base,
      comment: buildComment(base, descriptorReason, ply.comment, thresholds.inaccuracy),
    });

    counts[classification]++;
    if (color === "black") moveNumber++;
  }

  return {
    moves,
    criticalMoves: moves.filter((move) => move.critical),
    counts,
    pgn: toAnnotatedPgn(input, moves),
  };
}
