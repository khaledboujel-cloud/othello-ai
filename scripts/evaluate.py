#!/usr/bin/env python
"""Measure the engine against a baseline player.

Examples::

    python scripts/evaluate.py --opponent greedy --openings 10 --time-ms 50
    python scripts/evaluate.py --opponent random --openings 20 --time-ms 20 \
        --json benchmarks/vs-random.json

Every opening is played twice with the colours swapped, so the result cannot be
explained by the first-move advantage.
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path

from othello.arena import Match, random_openings, significance
from othello.baselines import GreedyEngine, RandomEngine
from othello.engine import Engine, find_engine


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine", type=Path, default=None)
    parser.add_argument("--book", type=Path, default=None)
    parser.add_argument("--weights", type=Path, default=None)
    parser.add_argument("--opponent", choices=["random", "greedy"], default="greedy")
    parser.add_argument("--openings", type=int, default=10)
    parser.add_argument("--seed", type=int, default=2024)
    parser.add_argument("--time-ms", type=int, default=50)
    parser.add_argument("--depth", type=int, default=None)
    parser.add_argument("--json", type=Path, default=None)
    args = parser.parse_args(argv)

    try:
        find_engine(args.engine)
    except FileNotFoundError as err:
        print(err, file=sys.stderr)
        return 2

    baseline = RandomEngine(args.seed) if args.opponent == "random" else GreedyEngine()
    openings = random_openings(args.openings, seed=args.seed)
    with Engine(args.engine, book=args.book, weights=args.weights) as engine:
        match = Match(
            engine,
            baseline,
            openings=openings,
            depth=args.depth,
            time_ms=None if args.depth is not None else args.time_ms,
        )
        report = match.run()

    print(report.summary())
    print(significance(report))

    if args.json:
        payload = {
            "engine": str(args.engine or "repository build"),
            "book": str(args.book) if args.book else None,
            "weights": str(args.weights) if args.weights else None,
            "opponent": args.opponent,
            "time_ms": None if args.depth is not None else args.time_ms,
            "depth": args.depth,
            "openings": args.openings,
            "seed": args.seed,
            "games": report.games,
            "wins": report.wins,
            "losses": report.losses,
            "draws": report.draws,
            "score": round(report.score, 4),
            "elo": _finite(report.elo),
            "elo_95": [_finite(bound) for bound in (report.elo_interval or (0.0, 0.0))],
            "nodes": {"engine": report.nodes_a, "opponent": report.nodes_b},
        }
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
        print(f"wrote {args.json}")
    return 0


def _finite(value: float | None) -> float | None:
    """JSON has no infinity: an open-ended interval bound is written as null."""
    if value is None or not math.isfinite(value):
        return None
    return round(value, 1)


if __name__ == "__main__":
    sys.exit(main())
