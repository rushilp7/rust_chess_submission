//! Core chess primitives: colors, piece kinds, pieces, and squares.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use thiserror::Error;

/// Color of a chess piece or side to move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Color {
    White,
    Black,
}

impl Color {
    /// Returns the opposite color.
    pub const fn opp(self) -> Color {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }

    /// Index 0 for white, 1 for black.
    pub const fn index(self) -> usize {
        match self {
            Color::White => 0,
            Color::Black => 1,
        }
    }
}

/// Kind of chess piece, independent of color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PieceKind {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

impl PieceKind {
    /// Index 0..6 for table lookups.
    pub const fn index(self) -> usize {
        match self {
            PieceKind::Pawn => 0,
            PieceKind::Knight => 1,
            PieceKind::Bishop => 2,
            PieceKind::Rook => 3,
            PieceKind::Queen => 4,
            PieceKind::King => 5,
        }
    }

    /// Lowercase letter used in FEN for the black piece of this kind.
    pub const fn fen_lower(self) -> char {
        match self {
            PieceKind::Pawn => 'p',
            PieceKind::Knight => 'n',
            PieceKind::Bishop => 'b',
            PieceKind::Rook => 'r',
            PieceKind::Queen => 'q',
            PieceKind::King => 'k',
        }
    }
}

/// A piece is a (color, kind) pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Piece {
    pub color: Color,
    pub kind: PieceKind,
}

impl Piece {
    /// Construct a new piece.
    pub const fn new(color: Color, kind: PieceKind) -> Self {
        Self { color, kind }
    }

    /// FEN-style character (uppercase white, lowercase black).
    pub fn fen_char(self) -> char {
        let c = self.kind.fen_lower();
        match self.color {
            Color::White => c.to_ascii_uppercase(),
            Color::Black => c,
        }
    }

    /// Unicode glyph for terminal rendering.
    pub fn unicode(self) -> char {
        match (self.color, self.kind) {
            (Color::White, PieceKind::King) => '\u{2654}',
            (Color::White, PieceKind::Queen) => '\u{2655}',
            (Color::White, PieceKind::Rook) => '\u{2656}',
            (Color::White, PieceKind::Bishop) => '\u{2657}',
            (Color::White, PieceKind::Knight) => '\u{2658}',
            (Color::White, PieceKind::Pawn) => '\u{2659}',
            (Color::Black, PieceKind::King) => '\u{265A}',
            (Color::Black, PieceKind::Queen) => '\u{265B}',
            (Color::Black, PieceKind::Rook) => '\u{265C}',
            (Color::Black, PieceKind::Bishop) => '\u{265D}',
            (Color::Black, PieceKind::Knight) => '\u{265E}',
            (Color::Black, PieceKind::Pawn) => '\u{265F}',
        }
    }
}

/// A board square, indexed 0..64 with `square = rank * 8 + file`, a1 = 0, h8 = 63.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Square(pub u8);

/// Error parsing a square from a string.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SquareError {
    #[error("square string must be exactly 2 chars (e.g., e4), got {0:?}")]
    BadLength(String),
    #[error("invalid file character {0:?}")]
    BadFile(char),
    #[error("invalid rank character {0:?}")]
    BadRank(char),
}

impl Square {
    /// Construct from 0-based file (0..8, a..h) and rank (0..8, 1..8).
    pub const fn from_file_rank(file: u8, rank: u8) -> Self {
        debug_assert!(file < 8 && rank < 8);
        Self(rank * 8 + file)
    }

    /// File 0..8 (a..h).
    pub const fn file(self) -> u8 {
        self.0 % 8
    }

    /// Rank 0..8 (1..8).
    pub const fn rank(self) -> u8 {
        self.0 / 8
    }

    /// 0..64 raw index.
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Iterate every square in ascending index order.
    pub fn all() -> impl Iterator<Item = Square> {
        (0..64u8).map(Square)
    }
}

impl fmt::Display for Square {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = (b'a' + self.file()) as char;
        let rank = (b'1' + self.rank()) as char;
        write!(f, "{}{}", file, rank)
    }
}

impl FromStr for Square {
    type Err = SquareError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bytes = s.as_bytes();
        if bytes.len() != 2 {
            return Err(SquareError::BadLength(s.to_string()));
        }
        let fc = bytes[0] as char;
        let rc = bytes[1] as char;
        if !('a'..='h').contains(&fc) {
            return Err(SquareError::BadFile(fc));
        }
        if !('1'..='8').contains(&rc) {
            return Err(SquareError::BadRank(rc));
        }
        Ok(Square::from_file_rank(bytes[0] - b'a', bytes[1] - b'1'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_round_trip() {
        for sq in Square::all() {
            let s = sq.to_string();
            let parsed: Square = s.parse().unwrap();
            assert_eq!(sq, parsed);
        }
    }

    #[test]
    fn file_rank_extraction() {
        let e4: Square = "e4".parse().unwrap();
        assert_eq!(e4.file(), 4);
        assert_eq!(e4.rank(), 3);
        assert_eq!(e4.index(), 28);
    }

    #[test]
    fn all_64_squares() {
        let count = Square::all().count();
        assert_eq!(count, 64);
    }

    #[test]
    fn corners() {
        let a1: Square = "a1".parse().unwrap();
        let h8: Square = "h8".parse().unwrap();
        assert_eq!(a1.0, 0);
        assert_eq!(h8.0, 63);
    }

    #[test]
    fn parse_errors() {
        assert!("e9".parse::<Square>().is_err());
        assert!("z3".parse::<Square>().is_err());
        assert!("e".parse::<Square>().is_err());
    }

    #[test]
    fn color_opp() {
        assert_eq!(Color::White.opp(), Color::Black);
        assert_eq!(Color::Black.opp(), Color::White);
    }
}
