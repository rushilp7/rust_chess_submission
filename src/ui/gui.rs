//! Macroquad-based graphical UI: drag-and-drop board with translucent legal-target
//! dots (chess.com-style), end-of-game overlay, and a sidebar with SAN move history.

use crate::board::Board;
use crate::game::{Game, GameResult};
use crate::moves::{Move, MoveKind};
use crate::notation::move_to_san;
use crate::persistence::{load_game, save_game};
use crate::rules::GameStatus;
use crate::search;
use crate::types::{Color as Side, Piece, PieceKind, Square};
use crate::ui::{MatchConfig, Player};
use macroquad::prelude::*;
use std::thread::{self, JoinHandle};

const SQ: f32 = 80.0;
const BOARD_PX: f32 = SQ * 8.0;
const BOARD_X: f32 = 40.0;
const BOARD_Y: f32 = 40.0;
const SIDEBAR_X: f32 = BOARD_X + BOARD_PX + 24.0;
const WIN_W: i32 = 980;
const WIN_H: i32 = 720;

const LIGHT_SQ: Color = Color::new(0.94, 0.85, 0.71, 1.0);
const DARK_SQ: Color = Color::new(0.71, 0.53, 0.39, 1.0);
const HL_LAST: Color = Color::new(1.0, 0.95, 0.30, 0.40);
const HL_SEL: Color = Color::new(1.0, 0.85, 0.0, 0.45);
const HL_CHECK: Color = Color::new(1.0, 0.20, 0.20, 0.55);
const DOT: Color = Color::new(0.0, 0.0, 0.0, 0.22);
const RING: Color = Color::new(0.0, 0.0, 0.0, 0.22);
const BG: Color = Color::new(0.16, 0.15, 0.13, 1.0);
const TEXT: Color = Color::new(0.92, 0.90, 0.86, 1.0);
const SUBTEXT: Color = Color::new(0.70, 0.68, 0.64, 1.0);

struct PieceTextures {
    white: [Texture2D; 6],
    black: [Texture2D; 6],
}

impl PieceTextures {
    fn load() -> Self {
        Self {
            white: [
                load_tex(include_bytes!("../../assets/pieces/wK.png")),
                load_tex(include_bytes!("../../assets/pieces/wQ.png")),
                load_tex(include_bytes!("../../assets/pieces/wR.png")),
                load_tex(include_bytes!("../../assets/pieces/wB.png")),
                load_tex(include_bytes!("../../assets/pieces/wN.png")),
                load_tex(include_bytes!("../../assets/pieces/wP.png")),
            ],
            black: [
                load_tex(include_bytes!("../../assets/pieces/bK.png")),
                load_tex(include_bytes!("../../assets/pieces/bQ.png")),
                load_tex(include_bytes!("../../assets/pieces/bR.png")),
                load_tex(include_bytes!("../../assets/pieces/bB.png")),
                load_tex(include_bytes!("../../assets/pieces/bN.png")),
                load_tex(include_bytes!("../../assets/pieces/bP.png")),
            ],
        }
    }

    fn get(&self, p: Piece) -> &Texture2D {
        let arr = match p.color {
            Side::White => &self.white,
            Side::Black => &self.black,
        };
        let idx = match p.kind {
            PieceKind::King => 0,
            PieceKind::Queen => 1,
            PieceKind::Rook => 2,
            PieceKind::Bishop => 3,
            PieceKind::Knight => 4,
            PieceKind::Pawn => 5,
        };
        &arr[idx]
    }
}

fn load_tex(bytes: &[u8]) -> Texture2D {
    let tex = Texture2D::from_file_with_format(bytes, Some(ImageFormat::Png));
    tex.set_filter(FilterMode::Linear);
    tex
}

struct PromotionPending {
    to: Square,
    candidates: Vec<Move>,
}

struct GuiState {
    game: Game,
    config: MatchConfig,
    san_history: Vec<String>,
    selected: Option<Square>,
    drag: Option<Square>,
    last_move: Option<Move>,
    promotion: Option<PromotionPending>,
    message: String,
    ai_thread: Option<JoinHandle<Option<Move>>>,
    quit: bool,
    flipped: bool,
}

impl GuiState {
    fn new(game: Game, config: MatchConfig) -> Self {
        let last_move = game.moves.last().copied();
        let san_history = build_san_history(&game);
        let flipped = config.black == Player::Human && config.white == Player::Ai;
        Self {
            game,
            config,
            san_history,
            selected: None,
            drag: None,
            last_move,
            promotion: None,
            message: String::new(),
            ai_thread: None,
            quit: false,
            flipped,
        }
    }

    fn square_center(&self, sq: Square) -> (f32, f32) {
        let file = sq.file() as f32;
        let rank = sq.rank() as f32;
        let cx = if self.flipped {
            BOARD_X + ((7.0 - file) + 0.5) * SQ
        } else {
            BOARD_X + (file + 0.5) * SQ
        };
        let cy = if self.flipped {
            BOARD_Y + (rank + 0.5) * SQ
        } else {
            BOARD_Y + ((7.0 - rank) + 0.5) * SQ
        };
        (cx, cy)
    }

    fn play(&mut self, mv: Move) -> bool {
        if !matches!(self.game.result, GameResult::Ongoing) {
            return false;
        }
        let legal = self.game.board_mut().generate_legal();
        if !legal.contains(&mv) {
            self.message = "stale move".into();
            return false;
        }
        let san = move_to_san(self.game.board_mut(), mv);
        match self.game.play(mv) {
            Ok(_) => {
                self.san_history.push(san);
                self.last_move = Some(mv);
                self.selected = None;
                self.drag = None;
                self.promotion = None;
                true
            }
            Err(e) => {
                self.message = format!("illegal: {}", e);
                false
            }
        }
    }

    fn undo(&mut self) {
        if self.ai_thread.is_some() {
            return;
        }
        if self.game.undo() {
            self.san_history.pop();
            self.last_move = self.game.moves.last().copied();
            self.selected = None;
            self.drag = None;
            self.promotion = None;
            self.message = "undo".into();
        }
    }

    fn save(&mut self) {
        match save_game(&self.game, "game.chess.json") {
            Ok(_) => self.message = "saved -> game.chess.json".into(),
            Err(e) => self.message = format!("save failed: {}", e),
        }
    }

    fn load(&mut self) {
        if self.ai_thread.is_some() {
            return;
        }
        match load_game("game.chess.json") {
            Ok(g) => {
                let san_history = build_san_history(&g);
                self.game = g;
                self.san_history = san_history;
                self.last_move = self.game.moves.last().copied();
                self.selected = None;
                self.drag = None;
                self.promotion = None;
                self.message = "loaded <- game.chess.json".into();
            }
            Err(e) => self.message = format!("load failed: {}", e),
        }
    }

    fn resign(&mut self) {
        if !matches!(self.game.result, GameResult::Ongoing) {
            return;
        }
        self.game.result = match self.game.board().side_to_move {
            Side::White => GameResult::BlackWins,
            Side::Black => GameResult::WhiteWins,
        };
        self.message = "resigned".into();
    }

    fn legal_targets(&mut self) -> Vec<Move> {
        let from = match self.drag.or(self.selected) {
            Some(s) => s,
            None => return Vec::new(),
        };
        let me = self.game.board().side_to_move;
        if self.config.player_for(me) != Player::Human {
            return Vec::new();
        }
        self.game
            .board_mut()
            .generate_legal()
            .into_iter()
            .filter(|m| m.from == from)
            .collect()
    }

    fn human_to_move(&self) -> bool {
        let me = self.game.board().side_to_move;
        self.config.player_for(me) == Player::Human
    }

    fn poll_ai(&mut self) {
        let done = self
            .ai_thread
            .as_ref()
            .map(|h| h.is_finished())
            .unwrap_or(false);
        if !done {
            return;
        }
        let handle = self.ai_thread.take().unwrap();
        let mv = handle.join().ok().flatten();
        match mv {
            Some(mv) => {
                if self.play(mv) {
                    let san = self.san_history.last().cloned().unwrap_or_default();
                    self.message = format!("AI played {}", san);
                }
            }
            None => self.message = "AI: no legal move".into(),
        }
    }

    fn maybe_start_ai(&mut self) {
        if self.ai_thread.is_some() {
            return;
        }
        if !matches!(self.game.result, GameResult::Ongoing) {
            return;
        }
        if self.promotion.is_some() {
            return;
        }
        let me = self.game.board().side_to_move;
        if self.config.player_for(me) != Player::Ai {
            return;
        }
        let mut board = self.game.board().clone();
        let time = self.config.ai_time;
        self.ai_thread = Some(thread::spawn(move || search::best_move(&mut board, time)));
    }

    fn handle_input(&mut self) {
        if is_key_pressed(KeyCode::Q) {
            self.quit = true;
            return;
        }
        if is_key_pressed(KeyCode::Escape) {
            self.selected = None;
            self.drag = None;
            self.promotion = None;
        }
        // Save and undo / load / resign work even past game end (so users can save the result).
        if is_key_pressed(KeyCode::S) {
            self.save();
        }
        if !matches!(self.game.result, GameResult::Ongoing) {
            return;
        }
        if is_key_pressed(KeyCode::U) {
            self.undo();
            return;
        }
        if is_key_pressed(KeyCode::L) {
            self.load();
            return;
        }
        if is_key_pressed(KeyCode::R) {
            self.resign();
            return;
        }

        // Promotion overlay click handler.
        if self.promotion.is_some() {
            if is_mouse_button_pressed(MouseButton::Left) {
                if let Some(piece) = self.promotion_button_at_mouse() {
                    let chosen = self.promotion.as_ref().and_then(|p| {
                        p.candidates.iter().copied().find(|m| match m.kind {
                            MoveKind::Promotion(k) | MoveKind::PromotionCapture(k) => k == piece,
                            _ => false,
                        })
                    });
                    if let Some(mv) = chosen {
                        self.play(mv);
                    } else {
                        self.message = "promotion failed".into();
                        self.promotion = None;
                    }
                } else {
                    // Click outside any button cancels.
                    self.promotion = None;
                }
            }
            return;
        }

        // Mouse drag-and-drop.
        if !self.human_to_move() {
            return;
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            if let Some(sq) = self.square_at_mouse() {
                let me = self.game.board().side_to_move;
                if let Some(p) = self.game.board().piece_at(sq) {
                    if p.color == me {
                        self.drag = Some(sq);
                        self.selected = Some(sq);
                        return;
                    }
                }
                if let Some(from) = self.selected {
                    self.try_play_from_to(from, sq);
                }
            }
        } else if is_mouse_button_released(MouseButton::Left) {
            if let Some(from) = self.drag.take() {
                let to_sq = self.square_at_mouse();
                if let Some(to) = to_sq {
                    if to == from {
                        // No real drag — keep selection on the square so the user
                        // can click-to-move next.
                        return;
                    }
                    self.try_play_from_to(from, to);
                } else {
                    self.selected = None;
                }
            }
        }
    }

    fn try_play_from_to(&mut self, from: Square, to: Square) {
        let legal = self.game.board_mut().generate_legal();
        let candidates: Vec<Move> = legal
            .into_iter()
            .filter(|m| m.from == from && m.to == to)
            .collect();
        if candidates.is_empty() {
            let me = self.game.board().side_to_move;
            if let Some(p) = self.game.board().piece_at(to) {
                if p.color == me {
                    self.selected = Some(to);
                    return;
                }
            }
            self.selected = None;
            return;
        }
        let any_promo = candidates.iter().any(|m| {
            matches!(
                m.kind,
                MoveKind::Promotion(_) | MoveKind::PromotionCapture(_)
            )
        });
        if any_promo {
            self.promotion = Some(PromotionPending {
                to,
                candidates: candidates
                    .into_iter()
                    .filter(|m| {
                        matches!(
                            m.kind,
                            MoveKind::Promotion(_) | MoveKind::PromotionCapture(_)
                        )
                    })
                    .collect(),
            });
            self.message = "choose promotion".into();
            return;
        }
        let mv = candidates[0];
        self.play(mv);
    }

    fn promotion_button_at_mouse(&self) -> Option<PieceKind> {
        let promo = self.promotion.as_ref()?;
        let kinds = [
            PieceKind::Queen,
            PieceKind::Rook,
            PieceKind::Bishop,
            PieceKind::Knight,
        ];
        let (mx, my) = mouse_position();
        let (cx, cy) = self.square_center(promo.to);
        let bx = cx - SQ * 0.5;
        let by_start = cy + SQ * 0.5;
        for (i, k) in kinds.iter().enumerate() {
            let by = by_start + i as f32 * SQ;
            if mx >= bx && mx <= bx + SQ && my >= by && my <= by + SQ {
                return Some(*k);
            }
        }
        None
    }

    fn square_at_mouse(&self) -> Option<Square> {
        let (mx, my) = mouse_position();
        if !(BOARD_X..BOARD_X + BOARD_PX).contains(&mx) || !(BOARD_Y..BOARD_Y + BOARD_PX).contains(&my)
        {
            return None;
        }
        let file_raw = ((mx - BOARD_X) / SQ) as u32;
        let rank_raw = ((my - BOARD_Y) / SQ) as u32;
        if file_raw >= 8 || rank_raw >= 8 {
            return None;
        }
        let (file, rank) = if self.flipped {
            (7 - file_raw, rank_raw)
        } else {
            (file_raw, 7 - rank_raw)
        };
        Some(Square::from_file_rank(file as u8, rank as u8))
    }
}

fn build_san_history(game: &Game) -> Vec<String> {
    let mut out = Vec::with_capacity(game.moves.len());
    let mut board = match Board::from_fen(&game.initial_fen) {
        Ok(b) => b,
        Err(_) => return out,
    };
    for mv in &game.moves {
        out.push(move_to_san(&mut board, *mv));
        board.make_move(*mv);
    }
    out
}

fn draw_piece(textures: &PieceTextures, p: Piece, cx: f32, cy: f32, size: f32) {
    let tex = textures.get(p);
    draw_texture_ex(
        tex,
        cx - size / 2.0,
        cy - size / 2.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(size, size)),
            ..Default::default()
        },
    );
}

fn draw_board(state: &GuiState) {
    for rank in 0u8..8 {
        for file in 0u8..8 {
            let sq = Square::from_file_rank(file, rank);
            let dark = (file + rank) % 2 == 0;
            let bg = if dark { DARK_SQ } else { LIGHT_SQ };
            let x = BOARD_X + file as f32 * SQ;
            let y = BOARD_Y + (7 - rank) as f32 * SQ;
            draw_rectangle(x, y, SQ, SQ, bg);
            if let Some(m) = state.last_move {
                if m.from == sq || m.to == sq {
                    draw_rectangle(x, y, SQ, SQ, HL_LAST);
                }
            }
            if Some(sq) == state.selected || Some(sq) == state.drag {
                draw_rectangle(x, y, SQ, SQ, HL_SEL);
            }
        }
    }
    for file in 0u8..8 {
        let file_idx = if state.flipped { 7 - file } else { file };
        let f = (b'a' + file_idx) as char;
        let x = BOARD_X + file as f32 * SQ + SQ - 12.0;
        let y = if state.flipped {
            BOARD_Y - 4.0
        } else {
            BOARD_Y + 8.0 * SQ - 4.0
        };
        let dark_at_pos = if state.flipped {
            (file + 1) % 2 == 0  // since top row is rank 8, which is odd
        } else {
            file % 2 == 0
        };
        let c = if dark_at_pos { LIGHT_SQ } else { DARK_SQ };
        draw_text(&f.to_string(), x, y, 14.0, c);
    }
    for rank in 0u8..8 {
        let rank_idx = if state.flipped { 7 - rank } else { rank };
        let r = (b'1' + rank_idx) as char;
        let x = if state.flipped {
            BOARD_X + 8.0 * SQ - 12.0
        } else {
            BOARD_X + 4.0
        };
        let y = BOARD_Y + (7 - rank) as f32 * SQ + 14.0;
        let dark_at_pos = if state.flipped {
            (rank + 1) % 2 == 0  // right side
        } else {
            rank % 2 == 0
        };
        let c = if dark_at_pos { LIGHT_SQ } else { DARK_SQ };
        draw_text(&r.to_string(), x, y, 14.0, c);
    }
    if matches!(state.game.result, GameResult::Ongoing) && state.game.board().in_check() {
        if let Some(king) = state
            .game
            .board()
            .king_square(state.game.board().side_to_move)
        {
            let (cx, cy) = state.square_center(king);
            draw_circle(cx, cy, SQ * 0.46, HL_CHECK);
        }
    }
}

fn draw_legal_targets(state: &GuiState, targets: &[Move]) {
    for mv in targets {
        let (cx, cy) = state.square_center(mv.to);
        if mv.is_capture() {
            draw_circle_lines(cx, cy, SQ * 0.42, 5.0, RING);
        } else {
            draw_circle(cx, cy, SQ * 0.13, DOT);
        }
    }
}

fn draw_pieces(state: &GuiState, textures: &PieceTextures) {
    for sq in Square::all() {
        if Some(sq) == state.drag {
            continue;
        }
        if let Some(p) = state.game.board().piece_at(sq) {
            let (cx, cy) = state.square_center(sq);
            draw_piece(textures, p, cx, cy, SQ);
        }
    }
    if let Some(sq) = state.drag {
        if let Some(p) = state.game.board().piece_at(sq) {
            let (mx, my) = mouse_position();
            draw_piece(textures, p, mx, my, SQ);
        }
    }
}

fn status_text(state: &GuiState) -> String {
    match state.game.result {
        GameResult::Ongoing => match state.game.board().side_to_move {
            Side::White => "White to move".into(),
            Side::Black => "Black to move".into(),
        },
        GameResult::WhiteWins => "1-0  White wins".into(),
        GameResult::BlackWins => "0-1  Black wins".into(),
        GameResult::Draw => "1/2-1/2  Draw".into(),
    }
}

fn draw_sidebar(state: &GuiState) {
    let x = SIDEBAR_X;
    let mut y = BOARD_Y + 18.0;
    draw_text(&status_text(state), x, y, 26.0, TEXT);
    y += 26.0;
    if state.ai_thread.is_some() {
        draw_text("AI thinking...", x, y, 18.0, SUBTEXT);
        y += 22.0;
    }
    if !state.message.is_empty() {
        draw_text(&state.message, x, y, 16.0, SUBTEXT);
        y += 22.0;
    }
    y += 10.0;
    draw_text("Moves", x, y, 18.0, TEXT);
    y += 22.0;
    let chunks: Vec<&[String]> = state.san_history.chunks(2).collect();
    let max_lines = 16;
    let skip = chunks.len().saturating_sub(max_lines);
    for (i, pair) in chunks.iter().enumerate().skip(skip) {
        let mvno = i + 1;
        let line = match pair {
            [w, b] => format!("{:>2}. {:<8} {}", mvno, w, b),
            [w] => format!("{:>2}. {}", mvno, w),
            _ => continue,
        };
        draw_text(&line, x, y, 16.0, TEXT);
        y += 18.0;
    }

    let mut hy = WIN_H as f32 - 110.0;
    draw_text("Drag a piece to move", x, hy, 14.0, SUBTEXT);
    hy += 18.0;
    for line in [
        "U: undo",
        "S: save",
        "L: load",
        "R: resign",
        "Esc: deselect",
        "Q: quit",
    ] {
        draw_text(line, x, hy, 14.0, SUBTEXT);
        hy += 16.0;
    }
}

fn draw_promotion_overlay(state: &GuiState, textures: &PieceTextures) {
    let promo = match state.promotion.as_ref() {
        Some(p) => p,
        None => return,
    };
    let kinds = [
        PieceKind::Queen,
        PieceKind::Rook,
        PieceKind::Bishop,
        PieceKind::Knight,
    ];
    let (cx, cy) = state.square_center(promo.to);
    let bx = cx - SQ * 0.5;
    let by_start = cy + SQ * 0.5;
    let mut max_y = by_start + 4.0 * SQ;
    let drop_above = max_y > BOARD_Y + BOARD_PX;
    let by_origin = if drop_above {
        cy - SQ * 0.5 - 4.0 * SQ
    } else {
        by_start
    };
    max_y = by_origin + 4.0 * SQ;
    let _ = max_y;
    draw_rectangle(
        bx - 4.0,
        by_origin - 4.0,
        SQ + 8.0,
        SQ * 4.0 + 8.0,
        Color::new(0.0, 0.0, 0.0, 0.65),
    );
    let me = state.game.board().side_to_move;
    for (i, k) in kinds.iter().enumerate() {
        let by = by_origin + i as f32 * SQ;
        draw_rectangle(bx, by, SQ, SQ, LIGHT_SQ);
        let p = Piece::new(me, *k);
        draw_piece(textures, p, bx + SQ * 0.5, by + SQ * 0.5, SQ);
    }
}

fn draw_result_overlay(state: &GuiState) {
    if matches!(state.game.result, GameResult::Ongoing) {
        return;
    }
    draw_rectangle(
        BOARD_X,
        BOARD_Y,
        BOARD_PX,
        BOARD_PX,
        Color::new(0.0, 0.0, 0.0, 0.55),
    );
    let title = match state.game.result {
        GameResult::WhiteWins => "WHITE WINS",
        GameResult::BlackWins => "BLACK WINS",
        GameResult::Draw => "DRAW",
        GameResult::Ongoing => return,
    };
    let reason = result_reason(&state.game);
    let title_size: u16 = 56;
    let title_dim = measure_text(title, None, title_size, 1.0);
    draw_text(
        title,
        BOARD_X + BOARD_PX / 2.0 - title_dim.width / 2.0,
        BOARD_Y + BOARD_PX / 2.0 - 24.0,
        title_size as f32,
        WHITE,
    );
    let sub_size: u16 = 22;
    let sub_dim = measure_text(&reason, None, sub_size, 1.0);
    draw_text(
        &reason,
        BOARD_X + BOARD_PX / 2.0 - sub_dim.width / 2.0,
        BOARD_Y + BOARD_PX / 2.0 + 14.0,
        sub_size as f32,
        WHITE,
    );
    let hint = "press Q to quit";
    let hint_dim = measure_text(hint, None, 18, 1.0);
    draw_text(
        hint,
        BOARD_X + BOARD_PX / 2.0 - hint_dim.width / 2.0,
        BOARD_Y + BOARD_PX / 2.0 + 50.0,
        18.0,
        WHITE,
    );
}

fn result_reason(game: &Game) -> String {
    let mut b = game.board().clone();
    match b.status() {
        GameStatus::Checkmate(loser) => match loser {
            Side::White => "White is checkmated".into(),
            Side::Black => "Black is checkmated".into(),
        },
        GameStatus::Stalemate => "Stalemate".into(),
        GameStatus::FiftyMove => "Fifty-move rule".into(),
        GameStatus::Threefold => "Threefold repetition".into(),
        GameStatus::InsufficientMaterial => "Insufficient material".into(),
        GameStatus::Ongoing => "Resignation".into(),
    }
}

async fn run_async(game: Game, config: MatchConfig) {
    let textures = PieceTextures::load();
    let mut state = GuiState::new(game, config);
    loop {
        state.poll_ai();
        state.maybe_start_ai();
        state.handle_input();

        let targets = state.legal_targets();

        clear_background(BG);
        draw_board(&state);
        draw_legal_targets(&state, &targets);
        draw_pieces(&state, &textures);
        draw_sidebar(&state);
        if state.promotion.is_some() {
            draw_promotion_overlay(&state, &textures);
        }
        draw_result_overlay(&state);

        if state.quit {
            break;
        }
        next_frame().await;
    }
}

/// Synchronous entry point: opens a window and blocks until the user quits.
pub fn run(game: Game, config: MatchConfig) {
    let conf = Conf {
        window_title: "rust_chess".to_string(),
        window_width: WIN_W,
        window_height: WIN_H,
        window_resizable: false,
        high_dpi: false,
        sample_count: 4,
        ..Default::default()
    };
    macroquad::Window::from_config(conf, run_async(game, config));
}
