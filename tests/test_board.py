import random

import pytest

from othello.board import (
    BLACK,
    EMPTY,
    FULL_BOARD,
    WHITE,
    Board,
    IllegalMoveError,
    iter_bits,
    square,
    square_name,
)
from tests import oracle


def to_mask(row: int, col: int) -> int:
    return 1 << (row * 8 + col)


def to_coords(mask: int) -> set[tuple[int, int]]:
    return {((bit.bit_length() - 1) // 8, (bit.bit_length() - 1) % 8) for bit in iter_bits(mask)}


def to_grid(board: Board) -> list[list[int]]:
    grid = [[EMPTY] * 8 for _ in range(8)]
    for index in range(64):
        bit = 1 << index
        if board.black & bit:
            grid[index // 8][index % 8] = BLACK
        elif board.white & bit:
            grid[index // 8][index % 8] = WHITE
    return grid


def perft(board: Board, depth: int) -> int:
    """Number of leaf positions reachable in ``depth`` plies (passes cost one ply)."""
    if depth == 0:
        return 1
    if not board.moves:
        if board.is_over:
            return 1
        return perft(board.pass_turn(), depth - 1)
    return sum(perft(board.play(move), depth - 1) for move in board.moves)


def test_initial_position_has_four_discs() -> None:
    board = Board()

    assert board.score == (2, 2)
    assert board.turn == BLACK
    assert board.player_discs == to_mask(4, 3) | to_mask(3, 4)
    assert board.opponent_discs == to_mask(3, 3) | to_mask(4, 4)


def test_initial_legal_moves_are_the_four_classic_openings() -> None:
    board = Board()

    assert {square_name(move) for move in board.moves} == {"c4", "d3", "e6", "f5"}


def test_play_flips_discs_and_gives_the_turn_away() -> None:
    board = Board().play(square("c4"))

    assert board.turn == WHITE
    assert board.score == (4, 1)
    assert board.black & square("d4")


def test_play_accepts_every_initial_move() -> None:
    for move in Board().moves:
        assert Board().play(move).turn == WHITE


@pytest.mark.parametrize(
    "move",
    [
        pytest.param(square("a1"), id="empty-square-that-flips-nothing"),
        pytest.param(square("d4"), id="occupied-square"),
        pytest.param(0, id="zero"),
        pytest.param(square("c4") | square("d3"), id="two-squares"),
    ],
)
def test_illegal_moves_are_rejected(move: int) -> None:
    with pytest.raises(IllegalMoveError):
        Board().play(move)


def test_board_rejects_overlapping_disc_masks() -> None:
    with pytest.raises(ValueError, match="overlap"):
        Board(black=1, white=1)


def test_board_rejects_invalid_turn() -> None:
    with pytest.raises(ValueError, match="side to move"):
        Board(turn=0)


def dead_locked_position() -> Board:
    """Black is blocked but white can still capture on e8."""
    return Board(
        black=FULL_BOARD & ~square("h8") & ~square("e8"),
        white=square("h8"),
        turn=BLACK,
    )


def test_locked_side_must_pass() -> None:
    board = dead_locked_position()

    assert board.moves == ()
    assert not board.is_over
    assert board.passes()


def test_pass_switches_the_turn_without_touching_discs() -> None:
    board = dead_locked_position()

    passed = board.pass_turn()

    assert passed.turn == WHITE
    assert passed.score == board.score
    assert passed.black == board.black
    assert passed.white == board.white


def test_passing_turn_unlocks_the_other_side() -> None:
    position = dead_locked_position().pass_turn()

    assert [square_name(move) for move in position.moves] == ["e8"]
    assert position.play(square("e8")).is_over


def test_pass_is_only_allowed_without_moves() -> None:
    with pytest.raises(IllegalMoveError):
        Board().pass_turn()


def test_full_board_is_final() -> None:
    board = Board(black=FULL_BOARD & ~square("h8"), white=square("h8"))

    assert board.is_full
    assert board.is_over
    assert board.moves == ()
    assert board.winner == BLACK


def test_draw_is_detected() -> None:
    half = (1 << 32) - 1
    board = Board(black=half, white=FULL_BOARD & ~half)

    assert board.winner == EMPTY
    assert board.score == (32, 32)


def test_square_notation_round_trips() -> None:
    for row in range(8):
        for col in range(8):
            name = f"{'abcdefgh'[col]}{row + 1}"
            assert square_name(square(name)) == name


@pytest.mark.parametrize("notation", ["", "a", "i5", "a9", "5a", "aa"])
def test_invalid_squares_are_rejected(notation: str) -> None:
    with pytest.raises(ValueError, match="invalid square"):
        square(notation)


def test_iter_bits_yields_each_disc_once() -> None:
    mask = square("a1") | square("d4") | square("h8")

    assert sorted(iter_bits(mask)) == sorted([square("a1"), square("d4"), square("h8")])
    assert list(iter_bits(0)) == []


@pytest.mark.parametrize("seed", range(10))
def test_move_generation_matches_the_naive_oracle(seed: int) -> None:
    rng = random.Random(seed)
    board = Board()
    grid = oracle.new_grid()
    turn = board.turn

    for _ in range(200):
        expected = oracle.legal_moves(grid, turn)
        assert to_coords(board.legal_moves) == expected

        if not expected:
            if board.is_over:
                break
            board, turn = board.pass_turn(), WHITE if turn == BLACK else BLACK
            continue

        row, col = rng.choice(sorted(expected))
        board = board.play(to_mask(row, col))
        grid = oracle.apply(grid, turn, (row, col))
        turn = board.turn

    black = sum(row.count(BLACK) for row in grid)
    white = sum(row.count(WHITE) for row in grid)
    assert board.score == (black, white)


@pytest.mark.parametrize(
    ("depth", "expected"),
    [(1, 4), (2, 12), (3, 56), (4, 244), (5, 1396), (6, 8200), (7, 55092)],
)
def test_perft_counts(depth: int, expected: int) -> None:
    assert perft(Board(), depth) == expected
