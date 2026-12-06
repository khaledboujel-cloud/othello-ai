# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-06

The engine moved from Python to Rust; the Python package became the laboratory
around it. No external Rust crates are used.

### Added

- Rust crate `othello-engine`: two-board representation, shift-based move
  generation, captures, passes, terminal detection, deterministic Zobrist keys.
- Negamax search with iterative deepening, principal variation search, a
  transposition table, late move reductions, killer moves and history
  heuristics.
- Exact endgame solver with a calibrated cost model, so a short time control
  never starts a solve it cannot finish.
- Handcrafted evaluation: mobility, potential mobility, corners, edge
  stability, frontier discs, static square table and disc difference.
- Opening book loader with weighted, seeded selection and a self-play generator
  that writes the same text format (`data/book.txt`, 40 games).
- Line-based text protocol (`docs/protocol.md`): position setup, moves, legal
  moves, search with depth/time/node limits, evaluation, undo, perft, book
  toggle and status.
- Python client that starts the engine process and raises on protocol errors.
- Match runner with colour-swapped openings, Elo estimate and a Wilson-based
  95% confidence interval; random and greedy baseline players.
- Benchmark script `scripts/evaluate.py`, writing reproducible JSON results to
  `benchmarks/`.
- Terminal interface `othello-play` with unicode board, legal move markers and
  score/depth/PV output.
- CI for both languages: formatting, clippy with `-D warnings`, release tests,
  Ruff, and the Python suite on 3.11-3.13 with a real engine build.

### Changed

- The Python `othello` package is now the laboratory and reference rules; all
  search and evaluation live in Rust.
- Perft follows the published convention where a pass costs one ply; the search
  still treats a pass as free, because it is not a move.

### Fixed

- A search interrupted by the clock no longer reports "pass". It returns the
  best move completed so far, or a legal fallback move, and the protocol
  double-checks before ever claiming a pass.

### Verified

- Perft depth 1-9 matches the published table, including 3,005,288 at depth 9.
- Move generation and captures match an independent naive implementation on
  hundreds of positions.
- The exact solver matches exhaustive minimax on random endgames with up to six
  empty squares.
- 47 Rust tests and 82 Python tests pass; clippy and Ruff are clean.
- 24-game matches at 30 ms per move: 24-0 against random, 24-0 against the
  greedy baseline.

## [0.1.0] - 2026-12-05

### Added

- Immutable bitboard position (`othello.board.Board`) with black and white disc
  masks and the side to move.
- Legal move generation and capture computation using directional shifts.
- Illegal move detection for occupied squares, non-capturing squares and
  malformed masks.
- Pass handling when a player has no move, and end-of-game detection.
- Disc count, winner and draw detection.
- ASCII board rendering and square notation helpers (`"d3"` and masks).
- Test suite with an independent naive rules implementation
  (`tests/oracle.py`), ten seeded differential games and perft validation to
  depth 7.
- Packaging with `pyproject.toml`, `ruff` lint and format configuration, and a
  GitHub Actions workflow running the suite on Python 3.11 to 3.13.
