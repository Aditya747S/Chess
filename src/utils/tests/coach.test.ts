import { describe, expect, test } from "vitest";
import { Chess } from "chessops";
import { parseSan } from "chessops/san";
import {
  buildCoachHint,
  buildSpyOverlay,
  buildThreatenedSquareShapes,
  classifyMoveQuality,
  computeAssistedCalculation,
  describeMove,
  evaluateCoachWatch,
  getThreatenedSquares,
} from "@/utils/coach";

describe("coach core helpers", () => {
  test("describeMove detects check, capture, and hanging pieces", () => {
    const pos = Chess.default();
    const e4 = parseSan(pos, "e4")!;
    const e4Desc = describeMove(pos, e4);
    expect(e4Desc.san).toBe("e4");
    expect(e4Desc.isCapture).toBe(false);
    expect(e4Desc.isCheck).toBe(false);
    expect(e4Desc.tags).not.toContain("capture");

    // Position where Qxe7 gives check and captures a pawn
    pos.play(e4);
    pos.play(parseSan(pos, "e5")!);
    pos.play(parseSan(pos, "Qh5")!);
    pos.play(parseSan(pos, "Nc6")!);
    pos.play(parseSan(pos, "Bc4")!);
    pos.play(parseSan(pos, "Nf6")!);
    const mate = parseSan(pos, "Qxf7#")!;
    const mateDesc = describeMove(pos, mate);
    expect(mateDesc.isCheckmate).toBe(true);
    expect(mateDesc.isCapture).toBe(true);
    expect(mateDesc.tags).toContain("checkmate");
  });

  test("classifyMoveQuality maps eval deltas accurately", () => {
    const best = { type: "cp" as const, value: 100 };
    expect(classifyMoveQuality({ type: "cp", value: 95 }, best, "white")).toBe("best");
    expect(classifyMoveQuality({ type: "cp", value: 65 }, best, "white")).toBe("good");
    expect(classifyMoveQuality({ type: "cp", value: 20 }, best, "white")).toBe("inaccuracy");
    expect(classifyMoveQuality({ type: "cp", value: -60 }, best, "white")).toBe("mistake");
    expect(classifyMoveQuality({ type: "cp", value: -250 }, best, "white")).toBe("blunder");

    // Sacrifice: leaves piece hanging while keeping near-best eval
    expect(
      classifyMoveQuality({ type: "cp", value: 85 }, best, "white", {
        leavesPieceHanging: true,
        materialDelta: 0,
        isCapture: false,
      }),
    ).toBe("sacrifice");
  });

  test("getThreatenedSquares identifies hanging and defended pieces", () => {
    // Black knight on a7 is undefended (far from king on e8) and attacked by White rook on a4.
    const fen = "4k3/n7/8/8/R7/8/8/4K3 w - - 0 1";
    const threatened = getThreatenedSquares(fen);
    const a7 = threatened.find((t) => t.square === "a7");
    expect(a7).toBeDefined();
    expect(a7?.status).toBe("hanging");
    expect(a7?.attackers).toBe(1);
    expect(a7?.defenders).toBe(0);

    const shapes = buildThreatenedSquareShapes(fen);
    expect(shapes.some((s) => s.orig === "a7" && s.brush === "red")).toBe(true);
  });

  test("buildCoachHint distinguishes subtle vs broad hints without engine", () => {
    const fen = "4k3/8/8/8/8/8/3R4/4K3 w - - 0 1";
    const subtle = buildCoachHint(fen, undefined, "subtle");
    expect(subtle).not.toBeNull();
    expect(subtle?.source).toBe("heuristic");
    expect(subtle?.shapes[0]?.dest).toBeUndefined();

    const broad = buildCoachHint(fen, undefined, "broad");
    expect(broad).not.toBeNull();
    expect(broad?.shapes[0]?.dest).toBeDefined();
  });

  test("buildSpyOverlay reports hanging targets when no engine PV exists", () => {
    const fen = "4k3/3r4/8/8/3N4/8/8/4K3 w - - 0 1";
    const spy = buildSpyOverlay(fen, undefined);
    expect(spy).not.toBeNull();
    expect(spy?.message).toContain("d4");
  });

  test("evaluateCoachWatch honors strict, balanced, and relaxed thresholds", () => {
    const prev = { type: "cp" as const, value: 120 };
    const next = { type: "cp" as const, value: 65 }; // 55 cp loss

    const strict = evaluateCoachWatch(prev, next, "white", "h3", "Nf3", "strict");
    expect(strict.shouldAlert).toBe(true);
    expect(strict.severity).toBe("inaccuracy");

    const relaxed = evaluateCoachWatch(prev, next, "white", "h3", "Nf3", "relaxed");
    expect(relaxed.shouldAlert).toBe(false);

    const blunder = evaluateCoachWatch(
      { type: "cp", value: 150 },
      { type: "cp", value: -200 },
      "white",
      "Qe4??",
      "Qd2",
      "balanced",
    );
    expect(blunder.shouldAlert).toBe(true);
    expect(blunder.severity).toBe("blunder");
    expect(blunder.message).toContain("Better was Qd2");
  });

  test("computeAssistedCalculation returns traffic-light colors for piece destinations", () => {
    const fen = "4k3/3q4/8/8/8/8/3R4/4K3 w - - 0 1";
    const targets = computeAssistedCalculation(fen, "d2");
    expect(targets.length).toBeGreaterThan(0);
    // Capturing the Black queen on d7 with Rxd7 must be rated green
    const capQ = targets.find((t) => t.dest === "d7");
    expect(capQ?.rating).toBe("green");
  });

  test("coach helpers parse Giveaway positions with mandatory captures", () => {
    const fen = "4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1";
    const targets = computeAssistedCalculation(fen, "e4", undefined, "Antichess");
    // e4xd5 is the only legal move because captures are mandatory.
    expect(targets.map((t) => t.dest)).toEqual(["d5"]);
    expect(getThreatenedSquares(fen, "Antichess")).toEqual(expect.any(Array));
  });
});
