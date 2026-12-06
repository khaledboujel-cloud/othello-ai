"""Baseline players, used for matches and for testing the tooling.

Both baselines speak the same three commands as :class:`othello.engine.Engine`,
so the arena can pair them with each other or with the real engine without a
special case. They are deliberately simple: they exist to give a change in the
engine something honest to be measured against.
"""

from __future__ import annotations

import random

from othello.board import Board, square, square_name
from othello.engine import SearchInfo

#: Classic square values: corners are best, squares next to corners are traps.
SQUARE_VALUES = (
    100,
    -20,
    10,
    5,
    5,
    10,
    -20,
    100,
    -20,
    -50,
    -2,
    -2,
    -2,
    -2,
    -50,
    -20,
    10,
    -2,
    1,
    1,
    1,
    1,
    -2,
    10,
    5,
    -2,
    1,
    0,
    0,
    1,
    -2,
    5,
    5,
    -2,
    1,
    0,
    0,
    1,
    -2,
    5,
    10,
    -2,
    1,
    1,
    1,
    1,
    -2,
    10,
    -20,
    -50,
    -2,
    -2,
    -2,
    -2,
    -50,
    -20,
    100,
    -20,
    10,
    5,
    5,
    10,
    -20,
    100,
)


class _TrackingEngine:
    """Shared bookkeeping for the in-process baselines."""

    def __init__(self) -> None:
        self.board = Board()

    def new(self) -> None:
        self.board = Board()

    def play(self, move: str) -> None:
        if move == "pass":
            self.board = self.board.pass_turn()
        else:
            self.board = self.board.play(square(move))

    def _choose(self, moves: tuple[int, ...]) -> str:  # pragma: no cover - overridden
        raise NotImplementedError


class RandomEngine(_TrackingEngine):
    """Plays a uniformly random legal move."""

    def __init__(self, seed: int = 2024) -> None:
        super().__init__()
        self._rng = random.Random(seed)

    def _choose(self, moves: tuple[int, ...]) -> str:
        return square_name(self._rng.choice(sorted(moves)))

    def go(
        self,
        *,
        depth: int | None = None,
        movetime_ms: int | None = None,
        nodes: int | None = None,
    ) -> SearchInfo:
        moves = self.board.moves
        if not moves:
            return SearchInfo(move="pass")
        return SearchInfo(move=self._choose(moves), depth=1, nodes=len(moves))


class GreedyEngine(_TrackingEngine):
    """Plays the legal move with the highest static square value."""

    def _choose(self, moves: tuple[int, ...]) -> str:
        best = max(moves, key=lambda move: (SQUARE_VALUES[move.bit_length() - 1], move))
        return square_name(best)

    def go(
        self,
        *,
        depth: int | None = None,
        movetime_ms: int | None = None,
        nodes: int | None = None,
    ) -> SearchInfo:
        moves = self.board.moves
        if not moves:
            return SearchInfo(move="pass")
        name = self._choose(moves)
        return SearchInfo(move=name, score=0.0, depth=1, nodes=len(moves), pv=(name,))
