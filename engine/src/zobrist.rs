//! Zobrist hashing.
//!
//! Keys are generated from a fixed seed, so a given position always hashes to
//! the same value on every machine. Reproducibility matters here: benchmark
//! numbers and regression matches are only comparable when the transposition
//! table behaves identically between runs.

/// Deterministic key set for the two boards and the side to move.
pub struct Zobrist {
    squares: [[u64; 2]; 64],
    side: u64,
}

impl Zobrist {
    /// Build the key set from a fixed seed.
    pub fn new() -> Self {
        let mut rng = SplitMix64::new(0x0F3A_55E1_0BAD_C0DE);
        let mut squares = [[0u64; 2]; 64];
        for square in squares.iter_mut() {
            square[0] = rng.next_u64();
            square[1] = rng.next_u64();
        }
        Zobrist {
            squares,
            side: rng.next_u64(),
        }
    }

    /// Hash of a position.
    #[inline]
    pub fn hash(&self, player: u64, opponent: u64, side: u8) -> u64 {
        let mut key = if side == 0 { 0 } else { self.side };
        let mut mine = player;
        while mine != 0 {
            let sq = mine.trailing_zeros() as usize;
            key ^= self.squares[sq][0];
            mine &= mine - 1;
        }
        let mut theirs = opponent;
        while theirs != 0 {
            let sq = theirs.trailing_zeros() as usize;
            key ^= self.squares[sq][1];
            theirs &= theirs - 1;
        }
        key
    }
}

impl Default for Zobrist {
    fn default() -> Self {
        Self::new()
    }
}

/// Small, fast, deterministic generator (Steele, Lea & Flood 2014).
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub const fn new(seed: u64) -> Self {
        SplitMix64 { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform integer in `0..bound`.
    pub fn below(&mut self, bound: u64) -> u64 {
        if bound == 0 {
            0
        } else {
            self.next_u64() % bound
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitboard::Position;

    #[test]
    fn hash_is_stable_and_side_aware() {
        let zobrist = Zobrist::new();
        let pos = Position::start();
        let a = zobrist.hash(pos.player, pos.opponent, pos.side);
        let b = zobrist.hash(pos.player, pos.opponent, pos.side);
        assert_eq!(a, b);
        assert_ne!(a, zobrist.hash(pos.player, pos.opponent, 1 - pos.side));
    }

    #[test]
    fn generator_is_deterministic() {
        let mut first = SplitMix64::new(42);
        let mut second = SplitMix64::new(42);
        for _ in 0..1000 {
            assert_eq!(first.next_u64(), second.next_u64());
        }
    }

    #[test]
    fn distinct_positions_usually_hash_differently() {
        let zobrist = Zobrist::new();
        let mut seen = std::collections::HashSet::new();
        let mut rng = SplitMix64::new(99);
        let mut pos = Position::start();
        for _ in 0..200 {
            let moves = pos.legal_moves();
            if moves == 0 {
                if pos.is_terminal() {
                    break;
                }
                pos = pos.pass();
                continue;
            }
            let mut list = Vec::new();
            let mut mask = moves;
            while mask != 0 {
                list.push(1u64 << mask.trailing_zeros());
                mask &= mask - 1;
            }
            let mv = list[(rng.next_u64() % list.len() as u64) as usize];
            pos = pos.play(mv).unwrap();
            assert!(
                seen.insert(zobrist.hash(pos.player, pos.opponent, pos.side)),
                "collision inside one game"
            );
        }
        assert!(seen.len() > 50, "not enough positions generated");
    }
}
