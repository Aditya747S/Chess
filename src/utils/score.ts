import type { Color } from "chessops";
import { match } from "ts-pattern";
import type { BestMoves, Score, ScoreValue } from "@/bindings";
import type { Annotation } from "./annotation";
import { positionFromFen } from "./chessops";

export const INITIAL_SCORE: Score = {
    value: {
        type: "cp",
        value: 15,
    },
    wdl: null,
};

const CP_CEILING = 1000;

const clamp = (value: number, min: number, max: number) => Math.min(Math.max(value, min), max);

export function formatScore(score: ScoreValue, precision = 2): string {
    let scoreText = match(score.type)
        .with("cp", () => Math.abs(score.value / 100).toFixed(precision))
        .with("mate", () => `M${Math.abs(score.value)}`)
        .with("dtz", () => `DTZ${Math.abs(score.value)}`)
        .exhaustive();
    if (score.type !== "dtz") {
        if (score.value > 0) {
            scoreText = `+${scoreText}`;
        }
        if (score.value < 0) {
            scoreText = `-${scoreText}`;
        }
    }
    return scoreText;
}

export function getWinChance(centipawns: number) {
    return 50 + 50 * (2 / (1 + Math.exp(-0.00368208 * centipawns)) - 1);
}

const MATE_CP = 10000;
const MATE_STEP = 10;

/**
 * A score in centipawns from the side to move at that position. Mate is folded
 * into a huge cp value that keeps its sign and gets bigger the closer the mate,
 * so the usual subtraction still ranks a mate above any normal score.
 */
export function scoreToCp(score: ScoreValue): number {
    if (score.type === "mate") {
        // Mate 0 means the side to move is already mated, so it is a loss for them.
        if (score.value === 0) return -MATE_CP;
        const distance = Math.min(Math.abs(score.value), 99);
        const magnitude = MATE_CP - distance * MATE_STEP;
        return score.value > 0 ? magnitude : -magnitude;
    }
    return score.value;
}

/** Lichess-style accuracy from the win chance before and after the move. */
export function moveAccuracy(beforeCp: number, afterCp: number): number {
    const drop = getWinChance(beforeCp) - getWinChance(afterCp);
    return Math.max(0, Math.min(100, 103.1668 * Math.exp(-0.04354 * drop) - 3.1669 + 1));
}

// Mate zero has no sign. Resolve its winner from the actual position, without
// changing the stored score (which must still round-trip as [%eval #0]). The
// signed sentinel is only for consumers that normalize mate scores by sign.
export function resolveMateScore(
    score: ScoreValue,
    fen: string,
    variant?: string | null,
): ScoreValue {
    if (score.type !== "mate" || score.value !== 0) return score;
    const [position] = positionFromFen(fen, variant);
    if (!position?.isCheckmate()) return score;
    return { type: "mate", value: position.turn === "white" ? -1 : 1 };
}

export function normalizeScore(score: ScoreValue, color: Color): number {
    let cp = score.value;
    if (color === "black") {
        cp *= -1;
    }
    if (score.type === "mate") {
        cp = CP_CEILING * Math.sign(cp);
    }
    return clamp(cp, -CP_CEILING, CP_CEILING);
}

function normalizeScores(
    prev: ScoreValue,
    next: ScoreValue,
    color: Color,
): { prevCP: number; nextCP: number } {
    return {
        prevCP: normalizeScore(prev, color),
        nextCP: normalizeScore(next, color),
    };
}

export function getAccuracy(prev: ScoreValue, next: ScoreValue, color: Color): number {
    const { prevCP, nextCP } = normalizeScores(prev, next, color);
    return clamp(
        103.1668 * Math.exp(-0.04354 * (getWinChance(prevCP) - getWinChance(nextCP))) - 3.1669 + 1,
        0,
        100,
    );
}

export function getCPLoss(prev: ScoreValue, next: ScoreValue, color: Color): number {
    const { prevCP, nextCP } = normalizeScores(prev, next, color);

    return Math.max(0, prevCP - nextCP);
}

export function getAnnotation(
    prevprev: ScoreValue | null,
    prev: ScoreValue | null,
    next: ScoreValue,
    color: Color,
    prevMoves: BestMoves[],
    is_sacrifice?: boolean,
    move?: string,
): Annotation {
    const { prevCP, nextCP } = normalizeScores(prev || { type: "cp", value: 0 }, next, color);
    const winChanceDiff = getWinChance(prevCP) - getWinChance(nextCP);

    if (winChanceDiff > 20) {
        return "??";
    }
    if (winChanceDiff > 10) {
        return "?";
    }
    if (winChanceDiff > 5) {
        return "?!";
    }

    if (prevMoves.length > 1) {
        const scores = normalizeScores(prevMoves[0].score.value, prevMoves[1].score.value, color);
        if (
            getWinChance(scores.prevCP) - getWinChance(scores.nextCP) > 10 &&
            move === prevMoves[0].sanMoves[0]
        ) {
            const scores = normalizeScores(
                prevprev || { type: "cp", value: 0 },
                prevMoves[0].score.value,
                color,
            );
            if (is_sacrifice) {
                return "!!";
            }
            if (getWinChance(scores.nextCP) - getWinChance(scores.prevCP) > 5) {
                return "!";
            }
        } else if (is_sacrifice && nextCP > -200) {
            return "!?";
        }
    }
    return "";
}
