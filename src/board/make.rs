//! `make_move` / `unmake_move` with full state restoration via [`UndoInfo`].

use crate::board::{zobrist, Board, CastlingRights};
use crate::moves::{Move, MoveKind};
use crate::types::{Color, Piece, PieceKind, Square};

/// Snapshot needed to undo a move exactly.
#[derive(Debug, Clone, Copy)]
pub struct UndoInfo {
    pub captured: Option<Piece>,
    pub captured_square: Option<Square>,
    pub prev_castling: CastlingRights,
    pub prev_en_passant: Option<Square>,
    pub prev_halfmove: u32,
    pub prev_zobrist: u64,
    pub history_len: usize,
    pub reset_history: bool,
}

impl Board {
    /// Apply `mv` to the board, returning the [`UndoInfo`] needed to reverse it.
    pub fn make_move(&mut self, mv: Move) -> UndoInfo {
        let prev_castling = self.castling;
        let prev_en_passant = self.en_passant;
        let prev_halfmove = self.halfmove_clock;
        let prev_zobrist = self.zobrist;
        let history_len = self.history.len();

        let me = self.side_to_move;
        let opp = me.opp();
        let mut moving = self.piece_at(mv.from).expect("from has a piece");
        let mut captured: Option<Piece> = None;
        let mut captured_square: Option<Square> = None;

        // Compute capture square (en passant captures the pawn behind the destination).
        if let MoveKind::EnPassant = mv.kind {
            let cap_rank = if me == Color::White { 4 } else { 3 };
            let cap_sq = Square::from_file_rank(mv.to.file(), cap_rank);
            captured = self.piece_at(cap_sq);
            captured_square = Some(cap_sq);
            self.set_piece(cap_sq, None);
        } else if let Some(p) = self.piece_at(mv.to) {
            captured = Some(p);
            captured_square = Some(mv.to);
        }

        // Reset the position-history stack on irreversible moves.
        let reset_history = captured.is_some()
            || moving.kind == PieceKind::Pawn
            || matches!(
                mv.kind,
                MoveKind::CastleKingside | MoveKind::CastleQueenside
            );

        // Move the piece.
        self.set_piece(mv.from, None);

        // Promotion swaps the piece kind on the destination square.
        if let MoveKind::Promotion(k) | MoveKind::PromotionCapture(k) = mv.kind {
            moving = Piece::new(me, k);
        }
        self.set_piece(mv.to, Some(moving));

        // Castling: move the rook too.
        match mv.kind {
            MoveKind::CastleKingside => {
                let rank = mv.from.rank();
                let rook_from = Square::from_file_rank(7, rank);
                let rook_to = Square::from_file_rank(5, rank);
                let rook = self.piece_at(rook_from);
                self.set_piece(rook_from, None);
                self.set_piece(rook_to, rook);
            }
            MoveKind::CastleQueenside => {
                let rank = mv.from.rank();
                let rook_from = Square::from_file_rank(0, rank);
                let rook_to = Square::from_file_rank(3, rank);
                let rook = self.piece_at(rook_from);
                self.set_piece(rook_from, None);
                self.set_piece(rook_to, rook);
            }
            _ => {}
        }

        // Update castling rights.
        update_castling(self, mv.from, mv.to, moving, captured, captured_square);

        // Update en passant square.
        self.en_passant = match mv.kind {
            MoveKind::DoublePawnPush => {
                let dir: i8 = if me == Color::White { 1 } else { -1 };
                let ep_rank = (mv.from.rank() as i8 + dir) as u8;
                Some(Square::from_file_rank(mv.from.file(), ep_rank))
            }
            _ => None,
        };

        // Halfmove clock & fullmove number.
        if moving.kind == PieceKind::Pawn || captured.is_some() {
            self.halfmove_clock = 0;
        } else {
            self.halfmove_clock += 1;
        }
        if me == Color::Black {
            self.fullmove_number += 1;
        }
        self.side_to_move = opp;

        // Recompute Zobrist from scratch — simple and correct, even if not the fastest.
        self.zobrist = zobrist::hash(self);

        // History bookkeeping for threefold detection.
        if reset_history {
            self.history.clear();
        }
        self.history.push(self.zobrist);

        UndoInfo {
            captured,
            captured_square,
            prev_castling,
            prev_en_passant,
            prev_halfmove,
            prev_zobrist,
            history_len,
            reset_history,
        }
    }

    /// Reverse a previous [`make_move`] using its [`UndoInfo`].
    pub fn unmake_move(&mut self, mv: Move, undo: UndoInfo) {
        // Flip side back first so `me` is the player who just moved.
        let me = self.side_to_move.opp();
        self.side_to_move = me;
        if me == Color::Black {
            self.fullmove_number -= 1;
        }

        // Move the piece back.
        let moved = self.piece_at(mv.to).expect("to has the moved piece");
        let original = match mv.kind {
            MoveKind::Promotion(_) | MoveKind::PromotionCapture(_) => {
                Piece::new(me, PieceKind::Pawn)
            }
            _ => moved,
        };
        self.set_piece(mv.from, Some(original));
        self.set_piece(mv.to, None);

        // Restore captured piece (if any).
        if let (Some(p), Some(sq)) = (undo.captured, undo.captured_square) {
            self.set_piece(sq, Some(p));
        }

        // Reverse castling rook movement.
        match mv.kind {
            MoveKind::CastleKingside => {
                let rank = mv.from.rank();
                let rook_from = Square::from_file_rank(7, rank);
                let rook_to = Square::from_file_rank(5, rank);
                let rook = self.piece_at(rook_to);
                self.set_piece(rook_to, None);
                self.set_piece(rook_from, rook);
            }
            MoveKind::CastleQueenside => {
                let rank = mv.from.rank();
                let rook_from = Square::from_file_rank(0, rank);
                let rook_to = Square::from_file_rank(3, rank);
                let rook = self.piece_at(rook_to);
                self.set_piece(rook_to, None);
                self.set_piece(rook_from, rook);
            }
            _ => {}
        }

        // Restore scalar state.
        self.castling = undo.prev_castling;
        self.en_passant = undo.prev_en_passant;
        self.halfmove_clock = undo.prev_halfmove;
        self.zobrist = undo.prev_zobrist;
        self.history.truncate(undo.history_len);
    }
}

fn update_castling(
    board: &mut Board,
    from: Square,
    to: Square,
    moving: Piece,
    _captured: Option<Piece>,
    captured_square: Option<Square>,
) {
    if moving.kind == PieceKind::King {
        match moving.color {
            Color::White => board
                .castling
                .remove(CastlingRights::WK | CastlingRights::WQ),
            Color::Black => board
                .castling
                .remove(CastlingRights::BK | CastlingRights::BQ),
        }
    }
    // Rook moves from its starting square.
    if moving.kind == PieceKind::Rook {
        match (moving.color, from.0) {
            (Color::White, 0) => board.castling.remove(CastlingRights::WQ),
            (Color::White, 7) => board.castling.remove(CastlingRights::WK),
            (Color::Black, 56) => board.castling.remove(CastlingRights::BQ),
            (Color::Black, 63) => board.castling.remove(CastlingRights::BK),
            _ => {}
        }
    }
    // Captured rook on its starting square.
    if let Some(sq) = captured_square {
        match sq.0 {
            0 => board.castling.remove(CastlingRights::WQ),
            7 => board.castling.remove(CastlingRights::WK),
            56 => board.castling.remove(CastlingRights::BQ),
            63 => board.castling.remove(CastlingRights::BK),
            _ => {}
        }
    }
    // The rook moving to the destination during castling already updated above.
    let _ = to;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn make_unmake_round_trip_from_start() {
        let start = Board::starting_position();
        let mut b = start.clone();
        let moves = b.generate_pseudolegal();
        for mv in moves {
            let snap = b.to_fen();
            let undo = b.make_move(mv);
            b.unmake_move(mv, undo);
            assert_eq!(b.to_fen(), snap, "failed to restore after {:?}", mv);
        }
    }
}
