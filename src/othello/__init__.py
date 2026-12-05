"""Othello: a bitboard engine and a search-based AI player."""

from othello.board import (
    BLACK,
    INITIAL_BLACK,
    INITIAL_WHITE,
    WHITE,
    Board,
    IllegalMoveError,
    captures,
    iter_bits,
    legal_moves,
    square,
    square_name,
)

__all__ = [
    "BLACK",
    "INITIAL_BLACK",
    "INITIAL_WHITE",
    "WHITE",
    "Board",
    "IllegalMoveError",
    "captures",
    "iter_bits",
    "legal_moves",
    "square",
    "square_name",
]

__version__ = "0.1.0"
