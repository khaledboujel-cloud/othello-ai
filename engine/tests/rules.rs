//! Rule tests against published perft counts and an independent naive
//! implementation.
//!
//! The naive side is written with arrays and explicit loops and shares no code
//! with the bitboard engine, so a rule bug would have to be made twice in
//! exactly the same way to slip through.

use othello_engine::bitboard::{flips, perft, squares, Position};
use othello_engine::zobrist::SplitMix64;

const DIRECTIONS: [(i32, i32); 8] = [
    (0, 1),
    (0, -1),
    (1, 0),
    (-1, 0),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cell {
    Empty,
    Black,
    White,
}

fn to_grid(pos: &Position) -> [Cell; 64] {
    let mut grid = [Cell::Empty; 64];
    for square in squares(pos.player) {
        grid[square] = if pos.side == 0 {
            Cell::Black
        } else {
            Cell::White
        };
    }
    for square in squares(pos.opponent) {
        grid[square] = if pos.side == 0 {
            Cell::White
        } else {
            Cell::Black
        };
    }
    grid
}

fn naive_flips(grid: &[Cell; 64], side: u8, index: usize) -> Vec<usize> {
    let mine = if side == 0 { Cell::Black } else { Cell::White };
    let theirs = if side == 0 { Cell::White } else { Cell::Black };
    let row = (index / 8) as i32;
    let col = (index % 8) as i32;
    let mut flipped = Vec::new();
    for (d_row, d_col) in DIRECTIONS {
        let mut line = Vec::new();
        let mut r = row + d_row;
        let mut c = col + d_col;
        while (0..8).contains(&r) && (0..8).contains(&c) && grid[(r * 8 + c) as usize] == theirs {
            line.push((r * 8 + c) as usize);
            r += d_row;
            c += d_col;
        }
        if !line.is_empty()
            && (0..8).contains(&r)
            && (0..8).contains(&c)
            && grid[(r * 8 + c) as usize] == mine
        {
            flipped.extend(line);
        }
    }
    flipped
}

fn naive_legal_moves(grid: &[Cell; 64], side: u8) -> u64 {
    let mut moves = 0u64;
    for index in 0..64 {
        if grid[index] == Cell::Empty && !naive_flips(grid, side, index).is_empty() {
            moves |= 1u64 << index;
        }
    }
    moves
}

fn naive_perft(grid: [Cell; 64], side: u8, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let moves = naive_legal_moves(&grid, side);
    if moves == 0 {
        let other = naive_legal_moves(&grid, 1 - side);
        if other == 0 {
            return 1;
        }
        return naive_perft(grid, 1 - side, depth - 1);
    }
    let mut nodes = 0;
    for index in squares(moves) {
        let flipped = naive_flips(&grid, side, index);
        let mut next = grid;
        next[index] = if side == 0 { Cell::Black } else { Cell::White };
        for square in flipped {
            next[square] = next[index];
        }
        nodes += naive_perft(next, 1 - side, depth - 1);
    }
    nodes
}

#[test]
fn perft_matches_the_published_values() {
    let pos = Position::start();
    let expected = [1, 4, 12, 56, 244, 1396, 8200, 55_092, 390_216, 3_005_288];
    for (depth, nodes) in expected.iter().enumerate() {
        assert_eq!(perft(&pos, depth as u32), *nodes, "perft({depth})");
    }
}

#[test]
fn perft_matches_the_naive_implementation() {
    let pos = Position::start();
    for depth in 1..=4 {
        assert_eq!(
            perft(&pos, depth),
            naive_perft(to_grid(&pos), pos.side, depth),
            "depth {depth}"
        );
    }
}

#[test]
fn move_generation_matches_the_naive_implementation_in_real_games() {
    let mut rng = SplitMix64::new(0x5EED_0F07_4E11);
    let mut positions = 0;
    for _ in 0..12 {
        let mut pos = Position::start();
        for _ in 0..60 {
            let grid = to_grid(&pos);
            assert_eq!(
                pos.legal_moves(),
                naive_legal_moves(&grid, pos.side),
                "legal moves diverged at {}",
                pos.to_board_string()
            );

            for index in squares(pos.legal_moves()) {
                let mv = 1u64 << index;
                let expected: u64 = naive_flips(&grid, pos.side, index)
                    .into_iter()
                    .map(|square| 1u64 << square)
                    .sum();
                assert_eq!(
                    flips(pos.player, pos.opponent, mv),
                    expected,
                    "flips at {index}"
                );
            }
            positions += 1;

            let moves = pos.legal_moves();
            if moves == 0 {
                if pos.is_terminal() {
                    break;
                }
                pos = pos.pass();
                continue;
            }
            let count = moves.count_ones() as u64;
            let mut skip = rng.below(count);
            let mut mask = moves;
            while skip > 0 {
                mask &= mask - 1;
                skip -= 1;
            }
            pos = pos
                .play(mask & mask.wrapping_neg())
                .expect("generated move");
        }
    }
    assert!(positions > 300, "only {positions} positions checked");
}

#[test]
fn disc_counts_and_scores_stay_consistent() {
    let mut rng = SplitMix64::new(1234);
    let mut pos = Position::start();
    loop {
        let (mine, theirs) = pos.disc_counts();
        assert_eq!(mine + theirs + pos.empties(), 64);
        let moves = pos.legal_moves();
        if moves == 0 {
            if pos.is_terminal() {
                break;
            }
            pos = pos.pass();
            continue;
        }
        let count = moves.count_ones() as u64;
        let mut skip = rng.below(count);
        let mut mask = moves;
        while skip > 0 {
            mask &= mask - 1;
            skip -= 1;
        }
        pos = pos
            .play(mask & mask.wrapping_neg())
            .expect("generated move");
    }
    assert!(pos.is_terminal());
}
