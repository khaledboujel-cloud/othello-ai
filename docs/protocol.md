# Engine protocol

The engine is a single binary that reads one command per line on stdin and
writes exactly one response line on stdout. Lines end with `\n`; `\r\n` is
accepted on input. Nothing is buffered on output: a client can wait for a
response after every command.

The protocol is intentionally small. It carries no state that the client cannot
reconstruct, and it is the only interface used by the Python tooling, so the
engine has no language bindings to keep in sync.

## Commands

| Command | Response | Notes |
| --- | --- | --- |
| `name` | `othello-engine 0.1.0` | Version handshake. |
| `new` | `ok` | Reset to the start position, clear the move history. |
| `setboard <64 chars> <b\|w>` | `ok` | Squares from a1 to h8; `x`/`X`/`*` black, `o`/`O` white, `.`/`-` empty. |
| `play <square>` | `ok` | `square` is `a1`..`h8`, lower or upper case. Illegal moves answer `error`. |
| `pass` | `ok` | Only legal when the side to move is blocked. |
| `gen` | `moves d3 c4 f5 e6` | Legal moves for the side to move; `moves` alone when blocked. |
| `go [depth N] [movetime MS] [nodes N]` | `bestmove ...` | At least one limit; later limits win. See below. |
| `eval` | `eval +0.12` | Static evaluation in discs. Useful for debugging the evaluator. |
| `undo` | `ok` | Undo one ply, including a pass. |
| `perft N` | `perft 8200` | Leaf count to depth `N` from the current position. Capped at 12. |
| `book on\|off` | `ok` | Enable or disable the opening book. |
| `status` | `status <board> <b\|w> <mine> <theirs> <empties>` | Board and disc counts, useful to resynchronise. |
| `help` | `commands: ...` | One-line command list. |
| `quit` / `exit` | — | Closes the session. |

Blank lines and lines starting with `#` produce an empty response and change
nothing.

## Search responses

```
bestmove f5 score +2.05 depth 8 nodes 25365 nps 1951153 pv f5 f6 e6
```

* `bestmove <square>` — `bestmove pass` when the side to move is blocked and
  `bestmove none` when the position is final.
* `score` — centidiscs divided by 100, so `+2.05` is a two-disc advantage for
  the side to move. Solved positions report the final disc margin.
* `depth` — completed iteration. When the position is inside the exact endgame
  window, this is the number of empty squares, i.e. the search is complete.
* `nodes`, `nps` — self-explanatory; `nps` is measured over the whole `go`.
* `pv` — principal variation, best line first, up to 24 plies.
* `bestmove f5 book` — the move came from the opening book; no search ran.

## Example session

```
> name
< othello-engine 0.1.0
> new
< ok
> gen
< moves d3 c4 f5 e6
> play f5
< ok
> go movetime 200
< bestmove f6 score +0.31 depth 12 nodes 214503 nps 1072515 pv f6 e6 d6
> undo
< ok
> status
< status ..........................ox....xo.......................... b 2 2 60
> book off
< ok
> quit
```

## Errors

Anything the engine cannot execute answers a single line starting with `error`:

```
error illegal move a1
error unknown command "frobnicate"
error pass is only legal when blocked
```

The Python client raises `othello.engine.EngineError` for these lines, so a
mistake in the caller never turns into a silent no-op.

## Conventions

* Squares use standard algebraic names, `a1` at the bottom left, rank 1 at the
  bottom. Internally, bit 0 is a1 and bit 63 is h8.
* Scores are always from the point of view of the side to move. Negate them to
  compare from the opponent's side.
* `pass` is a real command: the engine does not advance a blocked position on
  its own. Clients must send `pass` after `bestmove pass` before asking for the
  next move.

## Versioning

The protocol is versioned with the engine binary. New optional arguments and
new commands may be added; existing commands keep their meaning. Clients should
ignore unknown leading words in a response rather than assuming the exact set of
fields.
