"""Match runner and Elo statistics.

A change to the search or the evaluation is only kept when it wins a match by
more than the noise. This module provides the two pieces needed for that:
colour-balanced games from a fixed set of openings, and an Elo estimate with a
confidence interval.

Games are played through the reference board in :mod:`othello.board`, which is
also the legality oracle: a move the engine returns that the reference rejects
is reported as a desynchronised engine instead of silently corrupting the game.
"""

from __future__ import annotations

import math
import random
from dataclasses import dataclass, field
from typing import Protocol

from othello.board import BLACK, WHITE, Board, square, square_name
from othello.engine import SearchInfo

MAX_PLIES = 120
_Z_95 = 1.959963984540054


class EngineLike(Protocol):
    """Anything that speaks the three commands the arena needs."""

    def new(self) -> None: ...

    def play(self, move: str) -> None: ...

    def go(
        self,
        *,
        depth: int | None = None,
        movetime_ms: int | None = None,
        nodes: int | None = None,
    ) -> SearchInfo: ...


@dataclass(frozen=True)
class Opening:
    """A fixed move prefix, played identically in every game."""

    moves: tuple[str, ...]

    def __post_init__(self) -> None:
        board = Board()
        for move in self.moves:
            if move not in {square_name(m) for m in board.moves}:
                raise ValueError(f"opening contains an illegal move: {move}")
            board = board.play(square(move))


@dataclass
class GameRecord:
    opening: tuple[str, ...]
    moves: list[str]
    black: str
    white: str
    winner: int
    nodes: dict[str, int] = field(default_factory=dict)

    @property
    def result_for_black(self) -> float:
        if self.winner == BLACK:
            return 1.0
        if self.winner == WHITE:
            return 0.0
        return 0.5


@dataclass
class MatchReport:
    """Aggregated result of a match from the point of view of engine A."""

    games: int
    wins: int
    losses: int
    draws: int
    nodes_a: int
    nodes_b: int
    records: list[GameRecord]

    @property
    def score(self) -> float:
        return (self.wins + 0.5 * self.draws) / self.games if self.games else 0.0

    @property
    def elo(self) -> float | None:
        return elo_difference(self.score) if self.games else None

    @property
    def elo_interval(self) -> tuple[float, float] | None:
        if not self.games:
            return None
        return elo_confidence_interval(self.score, self.games)

    def summary(self) -> str:
        lines = [
            f"games {self.games}  A {self.wins}  B {self.losses}  draws {self.draws}",
            f"score A {self.score:.3f}",
        ]
        if self.games:
            low, high = self.elo_interval or (0.0, 0.0)
            elo = self.elo or 0.0
            lines.append(f"Elo A-B {elo:+.0f}  (95% CI {low:+.0f} .. {high:+.0f})")
            lines.append(f"nodes A {self.nodes_a}  B {self.nodes_b}")
        return "\n".join(lines)


def random_openings(count: int, *, plies: int = 8, seed: int = 2024) -> list[Opening]:
    """Generate deterministic random openings with the reference board."""
    rng = random.Random(seed)
    openings: list[Opening] = []
    for _ in range(count):
        board = Board()
        moves: list[str] = []
        while len(moves) < plies and not board.is_over:
            if board.passes():
                # A pass cannot be part of an opening prefix: keep the moves so far.
                break
            move = rng.choice(sorted(square_name(m) for m in board.moves))
            moves.append(move)
            board = board.play(square(move))
        openings.append(Opening(tuple(moves)))
    return openings


def play_game(
    engine_a: EngineLike,
    engine_b: EngineLike,
    opening: Opening,
    *,
    a_plays_black: bool,
    depth: int | None = None,
    time_ms: int | None = None,
) -> GameRecord:
    """Play one game from `opening` and return the record."""
    if depth is None and time_ms is None:
        raise ValueError("give the engines a depth or a time limit")

    engines: dict[int, EngineLike] = (
        {BLACK: engine_a, WHITE: engine_b} if a_plays_black else {BLACK: engine_b, WHITE: engine_a}
    )

    for engine in (engine_a, engine_b):
        engine.new()
    board = Board()
    for move in opening.moves:
        board = board.play(square(move))
        for engine in (engine_a, engine_b):
            engine.play(move)

    moves = list(opening.moves)
    nodes: dict[str, int] = {"a": 0, "b": 0}
    label_of = {id(engine_a): "a", id(engine_b): "b"}

    while not board.is_over:
        if len(moves) >= MAX_PLIES:
            raise RuntimeError(f"game exceeded {MAX_PLIES} plies: {moves}")
        if board.passes():
            board = board.pass_turn()
            moves.append("pass")
            for engine in (engine_a, engine_b):
                engine.play("pass")
            continue

        engine = engines[board.turn]
        info = engine.go(depth=depth, movetime_ms=time_ms)
        if info.move is None:
            raise RuntimeError("engine returned no move although moves are available")
        legal = {square_name(m) for m in board.moves}
        if info.move not in legal:
            raise RuntimeError(f"engine returned illegal move {info.move}; legal: {sorted(legal)}")
        nodes[label_of[id(engine)]] += info.nodes
        board = board.play(square(info.move))
        moves.append(info.move)
        for other in (engine_a, engine_b):
            other.play(info.move)

    return GameRecord(
        opening=opening.moves,
        moves=moves,
        black="a" if a_plays_black else "b",
        white="b" if a_plays_black else "a",
        winner=board.winner,
        nodes=nodes,
    )


@dataclass
class Match:
    """Colour-balanced match between two engines."""

    engine_a: EngineLike
    engine_b: EngineLike
    openings: list[Opening] = field(default_factory=list)
    depth: int | None = None
    time_ms: int | None = None
    swap_colours: bool = True

    def run(self) -> MatchReport:
        if self.depth is None and self.time_ms is None:
            raise ValueError("set depth or time_ms on the match")

        openings = self.openings or random_openings(10)
        records: list[GameRecord] = []
        for opening in openings:
            records.append(
                play_game(
                    self.engine_a,
                    self.engine_b,
                    opening,
                    a_plays_black=True,
                    depth=self.depth,
                    time_ms=self.time_ms,
                )
            )
            if self.swap_colours:
                records.append(
                    play_game(
                        self.engine_a,
                        self.engine_b,
                        opening,
                        a_plays_black=False,
                        depth=self.depth,
                        time_ms=self.time_ms,
                    )
                )

        wins = losses = draws = 0
        nodes_a = nodes_b = 0
        for record in records:
            if record.winner == BLACK:
                winner = record.black
            elif record.winner == WHITE:
                winner = record.white
            else:
                winner = None
            if winner == "a":
                wins += 1
            elif winner == "b":
                losses += 1
            else:
                draws += 1
            nodes_a += record.nodes["a"]
            nodes_b += record.nodes["b"]

        return MatchReport(
            games=len(records),
            wins=wins,
            losses=losses,
            draws=draws,
            nodes_a=nodes_a,
            nodes_b=nodes_b,
            records=records,
        )


def elo_difference(score: float) -> float:
    """Elo difference implied by a match score in ``[0, 1]``."""
    if not 0.0 <= score <= 1.0:
        raise ValueError(f"score must be in [0, 1], got {score}")
    if score in (0.0, 1.0):
        return math.inf if score == 1.0 else -math.inf
    return -400.0 * math.log10(1.0 / score - 1.0)


def wilson_interval(successes: float, games: int, z: float = _Z_95) -> tuple[float, float]:
    """Wilson score interval for a (possibly fractional) win rate.

    Draws count as half a win, which is what the Elo estimate uses. Wilson is
    preferred to the normal approximation because it stays inside ``[0, 1]``
    and remains meaningful for small matches.
    """
    if games <= 0:
        raise ValueError("games must be positive")
    p = successes / games
    denominator = 1.0 + z * z / games
    centre = (p + z * z / (2 * games)) / denominator
    margin = z * math.sqrt(p * (1 - p) / games + z * z / (4 * games * games)) / denominator
    return max(0.0, centre - margin), min(1.0, centre + margin)


def elo_confidence_interval(score: float, games: int, z: float = _Z_95) -> tuple[float, float]:
    """95% interval for the Elo difference, by transforming the Wilson bounds."""
    low, high = wilson_interval(score * games, games, z)
    # A bound at 0% or 100% means the interval is open-ended in Elo terms.
    low_elo = -math.inf if low <= 0.0 else elo_difference(low)
    high_elo = math.inf if high >= 1.0 else elo_difference(high)
    return low_elo, high_elo


def significance(report: MatchReport) -> str:
    """One-line verdict used by the tuning scripts."""
    if report.games == 0:
        return "no games"
    interval = report.elo_interval
    assert interval is not None
    low, high = interval
    if low > 0:
        return "A is stronger (interval excludes zero)"
    if high < 0:
        return "B is stronger (interval excludes zero)"
    return "inconclusive (interval contains zero)"
