//! `clap`-driven command-line interface dispatching into the engine.

use crate::board::Board;
use crate::game::Game;
use crate::persistence::load_game;
use crate::types::Color;
use crate::ui::{self, MatchConfig};
use clap::{Parser, Subcommand, ValueEnum};
use std::time::Duration;

/// Top-level CLI parser.
#[derive(Debug, Parser)]
#[command(
    name = "rust_chess",
    version,
    about = "Rust chess engine + GUI / terminal UI"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// Valid `--side` arguments for `vs-ai`.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Side {
    White,
    Black,
}

impl From<Side> for Color {
    fn from(s: Side) -> Color {
        match s {
            Side::White => Color::White,
            Side::Black => Color::Black,
        }
    }
}

/// Subcommands exposed by the binary.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// 2-player mode (no AI). Defaults to the macroquad GUI.
    Play {
        /// Use the crossterm terminal UI instead of the graphical window.
        #[arg(long)]
        terminal: bool,
    },
    /// Play against the AI.
    VsAi {
        /// Side controlled by the human.
        #[arg(long, value_enum, default_value_t = Side::White)]
        side: Side,
        /// Seconds the AI may think per move.
        #[arg(long, default_value_t = 5)]
        time: u64,
        /// Use the crossterm terminal UI instead of the graphical window.
        #[arg(long)]
        terminal: bool,
    },
    /// Run perft to a given depth from the starting (or `--fen`) position.
    Perft {
        /// Depth in plies.
        depth: u32,
        /// Custom starting FEN.
        #[arg(long)]
        fen: Option<String>,
    },
    /// Resume a saved game.
    Load {
        /// Path to a `.chess.json` file.
        path: std::path::PathBuf,
        /// Use the crossterm terminal UI instead of the graphical window.
        #[arg(long)]
        terminal: bool,
    },
    /// Start an interactive game from a custom FEN.
    Fen {
        /// Initial FEN string.
        fen: String,
        /// Use the crossterm terminal UI instead of the graphical window.
        #[arg(long)]
        terminal: bool,
    },
}

/// Recursive perft node count.
pub fn perft(board: &mut Board, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let moves = board.generate_legal();
    if depth == 1 {
        return moves.len() as u64;
    }
    let mut count = 0u64;
    for mv in moves {
        let undo = board.make_move(mv);
        count += perft(board, depth - 1);
        board.unmake_move(mv, undo);
    }
    count
}

fn launch(game: Game, config: MatchConfig, terminal: bool) -> anyhow::Result<()> {
    if terminal {
        ui::terminal::run(game, config)
    } else {
        ui::gui::run(game, config);
        Ok(())
    }
}

/// Dispatch a parsed CLI invocation.
pub fn dispatch(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Command::Play { terminal } => {
            launch(Game::new(), MatchConfig::two_player(), terminal)?;
        }
        Command::VsAi {
            side,
            time,
            terminal,
        } => {
            launch(
                Game::new(),
                MatchConfig::vs_ai(side.into(), Duration::from_secs(time)),
                terminal,
            )?;
        }
        Command::Perft { depth, fen } => {
            let mut board = match fen {
                Some(s) => Board::from_fen(&s)?,
                None => Board::starting_position(),
            };
            let n = perft(&mut board, depth);
            println!("{}", n);
        }
        Command::Load { path, terminal } => {
            let game = load_game(&path)?;
            launch(game, MatchConfig::two_player(), terminal)?;
        }
        Command::Fen { fen, terminal } => {
            let game = Game::from_fen(&fen)?;
            launch(game, MatchConfig::two_player(), terminal)?;
        }
    }
    Ok(())
}
