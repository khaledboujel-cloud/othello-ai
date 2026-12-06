from __future__ import annotations

from othello.baselines import GreedyEngine
from othello.board import BLACK, Board
from othello.cli import BLACK_DISC, WHITE_DISC, describe, play, render_board
from othello.engine import SearchInfo


def test_render_shows_discs_and_legal_moves() -> None:
    text = render_board(Board())

    assert text.count(BLACK_DISC) == 2
    assert text.count(WHITE_DISC) == 2
    assert text.count("*") == 4
    assert "a b c d e f g h" in text
    assert "Black 2  White 2" in text
    assert "legal: c4 d3 e6 f5" in text


def test_render_can_hide_legal_moves() -> None:
    text = render_board(Board(), show_moves=False)

    assert "*" not in text
    assert "legal:" not in text


def test_render_after_a_move_updates_the_counts() -> None:
    board = Board()

    text = render_board(board.play(1 << 19))  # d3

    assert text.count(BLACK_DISC) == 4
    assert text.count(WHITE_DISC) == 1
    assert "(White to move)" in text


def test_describe_formats_a_search_result() -> None:
    info = SearchInfo(
        move="c4",
        score=0.42,
        depth=8,
        nodes=12_300,
        nps=1_500_000,
        pv=("c4", "c3", "d3"),
    )

    text = describe(info)

    assert "c4" in text
    assert "+0.42" in text
    assert "depth 8" in text
    assert "12.3k nodes" in text
    assert "pv c4 c3 d3" in text


def test_describe_marks_book_moves() -> None:
    assert "(book)" in describe(SearchInfo(move="f5", from_book=True))


def test_describe_handles_a_pass() -> None:
    assert describe(SearchInfo(move=None)) == "engine: no move"


class ScriptedInput:
    """Feeds a fixed list of answers to the interactive prompt."""

    def __init__(self, answers: list[str]) -> None:
        self._answers = answers

    def __call__(self, _prompt: str) -> str:
        if not self._answers:
            raise AssertionError("the game asked for more input than expected")
        return self._answers.pop(0)


def test_interactive_game_rejects_illegal_input_and_stops_on_quit() -> None:
    output: list[str] = []
    script = ScriptedInput(["zz9", "d3", "quit"])

    result = play(
        GreedyEngine(),
        human_colour=BLACK,
        depth=1,
        input_fn=script,
        output_fn=output.append,
    )

    assert result is None
    assert any("illegal move" in line for line in output)
    assert any(line.startswith("engine:") for line in output)
    assert output[-1] == "Game abandoned."


def test_play_requires_a_limit() -> None:
    try:
        play(GreedyEngine(), input_fn=ScriptedInput([]), output_fn=lambda _line: None)
    except ValueError as err:
        assert "depth or a time limit" in str(err)
    else:  # pragma: no cover - defensive
        raise AssertionError("expected a ValueError")
