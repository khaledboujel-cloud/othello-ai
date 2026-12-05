# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Negamax search with alpha-beta pruning (in progress).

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
