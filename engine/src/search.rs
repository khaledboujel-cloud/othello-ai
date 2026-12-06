//! Search: iterative deepening, principal variation search, late move
//! reductions, transposition table and an exact endgame solver.
//!
//! Scores are centidiscs from the point of view of the side to move. Terminal
//! positions are scored `±(MATE + 100 * disc_difference)`, far above any
//! evaluation, so the search always prefers winning, then winning bigger, and
//! when losing prefers losing by fewer discs.
//!
//! The endgame solver is not a separate algorithm: once at most
//! [`Searcher::solver_empties`] squares are empty, the requested depth is raised
//! to the number of empty squares, which makes the tree finite. At that point
//! late move reductions are disabled, so the result is the exact minimax value
//! of the position.

use std::time::{Duration, Instant};

use crate::bitboard::{self, square_name, squares, Position};
use crate::eval::Evaluator;
use crate::tt::{TranspositionTable, EXACT, LOWER, UPPER};
use crate::zobrist::Zobrist;

/// Hard cap on the recursion depth, also the size of the killer table.
pub const MAX_PLY: usize = 72;

const INF: i32 = 30_000;
/// Base score of a won position; the disc margin is added on top.
pub const MATE: i32 = 10_000;

const CORNERS: u64 = 0x8100_0000_0000_0081;
const EDGES: u64 = 0xFF00_0000_0000_00FF | 0x0101_0101_0101_0101 | 0x8080_8080_8080_8080;

/// Budget for one search.
#[derive(Clone, Copy, Debug, Default)]
pub struct Limits {
    pub depth: Option<u32>,
    pub movetime_ms: Option<u64>,
    pub nodes: Option<u64>,
}

/// What a search produced.
#[derive(Clone, Debug, Default)]
pub struct SearchResult {
    pub best_move: Option<u64>,
    pub score: i32,
    pub depth: u32,
    pub nodes: u64,
    pub pv: Vec<u64>,
    pub elapsed_ms: u128,
    pub aborted: bool,
}

impl SearchResult {
    /// Nodes per second, rounded down.
    pub fn nps(&self) -> u64 {
        // Clamping at one millisecond keeps the division safe and avoids claiming
        // an infinite rate for a search that finished within the clock granularity.
        let millis = self.elapsed_ms.max(1);
        (self.nodes as u128 * 1000 / millis) as u64
    }

    /// Score in discs, as printed by the protocol. Solved positions report the
    /// final disc margin instead of the internal mate score.
    pub fn score_discs(&self) -> f32 {
        if self.score.abs() >= MATE {
            let margin = self.score - self.score.signum() * MATE;
            margin as f32 / 100.0
        } else {
            self.score as f32 / 100.0
        }
    }
}

/// Terminal score: win `MATE + margin`, loss `-MATE + margin`.
fn terminal_score(pos: &Position) -> i32 {
    let diff = pos.disc_diff();
    if diff > 0 {
        MATE + diff * 100
    } else if diff < 0 {
        -MATE + diff * 100
    } else {
        0
    }
}

/// Rough cost of an exact solve, in milliseconds, calibrated on this engine
/// (14 empty squares took about 220 ms on a 13th-gen i7).
///
/// The table doubles every square because the endgame branching factor is above
/// two in practice. Overshooting is harmless: the window is only narrowed when
/// the budget is clearly too small.
fn solve_estimate_ms(empties: u32) -> u64 {
    const TABLE: [u64; 25] = [
        0, 0, 0, 0, 0, 1, 2, 4, 8, 15, 30, 60, 120, 220, 400, 750, 1_400, 2_600, 5_000, 9_500,
        18_000, 35_000, 70_000, 140_000, 280_000,
    ];
    *TABLE.get(empties as usize).unwrap_or(&u64::MAX)
}

pub struct Searcher {
    pub tt: TranspositionTable,
    pub zobrist: Zobrist,
    pub eval: Evaluator,
    /// Maximum number of empty squares for the exact solver.
    pub solver_empties: u32,
    /// Effective solver window for the current search, narrowed when the clock
    /// cannot pay for a full solve.
    solve_limit: u32,
    /// Late move reductions; disabled by `--no-lmr` for A/B testing.
    pub use_lmr: bool,
    nodes: u64,
    node_limit: u64,
    deadline: Option<Instant>,
    aborted: bool,
    killers: [[u64; 2]; MAX_PLY],
    history: [i32; 64],
}

impl Searcher {
    pub fn new(megabytes: usize) -> Self {
        Searcher {
            tt: TranspositionTable::new(megabytes),
            zobrist: Zobrist::new(),
            eval: Evaluator::default(),
            solver_empties: 22,
            solve_limit: 22,
            use_lmr: true,
            nodes: 0,
            node_limit: u64::MAX,
            deadline: None,
            aborted: false,
            killers: [[0; 2]; MAX_PLY],
            history: [0; 64],
        }
    }

    /// Iterative deepening with a fixed budget, or one exact solve when the
    /// position is inside the endgame window.
    pub fn search(&mut self, pos: &Position, limits: Limits) -> SearchResult {
        let started = Instant::now();
        self.nodes = 0;
        self.aborted = false;
        self.node_limit = limits.nodes.unwrap_or(u64::MAX);
        self.deadline = limits
            .movetime_ms
            .map(|ms| started + Duration::from_millis(ms.max(1)));
        self.killers = [[0; 2]; MAX_PLY];
        self.history = [0; 64];
        self.tt.new_generation();

        self.solve_limit = self.solve_window(limits.movetime_ms);
        let mut result = SearchResult::default();
        let empties = pos.empties();
        if empties == 0 {
            result.score = terminal_score(pos);
            result.elapsed_ms = started.elapsed().as_millis();
            return result;
        }

        if empties <= self.solve_limit {
            // The tree is finite already: no iterative deepening, just solve it.
            let (score, best) = self.root(pos, empties as i32);
            result.score = score;
            result.depth = empties;
            result.best_move = (best != 0).then_some(best);
            result.aborted = self.aborted;
        } else {
            let max_depth = limits.depth.unwrap_or(64).clamp(1, MAX_PLY as u32);
            for depth in 1..=max_depth {
                let (score, best) = self.root(pos, depth as i32);
                if self.aborted {
                    result.aborted = true;
                    break;
                }
                result.score = score;
                result.depth = depth;
                result.best_move = (best != 0).then_some(best);
                if score.abs() >= MATE - 200 {
                    // The position is solved: deeper iterations cannot change it.
                    break;
                }
                if self
                    .deadline
                    .is_some_and(|deadline| Instant::now() >= deadline)
                {
                    break;
                }
            }
        }

        if result.best_move.is_none() && pos.legal_moves() != 0 {
            // The clock ran out before a move was completed: a legal move beats
            // pretending the side has to pass.
            result.best_move = squares(pos.legal_moves())
                .next()
                .map(|square| 1u64 << square);
            result.aborted = true;
        }
        result.nodes = self.nodes;
        result.elapsed_ms = started.elapsed().as_millis();
        result.pv = self.principal_variation(pos, 24);
        result
    }

    /// Narrow the solver window to what the clock can pay for.
    ///
    /// Exact solving grows roughly by a factor of two per empty square, so a
    /// 20-empty solve does not belong in a 50 ms move. Depth-limited searches
    /// use the evaluation instead and the solver stays a tool for positions
    /// that are actually affordable.
    fn solve_window(&self, movetime_ms: Option<u64>) -> u32 {
        let Some(budget) = movetime_ms else {
            return self.solver_empties;
        };
        let mut window = 0;
        for empties in 0..=self.solver_empties {
            if solve_estimate_ms(empties) <= budget {
                window = empties;
            }
        }
        window.min(self.solver_empties)
    }

    /// Root node. Keeps the best move of the completed iteration.
    fn root(&mut self, pos: &Position, depth: i32) -> (i32, u64) {
        let moves = pos.legal_moves();
        if moves == 0 {
            if pos.is_terminal() {
                return (terminal_score(pos), 0);
            }
            let score = -self.negamax(&pos.pass(), depth, -INF, INF, 1);
            return (score, 0);
        }

        let key = self.zobrist.hash(pos.player, pos.opponent, pos.side);
        let tt_move = self.tt.best_move(key);
        let ordered = self.order_moves(pos, moves, tt_move, 1);
        let mut alpha = -INF;
        let beta = INF;
        let mut best_score = -INF;
        let mut best_move = 0u64;

        for (index, mv) in ordered.into_iter().enumerate() {
            let child = pos.play(mv).expect("ordered move is legal");
            let score = if index == 0 {
                -self.negamax(&child, depth - 1, -beta, -alpha, 2)
            } else {
                let mut score = -self.negamax(&child, depth - 1, -alpha - 1, -alpha, 2);
                if score > alpha && score < beta {
                    score = -self.negamax(&child, depth - 1, -beta, -alpha, 2);
                }
                score
            };
            if self.aborted {
                // A move searched before the clock ran out is still better than
                // reporting no move at all.
                return (best_score, best_move);
            }
            if score > best_score {
                best_score = score;
                best_move = mv;
                if score > alpha {
                    alpha = score;
                }
            }
        }
        self.tt.store(key, depth, best_score, EXACT, best_move);
        (best_score, best_move)
    }

    fn negamax(
        &mut self,
        pos: &Position,
        depth: i32,
        mut alpha: i32,
        beta: i32,
        ply: usize,
    ) -> i32 {
        self.nodes += 1;
        if self.should_stop() {
            return 0;
        }
        if ply >= MAX_PLY - 1 {
            return self.eval.evaluate(pos);
        }

        let moves = pos.legal_moves();
        if moves == 0 {
            if pos.is_terminal() {
                return terminal_score(pos);
            }
            return -self.negamax(&pos.pass(), depth, -beta, -alpha, ply + 1);
        }

        let empties = pos.empties() as i32;
        let solving = empties <= self.solve_limit as i32;
        let depth = if solving { depth.max(empties) } else { depth };
        if depth <= 0 {
            return self.eval.evaluate(pos);
        }

        let key = self.zobrist.hash(pos.player, pos.opponent, pos.side);
        let probe = self.tt.probe(key, depth, alpha, beta);
        if let Some(score) = probe.score {
            return score;
        }

        let ordered = self.order_moves(pos, moves, probe.mv, ply);
        let mut best_score = -INF;
        let mut best_move = 0u64;
        let original_alpha = alpha;

        for (index, mv) in ordered.into_iter().enumerate() {
            let child = pos.play(mv).expect("ordered move is legal");
            let mut score;
            if index == 0 {
                score = -self.negamax(&child, depth - 1, -beta, -alpha, ply + 1);
            } else {
                let mut reduction = 0;
                if self.use_lmr && !solving && depth >= 3 && index >= 4 && mv & EDGES == 0 {
                    reduction = if index >= 10 { 2 } else { 1 };
                }
                score = -self.negamax(&child, depth - 1 - reduction, -alpha - 1, -alpha, ply + 1);
                if score > alpha && reduction > 0 {
                    score = -self.negamax(&child, depth - 1, -alpha - 1, -alpha, ply + 1);
                }
                if score > alpha && score < beta {
                    score = -self.negamax(&child, depth - 1, -beta, -alpha, ply + 1);
                }
            }
            if self.aborted {
                return 0;
            }

            if score > best_score {
                best_score = score;
                best_move = mv;
            }
            if score > alpha {
                alpha = score;
            }
            if alpha >= beta {
                let square = mv.trailing_zeros() as usize;
                if self.killers[ply][0] != mv {
                    self.killers[ply][1] = self.killers[ply][0];
                    self.killers[ply][0] = mv;
                }
                self.history[square] = self.history[square].saturating_add(depth * depth);
                self.tt.store(key, depth, alpha, LOWER, mv);
                return alpha;
            }
        }

        let flag = if alpha > original_alpha { EXACT } else { UPPER };
        self.tt.store(key, depth, best_score, flag, best_move);
        best_score
    }

    /// Order moves by transposition move, corners, history, killers and the
    /// opponent's mobility after the move.
    fn order_moves(
        &self,
        pos: &Position,
        moves: u64,
        tt_move: Option<u64>,
        ply: usize,
    ) -> Vec<u64> {
        let mut scored: Vec<(i32, u64)> = Vec::with_capacity(moves.count_ones() as usize);
        for square in squares(moves) {
            let mv = 1u64 << square;
            let score = if Some(mv) == tt_move {
                1 << 28
            } else if mv & CORNERS != 0 {
                1 << 20
            } else {
                let child = pos.play(mv).expect("generated move is legal");
                let opponent_moves =
                    bitboard::legal_moves(child.player, child.opponent).count_ones() as i32;
                let mut score = self.history[square] + (40 - opponent_moves) * 300;
                if mv & EDGES != 0 {
                    score += 400;
                }
                if self.killers[ply.min(MAX_PLY - 1)][0] == mv {
                    score += 100_000;
                } else if self.killers[ply.min(MAX_PLY - 1)][1] == mv {
                    score += 80_000;
                }
                score
            };
            scored.push((score, mv));
        }
        scored.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        scored.into_iter().map(|(_, mv)| mv).collect()
    }

    #[inline]
    fn should_stop(&mut self) -> bool {
        if self.aborted {
            return true;
        }
        if self.nodes >= self.node_limit {
            self.aborted = true;
            return true;
        }
        if self.nodes & 1023 == 0 {
            if let Some(deadline) = self.deadline {
                if Instant::now() >= deadline {
                    self.aborted = true;
                    return true;
                }
            }
        }
        false
    }

    /// Rebuild the principal variation by following transposition moves.
    pub fn principal_variation(&self, pos: &Position, max_len: usize) -> Vec<u64> {
        let mut pv = Vec::new();
        let mut current = *pos;
        for _ in 0..max_len {
            let key = self
                .zobrist
                .hash(current.player, current.opponent, current.side);
            let Some(mv) = self.tt.best_move(key) else {
                return pv;
            };
            if current.legal_moves() & mv == 0 {
                return pv;
            }
            pv.push(mv);
            current = current.play(mv).expect("legal by construction");
        }
        pv
    }

    /// Text form of a variation, e.g. `f5 d6 c3`.
    pub fn format_pv(pv: &[u64]) -> String {
        pv.iter()
            .map(|mv| square_name(mv.trailing_zeros() as usize))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(moves: &[&str]) -> Position {
        let mut pos = Position::start();
        for mv in moves {
            pos = pos.play(Position::parse_square(mv).unwrap()).unwrap();
        }
        pos
    }

    /// Independent brute-force solver, used to check the alpha-beta solver.
    fn brute_force(pos: &Position) -> i32 {
        let moves = pos.legal_moves();
        if moves == 0 {
            if pos.is_terminal() {
                return terminal_score(pos);
            }
            return -brute_force(&pos.pass());
        }
        squares(moves)
            .map(|sq| -brute_force(&pos.play(1u64 << sq).unwrap()))
            .max()
            .unwrap()
    }

    #[test]
    fn terminal_scores_are_ordered_by_margin() {
        // A final position with 64 black discs.
        let pos = Position::from_boards(u64::MAX, 0, 0);
        assert_eq!(terminal_score(&pos), MATE + 6400);
        assert!(pos.is_terminal());
    }

    #[test]
    fn search_finds_a_legal_move_at_shallow_depth() {
        let mut searcher = Searcher::new(4);
        let pos = Position::start();
        let result = searcher.search(
            &pos,
            Limits {
                depth: Some(4),
                ..Default::default()
            },
        );
        let mv = result.best_move.expect("a move must be returned");
        assert_ne!(pos.legal_moves() & mv, 0);
        assert_eq!(result.depth, 4);
        assert!(result.nodes > 0);
        assert!(!result.pv.is_empty());
    }

    #[test]
    fn search_is_deterministic() {
        let mut searcher = Searcher::new(8);
        let pos = play(&["d3", "c3", "b3"]);
        let first = searcher.search(
            &pos,
            Limits {
                depth: Some(6),
                ..Default::default()
            },
        );
        let second = searcher.search(
            &pos,
            Limits {
                depth: Some(6),
                ..Default::default()
            },
        );
        assert_eq!(first.best_move, second.best_move);
        assert_eq!(first.score, second.score);
    }

    /// Deterministic random playout that stops near `empties`. Returns `None`
    /// when the game ends before reaching that number of empty squares.
    fn playout_until(empties: u32, seed: u64) -> Option<Position> {
        let mut rng = crate::zobrist::SplitMix64::new(seed);
        let mut pos = Position::start();
        loop {
            if pos.empties() <= empties {
                return if pos.legal_moves() == 0 {
                    None
                } else {
                    Some(pos)
                };
            }
            let moves = pos.legal_moves();
            if moves == 0 {
                if pos.is_terminal() {
                    return None;
                }
                pos = pos.pass();
                continue;
            }
            let list: Vec<u64> = squares(moves).map(|sq| 1u64 << sq).collect();
            let pick = list[((rng.next_u64() >> 1) % list.len() as u64) as usize];
            pos = pos.play(pick).expect("move from the list is legal");
        }
    }

    #[test]
    fn solver_matches_brute_force_on_small_endgames() {
        let mut checked = 0;
        for seed in 0..12u64 {
            let Some(pos) = playout_until(6, 1000 + seed) else {
                continue;
            };
            let mut searcher = Searcher::new(4);
            searcher.solver_empties = 30;
            let result = searcher.search(
                &pos,
                Limits {
                    depth: Some(1),
                    ..Default::default()
                },
            );
            let value = brute_force(&pos);
            assert_eq!(
                result.score,
                value,
                "wrong value for {}",
                pos.to_board_string()
            );
            // Ties are allowed: what matters is that the chosen move reaches the
            // optimal value, not that it is the first optimal move.
            let chosen = result.best_move.expect("a move must be returned");
            let chosen_value = -brute_force(&pos.play(chosen).expect("legal move"));
            assert_eq!(chosen_value, value, "chosen move is not optimal");
            checked += 1;
        }
        assert!(checked >= 6, "only {checked} positions reached the solver");
    }

    #[test]
    fn tight_clock_still_returns_a_legal_move() {
        // About twenty empty squares: far too many to solve in a millisecond.
        let Some(pos) = playout_until(20, 909) else {
            return;
        };
        let mut searcher = Searcher::new(4);
        let result = searcher.search(
            &pos,
            Limits {
                movetime_ms: Some(1),
                ..Default::default()
            },
        );
        let mv = result.best_move.expect("a legal move must be returned");
        assert_ne!(pos.legal_moves() & mv, 0);
        assert!(result.aborted);
    }

    #[test]
    fn solve_window_shrinks_with_a_small_budget() {
        let searcher = Searcher::new(1);
        assert_eq!(searcher.solve_window(None), 22);
        assert!(searcher.solve_window(Some(0)) <= 4);
        assert!(searcher.solve_window(Some(50)) <= 12);
        assert!(searcher.solve_window(Some(500)) > searcher.solve_window(Some(50)));
    }

    #[test]
    fn solve_estimates_are_monotone() {
        let mut previous = 0;
        for empties in 0..=24 {
            let estimate = solve_estimate_ms(empties);
            assert!(estimate >= previous, "estimate decreased at {empties}");
            previous = estimate;
        }
    }

    #[test]
    fn solved_score_is_reported_as_a_win_or_a_loss() {
        let mut rng = crate::zobrist::SplitMix64::new(7);
        let mut decided = 0;
        for _ in 0..20 {
            let Some(pos) = playout_until(4, rng.next_u64()) else {
                continue;
            };
            let value = brute_force(&pos);
            if value == 0 {
                continue;
            }
            let mut searcher = Searcher::new(2);
            searcher.solver_empties = 30;
            let result = searcher.search(
                &pos,
                Limits {
                    depth: Some(1),
                    ..Default::default()
                },
            );
            assert_eq!(result.score, value);
            assert!(
                result.score.abs() >= MATE,
                "solved score must be a mate score"
            );
            decided += 1;
        }
        assert!(decided > 0, "no decided endgame was generated");
    }
}
