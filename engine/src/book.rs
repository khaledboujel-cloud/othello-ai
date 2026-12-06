//! Opening book.
//!
//! The book is a plain text file of game lines in protocol notation, one game
//! per line. Lines are replayed from the start position while loading, so the
//! file is human-readable and can be produced by the self-play script in
//! `python/othello_lab/bookgen.py`.
//!
//! Repeated moves in the same position accumulate weight, which lets a
//! generated book prefer the moves that won most often.

use std::collections::HashMap;
use std::path::Path;

use crate::bitboard::Position;
use crate::zobrist::{SplitMix64, Zobrist};

/// A weighted opening book.
pub struct OpeningBook {
    entries: HashMap<u64, Vec<(u64, u32)>>,
    zobrist: Zobrist,
    rng: SplitMix64,
    lines: usize,
}

impl OpeningBook {
    /// An empty book with a fixed random seed, so book choices are repeatable.
    pub fn new(zobrist: Zobrist) -> Self {
        OpeningBook {
            entries: HashMap::new(),
            zobrist,
            rng: SplitMix64::new(0xB00C_5EED),
            lines: 0,
        }
    }

    /// Load and replay a book file.
    pub fn load(path: &Path, zobrist: Zobrist) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|err| format!("cannot read book {}: {err}", path.display()))?;
        let mut book = OpeningBook::new(zobrist);
        for (index, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            book.add_line(line)
                .map_err(|err| format!("book line {}: {err}", index + 1))?;
        }
        Ok(book)
    }

    /// Add one game line such as `f5 d6 c3 d3 c4` from the starting position.
    pub fn add_line(&mut self, line: &str) -> Result<(), String> {
        let mut pos = Position::start();
        let mut played = 0;
        for token in line.split_whitespace() {
            let mv = Position::parse_square(token)?;
            if pos.legal_moves() & mv == 0 {
                if pos.must_pass() {
                    return Err(format!("move {token} after a forced pass"));
                }
                return Err(format!("illegal move {token}"));
            }
            let key = self.zobrist.hash(pos.player, pos.opponent, pos.side);
            let entry = self.entries.entry(key).or_default();
            match entry.iter_mut().find(|(stored, _)| *stored == mv) {
                Some((_, weight)) => *weight = weight.saturating_add(1),
                None => entry.push((mv, 1)),
            }
            pos = pos.play(mv).expect("checked above");
            played += 1;
        }
        if played == 0 {
            return Err("empty line".into());
        }
        self.lines += 1;
        Ok(())
    }

    /// A book move for `pos`, chosen with probability proportional to its weight.
    pub fn pick(&mut self, pos: &Position) -> Option<u64> {
        let key = self.zobrist.hash(pos.player, pos.opponent, pos.side);
        let legal = pos.legal_moves();
        let entries = self.entries.get(&key)?;
        let mut total = 0u64;
        for (mv, weight) in entries {
            if legal & mv != 0 {
                total += *weight as u64;
            }
        }
        if total == 0 {
            return None;
        }
        let mut pick = self.rng.next_u64() % total;
        for (mv, weight) in entries {
            if legal & mv == 0 {
                continue;
            }
            if pick < *weight as u64 {
                return Some(*mv);
            }
            pick -= *weight as u64;
        }
        None
    }

    /// Number of distinct positions covered by the book.
    pub fn positions(&self) -> usize {
        self.entries.len()
    }

    /// Number of game lines that were loaded.
    pub fn lines(&self) -> usize {
        self.lines
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loaded_lines_expose_book_moves() {
        let mut book = OpeningBook::new(Zobrist::new());
        book.add_line("f5 d6 c3").unwrap();
        book.add_line("f5 d6 c3").unwrap();
        let pos = Position::start();
        let first = book.pick(&pos).expect("book should have a move");
        assert_eq!(Position::square_name(first), "f5");
        let after = pos.play(first).unwrap();
        let second = book.pick(&after).expect("book should have a reply");
        assert_eq!(Position::square_name(second), "d6");
        let after = after.play(second).unwrap();
        let third = book.pick(&after).expect("book should have a third move");
        assert_eq!(Position::square_name(third), "c3");
    }

    #[test]
    fn weights_shift_the_distribution() {
        let mut book = OpeningBook::new(Zobrist::new());
        for _ in 0..100 {
            book.add_line("f5 d6 c3").unwrap();
        }
        book.add_line("c4 e3 f6").unwrap();
        let pos = Position::start();
        let mut f5 = 0;
        for _ in 0..500 {
            let mv = book.pick(&pos).unwrap();
            if Position::square_name(mv) == "f5" {
                f5 += 1;
            }
        }
        assert!(f5 > 450, "f5 should dominate, played {f5}/500");
    }

    #[test]
    fn illegal_lines_are_rejected() {
        let mut book = OpeningBook::new(Zobrist::new());
        assert!(book.add_line("a1").is_err());
        assert!(book.add_line("not-a-move").is_err());
        assert!(book.add_line("").is_err());
    }

    #[test]
    fn unknown_positions_return_nothing() {
        let book = OpeningBook::new(Zobrist::new());
        assert!(book.is_empty());
        assert_eq!(book.positions(), 0);
    }
}
