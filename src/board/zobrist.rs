//! Zobrist hashing with a fixed seed, generated once via [`OnceLock`].

use crate::board::{Board, CastlingRights};
use crate::types::{Color, Piece, Square};
use std::sync::OnceLock;

const SEED: u64 = 0x9E3779B97F4A7C15;

/// Pre-computed Zobrist random table.
pub struct Table {
    /// `pieces[color][kind][square]`.
    pub pieces: [[[u64; 64]; 6]; 2],
    pub side_to_move: u64,
    pub castling: [u64; 16],
    pub en_passant_file: [u64; 8],
}

static TABLE: OnceLock<Table> = OnceLock::new();

/// Deterministic xorshift64* PRNG used to fill the Zobrist tables.
struct XorShift {
    state: u64,
}

impl XorShift {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }
    fn next(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
}

/// Lazily build the Zobrist table on first access.
pub fn table() -> &'static Table {
    TABLE.get_or_init(|| {
        let mut rng = XorShift::new(SEED);
        let mut pieces = [[[0u64; 64]; 6]; 2];
        for color_table in pieces.iter_mut() {
            for kind_table in color_table.iter_mut() {
                for entry in kind_table.iter_mut() {
                    *entry = rng.next();
                }
            }
        }
        let side_to_move = rng.next();
        let mut castling = [0u64; 16];
        for entry in castling.iter_mut() {
            *entry = rng.next();
        }
        let mut en_passant_file = [0u64; 8];
        for entry in en_passant_file.iter_mut() {
            *entry = rng.next();
        }
        Table {
            pieces,
            side_to_move,
            castling,
            en_passant_file,
        }
    })
}

/// Compute the Zobrist hash for a position from scratch.
pub fn hash(board: &Board) -> u64 {
    let t = table();
    let mut h = 0u64;
    for sq in Square::all() {
        if let Some(p) = board.piece_at(sq) {
            h ^= piece_key(p, sq);
        }
    }
    if board.side_to_move == Color::Black {
        h ^= t.side_to_move;
    }
    h ^= t.castling[board.castling.0 as usize & 0x0F];
    if let Some(ep) = board.en_passant {
        h ^= t.en_passant_file[ep.file() as usize];
    }
    h
}

/// XOR key for a (piece, square) entry.
pub fn piece_key(piece: Piece, sq: Square) -> u64 {
    let t = table();
    t.pieces[piece.color.index()][piece.kind.index()][sq.index()]
}

/// XOR key for a castling-rights bitmask.
pub fn castling_key(rights: CastlingRights) -> u64 {
    table().castling[rights.0 as usize & 0x0F]
}

/// XOR key for an en passant file.
pub fn ep_key(sq: Square) -> u64 {
    table().en_passant_file[sq.file() as usize]
}

/// XOR key applied each ply to flip side-to-move.
pub fn side_key() -> u64 {
    table().side_to_move
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_is_deterministic() {
        let b = Board::starting_position();
        let h1 = hash(&b);
        let h2 = hash(&b);
        assert_eq!(h1, h2);
        assert_ne!(h1, 0);
    }

    #[test]
    fn hash_changes_with_color() {
        let mut b = Board::starting_position();
        let h1 = hash(&b);
        b.side_to_move = Color::Black;
        let h2 = hash(&b);
        assert_ne!(h1, h2);
    }
}
