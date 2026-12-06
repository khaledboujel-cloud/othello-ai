"""Terminal interface: play against the engine, or run a match.

Two entry points are installed with the package:

* ``othello-play`` — a human against the engine, with the board drawn in the
  terminal;
* ``othello-arena`` — a colour-balanced match between two engine builds, with
  an Elo estimate and a confidence interval.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Callable
from pathlib import Path

from othello.arena import Match, random_openings
from othello.board import BLACK, EMPTY, WHITE, Board, square, square_name
from othello.engine import Engine, SearchInfo

BLACK_DISC = "\u25cf"  # ●
WHITE_DISC = "\u25cb"  # ○
EMPTY_SQUARE = "\u00b7"  # ·

InputFn = Callable[[str], str]
OutputFn = Callable[[str], None]


def enable_utf8_output() -> None:
    """Let the console print the board glyphs on legacy code pages.

    Windows still defaults some consoles to cp1252, where the disc characters do
    not exist. Reconfiguring the stream is enough to keep the board readable.
    """
    for stream in (sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if reconfigure is None:
            continue
        try:
            reconfigure(encoding="utf-8", errors="replace")
        except (ValueError, OSError):
            # A redirected or already closed stream is not worth failing over.
            continue


def render_board(board: Board, *, show_moves: bool = True) -> str:
    """Draw the board with rank 8 at the top and legal moves marked."""
    legal = {square_name(move) for move in board.moves} if show_moves else set()
    lines = ["   " + " ".join("abcdefgh")]
    for row in range(7, -1, -1):
        cells = []
        for col in range(8):
            bit = 1 << (row * 8 + col)
            name = f"{'abcdefgh'[col]}{row + 1}"
            if board.black & bit:
                cells.append(BLACK_DISC)
            elif board.white & bit:
                cells.append(WHITE_DISC)
            elif name in legal:
                cells.append("*")
            else:
                cells.append(EMPTY_SQUARE)
        lines.append(f"{row + 1}  " + " ".join(cells))
    black, white = board.score
    side = "Black" if board.turn == BLACK else "White"
    lines.append("")
    lines.append(f"   Black {black}  White {white}   ({side} to move)")
    if legal:
        lines.append("   legal: " + " ".join(sorted(legal)))
    return "\n".join(lines)


def describe(info: SearchInfo) -> str:
    """One-line summary of a search result."""
    if info.move is None:
        return "engine: no move"
    parts = [f"engine: {info.move}"]
    if info.score is not None:
        parts.append(f"{info.score:+.2f}")
    if info.depth:
        parts.append(f"depth {info.depth}")
    if info.nodes:
        parts.append(f"{info.nodes / 1000:.1f}k nodes")
    if info.pv:
        parts.append("pv " + " ".join(info.pv[:8]))
    if info.from_book:
        parts.append("(book)")
    return "  ".join(parts)


def play(
    engine: Engine,
    *,
    human_colour: int = BLACK,
    depth: int | None = None,
    time_ms: int | None = None,
    input_fn: InputFn = input,
    output_fn: OutputFn = print,
) -> int | None:
    """Run one human game and return the winner, or ``None`` when abandoned."""
    if depth is None and time_ms is None:
        raise ValueError("give the engine a depth or a time limit")

    engine.new()
    board = Board()
    output_fn(render_board(board))

    while not board.is_over:
        if board.passes():
            board = board.pass_turn()
            engine.play("pass")
            side = "Black" if board.turn == BLACK else "White"
            output_fn(f"{side} has no move and passes.\n")
            continue

        if board.turn == human_colour:
            move = _ask_human(board, input_fn, output_fn)
            if move is None:
                output_fn("Game abandoned.")
                return None
            board = board.play(move)
            engine.play(square_name(move))
        else:
            info = engine.go(depth=depth, movetime_ms=time_ms)
            output_fn(describe(info))
            if info.move is None or info.move == "pass":
                output_fn("Engine passes.\n")
                board = board.pass_turn()
                engine.play("pass")
                continue
            board = board.play(square(info.move))
            engine.play(info.move)
        output_fn(render_board(board))

    black, white = board.score
    output_fn(f"Final: Black {black} - White {white}")
    if board.winner == EMPTY:
        output_fn("Draw.")
    else:
        output_fn(f"{'Black' if board.winner == BLACK else 'White'} wins.")
    return board.winner


def _ask_human(board: Board, input_fn: InputFn, output_fn: OutputFn) -> int | None:
    legal = {square_name(move) for move in board.moves}
    while True:
        raw = input_fn("your move (quit to resign): ").strip().lower()
        if raw in {"quit", "exit", "q"}:
            return None
        if raw in legal:
            return square(raw)
        output_fn(f"illegal move; legal: {' '.join(sorted(legal))}")


def play_main(argv: list[str] | None = None) -> int:
    enable_utf8_output()
    parser = argparse.ArgumentParser(description="Play Othello against the engine.")
    parser.add_argument("--engine", type=Path, default=None)
    parser.add_argument("--book", type=Path, default=None)
    parser.add_argument("--weights", type=Path, default=None)
    parser.add_argument("--black", action="store_true", help="play Black (default)")
    parser.add_argument("--white", action="store_true", help="play White")
    limits = parser.add_mutually_exclusive_group()
    limits.add_argument("--time-ms", type=int, default=1000)
    limits.add_argument("--depth", type=int, default=None)
    args = parser.parse_args(argv)

    human = WHITE if args.white else BLACK
    with Engine(args.engine, book=args.book, weights=args.weights) as engine:
        play(engine, human_colour=human, depth=args.depth, time_ms=args.time_ms)
    return 0


def arena_main(argv: list[str] | None = None) -> int:
    enable_utf8_output()
    parser = argparse.ArgumentParser(description="Colour-balanced match between two engine builds.")
    parser.add_argument(
        "--engine-a", type=Path, default=None, help="defaults to the repository build"
    )
    parser.add_argument("--engine-b", type=Path, default=None, help="defaults to engine A")
    parser.add_argument("--book-a", type=Path, default=None)
    parser.add_argument("--book-b", type=Path, default=None)
    parser.add_argument("--weights-a", type=Path, default=None)
    parser.add_argument("--weights-b", type=Path, default=None)
    parser.add_argument("--time-ms", type=int, default=200)
    parser.add_argument("--depth", type=int, default=None)
    parser.add_argument("--openings", type=int, default=5)
    parser.add_argument("--seed", type=int, default=2024)
    args = parser.parse_args(argv)

    engines = [
        Engine(args.engine_a, book=args.book_a, weights=args.weights_a),
        Engine(args.engine_b or args.engine_a, book=args.book_b, weights=args.weights_b),
    ]
    try:
        match = Match(
            engines[0],
            engines[1],
            openings=random_openings(args.openings, seed=args.seed),
            depth=args.depth,
            time_ms=None if args.depth is not None else args.time_ms,
        )
        report = match.run()
    finally:
        for engine in engines:
            engine.close()

    print(report.summary())
    return 0


def main(argv: list[str] | None = None) -> int:
    """Default to the interactive game; kept for ``python -m othello.cli``."""
    return play_main(argv)


if __name__ == "__main__":  # pragma: no cover - CLI entry point
    sys.exit(main())
