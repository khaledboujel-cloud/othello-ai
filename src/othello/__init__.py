"""Python tooling and reference rules for the Othello engine.

``othello.board`` is an independent pure-Python implementation of the rules. It
is used as a legality oracle by the tests and by the arena, so a bug in the Rust
bitboards cannot hide behind the same code path. The engine itself lives in
``engine/`` and is driven through ``othello.engine``.
"""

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

__version__ = "0.2.0"
