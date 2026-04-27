//! Move ordering: TT move first, then MVV-LVA captures, then killer moves.

use crate::board::Board;
use crate::moves::{Move, MoveKind, MoveList};
use crate::search::eval::material;
use crate::types::PieceKind;

/// Killer-move table: two slots per ply.
#[derive(Debug, Clone, Default)]
pub struct KillerTable {
    pub slots: Vec<[Option<Move>; 2]>,
}

impl KillerTable {
    /// Pre-allocate enough plies that no resize is needed mid-search.
    pub fn with_depth(max_ply: usize) -> Self {
        Self {
            slots: vec![[None, None]; max_ply.max(1)],
        }
    }
    /// Insert `mv` as a killer at `ply`, shifting the existing slot down.
    pub fn store(&mut self, ply: usize, mv: Move) {
        if ply >= self.slots.len() {
            self.slots.resize(ply + 1, [None, None]);
        }
        if self.slots[ply][0] != Some(mv) {
            self.slots[ply][1] = self.slots[ply][0];
            self.slots[ply][0] = Some(mv);
        }
    }
    /// Read the (up to) two killers for `ply`.
    pub fn killers(&self, ply: usize) -> [Option<Move>; 2] {
        self.slots.get(ply).copied().unwrap_or([None, None])
    }
}

/// Sort `moves` in-place using TT-first / MVV-LVA / killer ordering.
pub fn order_moves(
    board: &Board,
    moves: &mut MoveList,
    tt_move: Option<Move>,
    killers: [Option<Move>; 2],
) {
    moves.sort_by_cached_key(|mv| -score_move(board, *mv, tt_move, killers));
}

fn score_move(board: &Board, mv: Move, tt_move: Option<Move>, killers: [Option<Move>; 2]) -> i32 {
    if Some(mv) == tt_move {
        return 1_000_000;
    }
    if mv.is_capture() {
        let victim_kind = match mv.kind {
            MoveKind::EnPassant => PieceKind::Pawn,
            _ => board
                .piece_at(mv.to)
                .map(|p| p.kind)
                .unwrap_or(PieceKind::Pawn),
        };
        let attacker_kind = board
            .piece_at(mv.from)
            .map(|p| p.kind)
            .unwrap_or(PieceKind::Pawn);
        return 100_000 + material(victim_kind) - material(attacker_kind);
    }
    if killers[0] == Some(mv) {
        return 90_000;
    }
    if killers[1] == Some(mv) {
        return 80_000;
    }
    if let MoveKind::Promotion(k) | MoveKind::PromotionCapture(k) = mv.kind {
        return 70_000 + material(k);
    }
    0
}
