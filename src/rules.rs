//! Legal move filtering, attack tables, and game-status detection.

use crate::board::Board;
use crate::moves::{Move, MoveKind, MoveList};
use crate::types::{Color, Piece, PieceKind, Square};
use serde::{Deserialize, Serialize};

/// Whether a position is ongoing or has terminated (and how).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameStatus {
    Ongoing,
    Checkmate(Color),
    Stalemate,
    FiftyMove,
    Threefold,
    InsufficientMaterial,
}

impl Board {
    /// Is `sq` attacked by any piece of color `by`?
    pub fn is_square_attacked_by(&self, sq: Square, by: Color) -> bool {
        let f = sq.file() as i8;
        let r = sq.rank() as i8;
        // Pawns.
        let pawn_dir: i8 = if by == Color::White { -1 } else { 1 };
        for df in [-1i8, 1] {
            let nf = f + df;
            let nr = r + pawn_dir;
            if (0..8).contains(&nf) && (0..8).contains(&nr) {
                let s = Square::from_file_rank(nf as u8, nr as u8);
                if let Some(Piece {
                    color,
                    kind: PieceKind::Pawn,
                }) = self.piece_at(s)
                {
                    if color == by {
                        return true;
                    }
                }
            }
        }
        // Knights.
        for (df, dr) in [
            (1, 2),
            (2, 1),
            (2, -1),
            (1, -2),
            (-1, -2),
            (-2, -1),
            (-2, 1),
            (-1, 2),
        ] {
            let nf = f + df;
            let nr = r + dr;
            if (0..8).contains(&nf) && (0..8).contains(&nr) {
                let s = Square::from_file_rank(nf as u8, nr as u8);
                if let Some(Piece {
                    color,
                    kind: PieceKind::Knight,
                }) = self.piece_at(s)
                {
                    if color == by {
                        return true;
                    }
                }
            }
        }
        // King.
        for (df, dr) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let nf = f + df;
            let nr = r + dr;
            if (0..8).contains(&nf) && (0..8).contains(&nr) {
                let s = Square::from_file_rank(nf as u8, nr as u8);
                if let Some(Piece {
                    color,
                    kind: PieceKind::King,
                }) = self.piece_at(s)
                {
                    if color == by {
                        return true;
                    }
                }
            }
        }
        // Bishop / queen diagonals.
        for (df, dr) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let mut nf = f + df;
            let mut nr = r + dr;
            while (0..8).contains(&nf) && (0..8).contains(&nr) {
                let s = Square::from_file_rank(nf as u8, nr as u8);
                if let Some(p) = self.piece_at(s) {
                    if p.color == by && (p.kind == PieceKind::Bishop || p.kind == PieceKind::Queen)
                    {
                        return true;
                    }
                    break;
                }
                nf += df;
                nr += dr;
            }
        }
        // Rook / queen orthogonals.
        for (df, dr) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let mut nf = f + df;
            let mut nr = r + dr;
            while (0..8).contains(&nf) && (0..8).contains(&nr) {
                let s = Square::from_file_rank(nf as u8, nr as u8);
                if let Some(p) = self.piece_at(s) {
                    if p.color == by && (p.kind == PieceKind::Rook || p.kind == PieceKind::Queen) {
                        return true;
                    }
                    break;
                }
                nf += df;
                nr += dr;
            }
        }
        false
    }

    /// True iff the side to move is currently in check.
    pub fn in_check(&self) -> bool {
        let me = self.side_to_move;
        match self.king_square(me) {
            Some(king) => self.is_square_attacked_by(king, me.opp()),
            None => false,
        }
    }

    /// All legal moves for the side to move.
    pub fn generate_legal(&mut self) -> MoveList {
        let pseudo = self.generate_pseudolegal();
        let me = self.side_to_move;
        let mut legal = Vec::with_capacity(pseudo.len());
        for mv in pseudo {
            if self.is_legal_castle(mv).is_err() {
                continue;
            }
            let undo = self.make_move(mv);
            let king = self.king_square(me);
            let in_check = match king {
                Some(k) => self.is_square_attacked_by(k, me.opp()),
                None => true,
            };
            self.unmake_move(mv, undo);
            if !in_check {
                legal.push(mv);
            }
        }
        legal
    }

    /// Reject castling moves that would pass through or start in check.
    fn is_legal_castle(&self, mv: Move) -> Result<(), ()> {
        let me = self.side_to_move;
        let opp = me.opp();
        let rank = mv.from.rank();
        match mv.kind {
            MoveKind::CastleKingside => {
                if self.is_square_attacked_by(Square::from_file_rank(4, rank), opp)
                    || self.is_square_attacked_by(Square::from_file_rank(5, rank), opp)
                    || self.is_square_attacked_by(Square::from_file_rank(6, rank), opp)
                {
                    return Err(());
                }
            }
            MoveKind::CastleQueenside => {
                if self.is_square_attacked_by(Square::from_file_rank(4, rank), opp)
                    || self.is_square_attacked_by(Square::from_file_rank(3, rank), opp)
                    || self.is_square_attacked_by(Square::from_file_rank(2, rank), opp)
                {
                    return Err(());
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Compute the current [`GameStatus`].
    pub fn status(&mut self) -> GameStatus {
        if self.halfmove_clock >= 100 {
            return GameStatus::FiftyMove;
        }
        if self.is_threefold() {
            return GameStatus::Threefold;
        }
        if self.has_insufficient_material() {
            return GameStatus::InsufficientMaterial;
        }
        let legal = self.generate_legal();
        if legal.is_empty() {
            if self.in_check() {
                return GameStatus::Checkmate(self.side_to_move);
            }
            return GameStatus::Stalemate;
        }
        GameStatus::Ongoing
    }

    /// Three repetitions of the current Zobrist hash since the last irreversible move.
    pub fn is_threefold(&self) -> bool {
        let h = self.zobrist;
        self.history.iter().filter(|&&x| x == h).count() >= 3
    }

    /// K vs K, K+(B|N) vs K, and K+B vs K+B (same color squares) are draws.
    pub fn has_insufficient_material(&self) -> bool {
        let mut white_material: Vec<(PieceKind, Square)> = Vec::new();
        let mut black_material: Vec<(PieceKind, Square)> = Vec::new();
        for sq in Square::all() {
            if let Some(p) = self.piece_at(sq) {
                match p.color {
                    Color::White => white_material.push((p.kind, sq)),
                    Color::Black => black_material.push((p.kind, sq)),
                }
            }
        }
        let only_kings = |v: &[(PieceKind, Square)]| v.iter().all(|(k, _)| *k == PieceKind::King);
        if only_kings(&white_material) && only_kings(&black_material) {
            return true;
        }
        let minor_only = |v: &[(PieceKind, Square)]| {
            v.len() == 2
                && v.iter().any(|(k, _)| *k == PieceKind::King)
                && v.iter()
                    .any(|(k, _)| matches!(*k, PieceKind::Bishop | PieceKind::Knight))
        };
        if (only_kings(&white_material) && minor_only(&black_material))
            || (only_kings(&black_material) && minor_only(&white_material))
        {
            return true;
        }
        // K+B vs K+B same color squares.
        if minor_only(&white_material) && minor_only(&black_material) {
            let wb = white_material
                .iter()
                .find(|(k, _)| *k == PieceKind::Bishop)
                .map(|(_, s)| s);
            let bb = black_material
                .iter()
                .find(|(k, _)| *k == PieceKind::Bishop)
                .map(|(_, s)| s);
            if let (Some(ws), Some(bs)) = (wb, bb) {
                let wcolor = (ws.file() + ws.rank()) & 1;
                let bcolor = (bs.file() + bs.rank()) & 1;
                if wcolor == bcolor {
                    return true;
                }
            }
        }
        false
    }
}
