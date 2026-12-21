export interface EndgameEntry {
  id: string;
  title: string;
  category: "Basic Mates" | "Pawn Endings" | "Rook Endings" | "Minor Piece Endings";
  description: string;
  fen: string;
  goal: string;
}

/** Translation keys for the catalog fields; resolved at the render site. */
export const ENDGAME_CATEGORY_KEYS: Record<EndgameEntry["category"], string> = {
  "Basic Mates": "Endgame.Category.BasicMates",
  "Pawn Endings": "Endgame.Category.PawnEndings",
  "Rook Endings": "Endgame.Category.RookEndings",
  "Minor Piece Endings": "Endgame.Category.MinorPieceEndings",
};

export const ENDGAME_CATEGORY_SHORT_KEYS: Record<EndgameEntry["category"], string> = {
  "Basic Mates": "Endgame.CategoryShort.BasicMates",
  "Pawn Endings": "Endgame.CategoryShort.PawnEndings",
  "Rook Endings": "Endgame.CategoryShort.RookEndings",
  "Minor Piece Endings": "Endgame.CategoryShort.MinorPieceEndings",
};

export const ENDGAME_TITLE_KEYS: Record<string, string> = {
  kqk: "Endgame.Kqk.Title",
  krk: "Endgame.Krk.Title",
  kbbk: "Endgame.Kbbk.Title",
  kbnk: "Endgame.Kbnk.Title",
  "kpk-opposition": "Endgame.KpkOpposition.Title",
  "pawn-square": "Endgame.PawnSquare.Title",
  lucena: "Endgame.Lucena.Title",
  philidor: "Endgame.Philidor.Title",
  "rook-vs-pawn": "Endgame.RookVsPawn.Title",
  "bishop-vs-rook": "Endgame.BishopVsRook.Title",
  "knight-vs-pawn": "Endgame.KnightVsPawn.Title",
  "queen-vs-pawn-7th": "Endgame.QueenVsPawn7th.Title",
};

export const ENDGAME_DESCRIPTION_KEYS: Record<string, string> = {
  kqk: "Endgame.Kqk.Description",
  krk: "Endgame.Krk.Description",
  kbbk: "Endgame.Kbbk.Description",
  kbnk: "Endgame.Kbnk.Description",
  "kpk-opposition": "Endgame.KpkOpposition.Description",
  "pawn-square": "Endgame.PawnSquare.Description",
  lucena: "Endgame.Lucena.Description",
  philidor: "Endgame.Philidor.Description",
  "rook-vs-pawn": "Endgame.RookVsPawn.Description",
  "bishop-vs-rook": "Endgame.BishopVsRook.Description",
  "knight-vs-pawn": "Endgame.KnightVsPawn.Description",
  "queen-vs-pawn-7th": "Endgame.QueenVsPawn7th.Description",
};

export const ENDGAME_GOAL_KEYS: Record<string, string> = {
  kqk: "Endgame.Kqk.Goal",
  krk: "Endgame.Krk.Goal",
  kbbk: "Endgame.Kbbk.Goal",
  kbnk: "Endgame.Kbnk.Goal",
  "kpk-opposition": "Endgame.KpkOpposition.Goal",
  "pawn-square": "Endgame.PawnSquare.Goal",
  lucena: "Endgame.Lucena.Goal",
  philidor: "Endgame.Philidor.Goal",
  "rook-vs-pawn": "Endgame.RookVsPawn.Goal",
  "bishop-vs-rook": "Endgame.BishopVsRook.Goal",
  "knight-vs-pawn": "Endgame.KnightVsPawn.Goal",
  "queen-vs-pawn-7th": "Endgame.QueenVsPawn7th.Goal",
};

export const ENDGAME_CATALOG: EndgameEntry[] = [
  {
    id: "kqk",
    title: "Queen vs King (KQK)",
    category: "Basic Mates",
    description: "Restrict the lone king to the edge using the queen and bring your king close to deliver checkmate.",
    fen: "4k3/8/8/8/8/8/3Q4/4K3 w - - 0 1",
    goal: "Checkmate as White (or hold as Black)",
  },
  {
    id: "krk",
    title: "Rook vs King (KRK)",
    category: "Basic Mates",
    description: "Use opposition and the rook box method to push the defending king to the rim.",
    fen: "4k3/8/8/8/8/8/3R4/4K3 w - - 0 1",
    goal: "Checkmate with rook and king",
  },
  {
    id: "kbbk",
    title: "Two Bishops vs King (KBBK)",
    category: "Basic Mates",
    description: "Coordinate the bishop pair diagonally to drive the king into a corner.",
    fen: "4k3/8/8/8/8/8/2BB4/4K3 w - - 0 1",
    goal: "Checkmate using both bishops",
  },
  {
    id: "kbnk",
    title: "Bishop & Knight vs King (KBNK)",
    category: "Basic Mates",
    description: "Force the defending king into the corner controlled by your bishop.",
    fen: "4k3/8/8/8/8/8/3BN3/4K3 w - - 0 1",
    goal: "Checkmate in the light-square corner",
  },
  {
    id: "kpk-opposition",
    title: "King & Pawn Opposition",
    category: "Pawn Endings",
    description: "Take key squares in front of your passed pawn before pushing.",
    fen: "4k3/8/8/4P3/4K3/8/8/8 w - - 0 1",
    goal: "Promote the pawn and win",
  },
  {
    id: "pawn-square",
    title: "Rule of the Square",
    category: "Pawn Endings",
    description: "Evaluate whether the defending king can catch the advancing passed pawn.",
    fen: "8/8/8/P7/8/5k2/8/4K3 w - - 0 1",
    goal: "Race to promote the a-pawn",
  },
  {
    id: "lucena",
    title: "Lucena Position (Bridge)",
    category: "Rook Endings",
    description: "Build a bridge with your rook on the 4th rank to shelter the king from checks.",
    fen: "1K6/1P1k4/8/8/8/8/r7/4R3 w - - 0 1",
    goal: "Win by building the bridge",
  },
  {
    id: "philidor",
    title: "Philidor Defense",
    category: "Rook Endings",
    description: "Hold the 3rd/6th rank with the rook until the pawn advances, then check from behind.",
    fen: "8/8/4k3/4P3/4K3/8/2r5/5R2 b - - 0 1",
    goal: "Hold the draw as Black",
  },
  {
    id: "rook-vs-pawn",
    title: "Rook vs Passed Pawn",
    category: "Rook Endings",
    description: "Stop the advanced pawn using active rook checks and king approach.",
    fen: "8/8/8/8/2p5/2k5/8/R3K3 w - - 0 1",
    goal: "Stop and win the pawn",
  },
  {
    id: "bishop-vs-rook",
    title: "Bishop vs Rook (Defense)",
    category: "Minor Piece Endings",
    description: "Keep your king in the safe corner opposite the bishop's color to hold the draw.",
    fen: "7k/8/5KB1/8/8/8/8/6r1 b - - 0 1",
    goal: "Press with the rook or defend with the bishop",
  },
  {
    id: "knight-vs-pawn",
    title: "Knight vs Passed Pawn",
    category: "Minor Piece Endings",
    description: "Blockade the pawn and keep the king from forcing the knight away.",
    fen: "8/8/8/4k3/4p3/8/4N3/4K3 w - - 0 1",
    goal: "Blockade the e-pawn",
  },
  {
    id: "queen-vs-pawn-7th",
    title: "Queen vs 7th-Rank Pawn",
    category: "Pawn Endings",
    description: "Force the king in front of the pawn with checks to gain time to bring your own king.",
    fen: "8/8/8/5Q2/8/2K5/4p3/3k4 w - - 0 1",
    goal: "Win the pawn and checkmate",
  },
];
