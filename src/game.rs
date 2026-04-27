//! High-level game wrapper with move history and undo/redo.

use crate::board::{Board, UndoInfo};
use crate::moves::Move;
use crate::rules::GameStatus;
use serde::{Deserialize, Serialize};

/// Outcome string used for serialization (`*` while the game is ongoing).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameResult {
    Ongoing,
    WhiteWins,
    BlackWins,
    Draw,
}

impl GameResult {
    /// PGN-style result string.
    pub fn as_str(&self) -> &'static str {
        match self {
            GameResult::Ongoing => "*",
            GameResult::WhiteWins => "1-0",
            GameResult::BlackWins => "0-1",
            GameResult::Draw => "1/2-1/2",
        }
    }
}

/// Game state: starting FEN + move list + redo stack + cached current board.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    pub initial_fen: String,
    pub moves: Vec<Move>,
    #[serde(skip, default)]
    pub board: Board,
    #[serde(skip, default)]
    pub undo_stack: Vec<UndoInfo>,
    #[serde(skip, default)]
    pub redo_stack: Vec<Move>,
    pub result: GameResult,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    /// New game starting from the standard position.
    pub fn new() -> Self {
        let board = Board::starting_position();
        Self {
            initial_fen: board.to_fen(),
            moves: Vec::new(),
            board,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            result: GameResult::Ongoing,
        }
    }

    /// New game from an arbitrary FEN.
    pub fn from_fen(fen: &str) -> anyhow::Result<Self> {
        let board = Board::from_fen(fen)?;
        Ok(Self {
            initial_fen: board.to_fen(),
            moves: Vec::new(),
            board,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            result: GameResult::Ongoing,
        })
    }

    /// Reset transient (skipped-on-serialize) fields after deserialization.
    pub fn rebuild_after_load(&mut self) -> anyhow::Result<()> {
        self.board = Board::from_fen(&self.initial_fen)?;
        self.undo_stack = Vec::new();
        self.redo_stack = Vec::new();
        let played: Vec<Move> = self.moves.clone();
        self.moves.clear();
        for mv in played {
            self.play(mv)?;
        }
        Ok(())
    }

    /// Apply a move; returns an error if it's not legal.
    pub fn play(&mut self, mv: Move) -> anyhow::Result<()> {
        let legal = self.board.generate_legal();
        if !legal.contains(&mv) {
            anyhow::bail!("move {} is not legal", mv.coord());
        }
        let undo = self.board.make_move(mv);
        self.moves.push(mv);
        self.undo_stack.push(undo);
        self.redo_stack.clear();
        self.refresh_result();
        Ok(())
    }

    /// Pop one ply.
    pub fn undo(&mut self) -> bool {
        if let (Some(mv), Some(undo)) = (self.moves.pop(), self.undo_stack.pop()) {
            self.board.unmake_move(mv, undo);
            self.redo_stack.push(mv);
            self.refresh_result();
            return true;
        }
        false
    }

    /// Re-apply a previously undone ply.
    pub fn redo(&mut self) -> bool {
        if let Some(mv) = self.redo_stack.pop() {
            let undo = self.board.make_move(mv);
            self.moves.push(mv);
            self.undo_stack.push(undo);
            self.refresh_result();
            return true;
        }
        false
    }

    /// Update [`GameResult`] from the current [`GameStatus`].
    pub fn refresh_result(&mut self) {
        match self.board.status() {
            GameStatus::Ongoing => self.result = GameResult::Ongoing,
            GameStatus::Checkmate(loser) => {
                self.result = match loser {
                    crate::types::Color::White => GameResult::BlackWins,
                    crate::types::Color::Black => GameResult::WhiteWins,
                };
            }
            GameStatus::Stalemate
            | GameStatus::FiftyMove
            | GameStatus::Threefold
            | GameStatus::InsufficientMaterial => self.result = GameResult::Draw,
        }
    }

    /// Borrow the current board.
    pub fn board(&self) -> &Board {
        &self.board
    }

    /// Mutable access for callers that want to inspect attack tables.
    pub fn board_mut(&mut self) -> &mut Board {
        &mut self.board
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notation::parse_san;

    #[test]
    fn undo_redo_round_trip() {
        let mut g = Game::new();
        let sans = ["e4", "e5", "Nf3", "Nc6", "Bc4"];
        for s in sans {
            let mv = parse_san(g.board_mut(), s).unwrap();
            g.play(mv).unwrap();
        }
        let after_5 = g.board().to_fen();
        for _ in 0..3 {
            assert!(g.undo());
        }
        for _ in 0..2 {
            assert!(g.redo());
        }
        let after_4 = g.board().to_fen();
        assert_ne!(after_5, after_4);
    }
}
