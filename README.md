# othello-ai

A bitboard Othello (Reversi) engine and AI player in pure Python.

The project is built the way a game engine should be: the rules live in a small,
heavily tested core, and everything above it (search, evaluation, interfaces) is
built on top of that core. Correctness comes first, speed second, and every
optimisation has to survive the same test suite.

## Status

| Component                      | State       |
| ------------------------------ | ----------- |
| Board representation (bitboard) | done        |
| Move generation and captures    | done        |
| Pass and end-of-game handling   | done        |
| Alpha-beta search               | in progress |
| Piece-square evaluation         | planned     |
| Iterative deepening + time budget | planned   |
| Interactive CLI                 | planned     |

The rules engine is complete and validated (see [Testing](#testing)). The search
and the interfaces are the next increments.

## Requirements

- Python 3.11 or newer (3.14 is what the project is developed on)

## Installation

```bash
git clone git@github.com:khaledboujel-cloud/othello-ai.git
cd othello-ai
python -m venv .venv
source .venv/bin/activate        # Linux and macOS
.venv\Scripts\activate           # Windows
pip install -e ".[dev]"
```

## Quick start

```python
from othello.board import Board, square, square_name

board = Board()
print(board.render())
print([square_name(move) for move in board.moves])  # ['d3', 'c4', 'f5', 'e6']

board = board.play(square("c4"))
print(board.score)  # (4, 1): c4 captures d4
print(board.turn)   # -1, white to move
```

```
  a b c d e f g h
8 . . . . . . . .
7 . . . . . . . .
6 . . . . . . . .
5 . . . B W . . .
4 . . . W B . . .
3 . . . . . . . .
2 . . . . . . . .
1 . . . . . . . .
```

### Coordinates and conventions

- Squares are indexed `row * 8 + col` on a single 64-bit integer, with bit 0 at
  a1 and bit 63 at h8.
- Each player owns one integer (`Board.black`, `Board.white`), so the rules are
  shifts and masks rather than nested loops.
- `Board` is immutable: `play()` returns the resulting position instead of
  mutating the current one. That makes the object safe to share with a search
  and impossible to corrupt by accident.
- Illegal moves raise `IllegalMoveError` rather than being silently ignored.

## Architecture

```
src/othello/
├── board.py   # position, legal moves, captures, pass, end of game
└── __init__.py
tests/
├── oracle.py       # naive list-based rules, used as an independent oracle
└── test_board.py   # rule tests, oracle cross-check, perft
```

`board.py` has no dependency on search, evaluation or I/O. The oracle in
`tests/oracle.py` reimplements the rules from scratch with a different data
structure and a different algorithm, so a mistake would have to be duplicated in
both implementations to go unnoticed.

## Testing

```bash
pytest                 # rules, oracle cross-check, perft
ruff check .           # lint
ruff format --check .  # formatting
```

The suite combines three layers:

1. **Unit tests** for the rules: initial position, opening moves, captures,
   rejected illegal moves, passes, full board, draw detection, notation
   round-trip.
2. **Differential testing** against `tests/oracle.py`: ten seeded random games
   compared position by position, including the final disc count.
3. **Perft**: the number of positions reachable after *n* plies must match the
   published counts for Othello.

| Depth | Positions |
| ----- | --------- |
| 1     | 4         |
| 2     | 12        |
| 3     | 56        |
| 4     | 244       |
| 5     | 1,396     |
| 6     | 8,200     |
| 7     | 55,092    |

Measured on a laptop with Python 3.14: perft(7) runs in about 0.6 s, i.e. roughly
90,000 positions per second for move generation and move making. That number is
the budget the search has to work with.

## Roadmap

- [x] Bitboard position with legal move generation
- [x] Differential tests against a naive implementation
- [x] Perft to depth 7
- [ ] Negamax with alpha-beta pruning
- [ ] Evaluation: corners, mobility, frontier discs, parity
- [ ] Iterative deepening with a configurable time budget
- [ ] CLI to play against the engine
- [ ] Self-play benchmark and Elo estimate against a random player

## License

MIT. See [LICENSE](LICENSE).
