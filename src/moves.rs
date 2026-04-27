//! Moves: encoding and pseudolegal generation.

use crate::board::{Board, CastlingRights};
use crate::types::{Color, Piece, PieceKind, Square};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Tag describing the kind of move (encodes pawn special cases).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MoveKind {
    Quiet,
    Capture,
    DoublePawnPush,
    EnPassant,
    CastleKingside,
    CastleQueenside,
    Promotion(PieceKind),
    PromotionCapture(PieceKind),
}

/// A from/to/kind move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Move {
    pub from: Square,
    pub to: Square,
    pub kind: MoveKind,
}

impl Move {
    /// Print as long algebraic coordinate notation, e.g. `e2e4`, `e7e8q`.
    pub fn coord(&self) -> String {
        let promo = match self.kind {
            MoveKind::Promotion(k) | MoveKind::PromotionCapture(k) => match k {
                PieceKind::Queen => "q",
                PieceKind::Rook => "r",
                PieceKind::Bishop => "b",
                PieceKind::Knight => "n",
                _ => "",
            },
            _ => "",
        };
        format!("{}{}{}", self.from, self.to, promo)
    }

    /// Whether the move is any kind of capture (including en passant and promotion captures).
    pub fn is_capture(&self) -> bool {
        matches!(
            self.kind,
            MoveKind::Capture | MoveKind::EnPassant | MoveKind::PromotionCapture(_)
        )
    }
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.coord())
    }
}

/// Vector wrapper for generated moves.
pub type MoveList = Vec<Move>;

/// Knight relative offsets (file_delta, rank_delta).
const KNIGHT_DELTAS: [(i8, i8); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
];

const BISHOP_DIRS: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, -1), (-1, 1)];
const ROOK_DIRS: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const KING_DIRS: [(i8, i8); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

fn try_offset(sq: Square, df: i8, dr: i8) -> Option<Square> {
    let f = sq.file() as i8 + df;
    let r = sq.rank() as i8 + dr;
    if (0..8).contains(&f) && (0..8).contains(&r) {
        Some(Square::from_file_rank(f as u8, r as u8))
    } else {
        None
    }
}

impl Board {
    /// Generate every pseudolegal move for the side to move (king-safety unchecked).
    pub fn generate_pseudolegal(&self) -> MoveList {
        let mut moves = Vec::with_capacity(64);
        let me = self.side_to_move;
        for sq in Square::all() {
            let Some(piece) = self.piece_at(sq) else {
                continue;
            };
            if piece.color != me {
                continue;
            }
            match piece.kind {
                PieceKind::Pawn => self.gen_pawn(sq, piece, &mut moves),
                PieceKind::Knight => self.gen_offsets(sq, &KNIGHT_DELTAS, false, &mut moves),
                PieceKind::Bishop => self.gen_slider(sq, &BISHOP_DIRS, &mut moves),
                PieceKind::Rook => self.gen_slider(sq, &ROOK_DIRS, &mut moves),
                PieceKind::Queen => {
                    self.gen_slider(sq, &BISHOP_DIRS, &mut moves);
                    self.gen_slider(sq, &ROOK_DIRS, &mut moves);
                }
                PieceKind::King => {
                    self.gen_offsets(sq, &KING_DIRS, false, &mut moves);
                    self.gen_castling(sq, piece, &mut moves);
                }
            }
        }
        moves
    }

    /// Knight / king-style single-step moves.
    fn gen_offsets(&self, from: Square, deltas: &[(i8, i8)], _: bool, out: &mut MoveList) {
        let me = self.side_to_move;
        for &(df, dr) in deltas {
            let Some(to) = try_offset(from, df, dr) else {
                continue;
            };
            match self.piece_at(to) {
                None => out.push(Move {
                    from,
                    to,
                    kind: MoveKind::Quiet,
                }),
                Some(p) if p.color != me => out.push(Move {
                    from,
                    to,
                    kind: MoveKind::Capture,
                }),
                _ => {}
            }
        }
    }

    /// Bishop / rook / queen sliding rays.
    fn gen_slider(&self, from: Square, dirs: &[(i8, i8)], out: &mut MoveList) {
        let me = self.side_to_move;
        for &(df, dr) in dirs {
            let mut cur = from;
            while let Some(next) = try_offset(cur, df, dr) {
                cur = next;
                match self.piece_at(cur) {
                    None => out.push(Move {
                        from,
                        to: cur,
                        kind: MoveKind::Quiet,
                    }),
                    Some(p) if p.color != me => {
                        out.push(Move {
                            from,
                            to: cur,
                            kind: MoveKind::Capture,
                        });
                        break;
                    }
                    _ => break,
                }
            }
        }
    }

    /// Pawn pushes, captures, double pushes, en passant, and promotions.
    fn gen_pawn(&self, from: Square, piece: Piece, out: &mut MoveList) {
        let dir: i8 = if piece.color == Color::White { 1 } else { -1 };
        let start_rank = if piece.color == Color::White { 1 } else { 6 };
        let promo_rank = if piece.color == Color::White { 7 } else { 0 };
        // Single push.
        if let Some(one) = try_offset(from, 0, dir) {
            if self.piece_at(one).is_none() {
                if one.rank() == promo_rank {
                    push_promotions(from, one, false, out);
                } else {
                    out.push(Move {
                        from,
                        to: one,
                        kind: MoveKind::Quiet,
                    });
                    if from.rank() == start_rank {
                        if let Some(two) = try_offset(from, 0, dir * 2) {
                            if self.piece_at(two).is_none() {
                                out.push(Move {
                                    from,
                                    to: two,
                                    kind: MoveKind::DoublePawnPush,
                                });
                            }
                        }
                    }
                }
            }
        }
        // Captures.
        for df in [-1i8, 1] {
            let Some(target) = try_offset(from, df, dir) else {
                continue;
            };
            if let Some(p) = self.piece_at(target) {
                if p.color != piece.color {
                    if target.rank() == promo_rank {
                        push_promotions(from, target, true, out);
                    } else {
                        out.push(Move {
                            from,
                            to: target,
                            kind: MoveKind::Capture,
                        });
                    }
                }
            }
            // En passant.
            if let Some(ep) = self.en_passant {
                if ep == target {
                    out.push(Move {
                        from,
                        to: target,
                        kind: MoveKind::EnPassant,
                    });
                }
            }
        }
    }

    /// Castling slot generation (legality of through-check is verified later).
    fn gen_castling(&self, from: Square, piece: Piece, out: &mut MoveList) {
        let (rank, ks_flag, qs_flag) = match piece.color {
            Color::White => (0u8, CastlingRights::WK, CastlingRights::WQ),
            Color::Black => (7u8, CastlingRights::BK, CastlingRights::BQ),
        };
        if from != Square::from_file_rank(4, rank) {
            return;
        }
        if self.castling.0 & ks_flag != 0
            && self.piece_at(Square::from_file_rank(5, rank)).is_none()
            && self.piece_at(Square::from_file_rank(6, rank)).is_none()
        {
            out.push(Move {
                from,
                to: Square::from_file_rank(6, rank),
                kind: MoveKind::CastleKingside,
            });
        }
        if self.castling.0 & qs_flag != 0
            && self.piece_at(Square::from_file_rank(1, rank)).is_none()
            && self.piece_at(Square::from_file_rank(2, rank)).is_none()
            && self.piece_at(Square::from_file_rank(3, rank)).is_none()
        {
            out.push(Move {
                from,
                to: Square::from_file_rank(2, rank),
                kind: MoveKind::CastleQueenside,
            });
        }
    }
}

fn push_promotions(from: Square, to: Square, is_capture: bool, out: &mut MoveList) {
    for &k in &[
        PieceKind::Queen,
        PieceKind::Rook,
        PieceKind::Bishop,
        PieceKind::Knight,
    ] {
        let kind = if is_capture {
            MoveKind::PromotionCapture(k)
        } else {
            MoveKind::Promotion(k)
        };
        out.push(Move { from, to, kind });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starting_position_has_20_pseudolegal_moves() {
        let b = Board::starting_position();
        assert_eq!(b.generate_pseudolegal().len(), 20);
    }
}
