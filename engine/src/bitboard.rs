//! Board representation and Othello move generation.
//!
//! A position is stored as two 64-bit boards: the discs of the side to move and
//! the discs of the opponent. Keeping the side to move inside the representation
//! removes every "colour" branch from the hot loops, which is why every serious
//! Othello engine works this way.
//!
//! Squares are numbered `rank * 8 + file`, with rank 0 being rank 1 and file 0
//! being the a-file. Bit 0 is therefore `a1` and bit 63 is `h8`.
//!
//! Move generation uses ray shifts. For each of the eight directions the own
//! discs are shifted once, intersected with the enemy discs, then extended five
//! more times; the last shift lands on an empty square, which is a legal move.
//! Six extension steps are needed because an enemy run can contain at most six
//! discs on an eight-square line.

/// Side encoded as an index into the two boards.
pub const BLACK: usize = 0;
pub const WHITE: usize = 1;

/// Masks that stop a shift from wrapping around the board edge.
const NOT_A_FILE: u64 = 0xFEFE_FEFE_FEFE_FEFE;
const NOT_H_FILE: u64 = 0x7F7F_7F7F_7F7F_7F7F;

pub const FILE_NAMES: [char; 8] = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'];

/// Shift a set of squares one step in `dir`, discarding squares that would wrap.
///
/// Directions are numbered clockwise from east: 0=E, 1=W, 2=N, 3=S, 4=NE, 5=NW,
/// 6=SE, 7=SW.
#[inline(always)]
pub fn shift(x: u64, dir: usize) -> u64 {
    match dir {
        0 => (x << 1) & NOT_A_FILE,
        1 => (x >> 1) & NOT_H_FILE,
        2 => x << 8,
        3 => x >> 8,
        4 => (x << 9) & NOT_A_FILE,
        5 => (x << 7) & NOT_H_FILE,
        6 => (x >> 7) & NOT_A_FILE,
        7 => (x >> 9) & NOT_H_FILE,
        _ => 0,
    }
}

/// Every empty square on which `player` may legally play.
#[inline]
pub fn legal_moves(player: u64, opponent: u64) -> u64 {
    let empty = !(player | opponent);
    let mut moves = 0u64;
    for dir in 0..8 {
        let mut run = shift(player, dir) & opponent;
        // A run holds at most six discs, so the seed plus five extensions is
        // enough to walk the whole line.
        for _ in 0..5 {
            run |= shift(run, dir) & opponent;
        }
        moves |= shift(run, dir) & empty;
    }
    moves
}

/// The enemy discs that playing `mv` captures.
#[inline]
pub fn flips(player: u64, opponent: u64, mv: u64) -> u64 {
    let mut flips = 0u64;
    for dir in 0..8 {
        let mut captured = 0u64;
        let mut square = shift(mv, dir);
        while square != 0 && square & opponent != 0 {
            captured |= square;
            square = shift(square, dir);
        }
        // A bracketing own disc is required; otherwise nothing is captured.
        if captured != 0 && square & player != 0 {
            flips |= captured;
        }
    }
    flips
}

/// A position in the to-move-centric bitboard representation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Position {
    /// Discs of the side to move.
    pub player: u64,
    /// Discs of the opponent.
    pub opponent: u64,
    /// Colour of the side to move: [`BLACK`] or [`WHITE`], for display only.
    pub side: u8,
}

impl Default for Position {
    fn default() -> Self {
        Self::start()
    }
}

impl Position {
    /// The standard starting position, Black to move.
    pub const fn start() -> Self {
        // d4/e5 white, d5/e4 black.
        Position {
            player: (1u64 << 28) | (1u64 << 35),
            opponent: (1u64 << 27) | (1u64 << 36),
            side: BLACK as u8,
        }
    }

    /// Build a position from raw boards.
    ///
    /// # Panics
    /// Panics when the two boards overlap.
    pub fn from_boards(player: u64, opponent: u64, side: u8) -> Self {
        assert_eq!(player & opponent, 0, "boards overlap");
        Position {
            player,
            opponent,
            side,
        }
    }

    /// All legal moves for the side to move.
    #[inline]
    pub fn legal_moves(&self) -> u64 {
        legal_moves(self.player, self.opponent)
    }

    /// True when the side to move has at least one legal move.
    #[inline]
    pub fn has_moves(&self) -> bool {
        self.legal_moves() != 0
    }

    /// True when neither side can move, i.e. the game is over.
    #[inline]
    pub fn is_terminal(&self) -> bool {
        self.legal_moves() == 0 && legal_moves(self.opponent, self.player) == 0
    }

    /// True when the side to move has to pass.
    #[inline]
    pub fn must_pass(&self) -> bool {
        self.legal_moves() == 0 && legal_moves(self.opponent, self.player) != 0
    }

    /// Play `mv`, returning the resulting position with the turn swapped.
    ///
    /// Returns `None` when `mv` is not legal.
    pub fn play(&self, mv: u64) -> Option<Position> {
        if mv == 0 || mv & (mv.wrapping_sub(1)) != 0 {
            return None;
        }
        if mv & self.legal_moves() == 0 {
            return None;
        }
        let flips = flips(self.player, self.opponent, mv);
        Some(Position {
            player: self.opponent & !flips,
            opponent: self.player | mv | flips,
            side: 1 - self.side,
        })
    }

    /// Pass the turn; only meaningful when [`Position::must_pass`] holds.
    pub fn pass(&self) -> Position {
        Position {
            player: self.opponent,
            opponent: self.player,
            side: 1 - self.side,
        }
    }

    /// Number of empty squares.
    #[inline]
    pub fn empties(&self) -> u32 {
        (!(self.player | self.opponent)).count_ones()
    }

    /// Disc count of the side to move and of the opponent.
    #[inline]
    pub fn disc_counts(&self) -> (u32, u32) {
        (self.player.count_ones(), self.opponent.count_ones())
    }

    /// Final score from the perspective of the side to move, in discs.
    ///
    /// Empty squares are awarded to the winner, as in the official rules.
    #[inline]
    pub fn disc_diff(&self) -> i32 {
        let (mine, theirs) = self.disc_counts();
        let empty = self.empties();
        if mine > theirs {
            (mine + empty) as i32 - theirs as i32
        } else if theirs > mine {
            mine as i32 - (theirs + empty) as i32
        } else {
            0
        }
    }

    /// The board as 64 characters from `a1` to `h8`: `x` black, `o` white,
    /// `.` empty.
    pub fn to_board_string(&self) -> String {
        let (black, white) = if self.side as usize == BLACK {
            (self.player, self.opponent)
        } else {
            (self.opponent, self.player)
        };
        (0..64)
            .map(|sq| {
                let bit = 1u64 << sq;
                if black & bit != 0 {
                    'x'
                } else if white & bit != 0 {
                    'o'
                } else {
                    '.'
                }
            })
            .collect()
    }

    /// Parse the format produced by [`Position::to_board_string`].
    pub fn from_board_string(text: &str, black_to_move: bool) -> Result<Self, String> {
        let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        if chars.len() != 64 {
            return Err(format!("expected 64 squares, found {}", chars.len()));
        }
        let mut black = 0u64;
        let mut white = 0u64;
        for (sq, ch) in chars.iter().enumerate() {
            match ch {
                'x' | 'X' | '*' | 'b' | 'B' => black |= 1u64 << sq,
                'o' | 'O' | 'w' | 'W' => white |= 1u64 << sq,
                '.' | '-' => {}
                other => return Err(format!("unexpected square character {other:?}")),
            }
        }
        let side = if black_to_move {
            BLACK as u8
        } else {
            WHITE as u8
        };
        Ok(Position::from_boards(
            if black_to_move { black } else { white },
            if black_to_move { white } else { black },
            side,
        ))
    }

    /// Move sequence notation used by the protocol and the game records.
    pub fn square_name(mv: u64) -> String {
        let sq = mv.trailing_zeros() as usize;
        square_name(sq)
    }

    /// Parse a square name such as `d3` into a single-bit mask.
    pub fn parse_square(text: &str) -> Result<u64, String> {
        let bytes = text.as_bytes();
        if bytes.len() != 2 {
            return Err(format!("bad square {text:?}"));
        }
        let file = (bytes[0] as char).to_ascii_lowercase() as i32 - 'a' as i32;
        let rank = (bytes[1] as char) as i32 - '1' as i32;
        if !(0..8).contains(&file) || !(0..8).contains(&rank) {
            return Err(format!("bad square {text:?}"));
        }
        Ok(1u64 << (rank * 8 + file))
    }
}

/// Human-readable name of a square index.
pub fn square_name(sq: usize) -> String {
    format!("{}{}", FILE_NAMES[sq % 8], sq / 8 + 1)
}

/// Iterate over the squares of a bitboard, lowest index first.
pub fn squares(mut mask: u64) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        if mask == 0 {
            None
        } else {
            let sq = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            Some(sq)
        }
    })
}

/// Play up to `plies` random legal moves, passing when forced.
///
/// Used by benchmarks and property tests to reach realistic positions without
/// shipping any game database.
pub fn random_playout(
    mut pos: Position,
    plies: usize,
    rng: &mut crate::zobrist::SplitMix64,
) -> Position {
    for _ in 0..plies {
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
    pos
}

/// Count the leaf nodes of the game tree below `pos` to `depth` plies.
///
/// A pass costs one ply here. That is the convention behind the published
/// Othello perft table (4, 12, 56, 244, ... 3,005,288 at depth 9); the search
/// itself does not consume depth on a pass, because a pass is not a move.
pub fn perft(pos: &Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let moves = pos.legal_moves();
    if moves == 0 {
        if pos.is_terminal() {
            return 1;
        }
        return perft(&pos.pass(), depth - 1);
    }
    squares(moves)
        .map(|sq| {
            perft(
                &pos.play(1u64 << sq).expect("generated move is legal"),
                depth - 1,
            )
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play_sequence(moves: &[&str]) -> Position {
        let mut pos = Position::start();
        for mv in moves {
            let bit = Position::parse_square(mv).unwrap();
            pos = pos.play(bit).unwrap_or_else(|| panic!("illegal move {mv}"));
        }
        pos
    }

    #[test]
    fn start_position_has_four_moves() {
        let pos = Position::start();
        assert_eq!(pos.legal_moves().count_ones(), 4);
        for name in ["d3", "c4", "f5", "e6"] {
            let bit = Position::parse_square(name).unwrap();
            assert_ne!(pos.legal_moves() & bit, 0, "{name} should be legal");
        }
    }

    #[test]
    fn start_position_discs_are_correct() {
        let pos = Position::start();
        assert_eq!(pos.disc_counts(), (2, 2));
        assert_eq!(pos.empties(), 60);
        assert_eq!(pos.side as usize, BLACK);
    }

    #[test]
    fn playing_d3_flips_d4() {
        let pos = play_sequence(&["d3"]);
        // Black played d3 and captured d4: four black discs against two white.
        assert_eq!(pos.side as usize, WHITE);
        assert_eq!(pos.disc_counts(), (1, 4));
        let black_board = pos.opponent;
        assert_ne!(black_board & Position::parse_square("d3").unwrap(), 0);
        assert_ne!(black_board & Position::parse_square("d4").unwrap(), 0);
        assert_eq!(pos.player & Position::parse_square("d4").unwrap(), 0);
    }

    #[test]
    fn illegal_moves_are_rejected() {
        let pos = Position::start();
        let occupied = Position::parse_square("d4").unwrap();
        assert!(pos.play(occupied).is_none());
        let adjacent = Position::parse_square("c3").unwrap();
        assert!(pos.play(adjacent).is_none());
        assert!(pos.play(0).is_none());
        assert!(pos.play(occupied | adjacent).is_none());
    }

    #[test]
    fn board_string_round_trip() {
        let pos = play_sequence(&["d3", "c3", "b3"]);
        let text = pos.to_board_string();
        let parsed = Position::from_board_string(&text, pos.side as usize == BLACK).unwrap();
        assert_eq!(parsed, pos);
        assert_eq!(
            text.chars().filter(|c| *c == 'x').count(),
            5,
            "three black moves plus two discs"
        );
        assert_eq!(text.chars().filter(|c| *c == 'o').count(), 2);
        assert_eq!(text.chars().filter(|c| *c == '.').count(), 57);
    }

    #[test]
    fn full_board_is_terminal() {
        let pos = Position::from_boards(!1u64, 1u64, BLACK as u8);
        assert!(pos.is_terminal());
        assert!(!pos.must_pass());
        assert_eq!(pos.empties(), 0);
        assert_eq!(pos.disc_diff(), 62);
    }

    #[test]
    fn passes_are_detected_in_real_games() {
        // Passes happen when a player is blocked but the opponent is not. Scan
        // deterministic playouts until one shows up; the scenario is rare enough
        // that hand-built boards are harder to trust than real games.
        let mut rng = crate::zobrist::SplitMix64::new(4711);
        let mut passes = 0;
        for _ in 0..40 {
            let mut pos = Position::start();
            loop {
                if pos.is_terminal() {
                    break;
                }
                if pos.must_pass() {
                    assert_eq!(pos.legal_moves(), 0);
                    passes += 1;
                    pos = pos.pass();
                    continue;
                }
                let moves = pos.legal_moves();
                let mut list = Vec::new();
                let mut mask = moves;
                while mask != 0 {
                    list.push(1u64 << mask.trailing_zeros());
                    mask &= mask - 1;
                }
                let mv = list[(rng.next_u64() % list.len() as u64) as usize];
                pos = pos.play(mv).expect("move from the generated list");
            }
        }
        assert!(passes > 0, "no pass occurred in 40 random games");
    }

    #[test]
    fn square_names_round_trip() {
        for sq in 0..64 {
            let name = square_name(sq);
            assert_eq!(Position::parse_square(&name).unwrap(), 1u64 << sq);
        }
        assert!(Position::parse_square("i1").is_err());
        assert!(Position::parse_square("a9").is_err());
        assert!(Position::parse_square("a").is_err());
    }

    #[test]
    fn pass_swaps_the_boards() {
        let pos = Position::start();
        let passed = pos.pass();
        assert_eq!(passed.player, pos.opponent);
        assert_eq!(passed.opponent, pos.player);
        assert_eq!(passed.side, 1 - pos.side);
    }
}
