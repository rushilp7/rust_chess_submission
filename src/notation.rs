//! Move notation: long algebraic coordinate (`e2e4`) and SAN (`Nf3`, `O-O`, `Qxe5+`).

use crate::board::Board;
use crate::moves::{Move, MoveKind};
use crate::types::{Color, PieceKind, Square};
use thiserror::Error;

/// Error returned when a notation string cannot be parsed in the current position.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum NotationError {
    #[error("empty notation string")]
    Empty,
    #[error("unrecognized notation {0:?}")]
    Unrecognized(String),
    #[error("notation {0:?} is ambiguous in this position")]
    Ambiguous(String),
    #[error("notation {0:?} is not a legal move in this position")]
    Illegal(String),
}

/// Parse `e2e4` / `e7e8q` long-algebraic coordinate notation against the legal-move list.
pub fn parse_coord(board: &mut Board, s: &str) -> Result<Move, NotationError> {
    let s = s.trim();
    if s.len() < 4 {
        return Err(NotationError::Unrecognized(s.to_string()));
    }
    let from: Square = s[..2]
        .parse()
        .map_err(|_| NotationError::Unrecognized(s.to_string()))?;
    let to: Square = s[2..4]
        .parse()
        .map_err(|_| NotationError::Unrecognized(s.to_string()))?;
    let promo = s.chars().nth(4).map(promo_char);
    let legal = board.generate_legal();
    let promo_kind = promo.flatten();
    let mut fallback_queen: Option<Move> = None;
    for mv in legal {
        if mv.from != from || mv.to != to {
            continue;
        }
        match (mv.kind, promo_kind) {
            (MoveKind::Promotion(k), Some(p)) | (MoveKind::PromotionCapture(k), Some(p))
                if k == p =>
            {
                return Ok(mv);
            }
            (MoveKind::Promotion(k), None) | (MoveKind::PromotionCapture(k), None) => {
                if k == PieceKind::Queen {
                    fallback_queen = Some(mv);
                }
                continue;
            }
            _ if !matches!(
                mv.kind,
                MoveKind::Promotion(_) | MoveKind::PromotionCapture(_)
            ) =>
            {
                return Ok(mv);
            }
            _ => continue,
        }
    }
    if let Some(mv) = fallback_queen {
        return Ok(mv);
    }
    Err(NotationError::Illegal(s.to_string()))
}

fn promo_char(c: char) -> Option<PieceKind> {
    match c.to_ascii_lowercase() {
        'q' => Some(PieceKind::Queen),
        'r' => Some(PieceKind::Rook),
        'b' => Some(PieceKind::Bishop),
        'n' => Some(PieceKind::Knight),
        _ => None,
    }
}

/// Parse SAN such as `Nf3`, `Nbd7`, `O-O`, `Qxe5+`, `e8=Q#` against the legal-move list.
pub fn parse_san(board: &mut Board, san: &str) -> Result<Move, NotationError> {
    let raw = san.trim();
    if raw.is_empty() {
        return Err(NotationError::Empty);
    }
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(*c, '+' | '#' | '!' | '?'))
        .collect();
    let legal = board.generate_legal();
    if cleaned == "O-O" || cleaned == "0-0" {
        for mv in &legal {
            if matches!(mv.kind, MoveKind::CastleKingside) {
                return Ok(*mv);
            }
        }
        return Err(NotationError::Illegal(raw.to_string()));
    }
    if cleaned == "O-O-O" || cleaned == "0-0-0" {
        for mv in &legal {
            if matches!(mv.kind, MoveKind::CastleQueenside) {
                return Ok(*mv);
            }
        }
        return Err(NotationError::Illegal(raw.to_string()));
    }

    // Drop trailing promotion / disambiguation suffixes by parsing right-to-left.
    let chars: Vec<char> = cleaned.chars().collect();
    let mut promo: Option<PieceKind> = None;
    let mut end = chars.len();
    if end >= 2 && chars[end - 2] == '=' {
        promo = promo_char(chars[end - 1]);
        end -= 2;
    } else if end >= 2 {
        if let Some(p) = promo_char(chars[end - 1]) {
            // Only treat as promotion if there's no piece-letter prefix and previous chars look
            // like a destination square.
            if end >= 3 && chars[end - 2].is_ascii_digit() && chars[end - 3].is_ascii_alphabetic() {
                promo = Some(p);
                end -= 1;
            }
        }
    }
    if end < 2 {
        return Err(NotationError::Unrecognized(raw.to_string()));
    }
    let to: Square = chars[end - 2..end]
        .iter()
        .collect::<String>()
        .parse()
        .map_err(|_| NotationError::Unrecognized(raw.to_string()))?;
    let mut idx = 0usize;
    let kind = match chars[0] {
        'N' => {
            idx = 1;
            PieceKind::Knight
        }
        'B' => {
            idx = 1;
            PieceKind::Bishop
        }
        'R' => {
            idx = 1;
            PieceKind::Rook
        }
        'Q' => {
            idx = 1;
            PieceKind::Queen
        }
        'K' => {
            idx = 1;
            PieceKind::King
        }
        _ => PieceKind::Pawn,
    };
    let mut disamb_file: Option<u8> = None;
    let mut disamb_rank: Option<u8> = None;
    let mut is_capture = false;
    while idx < end - 2 {
        let c = chars[idx];
        if c == 'x' {
            is_capture = true;
        } else if ('a'..='h').contains(&c) {
            disamb_file = Some(c as u8 - b'a');
        } else if ('1'..='8').contains(&c) {
            disamb_rank = Some(c as u8 - b'1');
        }
        idx += 1;
    }
    let _ = is_capture;
    let me = board.side_to_move;
    let mut candidates = Vec::new();
    for mv in &legal {
        let piece = match board.piece_at(mv.from) {
            Some(p) => p,
            None => continue,
        };
        if piece.color != me || piece.kind != kind {
            continue;
        }
        if mv.to != to {
            continue;
        }
        if let Some(f) = disamb_file {
            if mv.from.file() != f {
                continue;
            }
        }
        if let Some(r) = disamb_rank {
            if mv.from.rank() != r {
                continue;
            }
        }
        match (mv.kind, promo) {
            (MoveKind::Promotion(k), Some(p)) | (MoveKind::PromotionCapture(k), Some(p))
                if k == p =>
            {
                candidates.push(*mv);
            }
            (MoveKind::Promotion(_), None) | (MoveKind::PromotionCapture(_), None) => {}
            _ if !matches!(
                mv.kind,
                MoveKind::Promotion(_) | MoveKind::PromotionCapture(_)
            ) =>
            {
                candidates.push(*mv);
            }
            _ => {}
        }
    }
    match candidates.len() {
        0 => Err(NotationError::Illegal(raw.to_string())),
        1 => Ok(candidates[0]),
        _ => Err(NotationError::Ambiguous(raw.to_string())),
    }
}

/// Render a move in SAN against the position it is being played in.
pub fn move_to_san(board: &mut Board, mv: Move) -> String {
    let mut s = String::new();
    let piece = board.piece_at(mv.from).expect("move has a from-piece");
    match mv.kind {
        MoveKind::CastleKingside => return "O-O".to_string(),
        MoveKind::CastleQueenside => return "O-O-O".to_string(),
        _ => {}
    }
    let is_capture = matches!(
        mv.kind,
        MoveKind::Capture | MoveKind::EnPassant | MoveKind::PromotionCapture(_)
    );
    if piece.kind != PieceKind::Pawn {
        s.push(match piece.kind {
            PieceKind::Knight => 'N',
            PieceKind::Bishop => 'B',
            PieceKind::Rook => 'R',
            PieceKind::Queen => 'Q',
            PieceKind::King => 'K',
            _ => unreachable!(),
        });
        // Disambiguation.
        let legal = board.generate_legal();
        let same: Vec<Move> = legal
            .iter()
            .copied()
            .filter(|m| {
                m.to == mv.to
                    && m.from != mv.from
                    && board.piece_at(m.from).map(|p| p.kind) == Some(piece.kind)
                    && board.piece_at(m.from).map(|p| p.color) == Some(piece.color)
            })
            .collect();
        if !same.is_empty() {
            let same_file = same.iter().any(|m| m.from.file() == mv.from.file());
            let same_rank = same.iter().any(|m| m.from.rank() == mv.from.rank());
            if !same_file {
                s.push((b'a' + mv.from.file()) as char);
            } else if !same_rank {
                s.push((b'1' + mv.from.rank()) as char);
            } else {
                s.push((b'a' + mv.from.file()) as char);
                s.push((b'1' + mv.from.rank()) as char);
            }
        }
    } else if is_capture {
        s.push((b'a' + mv.from.file()) as char);
    }
    if is_capture {
        s.push('x');
    }
    s.push((b'a' + mv.to.file()) as char);
    s.push((b'1' + mv.to.rank()) as char);
    if let MoveKind::Promotion(k) | MoveKind::PromotionCapture(k) = mv.kind {
        s.push('=');
        s.push(match k {
            PieceKind::Queen => 'Q',
            PieceKind::Rook => 'R',
            PieceKind::Bishop => 'B',
            PieceKind::Knight => 'N',
            _ => 'Q',
        });
    }
    let undo = board.make_move(mv);
    let in_check = board.in_check();
    let mate = in_check && board.generate_legal().is_empty();
    board.unmake_move(mv, undo);
    if mate {
        s.push('#');
    } else if in_check {
        s.push('+');
    }
    s
}

/// Render the move list of a played-out game as PGN move text (no headers).
pub fn pgn_move_list(start: &Board, moves: &[Move]) -> String {
    let mut board = start.clone();
    let mut out = String::new();
    let mut count = board.fullmove_number;
    let mut white_to_move = board.side_to_move == Color::White;
    for mv in moves {
        let san = move_to_san(&mut board, *mv);
        if white_to_move {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&format!("{}.", count));
            out.push(' ');
            out.push_str(&san);
        } else {
            out.push(' ');
            out.push_str(&san);
            count += 1;
        }
        white_to_move = !white_to_move;
        board.make_move(*mv);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moves::MoveKind;

    fn play_san(board: &mut Board, sans: &[&str]) -> Vec<Move> {
        let mut moves = Vec::new();
        for s in sans {
            let mv = parse_san(board, s).unwrap_or_else(|e| panic!("parse {}: {:?}", s, e));
            moves.push(mv);
            board.make_move(mv);
        }
        moves
    }

    #[test]
    fn coord_e2e4_from_start() {
        let mut b = Board::starting_position();
        let mv = parse_coord(&mut b, "e2e4").unwrap();
        assert_eq!(mv.kind, MoveKind::DoublePawnPush);
    }

    #[test]
    fn italian_game_round_trip() {
        let mut b = Board::starting_position();
        let sans = [
            "e4", "e5", "Nf3", "Nc6", "Bc4", "Bc5", "c3", "Nf6", "d4", "exd4",
        ];
        play_san(&mut b, &sans);
    }

    #[test]
    fn castling_kingside() {
        let mut b = Board::from_fen("r3k2r/pppppppp/8/8/8/8/PPPPPPPP/R3K2R w KQkq - 0 1").unwrap();
        let mv = parse_san(&mut b, "O-O").unwrap();
        assert_eq!(mv.kind, MoveKind::CastleKingside);
    }
}
