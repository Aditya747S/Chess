import {
    Chess,
    type Color,
    type DropMove,
    IllegalSetup,
    Material,
    type Move,
    makeSquare,
    type PositionError,
    parseUci,
    type Role,
    type Setup,
    type Square,
    type SquareName,
    SquareSet,
    squareFile,
    squareRank,
} from "chessops";
import { type FenError, InvalidFen, makeFen, parseFen } from "chessops/fen";
import { parseSan } from "chessops/san";
import { squareFromCoords } from "chessops/util";
import { setupPosition } from "chessops/variant";
import { match } from "ts-pattern";
import { rulesFromVariant } from "./variants";

export function positionFromFen(
    fen: string,
    variant?: string | null,
): [Chess, null] | [null, FenError | PositionError] {
    const [setup, error] = parseFen(fen).unwrap(
        (v) => [v, null],
        (e) => [null, e],
    );
    if (error) {
        return [null, error];
    }

    return setupPosition(rulesFromVariant(variant), setup).unwrap(
        (v) => [v as unknown as Chess, null],
        (e) => [null, e],
    );
}

export function swapMove(fen: string, color?: Color) {
    const setup = parseFen(fen).unwrap();
    if (color) {
        setup.turn = color;
    } else {
        setup.turn = setup.turn === "white" ? "black" : "white";
    }
    setup.epSquare = undefined;

    return makeFen(setup);
}

export function squareFromBoardPoint(
    x: number,
    y: number,
    rect: { left: number; top: number; width: number; height: number },
    orientation: "white" | "black",
): Square | undefined {
    if (rect.width <= 0 || rect.height <= 0) return undefined;
    const col = Math.floor(((x - rect.left) / rect.width) * 8);
    const row = Math.floor(((y - rect.top) / rect.height) * 8);
    if (col < 0 || col > 7 || row < 0 || row > 7) return undefined;
    const file = orientation === "white" ? col : 7 - col;
    const rank = orientation === "white" ? 7 - row : row;
    return rank * 8 + file;
}

export function squareToCoordinates(square: Square, orientation: "white" | "black") {    let file = squareFile(square) + 1;
    let rank = squareRank(square) + 1;
    if (orientation === "black") {
        file = 9 - file;
        rank = 9 - rank;
    }
    return { file, rank };
}

/** Squares covered by an Atomic explosion centered on the capture square. */
export function atomicExplosionSquares(to: Square): Square[] {
    const file = squareFile(to);
    const rank = squareRank(to);
    const squares: Square[] = [];
    for (let df = -1; df <= 1; df++) {
        for (let dr = -1; dr <= 1; dr++) {
            const f = file + df;
            const r = rank + dr;
            if (f >= 0 && f < 8 && r >= 0 && r < 8) squares.push(r * 8 + f);
        }
    }
    return squares;
}

/** Adds a piece to a pocket (crazyhouse hand), optionally removing it from a board square first. */
export function addPocketPiece(fen: string, color: Color, role: Role, from?: Square): string {
    const setup = parseFen(fen).unwrap();
    if (from !== undefined) {
        setup.board.take(from);
    }
    const pockets = setup.pockets ?? Material.empty();
    pockets[color][role] += 1;
    setup.pockets = pockets;
    return makeFen(setup);
}

/** Removes one piece from a pocket (crazyhouse hand); drops the pocket part when empty. */
export function removePocketPiece(fen: string, color: Color, role: Role): string {
    const setup = parseFen(fen).unwrap();
    const pockets = setup.pockets;
    if (!pockets || pockets[color][role] <= 0) {
        return fen;
    }
    pockets[color][role] -= 1;
    setup.pockets = pockets.isEmpty() ? undefined : pockets;
    return makeFen(setup);
}

const DROP_ROLES: Role[] = ["queen", "rook", "bishop", "knight", "pawn"];

/** Legal drop squares for the side to move, when the variant has pockets. */
export function getDropTargets(pos: Chess): SquareSet | undefined {
    const dropCapable = pos as unknown as {
        pockets?: { [color: string]: Record<Role, number> };
        dropDests?: () => SquareSet;
    };
    if (!dropCapable.pockets || !dropCapable.dropDests) {
        return undefined;
    }
    return dropCapable.dropDests();
}

/** All legal drops for the side to move (Crazyhouse-style variants). */
export function listDropMoves(pos: Chess): DropMove[] {
    const targets = getDropTargets(pos);
    if (!targets) {
        return [];
    }
    const pockets = (pos as unknown as { pockets: { [color: string]: Record<Role, number> } })
        .pockets[pos.turn];
    const moves: DropMove[] = [];
    for (const role of DROP_ROLES) {
        if ((pockets[role] ?? 0) <= 0) {
            continue;
        }
        for (const to of targets) {
            moves.push({ role, to });
        }
    }
    return moves;
}

export function chessopsError(error: PositionError | FenError) {
    return match(error)
        .with({ message: IllegalSetup.Empty }, () => "Errors.EmptyBoard")
        .with({ message: IllegalSetup.Kings }, () => "Errors.InvalidKings")
        .with({ message: IllegalSetup.OppositeCheck }, () => "Errors.OppositeCheck")
        .with({ message: IllegalSetup.PawnsOnBackrank }, () => "Errors.PawnsOnBackrank")
        .with({ message: InvalidFen.Board }, () => "Errors.InvalidBoard")
        .with({ message: InvalidFen.Castling }, () => "Errors.InvalidCastlingRights")
        .with({ message: InvalidFen.EpSquare }, () => "Errors.InvalidEpSquare")
        .with({ message: InvalidFen.Fen }, () => "Errors.InvalidFen")
        .with({ message: InvalidFen.Fullmoves }, () => "Errors.InvalidFullmoves")
        .with({ message: InvalidFen.Halfmoves }, () => "Errors.InvalidHalfmoves")
        .with({ message: InvalidFen.Pockets }, () => "Errors.InvalidPockets")
        .with({ message: InvalidFen.RemainingChecks }, () => "Errors.InvalidRemainingChecks")
        .with({ message: InvalidFen.Turn }, () => "Errors.InvalidTurn")
        .otherwise(() => "Errors.Unknown");
}

export function forceEnPassant(dests: Map<SquareName, SquareName[]>, pos: Chess) {
    const epSquare = pos.epSquare ? makeSquare(pos.epSquare) : undefined;
    if (!epSquare) {
        return dests;
    }
    for (const [from, to] of dests.entries()) {
        let seen = false;
        if (to.includes(epSquare)) {
            seen = true;
            dests.set(from, [epSquare]);
        }
        if (!seen) {
            dests.delete(from);
        }
    }
    return dests;
}

export function getPiecesCount(pos: Chess) {
    return (
        pos.board.pawn.size() +
        pos.board.knight.size() +
        pos.board.bishop.size() +
        pos.board.rook.size() +
        pos.board.queen.size() +
        pos.board.king.size()
    );
}

export function hasCaptures(pos: Chess) {
    const dests = pos.allDests();
    for (const to of dests.values()) {
        for (const square of to) {
            if (pos.board.get(square)) {
                return true;
            }
        }
    }
    return false;
}

export function isOp1(pos: Chess) {
    const whitePawns = pos.board.pawn.intersect(pos.board.white);
    const blackPawns = pos.board.pawn.intersect(pos.board.black);

    // Exclude positions where one side has only a king and at most one pawn
    const whiteSize = pos.board.white.size();
    const blackSize = pos.board.black.size();
    if (whiteSize <= 2 && whitePawns.size() === whiteSize - 1) return false;
    if (blackSize <= 2 && blackPawns.size() === blackSize - 1) return false;

    // Check for at least one opposing pair of pawns
    let shifted = whitePawns.shl64(8);
    let squaresInFront = shifted;
    for (let i = 0; i < 4 && shifted.nonEmpty(); i++) {
        shifted = shifted.shl64(8);
        squaresInFront = squaresInFront.union(shifted);
    }
    return squaresInFront.intersects(blackPawns);
}

export function parseSanOrUci(pos: Chess, sanOrUci: string): Move | null {
    const sanParsed = parseSan(pos, sanOrUci);
    if (sanParsed) {
        return sanParsed;
    }

    const uciParsed = parseUci(sanOrUci);
    if (uciParsed) {
        return uciParsed;
    }

    return null;
}

export function getCastlingSquare(setup: Setup, color: "w" | "b", side: "q" | "k") {
    const kingSquare = (color === "w" ? setup.board.white : setup.board.black)
        .intersect(setup.board.king)
        .singleSquare();
    if (kingSquare === undefined) {
        return;
    }

    let possibleRookSquares = SquareSet.empty();
    for (let file = 0; file < 8; file++) {
        const newSquare = squareFromCoords(file, squareRank(kingSquare));
        if (newSquare === undefined) {
            continue;
        }
        if (side === "q" && file < squareFile(kingSquare)) {
            possibleRookSquares = possibleRookSquares.set(newSquare, true);
        } else if (side === "k" && file > squareFile(kingSquare)) {
            possibleRookSquares = possibleRookSquares.set(newSquare, true);
        }
    }

    const rookSquares = (color === "w" ? setup.board.white : setup.board.black)
        .intersect(setup.board.rook)
        .intersect(possibleRookSquares);

    return rookSquares.first();
}
