"""Generate an opening book from self-play.

Each game starts from a short random prefix, so the book covers more than a
single line, and then continues with the engine playing itself. The output is a
plain text file with one game per line, which is exactly what the Rust loader
expects.

Usage::

    python -m othello.bookgen --games 40 --time-ms 100 --plies 12
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
from pathlib import Path

from othello.arena import EngineLike, random_openings
from othello.board import Board, square, square_name


@dataclass
class BookGeneration:
    lines: tuple[tuple[str, ...], ...]
    games: int

    def write(self, path: Path, *, header: str = "") -> Path:
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("w", encoding="utf-8", newline="\n") as handle:
            handle.write("# othello-ai opening book\n")
            if header:
                for line in header.splitlines():
                    handle.write(f"# {line}\n")
            for line in self.lines:
                handle.write(" ".join(line) + "\n")
        return path


def play_self_game(
    engine: EngineLike,
    opening: tuple[str, ...],
    *,
    plies: int,
    depth: int | None,
    time_ms: int | None,
) -> tuple[str, ...]:
    """Play one self-play game and return its move sequence."""
    engine.new()
    board = Board()
    moves = list(opening)
    for move in opening:
        board = board.play(square(move))
        engine.play(move)

    while len(moves) < plies and not board.is_over:
        if board.passes():
            board = board.pass_turn()
            engine.play("pass")
            continue
        info = engine.go(depth=depth, movetime_ms=time_ms)
        if info.move is None:
            raise RuntimeError("engine returned no move although moves are available")
        legal = {square_name(m) for m in board.moves}
        if info.move not in legal:
            raise RuntimeError(f"engine returned illegal move {info.move}")
        board = board.play(square(info.move))
        moves.append(info.move)
        engine.play(info.move)
    return tuple(moves)


def generate(
    engine: EngineLike,
    *,
    games: int,
    plies: int,
    depth: int | None = None,
    time_ms: int | None = None,
    seed: int = 2024,
    opening_plies: int = 4,
) -> BookGeneration:
    if depth is None and time_ms is None:
        raise ValueError("give the generator a depth or a time limit")
    if games <= 0:
        raise ValueError("games must be positive")
    openings = random_openings(games, plies=opening_plies, seed=seed)
    lines = tuple(
        play_self_game(engine, opening.moves, plies=plies, depth=depth, time_ms=time_ms)
        for opening in openings
    )
    return BookGeneration(lines=lines, games=games)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--games", type=int, default=20)
    parser.add_argument("--plies", type=int, default=12)
    parser.add_argument("--depth", type=int, default=None)
    parser.add_argument("--time-ms", type=int, default=100)
    parser.add_argument("--seed", type=int, default=2024)
    parser.add_argument("--opening-plies", type=int, default=4)
    parser.add_argument("--engine", type=Path, default=None)
    parser.add_argument("--output", type=Path, default=Path("data/book.txt"))
    args = parser.parse_args(argv)

    from othello.engine import Engine

    with Engine(args.engine) as engine:
        generation = generate(
            engine,
            games=args.games,
            plies=args.plies,
            depth=args.depth,
            time_ms=None if args.depth is not None else args.time_ms,
            seed=args.seed,
            opening_plies=args.opening_plies,
        )
    header = (
        f"games {generation.games}, plies {args.plies}, seed {args.seed}, "
        f"opening plies {args.opening_plies}"
    )
    path = generation.write(args.output, header=header)
    print(f"wrote {len(generation.lines)} lines to {path}")
    return 0


if __name__ == "__main__":  # pragma: no cover - CLI entry point
    raise SystemExit(main())
