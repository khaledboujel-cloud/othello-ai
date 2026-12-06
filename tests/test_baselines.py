from __future__ import annotations

import pytest

from othello.baselines import GreedyEngine, RandomEngine
from othello.board import WHITE, Board, IllegalMoveError, square, square_name


def test_random_engine_returns_legal_moves() -> None:
    engine = RandomEngine(seed=3)
    for _ in range(10):
        moves = {square_name(move) for move in engine.board.moves}
        info = engine.go(depth=1)
        assert info.move in moves
        engine.play(info.move)


def test_random_engine_is_reproducible() -> None:
    first = [RandomEngine(seed=9).go(depth=1).move for _ in range(3)]
    second = [RandomEngine(seed=9).go(depth=1).move for _ in range(3)]
    assert first == second


def test_greedy_engine_prefers_the_corner() -> None:
    # Black can take a1 (capturing b2 through c3) or play the quiet f6.
    board = Board(
        black=square("c3") | square("d4"),
        white=square("b2") | square("e5"),
    )
    engine = GreedyEngine()
    engine.board = board

    info = engine.go(depth=1)

    assert "a1" in {square_name(move) for move in board.moves}
    assert info.move == "a1"
    assert info.pv == ("a1",)


def test_greedy_engine_tracks_the_board() -> None:
    engine = GreedyEngine()

    engine.play("d3")

    assert engine.board.score == (4, 1)
    assert engine.board.turn == WHITE

    engine.new()

    assert engine.board.score == (2, 2)


def test_pass_is_only_forwarded_when_legal() -> None:
    with pytest.raises(IllegalMoveError):
        GreedyEngine().play("pass")
