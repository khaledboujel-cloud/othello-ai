//! Handcrafted evaluation, version 1.
//!
//! Every score is in centidiscs: +100 means "one disc ahead at the end of the
//! game". The evaluator is a plain weighted sum of named features, so a pattern
//! or NNUE model can replace it behind the same interface, and so that tuned
//! weights can be loaded from a text file.
//!
//! Features: mobility, potential mobility, corners, edge stability, frontier
//! discs, positional table and disc difference. The disc-difference weight grows
//! as the board fills, because territory matters more late.
//!
//! Every feature is zero-sum: `evaluate(swap(pos)) == -evaluate(pos)`. That has
//! to hold for negamax, which uses `-evaluate(child)` and would otherwise count
//! a tempo bonus twice. Parity is therefore not an evaluation term here; it is
//! handled exactly by the endgame solver.

use crate::bitboard::{shift, squares, Position};

/// A set of scalar feature weights.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Weights {
    pub mobility: i32,
    pub potential: i32,
    pub corners: i32,
    pub stability: i32,
    pub frontier: i32,
    pub edge: i32,
    pub disc_base: i32,
    pub disc_scale: i32,
}

impl Default for Weights {
    fn default() -> Self {
        Weights {
            mobility: 45,
            potential: 12,
            corners: 300,
            stability: 40,
            frontier: -25,
            edge: 15,
            disc_base: 8,
            disc_scale: 2,
        }
    }
}

impl Weights {
    /// Apply `name = value` pairs, rejecting unknown names so that a typo in a
    /// tuned file never silently falls back to a default.
    pub fn from_pairs<'a, I>(pairs: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = (&'a str, i32)>,
    {
        let mut weights = Weights::default();
        for (name, value) in pairs {
            match name {
                "mobility" => weights.mobility = value,
                "potential" => weights.potential = value,
                "corners" => weights.corners = value,
                "stability" => weights.stability = value,
                "frontier" => weights.frontier = value,
                "edge" => weights.edge = value,
                "disc_base" => weights.disc_base = value,
                "disc_scale" => weights.disc_scale = value,
                other => return Err(format!("unknown weight {other:?}")),
            }
        }
        Ok(weights)
    }

    /// Parse a whitespace-separated `name value` file, ignoring `#` comments.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut pairs = Vec::new();
        for (line_no, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let mut fields = line.split_whitespace();
            let name = fields.next().unwrap_or_default();
            let value = fields
                .next()
                .ok_or_else(|| format!("line {}: missing value for {name}", line_no + 1))?;
            let value: i32 = value
                .parse()
                .map_err(|_| format!("line {}: {value:?} is not an integer", line_no + 1))?;
            pairs.push((name, value));
        }
        Weights::from_pairs(pairs)
    }

    /// Load a weight file from disk.
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        Weights::parse(&text)
    }
}

/// Static square values: corners are gold, the diagonal neighbours of corners
/// are traps, the X-squares are worst.
#[rustfmt::skip]
const TABLE: [i32; 64] = [
     300, -120,   20,    5,    5,   20, -120,  300,
    -120, -160,  -10,   -5,   -5,  -10, -160, -120,
      20,  -10,    5,    2,    2,    5,  -10,   20,
       5,   -5,    2,    0,    0,    2,   -5,    5,
       5,   -5,    2,    0,    0,    2,   -5,    5,
      20,  -10,    5,    2,    2,    5,  -10,   20,
    -120, -160,  -10,   -5,   -5,  -10, -160, -120,
     300, -120,   20,    5,    5,   20, -120,  300,
];

const CORNERS: u64 = 0x8100_0000_0000_0081;
const EDGE_MASK: u64 = 0xFF00_0000_0000_00FF | 0x0101_0101_0101_0101 | 0x8080_8080_8080_8080;

/// Corners and the two edge directions that run from each corner.
const CORNER_RAYS: [(u64, usize, usize); 4] = [
    (1u64 << 0, 0, 2),  // a1: east, north
    (1u64 << 7, 1, 2),  // h1: west, north
    (1u64 << 56, 0, 3), // a8: east, south
    (1u64 << 63, 1, 3), // h8: west, south
];

/// Evaluation of `pos` from the point of view of the side to move.
#[derive(Default)]
pub struct Evaluator {
    pub weights: Weights,
}

impl Evaluator {
    pub fn new(weights: Weights) -> Self {
        Evaluator { weights }
    }

    /// Score the position in centidiscs.
    pub fn evaluate(&self, pos: &Position) -> i32 {
        let mine = pos.player;
        let theirs = pos.opponent;
        let w = &self.weights;

        let mobility = count(pos.legal_moves()) as i32
            - count(crate::bitboard::legal_moves(theirs, mine)) as i32;
        let potential = potential_mobility(mine, theirs) - potential_mobility(theirs, mine);
        let corners = (mine & CORNERS).count_ones() as i32 - (theirs & CORNERS).count_ones() as i32;
        let stability = stable_edges(mine) - stable_edges(theirs);
        let frontier = frontier_discs(mine, theirs) - frontier_discs(theirs, mine);
        let edge =
            (mine & EDGE_MASK).count_ones() as i32 - (theirs & EDGE_MASK).count_ones() as i32;
        let disc_diff = count(mine) as i32 - count(theirs) as i32;
        let disc_weight = w.disc_base + w.disc_scale * (60 - pos.empties() as i32).max(0);

        let table: i32 = squares(mine).map(|sq| TABLE[sq]).sum::<i32>()
            - squares(theirs).map(|sq| TABLE[sq]).sum::<i32>();

        let score = w.mobility * mobility
            + w.potential * potential
            + w.corners * corners
            + w.stability * stability
            + w.frontier * frontier
            + w.edge * edge
            + disc_weight * disc_diff
            + table;

        score.clamp(-9_000, 9_000)
    }
}

#[inline]
fn count(mask: u64) -> u32 {
    mask.count_ones()
}

/// Squares sharing an edge or a corner with `mask`.
#[inline]
fn neighbours(mask: u64) -> u64 {
    let mut neighbours = 0u64;
    for dir in 0..8 {
        neighbours |= shift(mask, dir);
    }
    neighbours
}

/// Empty squares adjacent to `target` discs: a cheap proxy for future mobility.
#[inline]
fn potential_mobility(mine: u64, target: u64) -> i32 {
    count(neighbours(target) & !(mine | target)) as i32
}

/// Discs of `own` touching an empty square. They can still be flipped later, so
/// a large frontier is a weakness.
#[inline]
fn frontier_discs(own: u64, opposite: u64) -> i32 {
    count(own & neighbours(!(own | opposite))) as i32
}

/// Lower bound on stable discs: runs of `own` starting at a corner and running
/// along an edge can never be flipped. Interior stability is not counted.
pub fn stable_edges(own: u64) -> i32 {
    let mut stable = 0i32;
    for (corner, dir_a, dir_b) in CORNER_RAYS {
        if own & corner == 0 {
            continue;
        }
        stable += 1;
        for dir in [dir_a, dir_b] {
            let mut current = corner;
            for _ in 0..7 {
                let next = shift(current, dir);
                if next & EDGE_MASK & own == 0 {
                    break;
                }
                stable += 1;
                current = next;
            }
        }
    }
    stable
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic random playout used to obtain realistic positions.
    fn playout(plies: usize, seed: u64) -> Position {
        let mut rng = crate::zobrist::SplitMix64::new(seed);
        let mut pos = Position::start();
        for _ in 0..plies {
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
            pos = pos.play(mv).expect("move from the generated list");
        }
        pos
    }

    #[test]
    fn start_position_is_symmetric() {
        let evaluator = Evaluator::default();
        let pos = Position::start();
        let score = evaluator.evaluate(&pos);
        assert!(
            score.abs() <= 50,
            "start eval should be near zero, got {score}"
        );
    }

    #[test]
    fn taking_a_corner_is_rewarded() {
        let evaluator = Evaluator::default();
        // Same discs, only the a1 corner changes hands.
        let without_corner = Position::from_boards(1u64 << 9, 1u64 << 14, 0);
        let with_corner = Position::from_boards((1u64 << 9) | 1, 1u64 << 14, 0);
        assert!(evaluator.evaluate(&with_corner) > evaluator.evaluate(&without_corner) + 250);
    }

    #[test]
    fn evaluation_is_antisymmetric() {
        let evaluator = Evaluator::default();
        for seed in 0..8 {
            let pos = playout(24, 300 + seed);
            let mirrored = Position::from_boards(pos.opponent, pos.player, 1 - pos.side);
            assert_eq!(evaluator.evaluate(&pos), -evaluator.evaluate(&mirrored));
        }
    }

    #[test]
    fn stability_counts_only_corner_runs() {
        // Corner plus two discs along the first rank, plus one disc of the
        // opponent elsewhere.
        let own = 1u64 | 2u64 | 4u64 | (1u64 << 27);
        let opposite = 1u64 << 40;
        assert_eq!(stable_edges(own), 3);
        assert_eq!(stable_edges(opposite), 0);
        // A disc merely touching a corner is not stable.
        assert_eq!(stable_edges(1u64 << 9), 0);
    }

    #[test]
    fn weights_round_trip_through_text() {
        let text = "# tuned weights\nmobility 60\ncorners 400\n";
        let weights = Weights::parse(text).unwrap();
        assert_eq!(weights.mobility, 60);
        assert_eq!(weights.corners, 400);
        assert_eq!(weights.stability, Weights::default().stability);
    }

    #[test]
    fn weights_reject_unknown_names_and_bad_values() {
        assert!(Weights::parse("mobilty 10\n").is_err());
        assert!(Weights::parse("mobility ten\n").is_err());
        assert!(Weights::parse("mobility\n").is_err());
    }
}
