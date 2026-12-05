"""Bitboard representation of an Othello (Reversi) position.

Squares are addressed with the bit index ``row * 8 + col``, where row 0 is the
first rank (bottom of the board) and column 0 is the a-file. Bit 0 is therefore
a1 and bit 63 is h8.

Each player owns one 64-bit integer. That turns the rules of the game into a
few shifts and masks instead of a double loop over the board, which is what
makes a search deep enough to be interesting possible in pure Python.

This module only knows the rules: which moves are legal, which discs a move
captures, and when the game is over. Search and evaluation live elsewhere.
"""

from __future__ import annotations

from collections.abc import Iterator
from dataclasses import dataclass
from typing import Final

BOARD_SIZE: Final = 8
NUM_SQUARES: Final = BOARD_SIZE * BOARD_SIZE
FULL_BOARD: Final = (1 << NUM_SQUARES) - 1

FILE_A: Final = 0x0101010101010101
FILE_H: Final = 0x8080808080808080

BLACK: Final = 1
WHITE: Final = -1
EMPTY: Final = 0

#: Official starting position: black on d5 and e4, white on d4 and e5.
INITIAL_BLACK: Final = 0x0000000810000000
INITIAL_WHITE: Final = 0x0000001008000000

PLAYER_NAMES: Final = {BLACK: "black", WHITE: "white"}

FILES: Final = "abcdefgh"
RANKS: Final = "12345678"


class IllegalMoveError(ValueError):
    """Raised when a move cannot be played in the current position."""


def _north(bitboard: int) -> int:
    return (bitboard << 8) & FULL_BOARD


def _south(bitboard: int) -> int:
    return bitboard >> 8


def _east(bitboard: int) -> int:
    return (bitboard & ~FILE_H) << 1 & FULL_BOARD


def _west(bitboard: int) -> int:
    return (bitboard & ~FILE_A) >> 1


def _north_east(bitboard: int) -> int:
    return (bitboard & ~FILE_H) << 9 & FULL_BOARD


def _north_west(bitboard: int) -> int:
    return (bitboard & ~FILE_A) << 7 & FULL_BOARD


def _south_east(bitboard: int) -> int:
    return (bitboard & ~FILE_H) >> 7


def _south_west(bitboard: int) -> int:
    return (bitboard & ~FILE_A) >> 9


_SHIFTS: Final = (
    _north,
    _south,
    _east,
    _west,
    _north_east,
    _north_west,
    _south_east,
    _south_west,
)


def iter_bits(bitboard: int) -> Iterator[int]:
    """Yield each set bit of ``bitboard`` as its own single-bit mask."""
    remaining = bitboard
    while remaining:
        lowest = remaining & -remaining
        yield lowest
        remaining ^= lowest


def square(notation: str) -> int:
    """Return the single-bit mask of a square written like ``"d3"``."""
    if len(notation) != 2 or notation[0].lower() not in FILES or notation[1] not in RANKS:
        raise ValueError(f"invalid square notation: {notation!r}")
    col = ord(notation[0].lower()) - ord("a")
    row = int(notation[1]) - 1
    return 1 << (row * BOARD_SIZE + col)


def square_name(bit: int) -> str:
    """Return the algebraic name of a single-bit mask, e.g. ``"d3"``."""
    index = bit.bit_length() - 1
    return f"{FILES[index % BOARD_SIZE]}{index // BOARD_SIZE + 1}"


def legal_moves(player: int, opponent: int) -> int:
    """Return the mask of empty squares where ``player`` may play."""
    empty = FULL_BOARD & ~(player | opponent)
    moves = 0
    for shift in _SHIFTS:
        run = shift(player) & opponent
        # Follow the line of opponent discs until it breaks; every square
        # right after a run of them is a legal move.
        while run:
            moves |= shift(run) & empty
            run = shift(run) & opponent
    return moves


def captures(player: int, opponent: int, move: int) -> int:
    """Return the discs flipped by ``player`` when playing on ``move``.

    The result is zero when the move is not legal.
    """
    flipped = 0
    for shift in _SHIFTS:
        run = 0
        target = shift(move)
        while target & opponent:
            run |= target
            target = shift(target)
        if run and target & player:
            flipped |= run
    return flipped


@dataclass(frozen=True, slots=True)
class Board:
    """A complete Othello position: two disc masks and the side to move."""

    black: int = INITIAL_BLACK
    white: int = INITIAL_WHITE
    turn: int = BLACK

    def __post_init__(self) -> None:
        if self.black & self.white:
            raise ValueError("black and white discs overlap")
        if self.black & ~FULL_BOARD or self.white & ~FULL_BOARD:
            raise ValueError("disc masks must fit on the board")
        if self.turn not in (BLACK, WHITE):
            raise ValueError(f"invalid side to move: {self.turn!r}")

    @property
    def occupied(self) -> int:
        return self.black | self.white

    @property
    def empty(self) -> int:
        return FULL_BOARD & ~self.occupied

    @property
    def opponent_turn(self) -> int:
        return WHITE if self.turn == BLACK else BLACK

    @property
    def player_discs(self) -> int:
        return self.discs(self.turn)

    @property
    def opponent_discs(self) -> int:
        return self.discs(self.opponent_turn)

    @property
    def legal_moves(self) -> int:
        return legal_moves(self.player_discs, self.opponent_discs)

    @property
    def moves(self) -> tuple[int, ...]:
        """Legal moves as a tuple of single-bit masks, in ascending order."""
        return tuple(iter_bits(self.legal_moves))

    @property
    def is_full(self) -> bool:
        return self.occupied == FULL_BOARD

    @property
    def is_over(self) -> bool:
        """True when neither side can move; the position is then final."""
        if self.is_full:
            return True
        if legal_moves(self.player_discs, self.opponent_discs):
            return False
        return not legal_moves(self.opponent_discs, self.player_discs)

    @property
    def score(self) -> tuple[int, int]:
        """Disc count per player as ``(black, white)``."""
        return self.black.bit_count(), self.white.bit_count()

    @property
    def winner(self) -> int:
        """``BLACK``, ``WHITE`` or ``EMPTY`` for a draw."""
        black, white = self.score
        if black == white:
            return EMPTY
        return BLACK if black > white else WHITE

    def discs(self, player: int) -> int:
        if player == BLACK:
            return self.black
        if player == WHITE:
            return self.white
        raise ValueError(f"invalid player: {player!r}")

    def passes(self) -> bool:
        """True when the side to move has no move but the game goes on."""
        return not self.legal_moves and not self.is_over

    def flips(self, move: int) -> int:
        """Discs flipped by the side to move if it plays on ``move``."""
        return captures(self.player_discs, self.opponent_discs, move)

    def is_legal(self, move: int) -> bool:
        return bool(move & self.legal_moves)

    def play(self, move: int) -> Board:
        """Return the position after the side to move plays on ``move``."""
        if move <= 0 or move & (move - 1):
            raise IllegalMoveError(f"expected a single square, got {move:#x}")
        if not move & self.empty:
            raise IllegalMoveError(f"square {square_name(move)} is not empty")
        flipped = self.flips(move)
        if not flipped:
            raise IllegalMoveError(f"move {square_name(move)} flips no disc")

        mover_discs = self.player_discs | flipped | move
        other_discs = self.opponent_discs & ~flipped
        if self.turn == BLACK:
            return Board(black=mover_discs, white=other_discs, turn=WHITE)
        return Board(black=other_discs, white=mover_discs, turn=BLACK)

    def pass_turn(self) -> Board:
        """Return the same position with the other side to move."""
        if not self.passes():
            raise IllegalMoveError("passing is only legal when no move exists")
        return Board(black=self.black, white=self.white, turn=self.opponent_turn)

    def render(self) -> str:
        """ASCII diagram of the position, from rank 8 down to rank 1."""
        lines = ["  " + " ".join(FILES)]
        for row in range(BOARD_SIZE - 1, -1, -1):
            cells = []
            for col in range(BOARD_SIZE):
                bit = 1 << (row * BOARD_SIZE + col)
                if self.black & bit:
                    cells.append("B")
                elif self.white & bit:
                    cells.append("W")
                else:
                    cells.append(".")
            lines.append(f"{row + 1} " + " ".join(cells))
        return "\n".join(lines)

    def __str__(self) -> str:
        return self.render()
