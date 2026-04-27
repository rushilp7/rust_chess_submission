//! Lazy-SMP-lite root-parallel search using `rayon`.
//!
//! At the root we split the legal-move list across threads; each thread runs
//! a serial alpha-beta on its slice and stores into a shared
//! `Arc<TtTable>` (Mutex-backed inside). Combine to pick the best.

use crate::board::Board;
use crate::moves::Move;
use crate::search::alphabeta::{negamax, SearchContext, INF};
use crate::search::tt::TtTable;
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Iterative-deepening root search; returns the best move within `time_budget`.
pub fn root_search(board: &mut Board, time_budget: Duration, tt: Arc<TtTable>) -> Option<Move> {
    let stop = Arc::new(AtomicBool::new(false));
    let deadline = Instant::now() + time_budget;
    let legal = board.generate_legal();
    if legal.is_empty() {
        return None;
    }

    let mut best: Option<Move> = legal.first().copied();
    let max_depth: i16 = 8;
    for depth in 1..=max_depth {
        if Instant::now() >= deadline {
            break;
        }
        let stop_iter = stop.clone();
        let tt_iter = tt.clone();
        // Spawn a watchdog thread to flip the stop flag at the deadline.
        let watchdog_stop = stop_iter.clone();
        let watchdog = std::thread::spawn(move || {
            while Instant::now() < deadline {
                if watchdog_stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            watchdog_stop.store(true, Ordering::Relaxed);
        });

        let scored: Vec<(Move, i32)> = legal
            .par_iter()
            .map(|mv| {
                let mut local = board.clone();
                let mut ctx = SearchContext::new(stop_iter.clone(), tt_iter.clone());
                let undo = local.make_move(*mv);
                let score = -negamax(&mut local, depth - 1, -INF, INF, 1, &mut ctx);
                local.unmake_move(*mv, undo);
                (*mv, score)
            })
            .collect();

        if !stop.load(Ordering::Relaxed) {
            if let Some((mv, _)) = scored.iter().max_by_key(|(_, s)| *s) {
                best = Some(*mv);
            }
        }
        // Stop the watchdog promptly once this iteration is done.
        stop.store(true, Ordering::Relaxed);
        let _ = watchdog.join();
        stop.store(false, Ordering::Relaxed);
    }
    best
}
