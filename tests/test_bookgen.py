from __future__ import annotations

from pathlib import Path

import pytest

from othello.baselines import GreedyEngine
from othello.board import Board, square, square_name
from othello.bookgen import generate, main, play_self_game
from othello.engine import find_engine


def test_self_play_game_respects_the_ply_limit() -> None:
    line = play_self_game(GreedyEngine(), ("f5", "f6"), plies=10, depth=1, time_ms=None)

    assert line[:2] == ("f5", "f6")
    assert len(line) <= 10


def test_generated_lines_are_legal() -> None:
    generation = generate(GreedyEngine(), games=2, plies=12, depth=1, seed=5)

    assert generation.games == 2
    assert len(generation.lines) == 2
    for line in generation.lines:
        board = Board()
        for move in line:
            if move == "pass":
                board = board.pass_turn()
                continue
            assert move in {square_name(m) for m in board.moves}, f"illegal move {move}"
            board = board.play(square(move))


def test_generate_requires_a_limit() -> None:
    with pytest.raises(ValueError):
        generate(GreedyEngine(), games=1, plies=4)


def test_write_creates_directories_and_a_parseable_file(tmp_path: Path) -> None:
    generation = generate(GreedyEngine(), games=2, plies=8, depth=1, seed=11)
    target = generation.write(tmp_path / "nested" / "book.txt", header="games 2")

    text = target.read_text(encoding="utf-8")
    lines = [line for line in text.splitlines() if line and not line.startswith("#")]
    assert len(lines) == 2
    assert all(line.split() for line in lines)
    assert "# games 2" in text


def test_cli_writes_a_book_with_the_real_engine(tmp_path: Path) -> None:
    try:
        find_engine()
    except FileNotFoundError as err:
        pytest.skip(str(err))

    target = tmp_path / "book.txt"
    exit_code = main(
        [
            "--games",
            "1",
            "--plies",
            "6",
            "--depth",
            "1",
            "--seed",
            "3",
            "--output",
            str(target),
        ]
    )

    assert exit_code == 0
    text = target.read_text(encoding="utf-8")
    assert text.startswith("# othello-ai opening book")
    lines = [line for line in text.splitlines() if line and not line.startswith("#")]
    assert len(lines) == 1
