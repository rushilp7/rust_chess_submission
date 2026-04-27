//! Negamax with alpha-beta, quiescence, and iterative deepening.

use crate::board::Board;
use crate::moves::{Move, MoveKind, MoveList};
use crate::search::eval::evaluate;
use crate::search::ordering::{order_moves, KillerTable};
use crate::search::tt::{Bound, TtTable};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Practical mate score (well above any plausible material eval).
pub const MATE_SCORE: i32 = 30_000;
/// Sentinel "infinity" used at the root of negamax.
pub const INF: i32 = 1_000_000;

/// Caller-side controls for a search invocation.
pub struct SearchContext {
    pub stop: Arc<AtomicBool>,
    pub tt: Arc<TtTable>,
    pub killers: KillerTable,
    pub nodes: u64,
}

impl SearchContext {
    /// Construct from a stop flag and a shared TT.
    pub fn new(stop: Arc<AtomicBool>, tt: Arc<TtTable>) -> Self {
        Self {
            stop,
            tt,
            killers: KillerTable::with_depth(64),
            nodes: 0,
        }
    }
    /// Returns true if the caller has signalled abort.
    pub fn should_stop(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Negamax with alpha-beta and TT.
pub fn negamax(
    board: &mut Board,
    depth: i16,
    mut alpha: i32,
    beta: i32,
    ply: usize,
    ctx: &mut SearchContext,
) -> i32 {
    ctx.nodes += 1;
    if ctx.should_stop() {
        return 0;
    }
    if depth <= 0 {
        return quiesce(board, alpha, beta, ply, ctx);
    }

    let alpha_orig = alpha;
    let key = board.zobrist;
    let mut tt_move: Option<Move> = None;
    if let Some((tt_depth, tt_score, tt_bound, tt_mv)) = ctx.tt.probe(key) {
        tt_move = tt_mv;
        if tt_depth >= depth {
            match tt_bound {
                Bound::Exact => return tt_score,
                Bound::Lower if tt_score >= beta => return tt_score,
                Bound::Upper if tt_score <= alpha => return tt_score,
                _ => {}
            }
        }
    }

    let mut moves: MoveList = board.generate_legal();
    if moves.is_empty() {
        if board.in_check() {
            return -MATE_SCORE + ply as i32;
        }
        return 0;
    }
    order_moves(board, &mut moves, tt_move, ctx.killers.killers(ply));

    let mut best_score = -INF;
    let mut best_move: Option<Move> = None;
    for mv in moves {
        let undo = board.make_move(mv);
        let score = -negamax(board, depth - 1, -beta, -alpha, ply + 1, ctx);
        board.unmake_move(mv, undo);
        if ctx.should_stop() {
            return 0;
        }
        if score > best_score {
            best_score = score;
            best_move = Some(mv);
        }
        if score > alpha {
            alpha = score;
        }
        if alpha >= beta {
            if !mv.is_capture()
                && !matches!(
                    mv.kind,
                    MoveKind::Promotion(_) | MoveKind::PromotionCapture(_)
                )
            {
                ctx.killers.store(ply, mv);
            }
            break;
        }
    }

    let bound = if best_score <= alpha_orig {
        Bound::Upper
    } else if best_score >= beta {
        Bound::Lower
    } else {
        Bound::Exact
    };
    ctx.tt.store(key, depth, best_score, bound, best_move);
    best_score
}

/// Quiescence search: extend on captures only.
pub fn quiesce(
    board: &mut Board,
    mut alpha: i32,
    beta: i32,
    _ply: usize,
    ctx: &mut SearchContext,
) -> i32 {
    ctx.nodes += 1;
    let stand_pat = evaluate(board);
    if stand_pat >= beta {
        return beta;
    }
    if alpha < stand_pat {
        alpha = stand_pat;
    }
    let mut captures: MoveList = board
        .generate_legal()
        .into_iter()
        .filter(|m| {
            m.is_capture()
                || matches!(
                    m.kind,
                    MoveKind::Promotion(_) | MoveKind::PromotionCapture(_)
                )
        })
        .collect();
    order_moves(board, &mut captures, None, [None, None]);
    for mv in captures {
        let undo = board.make_move(mv);
        let score = -quiesce(board, -beta, -alpha, _ply + 1, ctx);
        board.unmake_move(mv, undo);
        if ctx.should_stop() {
            return alpha;
        }
        if score >= beta {
            return beta;
        }
        if score > alpha {
            alpha = score;
        }
    }
    alpha
}
