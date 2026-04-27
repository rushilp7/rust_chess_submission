//! Crossterm-based terminal UI: alternate screen, raw mode, mouse + keyboard.

use crate::board::Board;
use crate::game::{Game, GameResult};
use crate::moves::{Move, MoveKind};
use crate::notation::{move_to_san, parse_coord, parse_san};
use crate::persistence::{load_game, save_game};
use crate::search;
use crate::types::{Color, Piece, PieceKind, Square};
use crate::ui::{MatchConfig, Player};
use anyhow::Result;
use crossterm::cursor::{Hide, MoveTo, Show};
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::style::{
    Color as XColor, Print, ResetColor, SetBackgroundColor, SetForegroundColor,
};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::{execute, queue};
use std::io::{stdout, Write};
use std::time::Duration;

/// One ply of pure rendering: writes a board snapshot to `out`.
///
/// Returns the number of bytes written. Used by both the live renderer and
/// the headless smoke test.
pub fn render<W: Write>(
    out: &mut W,
    board: &Board,
    cursor: Square,
    selected: Option<Square>,
    legal_targets: &[Square],
    last_move: Option<Move>,
    status_bar: &str,
    flipped: bool,
) -> Result<usize> {
    let mut bytes = 0usize;
    let header = if flipped {
        "  h g f e d c b a\n"
    } else {
        "  a b c d e f g h\n"
    };
    out.write_all(header.as_bytes())?;
    bytes += header.len();
    let rank_iter: Vec<u8> = if flipped { (0..8).collect() } else { (0..8).rev().collect() };
    for rank in rank_iter {
        let row_label = format!("{} ", rank + 1);
        out.write_all(row_label.as_bytes())?;
        bytes += row_label.len();
        let file_iter: Vec<u8> = if flipped { (0..8).rev().collect() } else { (0..8).collect() };
        for file in file_iter {
            let sq = Square::from_file_rank(file, rank);
            let dark = (file + rank) % 2 == 0;
            let bg = if Some(sq) == selected {
                XColor::Yellow
            } else if legal_targets.contains(&sq) {
                XColor::Green
            } else if last_move.is_some()
                && (last_move.unwrap().from == sq || last_move.unwrap().to == sq)
            {
                XColor::DarkBlue
            } else if sq == cursor {
                XColor::DarkCyan
            } else if dark {
                XColor::DarkGrey
            } else {
                XColor::Grey
            };
            queue!(out, SetBackgroundColor(bg))?;
            let glyph = match board.piece_at(sq) {
                Some(p) => piece_glyph(p),
                None => ' ',
            };
            let fg = match board.piece_at(sq) {
                Some(p) if p.color == Color::White => XColor::White,
                Some(_) => XColor::Black,
                None => XColor::Black,
            };
            queue!(
                out,
                SetForegroundColor(fg),
                Print(format!("{} ", glyph)),
                ResetColor,
            )?;
            bytes += 2;
        }
        let trailing = format!(" {}\n", rank + 1);
        out.write_all(trailing.as_bytes())?;
        bytes += trailing.len();
    }
    out.write_all(header.as_bytes())?;
    bytes += header.len();
    out.write_all(status_bar.as_bytes())?;
    out.write_all(b"\n")?;
    bytes += status_bar.len() + 1;
    Ok(bytes)
}

fn piece_glyph(p: Piece) -> char {
    p.unicode()
}

/// Run the interactive UI to completion (or until the user quits).
pub fn run(mut game: Game, config: MatchConfig) -> Result<()> {
    enable_raw_mode()?;
    let mut out = stdout();
    execute!(out, EnterAlternateScreen, EnableMouseCapture, Hide)?;
    let result = run_inner(&mut game, config, &mut out);
    execute!(out, Show, DisableMouseCapture, LeaveAlternateScreen)?;
    disable_raw_mode()?;
    result
}

/// Mutable UI state shared between the main loop and event handlers.
struct UiState {
    cursor: Square,
    selected: Option<Square>,
    last_move: Option<Move>,
    command_buf: String,
    command_mode: bool,
    message: String,
    promotion_pending: Option<(Square, Square)>,
    flipped: bool,
}

fn run_inner<W: Write>(game: &mut Game, config: MatchConfig, out: &mut W) -> Result<()> {
    let mut state = UiState {
        cursor: Square::from_file_rank(4, 1),
        selected: None,
        last_move: game.moves.last().copied(),
        command_buf: String::new(),
        command_mode: false,
        message: String::new(),
        promotion_pending: None,
        flipped: config.black == Player::Human && config.white == Player::Ai,
    };

    loop {
        let legal = game.board_mut().generate_legal();
        let legal_targets: Vec<Square> = match state.selected {
            Some(from) => legal
                .iter()
                .filter(|m| m.from == from)
                .map(|m| m.to)
                .collect(),
            None => Vec::new(),
        };
        queue!(out, MoveTo(0, 0))?;
        let status_bar = build_status(game, &state.message, state.command_mode, &state.command_buf);
        render(
            out,
            game.board(),
            state.cursor,
            state.selected,
            &legal_targets,
            state.last_move,
            &status_bar,
            state.flipped,
        )?;
        out.flush()?;

        if !matches!(game.result, GameResult::Ongoing) {
            wait_for_key()?;
            return Ok(());
        }

        let to_move = game.board().side_to_move;
        if config.player_for(to_move) == Player::Ai {
            let mv = search::best_move(game.board_mut(), config.ai_time);
            if let Some(mv) = mv {
                state.last_move = Some(mv);
                game.play(mv)?;
                state.message = format!("AI played {}", mv.coord());
            } else {
                state.message = "AI: no legal moves".to_string();
            }
            continue;
        }

        if let Some((from, to)) = state.promotion_pending {
            if let Some(Event::Key(KeyEvent {
                code: KeyCode::Char(c),
                ..
            })) = poll_event()?
            {
                if let Some(piece) = promo_kind(c) {
                    let mv = legal
                        .iter()
                        .copied()
                        .find(|m| {
                            m.from == from
                                && m.to == to
                                && matches!(
                                    m.kind,
                                    MoveKind::Promotion(k) | MoveKind::PromotionCapture(k)
                                        if k == piece
                                )
                        })
                        .ok_or_else(|| anyhow::anyhow!("no matching promotion"))?;
                    state.last_move = Some(mv);
                    game.play(mv)?;
                    state.promotion_pending = None;
                    state.selected = None;
                    state.message = format!("Promoted to {}", c);
                }
            }
            continue;
        }

        if let Some(ev) = poll_event()? {
            if state.command_mode {
                handle_command_input(ev, &mut state, game)?;
            } else {
                match ev {
                    Event::Key(k) => {
                        if let Some(action) = handle_key(k, &mut state, game)? {
                            if matches!(action, KeyAction::Quit) {
                                return Ok(());
                            }
                        }
                    }
                    Event::Mouse(m) => handle_mouse(m, game, &mut state)?,
                    _ => {}
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum KeyAction {
    Quit,
}

fn build_status(game: &Game, message: &str, command_mode: bool, buf: &str) -> String {
    let side = if game.board().side_to_move == Color::White {
        "White"
    } else {
        "Black"
    };
    let result = match &game.result {
        GameResult::Ongoing => "ongoing".to_string(),
        GameResult::WhiteWins => "1-0".to_string(),
        GameResult::BlackWins => "0-1".to_string(),
        GameResult::Draw => "1/2-1/2".to_string(),
    };
    let last = game
        .moves
        .last()
        .map(|m| m.coord())
        .unwrap_or_else(|| "-".to_string());
    let prefix = format!(
        "Side: {}  Move: {}  Last: {}  Status: {}  Msg: {}",
        side,
        game.board().fullmove_number,
        last,
        result,
        message
    );
    if command_mode {
        format!("{}\n:{}", prefix, buf)
    } else {
        format!(
            "{}\n[arrows/click=move] [enter=select] [u=undo] [r=resign] [s=save] [l=load] [:=cmd] [q=quit]",
            prefix
        )
    }
}

fn poll_event() -> Result<Option<Event>> {
    if event::poll(Duration::from_millis(100))? {
        return Ok(Some(event::read()?));
    }
    Ok(None)
}

fn wait_for_key() -> Result<()> {
    loop {
        if let Event::Key(_) = event::read()? {
            return Ok(());
        }
    }
}

fn handle_key(k: KeyEvent, state: &mut UiState, game: &mut Game) -> Result<Option<KeyAction>> {
    if k.kind == KeyEventKind::Release {
        return Ok(None);
    }
    match k.code {
        KeyCode::Char('q') => return Ok(Some(KeyAction::Quit)),
        KeyCode::Esc => state.selected = None,
        KeyCode::Char('u') => {
            if game.undo() {
                state.last_move = game.moves.last().copied();
                state.message = "undo".to_string();
            }
        }
        KeyCode::Char('r') => {
            game.result = match game.board().side_to_move {
                Color::White => GameResult::BlackWins,
                Color::Black => GameResult::WhiteWins,
            };
            state.message = "resigned".to_string();
        }
        KeyCode::Char('s') => {
            save_game(game, "game.chess.json")?;
            state.message = "saved -> game.chess.json".to_string();
        }
        KeyCode::Char('l') => match load_game("game.chess.json") {
            Ok(loaded) => {
                *game = loaded;
                state.last_move = game.moves.last().copied();
                state.message = "loaded <- game.chess.json".to_string();
            }
            Err(e) => state.message = format!("load failed: {}", e),
        },
        KeyCode::Char(':') => {
            state.command_mode = true;
            state.command_buf.clear();
        }
        KeyCode::Up => {
            if state.flipped {
                if state.cursor.rank() > 0 {
                    state.cursor = Square::from_file_rank(state.cursor.file(), state.cursor.rank() - 1);
                }
            } else {
                if state.cursor.rank() < 7 {
                    state.cursor = Square::from_file_rank(state.cursor.file(), state.cursor.rank() + 1);
                }
            }
        }
        KeyCode::Down => {
            if state.flipped {
                if state.cursor.rank() < 7 {
                    state.cursor = Square::from_file_rank(state.cursor.file(), state.cursor.rank() + 1);
                }
            } else {
                if state.cursor.rank() > 0 {
                    state.cursor = Square::from_file_rank(state.cursor.file(), state.cursor.rank() - 1);
                }
            }
        }
        KeyCode::Left => {
            if state.flipped {
                if state.cursor.file() < 7 {
                    state.cursor = Square::from_file_rank(state.cursor.file() + 1, state.cursor.rank());
                }
            } else {
                if state.cursor.file() > 0 {
                    state.cursor = Square::from_file_rank(state.cursor.file() - 1, state.cursor.rank());
                }
            }
        }
        KeyCode::Right => {
            if state.flipped {
                if state.cursor.file() > 0 {
                    state.cursor = Square::from_file_rank(state.cursor.file() - 1, state.cursor.rank());
                }
            } else {
                if state.cursor.file() < 7 {
                    state.cursor = Square::from_file_rank(state.cursor.file() + 1, state.cursor.rank());
                }
            }
        }
        KeyCode::Enter | KeyCode::Char(' ') => {
            handle_select(state.cursor, state, game)?;
        }
        _ => {}
    }
    Ok(None)
}

fn handle_select(sq: Square, state: &mut UiState, game: &mut Game) -> Result<()> {
    let me = game.board().side_to_move;
    match state.selected {
        None => {
            if let Some(p) = game.board().piece_at(sq) {
                if p.color == me {
                    state.selected = Some(sq);
                }
            }
        }
        Some(from) => {
            let legal = game.board_mut().generate_legal();
            let candidates: Vec<Move> = legal
                .iter()
                .copied()
                .filter(|m| m.from == from && m.to == sq)
                .collect();
            if candidates.is_empty() {
                if let Some(p) = game.board().piece_at(sq) {
                    if p.color == me {
                        state.selected = Some(sq);
                        return Ok(());
                    }
                }
                state.selected = None;
            } else if candidates.iter().any(|m| {
                matches!(
                    m.kind,
                    MoveKind::Promotion(_) | MoveKind::PromotionCapture(_)
                )
            }) {
                state.promotion_pending = Some((from, sq));
                state.message = "promote: q/r/b/n".to_string();
            } else {
                let mv = candidates[0];
                state.last_move = Some(mv);
                game.play(mv)?;
                state.selected = None;
                state.message = format!("played {}", mv.coord());
            }
        }
    }
    Ok(())
}

fn handle_mouse(m: MouseEvent, game: &mut Game, state: &mut UiState) -> Result<()> {
    if !matches!(m.kind, MouseEventKind::Down(MouseButton::Left)) {
        return Ok(());
    }
    let col = m.column;
    let row = m.row;
    if col < 2 || row == 0 || row > 8 {
        return Ok(());
    }
    let raw_file = ((col - 2) / 2) as u8;
    if raw_file >= 8 {
        return Ok(());
    }
    let file = if state.flipped { 7 - raw_file } else { raw_file };
    let rank = if state.flipped { (row - 1) as u8 } else { (8 - row) as u8 };
    if rank >= 8 {
        return Ok(());
    }
    let sq = Square::from_file_rank(file, rank);
    state.cursor = sq;
    handle_select(sq, state, game)?;
    Ok(())
}

fn handle_command_input(ev: Event, state: &mut UiState, game: &mut Game) -> Result<()> {
    let Event::Key(k) = ev else { return Ok(()) };
    if k.kind == KeyEventKind::Release {
        return Ok(());
    }
    match k.code {
        KeyCode::Esc => {
            state.command_mode = false;
            state.command_buf.clear();
        }
        KeyCode::Backspace => {
            state.command_buf.pop();
        }
        KeyCode::Enter => {
            let cmd = state.command_buf.clone();
            state.command_buf.clear();
            state.command_mode = false;
            let mv =
                parse_san(game.board_mut(), &cmd).or_else(|_| parse_coord(game.board_mut(), &cmd));
            match mv {
                Ok(mv) => {
                    state.last_move = Some(mv);
                    game.play(mv)?;
                    state.message = format!("played {}", move_to_san(game.board_mut(), mv));
                }
                Err(e) => state.message = format!("bad move: {}", e),
            }
        }
        KeyCode::Char(c) => state.command_buf.push(c),
        _ => {}
    }
    Ok(())
}

fn promo_kind(c: char) -> Option<PieceKind> {
    match c.to_ascii_lowercase() {
        'q' => Some(PieceKind::Queen),
        'r' => Some(PieceKind::Rook),
        'b' => Some(PieceKind::Bishop),
        'n' => Some(PieceKind::Knight),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke_render_starting_position() {
        let game = Game::new();
        let mut buf: Vec<u8> = Vec::new();
        let cursor = Square::from_file_rank(4, 1);
        let n = render(&mut buf, game.board(), cursor, None, &[], None, "status", false).unwrap();
        assert!(n > 0);
        let s = String::from_utf8_lossy(&buf);
        assert!(s.contains('\u{2654}') || s.contains('K'));
    }
}
