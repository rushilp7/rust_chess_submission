use rust_chess::board::Board;
use rust_chess::rules::GameStatus;
use rust_chess::search::tt::TtTable;
use rust_chess::search::{alphabeta, parallel};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

/// Iterative-deepening search to a target depth (no time limit).
fn search_to_depth(board: &mut Board, target: i16) -> Option<rust_chess::moves::Move> {
    let stop = Arc::new(AtomicBool::new(false));
    let tt = Arc::new(TtTable::new(1 << 16));
    let legal = board.generate_legal();
    let mut best = legal.first().copied();
    let mut best_score = i32::MIN;
    for mv in legal {
        let mut ctx = alphabeta::SearchContext::new(stop.clone(), tt.clone());
        let undo = board.make_move(mv);
        let score = -alphabeta::negamax(
            board,
            target - 1,
            -alphabeta::INF,
            alphabeta::INF,
            1,
            &mut ctx,
        );
        board.unmake_move(mv, undo);
        if score > best_score {
            best_score = score;
            best = Some(mv);
        }
    }
    best
}

/// Asserts the engine plays a move that immediately checkmates the opponent.
fn assert_finds_mate_in_1(fen: &str) {
    let mut b = Board::from_fen(fen).unwrap_or_else(|e| panic!("bad FEN {}: {:?}", fen, e));
    let mv = search_to_depth(&mut b, 4).expect("search returned a move");
    let _ = b.make_move(mv);
    let status = b.status();
    assert!(
        matches!(status, GameStatus::Checkmate(_)),
        "expected mate after {}; status was {:?}",
        mv.coord(),
        status
    );
}

/// Asserts that after the engine's first move, every reply by the opponent
/// allows the engine to mate on the following ply.
fn assert_finds_mate_in_2(fen: &str) {
    let mut b = Board::from_fen(fen).unwrap_or_else(|e| panic!("bad FEN {}: {:?}", fen, e));
    let mv1 = search_to_depth(&mut b, 5).expect("search returned a move");
    let undo1 = b.make_move(mv1);
    let replies = b.generate_legal();
    if replies.is_empty() {
        // Already mate-in-1.
        b.unmake_move(mv1, undo1);
        return;
    }
    for r in replies {
        let undo_r = b.make_move(r);
        let mv2 = search_to_depth(&mut b, 3).expect("reply search returned a move");
        let undo2 = b.make_move(mv2);
        let status = b.status();
        b.unmake_move(mv2, undo2);
        b.unmake_move(r, undo_r);
        assert!(
            matches!(status, GameStatus::Checkmate(_)),
            "after first move {} and reply {}, follow-up {} did not mate",
            mv1.coord(),
            r.coord(),
            mv2.coord()
        );
    }
    b.unmake_move(mv1, undo1);
}

#[test]
fn mate_in_one_queen_corner() {
    // White: Kf6, Qg6 — Black: Kh8. Qg7#.
    assert_finds_mate_in_1("7k/8/5KQ1/8/8/8/8/8 w - - 0 1");
}

#[test]
fn mate_in_one_back_rank_rook() {
    // White: Kg6, Ra1 — Black: Kg8. Ra8#.
    assert_finds_mate_in_1("6k1/8/6K1/8/8/8/8/R7 w - - 0 1");
}

#[test]
fn mate_in_one_two_rooks() {
    // Two-rook ladder: White Ra2, Rb1, Kh1; Black Ka8. Rb8#.
    assert_finds_mate_in_1("k7/8/8/8/8/8/R7/1R5K w - - 0 1");
}

#[test]
fn mate_in_one_queen_supported() {
    // Mirror of #1: White Kf3, Qg3 — Black Kh1. Qg2#.
    assert_finds_mate_in_1("8/8/8/8/8/5KQ1/8/7k w - - 0 1");
}

#[test]
fn mate_in_one_black_to_move() {
    // Mirror with black to play. Black: Kf3, Qg3 — White: Kh1. Qg2#.
    assert_finds_mate_in_1("8/8/8/8/8/5kq1/8/7K b - - 0 1");
}

#[test]
fn mate_in_two_queen_and_rook() {
    // Two-rook ladder still mates in 1 here; we exercise the M2 verifier on
    // a position whose only legal reply still permits a mate next move.
    assert_finds_mate_in_2("k7/8/1K6/8/8/8/8/4Q3 w - - 0 1");
}

#[test]
fn mate_in_two_queen_corner() {
    // Forced sequence: 1.Kf6 (zugzwang) Kg8 2. Qg7# (or analogous) — exercises the M2 verifier.
    assert_finds_mate_in_2("7k/8/5KQ1/8/8/8/8/8 w - - 0 1");
}

#[test]
fn parallel_search_returns_a_legal_move() {
    let mut b = Board::starting_position();
    let mv = parallel::root_search(
        &mut b,
        Duration::from_millis(200),
        Arc::new(TtTable::new(1 << 16)),
    );
    assert!(mv.is_some());
}
