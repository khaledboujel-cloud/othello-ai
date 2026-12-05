"""Naive Othello rules, used as an independent oracle in the tests.

The production engine uses bitboards, shifts and masks. This module is the
opposite on purpose: a list of lists and one explicit loop per rule. The two
implementations share no code, so a bug would have to be duplicated in both to
slip through the cross-check in ``test_board.py``.

Coordinates are ``grid[row][col]`` with row 0 on rank 1 and col 0 on the
a-file. A cell holds ``BLACK`` (1), ``WHITE`` (-1) or ``EMPTY`` (0).
"""

BLACK = 1
WHITE = -1
EMPTY = 0

BOARD_SIZE = 8

DIRECTIONS = (
    (0, 1),
    (0, -1),
    (1, 0),
    (-1, 0),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
)


def new_grid() -> list[list[int]]:
    """Return the official starting position."""
    grid = [[EMPTY] * BOARD_SIZE for _ in range(BOARD_SIZE)]
    grid[4][3] = BLACK  # d5
    grid[3][4] = BLACK  # e4
    grid[3][3] = WHITE  # d4
    grid[4][4] = WHITE  # e5
    return grid


def flips(grid: list[list[int]], player: int, move: tuple[int, int]) -> list[tuple[int, int]]:
    """Discs captured by ``player`` playing on ``move``; empty if illegal."""
    row, col = move
    captured: list[tuple[int, int]] = []
    for d_row, d_col in DIRECTIONS:
        line: list[tuple[int, int]] = []
        r, c = row + d_row, col + d_col
        while 0 <= r < BOARD_SIZE and 0 <= c < BOARD_SIZE and grid[r][c] == -player:
            line.append((r, c))
            r += d_row
            c += d_col
        if line and 0 <= r < BOARD_SIZE and 0 <= c < BOARD_SIZE and grid[r][c] == player:
            captured.extend(line)
    return captured


def legal_moves(grid: list[list[int]], player: int) -> set[tuple[int, int]]:
    """Every empty square on which ``player`` may play."""
    return {
        (row, col)
        for row in range(BOARD_SIZE)
        for col in range(BOARD_SIZE)
        if grid[row][col] == EMPTY and flips(grid, player, (row, col))
    }


def apply(grid: list[list[int]], player: int, move: tuple[int, int]) -> list[list[int]]:
    """Return the position after ``player`` plays on ``move``."""
    captured = flips(grid, player, move)
    if not captured:
        raise ValueError(f"illegal move: {move}")
    result = [row[:] for row in grid]
    result[move[0]][move[1]] = player
    for row, col in captured:
        result[row][col] = player
    return result
