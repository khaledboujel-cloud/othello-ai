from __future__ import annotations

import math

import pytest

from othello.arena import (
    Match,
    Opening,
    elo_confidence_interval,
    elo_difference,
    play_game,
    random_openings,
    significance,
    wilson_interval,
)
from othello.baselines import GreedyEngine
from othello.board import BLACK, EMPTY, WHITE, Board, square, square_name


def test_elo_of_an_even_match_is_zero() -> None:
    assert elo_difference(0.5) == pytest.approx(0.0)


def test_elo_of_75_percent_is_about_191() -> None:
    assert elo_difference(0.75) == pytest.approx(190.85, abs=0.01)
    assert elo_difference(0.25) == pytest.approx(-190.85, abs=0.01)


def test_elo_handles_extreme_scores() -> None:
    assert math.isinf(elo_difference(1.0))
    assert math.isinf(elo_difference(0.0))
    with pytest.raises(ValueError):
        elo_difference(1.5)


def test_wilson_interval_stays_inside_the_unit_range() -> None:
    low, high = wilson_interval(10, 10)

    assert 0.0 < low < high <= 1.0
    low, high = wilson_interval(0, 10)
    assert 0.0 <= low < high < 1.0


def test_wilson_interval_brackets_the_estimate() -> None:
    low, high = wilson_interval(50, 100)

    assert low < 0.5 < high
    assert high - low == pytest.approx(0.192, abs=0.005)


def test_elo_interval_narrows_with_more_games() -> None:
    small = elo_confidence_interval(0.62, 20)
    large = elo_confidence_interval(0.62, 400)
    estimate = elo_difference(0.62)

    assert small[0] < estimate < small[1]
    assert large[0] < estimate < large[1]
    assert small[1] - small[0] > large[1] - large[0] > 0


def test_even_score_interval_contains_zero() -> None:
    low, high = elo_confidence_interval(0.5, 20)

    assert low < 0 < high


def test_openings_are_legal_and_reproducible() -> None:
    first = random_openings(2, plies=6, seed=7)
    second = random_openings(2, plies=6, seed=7)

    assert first == second
    for opening in first:
        board = Board()
        for move in opening.moves:
            assert move in {square_name(m) for m in board.moves}
            board = board.play(square(move))


def test_opening_rejects_illegal_prefixes() -> None:
    with pytest.raises(ValueError):
        Opening(("d3", "d3"))


def test_single_game_finishes_with_a_consistent_record() -> None:
    record = play_game(
        GreedyEngine(),
        GreedyEngine(),
        Opening(("f5", "f6")),
        a_plays_black=True,
        depth=1,
    )

    assert record.moves[:2] == ["f5", "f6"]
    assert record.winner in (BLACK, WHITE, EMPTY)
    assert record.black == "a" and record.white == "b"
    assert record.nodes["a"] > 0 and record.nodes["b"] > 0

    board = Board()
    for move in record.moves:
        if move == "pass":
            board = board.pass_turn()
            continue
        assert move in {square_name(m) for m in board.moves}
        board = board.play(square(move))
    assert board.is_over


def test_match_swaps_colours_and_aggregates() -> None:
    match = Match(
        GreedyEngine(),
        GreedyEngine(),
        openings=[Opening(("f5", "f6"))],
        depth=1,
        swap_colours=True,
    )

    report = match.run()

    assert report.games == 2
    assert report.wins + report.losses + report.draws == 2
    assert report.records[0].black == "a"
    assert report.records[1].black == "b"
    assert 0.0 <= report.score <= 1.0
    assert report.elo is not None
    low, high = report.elo_interval
    assert low <= report.elo <= high


def test_identical_engines_score_evenly() -> None:
    report = Match(
        GreedyEngine(),
        GreedyEngine(),
        openings=[Opening(("f5", "f6")), Opening(("c4", "c3"))],
        depth=1,
    ).run()

    assert report.wins + report.losses + report.draws == report.games == 4
    assert report.score == pytest.approx(0.5)
    assert "inconclusive" in significance(report)


def test_match_requires_a_limit() -> None:
    with pytest.raises(ValueError):
        Match(GreedyEngine(), GreedyEngine()).run()
