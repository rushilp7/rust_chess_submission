//! Fixed-size shared transposition table indexed by Zobrist hash.

use crate::moves::Move;
use std::sync::Mutex;

/// Bound type for a stored score (Exact, Lower, Upper).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bound {
    Exact,
    Lower,
    Upper,
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    key: u64,
    depth: i16,
    score: i32,
    bound: Bound,
    best_move: Option<Move>,
    occupied: bool,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            key: 0,
            depth: 0,
            score: 0,
            bound: Bound::Exact,
            best_move: None,
            occupied: false,
        }
    }
}

/// Fixed-capacity hash table; keys mod capacity, last-writer-wins.
pub struct TtTable {
    entries: Mutex<Vec<Entry>>,
    mask: usize,
}

impl TtTable {
    /// `size` must be a power of two.
    pub fn new(size: usize) -> Self {
        assert!(size.is_power_of_two(), "tt size must be a power of two");
        Self {
            entries: Mutex::new(vec![Entry::default(); size]),
            mask: size - 1,
        }
    }

    /// Probe the table; returns (depth, score, bound, best_move) if the key matches.
    pub fn probe(&self, key: u64) -> Option<(i16, i32, Bound, Option<Move>)> {
        let entries = self.entries.lock().ok()?;
        let idx = (key as usize) & self.mask;
        let e = entries[idx];
        if e.occupied && e.key == key {
            Some((e.depth, e.score, e.bound, e.best_move))
        } else {
            None
        }
    }

    /// Store / overwrite an entry.
    pub fn store(&self, key: u64, depth: i16, score: i32, bound: Bound, best_move: Option<Move>) {
        if let Ok(mut entries) = self.entries.lock() {
            let idx = (key as usize) & self.mask;
            entries[idx] = Entry {
                key,
                depth,
                score,
                bound,
                best_move,
                occupied: true,
            };
        }
    }
}
