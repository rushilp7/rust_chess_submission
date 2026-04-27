//! AI search: evaluation, alpha-beta, transposition table, and a parallel root.

pub mod alphabeta;
pub mod eval;
pub mod ordering;
pub mod parallel;
pub mod tt;

use crate::board::Board;
use crate::moves::Move;
use std::sync::Arc;
use std::time::Duration;

/// Public entry point: returns the best move within the time budget.
pub fn best_move(board: &mut Board, time_budget: Duration) -> Option<Move> {
    let tt = Arc::new(tt::TtTable::new(1 << 20));
    parallel::root_search(board, time_budget, tt)
}
