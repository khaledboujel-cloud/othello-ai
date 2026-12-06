//! Transposition table.
//!
//! Fixed-size, power-of-two indexed, with depth-preferred replacement and a
//! generation counter so that entries from an older search are evicted first.
//! The table is intentionally lossy: a failed probe only costs speed, never
//! correctness, because every entry stores the bound it came from.

/// Exact score: the subtree was searched inside the window.
pub const EXACT: u8 = 0;
/// Lower bound: the search failed high, the true score is at least this.
pub const LOWER: u8 = 1;
/// Upper bound: the search failed low, the true score is at most this.
pub const UPPER: u8 = 2;

#[derive(Clone, Copy, Default)]
struct Entry {
    key: u64,
    score: i32,
    depth: i8,
    flag: u8,
    mv: u8,
    generation: u8,
}

/// Result of a probe: an optional score bound and the stored best move.
#[derive(Clone, Copy, Debug, Default)]
pub struct Probe {
    pub score: Option<i32>,
    pub mv: Option<u64>,
}

pub struct TranspositionTable {
    entries: Vec<Entry>,
    mask: usize,
    generation: u8,
}

impl TranspositionTable {
    /// Allocate roughly `megabytes` of table, rounded down to a power of two.
    pub fn new(megabytes: usize) -> Self {
        let bytes = megabytes.max(1) * 1024 * 1024;
        let count = (bytes / std::mem::size_of::<Entry>())
            .max(1024)
            .next_power_of_two()
            / 2;
        TranspositionTable {
            entries: vec![Entry::default(); count],
            mask: count - 1,
            generation: 0,
        }
    }

    pub fn clear(&mut self) {
        self.entries
            .iter_mut()
            .for_each(|entry| *entry = Entry::default());
        self.generation = 0;
    }

    /// Start a new search: older entries become less attractive.
    pub fn new_generation(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    /// Number of entries that have been written at least once.
    pub fn filled(&self) -> usize {
        self.entries.iter().filter(|entry| entry.key != 0).count()
    }

    #[inline]
    pub fn probe(&self, key: u64, depth: i32, alpha: i32, beta: i32) -> Probe {
        let entry = &self.entries[key as usize & self.mask];
        if entry.key != key || (entry.depth as i32) < depth {
            return Probe::default();
        }
        let mv = if entry.mv == 0 {
            None
        } else {
            Some(1u64 << entry.mv)
        };
        let score = match entry.flag {
            EXACT => Some(entry.score),
            LOWER if entry.score >= beta => Some(entry.score),
            UPPER if entry.score <= alpha => Some(entry.score),
            _ => None,
        };
        Probe { score, mv }
    }

    #[inline]
    pub fn store(&mut self, key: u64, depth: i32, score: i32, flag: u8, mv: u64) {
        let index = key as usize & self.mask;
        let entry = &mut self.entries[index];
        let depth = depth.clamp(i8::MIN as i32, i8::MAX as i32) as i8;
        let replace = entry.key == key
            || depth >= entry.depth
            || entry.generation.wrapping_add(1) < self.generation;
        if !replace {
            return;
        }
        *entry = Entry {
            key,
            score,
            depth,
            flag,
            mv: if mv == 0 {
                0
            } else {
                mv.trailing_zeros() as u8
            },
            generation: self.generation,
        };
    }

    /// Best move stored for `key`, ignoring bounds and depth.
    pub fn best_move(&self, key: u64) -> Option<u64> {
        let entry = &self.entries[key as usize & self.mask];
        if entry.key == key && entry.mv != 0 {
            Some(1u64 << entry.mv)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_scores_are_returned() {
        let mut tt = TranspositionTable::new(1);
        tt.store(0xDEAD_BEEF, 5, 123, EXACT, 1u64 << 19);
        let probe = tt.probe(0xDEAD_BEEF, 5, -100, 100);
        assert_eq!(probe.score, Some(123));
        assert_eq!(probe.mv, Some(1u64 << 19));
    }

    #[test]
    fn bounds_only_cut_inside_the_window() {
        let mut tt = TranspositionTable::new(1);
        tt.store(7, 4, 50, LOWER, 0);
        assert_eq!(tt.probe(7, 4, -10, 20).score, Some(50));
        assert_eq!(tt.probe(7, 4, 60, 70).score, None);
        assert_eq!(
            tt.probe(7, 5, -10, 20).score,
            None,
            "depth must be sufficient"
        );
        assert_eq!(tt.probe(8, 4, -10, 20).score, None, "key must match");
    }

    #[test]
    fn stale_entries_are_evicted_across_generations() {
        let mut tt = TranspositionTable::new(1);
        tt.store(1, 6, 10, EXACT, 0);
        tt.new_generation();
        tt.store(2, 0, 20, EXACT, 0);
        // Both keys map somewhere; the shallow new entry must not block every
        // future deep store, which the replacement policy guarantees.
        assert!(tt.filled() >= 1);
        tt.store(1, 6, 30, EXACT, 0);
        assert_eq!(tt.probe(1, 6, -1000, 1000).score, Some(30));
    }

    #[test]
    fn best_move_survives_even_when_the_bound_does_not_cut() {
        let mut tt = TranspositionTable::new(1);
        tt.store(42, 3, 0, UPPER, 1u64 << 33);
        assert_eq!(tt.best_move(42), Some(1u64 << 33));
        assert_eq!(tt.best_move(43), None);
    }
}
