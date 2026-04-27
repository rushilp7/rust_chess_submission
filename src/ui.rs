//! UI subsystem: shared match types, plus the crossterm and macroquad UIs.

pub mod gui;
pub mod terminal;

use crate::types::Color;
use std::time::Duration;

/// Either of the two players is currently human or driven by the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Player {
    Human,
    Ai,
}

/// Match-level configuration: which color is human, and AI thinking budget.
#[derive(Debug, Clone, Copy)]
pub struct MatchConfig {
    pub white: Player,
    pub black: Player,
    pub ai_time: Duration,
}

impl MatchConfig {
    /// Two-player human vs human (no AI).
    pub fn two_player() -> Self {
        Self {
            white: Player::Human,
            black: Player::Human,
            ai_time: Duration::from_secs(0),
        }
    }
    /// Human vs AI; `human` is the side controlled by the user.
    pub fn vs_ai(human: Color, ai_time: Duration) -> Self {
        let (white, black) = match human {
            Color::White => (Player::Human, Player::Ai),
            Color::Black => (Player::Ai, Player::Human),
        };
        Self {
            white,
            black,
            ai_time,
        }
    }
    /// Player driving the given side.
    pub fn player_for(&self, c: Color) -> Player {
        match c {
            Color::White => self.white,
            Color::Black => self.black,
        }
    }
}
