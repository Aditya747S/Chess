/**
 * Generates a random valid Chess960 (Fischer Random) starting FEN:
 * - Bishops on opposite colors
 * - King strictly between the two rooks
 */
export function generateChess960Fen(): string {
    const squares: (string | null)[] = Array(8).fill(null);

    const pick = (pool: number[]): number => {
        const idx = Math.floor(Math.random() * pool.length);
        return pool[idx];
    };

    // Bishops on opposite colors
    const lightSq = pick([1, 3, 5, 7]);
    const darkSq = pick([0, 2, 4, 6]);
    squares[lightSq] = "B";
    squares[darkSq] = "B";

    const remaining = () => squares.map((v, i) => (v === null ? i : -1)).filter((i) => i !== -1);

    // Queen
    squares[pick(remaining())] = "Q";

    // Two knights
    squares[pick(remaining())] = "N";
    squares[pick(remaining())] = "N";

    // Remaining three squares MUST be R - K - R in order
    const [r1, k, r2] = remaining();
    squares[r1] = "R";
    squares[k] = "K";
    squares[r2] = "R";

    const whiteRank = squares.join("");
    const blackRank = whiteRank.toLowerCase();

    // Shredder-FEN castling rights use the actual rook file letters so chessops,
    // shakmaty (CastlingMode::detect), and UCI engines (UCI_Chess960) all handle
    // castling accurately regardless of rook placement.
    const files = "abcdefgh";
    const castlingWhite = `${files[r2].toUpperCase()}${files[r1].toUpperCase()}`;
    const castlingBlack = `${files[r2]}${files[r1]}`;

    return `${blackRank}/pppppppp/8/8/8/8/PPPPPPPP/${whiteRank} w ${castlingWhite}${castlingBlack} - 0 1`;
}
