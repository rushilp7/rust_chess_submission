//! JSON save/load for [`Game`], plus FEN and PGN export helpers.

use crate::board::Board;
use crate::game::Game;
use crate::notation::pgn_move_list;
use std::fs;
use std::path::Path;

/// Write `game` to `path` as JSON.
pub fn save_game<P: AsRef<Path>>(game: &Game, path: P) -> anyhow::Result<()> {
    let json = serde_json::to_string_pretty(game)?;
    fs::write(path, json)?;
    Ok(())
}

/// Read a [`Game`] from a JSON file written by [`save_game`].
pub fn load_game<P: AsRef<Path>>(path: P) -> anyhow::Result<Game> {
    let txt = fs::read_to_string(path)?;
    let mut game: Game = serde_json::from_str(&txt)?;
    game.rebuild_after_load()?;
    Ok(game)
}

/// Export the current position as a single FEN string.
pub fn export_fen(board: &Board) -> String {
    board.to_fen()
}

/// Export a [`Game`] in PGN format with `[Event]` and `[Result]` headers.
pub fn export_pgn(game: &Game) -> anyhow::Result<String> {
    let start = Board::from_fen(&game.initial_fen)?;
    let body = pgn_move_list(&start, &game.moves);
    let mut out = String::new();
    out.push_str("[Event \"rust_chess\"]\n");
    out.push_str(&format!("[Result \"{}\"]\n\n", game.result.as_str()));
    out.push_str(&body);
    out.push(' ');
    out.push_str(game.result.as_str());
    out.push('\n');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notation::parse_san;
    use std::env;

    #[test]
    fn save_load_round_trip_is_identical() {
        let mut g = Game::new();
        let sans = ["e4", "e5", "Nf3", "Nc6"];
        for s in sans {
            let mv = parse_san(g.board_mut(), s).unwrap();
            g.play(mv).unwrap();
        }
        let mut path = env::temp_dir();
        path.push("rust_chess_round_trip.json");
        save_game(&g, &path).unwrap();
        let json1 = std::fs::read_to_string(&path).unwrap();
        let g2 = load_game(&path).unwrap();
        save_game(&g2, &path).unwrap();
        let json2 = std::fs::read_to_string(&path).unwrap();
        assert_eq!(json1, json2);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn fen_export_starting_position() {
        let g = Game::new();
        assert_eq!(
            export_fen(g.board()),
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"
        );
    }
}
