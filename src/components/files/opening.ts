import type { SetStateAction } from "react";
import { type Card, createEmptyCard, fsrs, type Grade, generatorParameters } from "ts-fsrs";
import { z } from "zod";
import type { PracticeData } from "@/state/atoms";
import { isPrefix } from "@/utils/misc";
import { type TreeNode, treeIterator } from "@/utils/treeReducer";

const params = generatorParameters({ enable_fuzz: true });

const f = fsrs(params);

export const positionSchema = z.object({
    fen: z.string(),
    answer: z.string(),
    answers: z.array(z.string()).optional(),
    card: z.object({}).passthrough(),
});

export type Position = {
    fen: string;
    answer: string;
    /** All valid repertoire replies from this position (branches). */
    answers?: string[];
    card: Card;
};

export function isAnswerCorrect(position: Position, san: string): boolean {
    if (position.answers && position.answers.length > 0) {
        return position.answers.includes(san);
    }
    return position.answer === san;
}

export function buildFromTree(
    tree: TreeNode,
    color: "white" | "black" | "both",
    start: number[],
) {
    const cards: Position[] = [];
    const byFen = new Map<string, Position>();
    const iterator = treeIterator(tree);
    for (const item of iterator) {
        if (item.node.children.length === 0) {
            continue;
        }
        // Drill only positions at or below Start, matching coverage/gap analysis.
        const belowStart =
            start.length === 0 ||
            (isPrefix(start, item.position) && item.position.length > start.length);
        if (!belowStart) {
            continue;
        }
        const sideMatches =
            color === "both" ||
            (color === "white" && item.node.halfMoves % 2 === 0) ||
            (color === "black" && item.node.halfMoves % 2 === 1);
        if (!sideMatches) continue;

        const childSans = item.node.children
            .map((child) => child.san)
            .filter((s): s is string => Boolean(s));
        if (childSans.length === 0) continue;

        const existing = byFen.get(item.node.fen);
        if (existing) {
            const merged = existing.answers ?? [existing.answer];
            for (const s of childSans) {
                if (!merged.includes(s)) merged.push(s);
            }
            existing.answers = merged;
            continue;
        }

        const card: Position = {
            fen: item.node.fen,
            answer: childSans[0],
            answers: childSans,
            card: createEmptyCard(),
        };
        byFen.set(item.node.fen, card);
        cards.push(card);
    }
    return cards;
}

export type PositionStatus = "unseen" | "due" | "practiced";

export function getPositionStatus(card: Card, now: Date = new Date()): PositionStatus {
    if (card.reps === 0) {
        return "unseen";
    }
    const dueDate = new Date(card.due);
    return dueDate <= now ? "due" : "practiced";
}

type Stats = {
    unseen: number;
    due: number;
    practiced: number;
    nextDue: Date | null;
    total: number;
};

export function getStats(positions: Position[], now: Date = new Date()) {
    const stats: Stats = {
        unseen: 0,
        due: 0,
        practiced: 0,
        nextDue: null,
        total: positions.length,
    };
    for (const card of positions) {
        const status = getPositionStatus(card.card, now);
        if (status === "unseen") {
            stats.unseen++;
        } else if (status === "due") {
            stats.due++;
        } else {
            stats.practiced++;
            const dueDate = new Date(card.card.due);
            if (!stats.nextDue || dueDate < stats.nextDue) {
                stats.nextDue = dueDate;
            }
        }
    }
    return stats;
}

export function getCardForReview(
    positions: Position[],
    options: { random: boolean } = { random: false },
): Position | null {
    if (options.random) {
        return positions[Math.floor(Math.random() * positions.length)];
    }
    const now = new Date();

    const filtered = positions.filter((position) => new Date(position.card.due) <= now);

    return filtered.length > 0 ? filtered[0] : null;
}

export function updateCardPerformance(
    setPositions: React.Dispatch<SetStateAction<PracticeData>>,
    i: number,
    card: Card,
    grade: 1 | 2 | 3 | 4,
) {
    const schedulingCards = f.repeat(card, new Date());

    const { card: newCard, log } = schedulingCards[grade];

    setPositions((data) => {
        data.positions[i].card = newCard;
        data.logs.push({ ...log, fen: data.positions[i].fen });
        return {
            positions: data.positions,
            logs: data.logs,
        };
    });
}

export function syncDeck(
    existing: Position[],
    tree: TreeNode,
    color: "white" | "black" | "both",
    start: number[],
): { positions: Position[]; added: number; removed: number } {
    const freshPositions = buildFromTree(tree, color, start);

    const existingByFen = new Map<string, Position>();
    for (const pos of existing) {
        existingByFen.set(pos.fen, pos);
    }

    let added = 0;
    const merged: Position[] = [];
    for (const pos of freshPositions) {
        const prev = existingByFen.get(pos.fen);
        if (prev) {
            merged.push({ ...prev, answer: pos.answer, answers: pos.answers });
        } else {
            merged.push(pos);
            added++;
        }
    }

    const freshFens = new Set(freshPositions.map((p) => p.fen));
    const removed = existing.filter((p) => !freshFens.has(p.fen)).length;

    return { positions: merged, added, removed };
}

export function getNextReviewTimes(card: Card): Record<Grade, Date> {
    const schedulingCards = f.repeat(card, new Date());
    return {
        1: schedulingCards[1].card.due,
        2: schedulingCards[2].card.due,
        3: schedulingCards[3].card.due,
        4: schedulingCards[4].card.due,
    };
}

export function formatReviewInterval(dueDate: Date): string {
    const now = new Date();
    const diffMs = dueDate.getTime() - now.getTime();
    const diffMin = Math.round(diffMs / 60000);
    const diffHrs = Math.round(diffMs / 3600000);
    const diffDays = Math.round(diffMs / 86400000);

    if (diffMin < 1) return "< 1m";
    if (diffMin < 60) return `${diffMin}m`;
    if (diffHrs < 24) return `${diffHrs}h`;
    if (diffDays < 30) return `${diffDays}d`;
    return `${Math.round(diffDays / 30)}mo`;
}
