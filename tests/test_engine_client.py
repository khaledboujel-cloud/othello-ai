"""Tests for the engine protocol client.

The parsing helpers run everywhere. The integration tests need a built engine
and are skipped with a clear message when `cargo build --release` has not been
run yet.
"""

from __future__ import annotations

import pytest

from othello.engine import Engine, EngineError, find_engine, parse_search_info


@pytest.fixture(scope="module")
def engine() -> Engine:
    try:
        find_engine()
    except FileNotFoundError as err:
        pytest.skip(str(err))
    client = Engine()
    yield client
    client.close()


def test_parse_search_info_with_bounds() -> None:
    info = parse_search_info("bestmove d3 score +0.43 depth 8 nodes 5700 nps 2850000 pv d3 c3 b3")

    assert info.move == "d3"
    assert info.score == pytest.approx(0.43)
    assert info.depth == 8
    assert info.nodes == 5700
    assert info.nps == 2_850_000
    assert info.pv == ("d3", "c3", "b3")
    assert not info.from_book


def test_parse_search_info_book_and_pass() -> None:
    assert parse_search_info("bestmove f5 book").from_book
    assert parse_search_info("bestmove f5 book").move == "f5"
    assert parse_search_info("bestmove pass").move == "pass"
    assert parse_search_info("bestmove none score +62.00 depth 0 nodes 0 nps 0").move is None


def test_parse_search_info_rejects_garbage() -> None:
    with pytest.raises(EngineError):
        parse_search_info("ok")


def test_engine_identifies_itself(engine: Engine) -> None:
    assert engine.name().startswith("othello-engine")


def test_initial_moves_match_the_rules(engine: Engine) -> None:
    engine.new()

    assert set(engine.moves()) == {"c4", "d3", "e6", "f5"}


def test_perft_matches_known_values(engine: Engine) -> None:
    engine.new()

    assert engine.perft(1) == 4
    assert engine.perft(4) == 244


def test_go_returns_a_legal_move(engine: Engine) -> None:
    engine.new()

    info = engine.go(depth=3)

    assert info.move in {"c4", "d3", "e6", "f5"}
    assert info.depth == 3
    assert info.nodes > 0


def test_set_board_round_trip(engine: Engine) -> None:
    engine.new()
    board_string, side, mine, theirs, empties = engine.status()

    engine.set_board(board_string, black_to_move=side == "b")
    again = engine.status()

    assert again[0] == board_string
    assert (mine, theirs, empties) == (2, 2, 60)


def test_illegal_moves_raise(engine: Engine) -> None:
    engine.new()

    with pytest.raises(EngineError):
        engine.play("a1")


def test_pass_is_rejected_when_moves_exist(engine: Engine) -> None:
    engine.new()

    with pytest.raises(EngineError):
        engine.play("pass")
