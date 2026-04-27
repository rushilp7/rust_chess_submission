//! Board representation and FEN parsing.

use crate::types::{Color, Piece, PieceKind, Square};
use std::fmt;
use thiserror::Error;

/// Castling rights stored as four flags packed into a byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CastlingRights(pub u8);

impl CastlingRights {
    pub const WK: u8 = 0b0001;
    pub const WQ: u8 = 0b0010;
    pub const BK: u8 = 0b0100;
    pub const BQ: u8 = 0b1000;
    pub const ALL: u8 = 0b1111;

    /// All four sides may still castle.
    pub const fn all() -> Self {
        Self(Self::ALL)
    }
    /// No castling rights remain.
    pub const fn none() -> Self {
        Self(0)
    }

    pub fn white_kingside(self) -> bool {
        self.0 & Self::WK != 0
    }
    pub fn white_queenside(self) -> bool {
        self.0 & Self::WQ != 0
    }
    pub fn black_kingside(self) -> bool {
        self.0 & Self::BK != 0
    }
    pub fn black_queenside(self) -> bool {
        self.0 & Self::BQ != 0
    }
    /// Drop the listed flag bits.
    pub fn remove(&mut self, flag: u8) {
        self.0 &= !flag;
    }
    /// FEN encoding ("KQkq" or "-").
    pub fn fen(self) -> String {
        if self.0 == 0 {
            return "-".to_string();
        }
        let mut s = String::new();
        if self.white_kingside() {
            s.push('K');
        }
        if self.white_queenside() {
            s.push('Q');
        }
        if self.black_kingside() {
            s.push('k');
        }
        if self.black_queenside() {
            s.push('q');
        }
        s
    }
}

/// Errors raised when parsing a FEN string.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum FenError {
    #[error("FEN must have at least 4 fields")]
    TooFewFields,
    #[error("invalid rank in FEN: {0}")]
    BadRank(String),
    #[error("invalid piece char {0:?} in FEN")]
    BadPiece(char),
    #[error("invalid side to move {0:?}")]
    BadSideToMove(String),
    #[error("invalid castling rights {0:?}")]
    BadCastling(String),
    #[error("invalid en passant {0:?}")]
    BadEp(String),
    #[error("invalid halfmove/fullmove number")]
    BadCounter,
}

/// Position state: pieces, side to move, castling rights, en passant, clocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub squares: [Option<Piece>; 64],
    pub side_to_move: Color,
    pub castling: CastlingRights,
    pub en_passant: Option<Square>,
    pub halfmove_clock: u32,
    pub fullmove_number: u32,
    /// Zobrist hash kept incrementally up to date.
    pub zobrist: u64,
    /// Hashes since the last irreversible move (pawn move / capture / castling-rights change).
    pub history: Vec<u64>,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            squares: [None; 64],
            side_to_move: Color::White,
            castling: CastlingRights::none(),
            en_passant: None,
            halfmove_clock: 0,
            fullmove_number: 1,
            zobrist: 0,
            history: Vec::new(),
        }
    }
}

impl Board {
    /// Standard chess starting position.
    pub fn starting_position() -> Self {
        Self::from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1")
            .expect("starting FEN is valid")
    }

    /// Get the piece at a square, if any.
    pub fn piece_at(&self, sq: Square) -> Option<Piece> {
        self.squares[sq.index()]
    }

    /// Place a piece on a square (overwriting).
    pub fn set_piece(&mut self, sq: Square, piece: Option<Piece>) {
        self.squares[sq.index()] = piece;
    }

    /// Locate the king of `color` (panics only if board is malformed).
    pub fn king_square(&self, color: Color) -> Option<Square> {
        for sq in Square::all() {
            if let Some(p) = self.squares[sq.index()] {
                if p.color == color && p.kind == PieceKind::King {
                    return Some(sq);
                }
            }
        }
        None
    }

    /// Parse a FEN string into a [`Board`].
    pub fn from_fen(fen: &str) -> Result<Self, FenError> {
        let parts: Vec<&str> = fen.split_whitespace().collect();
        if parts.len() < 4 {
            return Err(FenError::TooFewFields);
        }
        let mut board = Board::default();
        let ranks: Vec<&str> = parts[0].split('/').collect();
        if ranks.len() != 8 {
            return Err(FenError::BadRank(parts[0].to_string()));
        }
        // FEN ranks are listed 8 down to 1; rank index 7 down to 0.
        for (i, rank_str) in ranks.iter().enumerate() {
            let rank = 7 - i as u8;
            let mut file: u8 = 0;
            for ch in rank_str.chars() {
                if let Some(d) = ch.to_digit(10) {
                    file += d as u8;
                    continue;
                }
                let color = if ch.is_ascii_uppercase() {
                    Color::White
                } else {
                    Color::Black
                };
                let kind = match ch.to_ascii_lowercase() {
                    'p' => PieceKind::Pawn,
                    'n' => PieceKind::Knight,
                    'b' => PieceKind::Bishop,
                    'r' => PieceKind::Rook,
                    'q' => PieceKind::Queen,
                    'k' => PieceKind::King,
                    other => return Err(FenError::BadPiece(other)),
                };
                if file >= 8 {
                    return Err(FenError::BadRank(rank_str.to_string()));
                }
                board.set_piece(
                    Square::from_file_rank(file, rank),
                    Some(Piece::new(color, kind)),
                );
                file += 1;
            }
            if file != 8 {
                return Err(FenError::BadRank(rank_str.to_string()));
            }
        }
        board.side_to_move = match parts[1] {
            "w" => Color::White,
            "b" => Color::Black,
            other => return Err(FenError::BadSideToMove(other.to_string())),
        };
        let mut rights = 0u8;
        if parts[2] != "-" {
            for ch in parts[2].chars() {
                match ch {
                    'K' => rights |= CastlingRights::WK,
                    'Q' => rights |= CastlingRights::WQ,
                    'k' => rights |= CastlingRights::BK,
                    'q' => rights |= CastlingRights::BQ,
                    _ => return Err(FenError::BadCastling(parts[2].to_string())),
                }
            }
        }
        board.castling = CastlingRights(rights);
        board.en_passant = if parts[3] == "-" {
            None
        } else {
            Some(
                parts[3]
                    .parse()
                    .map_err(|_| FenError::BadEp(parts[3].to_string()))?,
            )
        };
        board.halfmove_clock = if parts.len() > 4 {
            parts[4].parse().map_err(|_| FenError::BadCounter)?
        } else {
            0
        };
        board.fullmove_number = if parts.len() > 5 {
            parts[5].parse().map_err(|_| FenError::BadCounter)?
        } else {
            1
        };
        board.zobrist = crate::board::zobrist::hash(&board);
        Ok(board)
    }

    /// Render the board as a FEN string.
    pub fn to_fen(&self) -> String {
        let mut s = String::new();
        for rank in (0..8u8).rev() {
            let mut empty = 0;
            for file in 0..8u8 {
                let sq = Square::from_file_rank(file, rank);
                match self.piece_at(sq) {
                    Some(p) => {
                        if empty > 0 {
                            s.push_str(&empty.to_string());
                            empty = 0;
                        }
                        s.push(p.fen_char());
                    }
                    None => empty += 1,
                }
            }
            if empty > 0 {
                s.push_str(&empty.to_string());
            }
            if rank > 0 {
                s.push('/');
            }
        }
        s.push(' ');
        s.push(if self.side_to_move == Color::White {
            'w'
        } else {
            'b'
        });
        s.push(' ');
        s.push_str(&self.castling.fen());
        s.push(' ');
        match self.en_passant {
            Some(sq) => s.push_str(&sq.to_string()),
            None => s.push('-'),
        }
        s.push(' ');
        s.push_str(&self.halfmove_clock.to_string());
        s.push(' ');
        s.push_str(&self.fullmove_number.to_string());
        s
    }
}

impl fmt::Display for Board {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for rank in (0..8u8).rev() {
            write!(f, "{} ", rank + 1)?;
            for file in 0..8u8 {
                let sq = Square::from_file_rank(file, rank);
                match self.piece_at(sq) {
                    Some(p) => write!(f, "{} ", p.fen_char())?,
                    None => write!(f, ". ")?,
                }
            }
            writeln!(f)?;
        }
        writeln!(f, "  a b c d e f g h")
    }
}

pub mod make;
pub mod zobrist;

pub use make::UndoInfo;

#[cfg(test)]
mod tests {
    use super::*;

    const STARTING: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
    const KIWIPETE: &str = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";

    #[test]
    fn starting_position_fen() {
        let b = Board::starting_position();
        assert_eq!(b.to_fen(), STARTING);
    }

    #[test]
    fn kiwipete_round_trip() {
        let b = Board::from_fen(KIWIPETE).unwrap();
        assert_eq!(b.to_fen(), KIWIPETE);
    }

    #[test]
    fn castling_fen_string() {
        assert_eq!(CastlingRights::all().fen(), "KQkq");
        assert_eq!(CastlingRights::none().fen(), "-");
    }
}
