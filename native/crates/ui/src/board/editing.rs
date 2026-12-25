//! Pure position-editing model (`PositionSetup` / `EditingCard` / free
//! chessground mode): arbitrary placement, free piece movement/replacement,
//! drop-off deletion, and Crazyhouse pocket editing preserving the original
//! FEN suffix (turn, castling, en passant, clocks).

use chess_core::{
    Board, ByColor, ByRole, Color, CoreError, GamePosition, Piece, Role, Square, Variant,
};

use super::model::POCKET_ROLES;

/// One free-placement editing session.
#[derive(Clone, Debug)]
pub struct EditBoard {
    board: Board,
    pockets: Option<ByColor<ByRole<u8>>>,
    /// Palette piece chosen in `EditingCard`/`PiecesGrid`.
    place_piece: Option<Piece>,
}

impl EditBoard {
    pub fn from_position(pos: &GamePosition) -> Self {
        let pockets = if pos.variant() == Variant::Crazyhouse {
            Some(pos.pockets().copied().unwrap_or_default())
        } else {
            None
        };
        Self {
            board: pos.board().clone(),
            pockets,
            place_piece: None,
        }
    }

    pub fn piece_at(&self, square: Square) -> Option<Piece> {
        self.board.piece_at(square)
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn pockets(&self) -> Option<&ByColor<ByRole<u8>>> {
        self.pockets.as_ref()
    }

    pub fn pocket(&self, color: Color) -> Option<ByRole<u8>> {
        self.pockets.as_ref().map(|pockets| pockets[color])
    }

    pub fn pocket_count(&self, color: Color, role: Role) -> u8 {
        self.pockets
            .as_ref()
            .map_or(0, |pockets| pockets[color][role])
    }

    pub fn place_piece(&self) -> Option<Piece> {
        self.place_piece
    }

    pub fn set_place_piece(&mut self, piece: Option<Piece>) {
        self.place_piece = piece;
    }

    /// `PiecesGrid` click: selecting the already selected piece clears it.
    pub fn toggle_place_piece(&mut self, piece: Piece) {
        self.place_piece = (self.place_piece != Some(piece)).then_some(piece);
    }

    pub fn set_piece(&mut self, square: Square, piece: Piece) -> bool {
        if self.board.piece_at(square) == Some(piece) {
            return false;
        }
        self.board.set_piece_at(square, piece);
        true
    }

    pub fn erase_square(&mut self, square: Square) -> bool {
        self.board.remove_piece_at(square).is_some()
    }

    pub fn clear_square(&mut self, square: Square) -> bool {
        self.erase_square(square)
    }

    /// Free chessground movement: replaces any destination occupant and does
    /// not change the side to move. Returns false when nothing changed.
    pub fn move_piece(&mut self, from: Square, to: Square) -> bool {
        if from == to {
            return false;
        }
        let Some(piece) = self.board.remove_piece_at(from) else {
            return false;
        };
        self.board.set_piece_at(to, piece);
        true
    }

    /// Adds one piece to a Crazyhouse pocket (palette drag to pocket rail).
    /// Kings are rejected like `PocketRail`'s role list.
    pub fn add_pocket_piece(&mut self, color: Color, role: Role) -> bool {
        if role == Role::King || !POCKET_ROLES.contains(&role) {
            return false;
        }
        let Some(pockets) = &mut self.pockets else {
            return false;
        };
        pockets[color][role] = pockets[color][role].saturating_add(1);
        true
    }

    /// `PocketRail` edit click: removes one piece from the pocket.
    pub fn remove_pocket_piece(&mut self, color: Color, role: Role) -> bool {
        if role == Role::King {
            return false;
        }
        let Some(pockets) = &mut self.pockets else {
            return false;
        };
        let count = &mut pockets[color][role];
        if *count == 0 {
            return false;
        }
        *count -= 1;
        true
    }

    /// Board piece dragged onto a pocket side in Crazyhouse editing: removes
    /// the piece from the board and adds its role to the target pocket colour.
    pub fn move_piece_to_pocket(&mut self, from: Square, pocket_color: Color) -> bool {
        let Some(piece) = self.board.piece_at(from) else {
            return false;
        };
        if piece.role == Role::King || !POCKET_ROLES.contains(&piece.role) {
            return false;
        }
        if self.add_pocket_piece(pocket_color, piece.role) {
            self.board.discard_piece_at(from);
            true
        } else {
            false
        }
    }

    /// Board piece dropped off the board while editing (`deleteOnDropOff` is
    /// enabled for every variant except Crazyhouse in `Board.tsx`).
    pub fn delete_dropped_piece(&mut self, from: Square, variant: Variant) -> bool {
        if variant == Variant::Crazyhouse {
            return false;
        }
        self.board.remove_piece_at(from).is_some()
    }

    fn board_token(&self) -> String {
        let mut fen = String::with_capacity(80);
        for rank_index in (0..8u32).rev() {
            let mut empty = 0u32;
            for file in 0..8u32 {
                let square = Square::from_coords(
                    chess_core::shakmaty::File::new(file),
                    chess_core::shakmaty::Rank::new(rank_index),
                );
                match self.board.piece_at(square) {
                    Some(piece) => {
                        if empty > 0 {
                            fen.push(char::from_digit(empty, 10).unwrap_or('0'));
                            empty = 0;
                        }
                        fen.push(piece.char());
                    }
                    None => empty += 1,
                }
            }
            if empty > 0 {
                fen.push(char::from_digit(empty, 10).unwrap_or('0'));
            }
            if rank_index > 0 {
                fen.push('/');
            }
        }
        if let Some(pockets) = &self.pockets {
            let mut pocket_token = String::new();
            // v0.3.3 accepts any order; emit Q,R,B,N,P white then black like
            // typical Crazyhouse display.
            for color in [Color::White, Color::Black] {
                for role in [Role::Queen, Role::Rook, Role::Bishop, Role::Knight, Role::Pawn] {
                    let mut count = pockets[color][role];
                    let ch = if color.is_white() {
                        role.upper_char()
                    } else {
                        role.char()
                    };
                    while count > 0 {
                        pocket_token.push(ch);
                        count -= 1;
                    }
                }
            }
            if !pocket_token.is_empty() {
                fen.push('[');
                fen.push_str(&pocket_token);
                fen.push(']');
            }
        }
        fen
    }

    /// Full FEN with the edited board/pockets and `original_fen`'s remaining
    /// fields (side to move, castling, en passant, half/fullmove clocks),
    /// matching `Board.tsx::setBoardFen` while keeping Crazyhouse pockets.
    pub fn edited_fen(&self, original_fen: &str) -> String {
        let mut fen = self.board_token();
        let suffix = original_fen
            .trim()
            .split_once(char::is_whitespace)
            .map(|(_, rest)| rest.trim());
        if let Some(suffix) = suffix {
            if !suffix.is_empty() {
                fen.push(' ');
                fen.push_str(suffix);
            }
        } else {
            fen.push_str(" w - - 0 1");
        }
        fen
    }

    /// Full edited FEN using the model's current position suffix.
    pub fn to_fen(&self, original: &GamePosition) -> String {
        self.edited_fen(&original.to_fen())
    }

    /// Builds a validated `GamePosition` from the edit (fails for illegal
    /// placements, exactly like the old app's FEN error bar).
    pub fn to_position(&self, original: &GamePosition) -> Result<GamePosition, CoreError> {
        let fen = self.to_fen(original);
        GamePosition::from_fen_variant(&fen, original.variant())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chess_core::Variant;

    fn start() -> GamePosition {
        GamePosition::start(Variant::Standard)
    }

    #[test]
    fn placement_and_free_moves_match_editing_card() {
        let pos = start();
        let mut edit = EditBoard::from_position(&pos);
        let white_knight = Piece {
            color: Color::White,
            role: Role::Knight,
        };
        assert!(edit.set_piece(Square::E4, white_knight));
        assert_eq!(edit.piece_at(Square::E4), Some(white_knight));
        assert!(!edit.set_piece(Square::E4, white_knight));
        // Free move keeps the mover's piece and leaves the suffix (side to
        // move/castling/clocks) untouched.
        assert!(edit.move_piece(Square::E2, Square::D3));
        assert_eq!(edit.piece_at(Square::D3).map(|p| p.role), Some(Role::Pawn));
        assert_eq!(edit.piece_at(Square::E2), None);
        assert_eq!(edit.piece_at(Square::E4), Some(white_knight));
        assert!(!edit.move_piece(Square::D3, Square::D3));
        assert!(edit.move_piece(Square::E4, Square::D3));
        assert_eq!(edit.piece_at(Square::D3), Some(white_knight));
        let mut fresh = EditBoard::from_position(&pos);
        let fen = fresh.to_fen(&pos);
        assert!(fen.ends_with(" w KQkq - 0 1"));
        assert_eq!(fresh.to_position(&pos).unwrap().variant(), Variant::Standard);

        // Place both colours on any square, including illegal setups.
        let black_king = Piece { color: Color::Black, role: Role::King };
        fresh.set_piece(Square::A1, white_knight);
        fresh.set_piece(Square::A1, black_king);
        assert_eq!(fresh.piece_at(Square::A1), Some(black_king));
        assert!(fresh.erase_square(Square::A1));
        assert_eq!(fresh.piece_at(Square::A1), None);
        assert!(!fresh.erase_square(Square::A1));

        // Toggle palette selection.
        fresh.toggle_place_piece(black_king);
        assert_eq!(fresh.place_piece(), Some(black_king));
        fresh.toggle_place_piece(black_king);
        assert_eq!(fresh.place_piece(), None);
    }

    #[test]
    fn editing_fen_preserves_suffix_and_round_trips() {
        let original = GamePosition::from_fen_variant(
            "4k3/8/8/8/8/8/8/4K3 b - - 12 34",
            Variant::Standard,
        )
        .unwrap();
        let mut edit = EditBoard::from_position(&original);
        edit.set_piece(
            Square::A8,
            Piece { color: Color::White, role: Role::Queen },
        );
        let fen = edit.to_fen(&original);
        assert!(fen.starts_with("Q3k3/"));
        assert!(fen.ends_with(" b - - 12 34"));
        assert_eq!(edit.edited_fen("garbage"), "Q3k3/8/8/8/8/8/8/4K3 w - - 0 1");
        let parsed = GamePosition::from_fen_variant(&fen, Variant::Standard).unwrap();
        assert_eq!(
            parsed.piece_at(Square::A8),
            Some(Piece { color: Color::White, role: Role::Queen })
        );
        assert_eq!(parsed.turn(), Color::Black);
    }

    #[test]
    fn crazyhouse_pockets_add_remove_drag_off_and_fen() {
        let pos = GamePosition::from_fen_variant(
            "4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1",
            Variant::Crazyhouse,
        )
        .unwrap();
        let mut edit = EditBoard::from_position(&pos);
        assert_eq!(edit.pocket_count(Color::White, Role::Queen), 1);
        assert!(!edit.add_pocket_piece(Color::White, Role::King));
        assert!(edit.add_pocket_piece(Color::White, Role::Knight));
        assert!(edit.remove_pocket_piece(Color::White, Role::Queen));
        assert_eq!(edit.pocket_count(Color::White, Role::Queen), 0);
        assert!(!edit.remove_pocket_piece(Color::White, Role::Queen));

        // Drag a board piece onto a pocket side (target colour need not match).
        assert!(edit.set_piece(
            Square::E4,
            Piece { color: Color::White, role: Role::Rook }
        ));
        assert!(edit.move_piece_to_pocket(Square::E4, Color::Black));
        assert_eq!(edit.piece_at(Square::E4), None);
        assert_eq!(edit.pocket_count(Color::Black, Role::Rook), 1);
        assert!(!edit.move_piece_to_pocket(Square::E4, Color::Black));

        let fen = edit.to_fen(&pos);
        assert!(fen.contains("[Nr]"), "{fen}");
        let parsed = GamePosition::from_fen_variant(&fen, Variant::Crazyhouse).unwrap();
        assert_eq!(parsed.pocket(Color::White).unwrap().knight, 1);
        assert_eq!(parsed.pocket(Color::Black).unwrap().rook, 1);

        // Deleting dropped pieces is disabled in Crazyhouse but enabled elsewhere.
        assert!(!edit.delete_dropped_piece(Square::E1, Variant::Crazyhouse));
        assert_eq!(edit.piece_at(Square::E1), Some(pos.piece_at(Square::E1).unwrap()));
        let mut standard = EditBoard::from_position(&start());
        assert!(standard.delete_dropped_piece(Square::E1, Variant::Standard));
        assert_eq!(standard.piece_at(Square::E1), None);
    }
}
