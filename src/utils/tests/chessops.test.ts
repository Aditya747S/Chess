import { parseSquare } from "chessops";
import { parseFen } from "chessops/fen";
import { expect, test } from "vitest";
import {
    addPocketPiece,
    getCastlingSquare,
    removePocketPiece,
    squareFromBoardPoint,
} from "../chessops";

test("addPocketPiece adds to the hand and can remove the piece from the board", () => {
    const fen = "r3k2r/8/8/8/8/8/8/R3K2R w - - 0 1";
    expect(addPocketPiece(fen, "white", "queen")).toBe(
        "r3k2r/8/8/8/8/8/8/R3K2R[Q] w - - 0 1",
    );
    // a8 holds the black rook; moving it to White's hand leaves the square empty.
    expect(addPocketPiece(fen, "white", "rook", parseSquare("a8")!)).toBe(
        "4k2r/8/8/8/8/8/8/R3K2R[R] w - - 0 1",
    );
});

test("removePocketPiece removes one piece and drops an empty pocket", () => {
    expect(removePocketPiece("r3k2r/8/8/8/8/8/8/R3K2R[Q] w - - 0 1", "white", "queen")).toBe(
        "r3k2r/8/8/8/8/8/8/R3K2R w - - 0 1",
    );
    expect(removePocketPiece("4k3/8/8/8/8/8/8/4K3[QQq] w - - 0 1", "white", "queen")).toBe(
        "4k3/8/8/8/8/8/8/4K3[Qq] w - - 0 1",
    );
    const noPocket = "4k3/8/8/8/8/8/8/4K3 w - - 0 1";
    expect(removePocketPiece(noPocket, "white", "queen")).toBe(noPocket);
});

test("should get the correct castling square in the starting position", () => {
    const setup = parseFen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1").unwrap();
    expect(getCastlingSquare(setup, "w", "k")).toBe(parseSquare("h1"));
    expect(getCastlingSquare(setup, "w", "q")).toBe(parseSquare("a1"));
    expect(getCastlingSquare(setup, "b", "k")).toBe(parseSquare("h8"));
    expect(getCastlingSquare(setup, "b", "q")).toBe(parseSquare("a8"));
});

test("should get the correct castling square in FRC 1", () => {
    const setup = parseFen("bbqnnrkr/pppppppp/8/8/8/8/PPPPPPPP/BBQNNRKR w KQkq - 0 1").unwrap();
    expect(getCastlingSquare(setup, "w", "k")).toBe(parseSquare("h1"));
    expect(getCastlingSquare(setup, "w", "q")).toBe(parseSquare("f1"));
    expect(getCastlingSquare(setup, "b", "k")).toBe(parseSquare("h8"));
    expect(getCastlingSquare(setup, "b", "q")).toBe(parseSquare("f8"));
});

test("should get the correct castling square in FRC 500", () => {
    const setup = parseFen("brqnknrb/pppppppp/8/8/8/8/PPPPPPPP/BRQNKNRB w KQkq - 0 1").unwrap();
    expect(getCastlingSquare(setup, "w", "k")).toBe(parseSquare("g1"));
    expect(getCastlingSquare(setup, "w", "q")).toBe(parseSquare("b1"));
    expect(getCastlingSquare(setup, "b", "k")).toBe(parseSquare("g8"));
    expect(getCastlingSquare(setup, "b", "q")).toBe(parseSquare("b8"));
});

test("should get the correct castling square in FRC 600", () => {
    const setup = parseFen("rqbnkrnb/pppppppp/8/8/8/8/PPPPPPPP/RQBNKRNB w KQkq - 0 1").unwrap();
    expect(getCastlingSquare(setup, "w", "k")).toBe(parseSquare("f1"));
    expect(getCastlingSquare(setup, "w", "q")).toBe(parseSquare("a1"));
    expect(getCastlingSquare(setup, "b", "k")).toBe(parseSquare("f8"));
    expect(getCastlingSquare(setup, "b", "q")).toBe(parseSquare("a8"));
});

test("should get the correct castling square in FRC 608", () => {
    const setup = parseFen("rqnkrnbb/pppppppp/8/8/8/8/PPPPPPPP/RQNKRNBB w EAea - 0 1").unwrap();
    expect(getCastlingSquare(setup, "w", "k")).toBe(parseSquare("e1"));
    expect(getCastlingSquare(setup, "w", "q")).toBe(parseSquare("a1"));
    expect(getCastlingSquare(setup, "b", "k")).toBe(parseSquare("e8"));
    expect(getCastlingSquare(setup, "b", "q")).toBe(parseSquare("a8"));
});

test("maps a board drop point to a square in both orientations", () => {
    const rect = { left: 100, top: 50, width: 800, height: 800 };
    // Top-left square is a8 when White is at the bottom.
    expect(squareFromBoardPoint(150, 100, rect, "white")).toBe(56);
    // Top-left square is h1 when Black is at the bottom.
    expect(squareFromBoardPoint(150, 100, rect, "black")).toBe(7);
    expect(squareFromBoardPoint(50, 100, rect, "white")).toBeUndefined();
});
