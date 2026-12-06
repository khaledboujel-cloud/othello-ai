"""Client for the Rust engine's text protocol.

The Python side never links against the engine: it starts the binary once and
talks to it over stdin/stdout. That keeps the tooling readable and makes the
engine reusable from any language, at the cost of one process per session.
"""

from __future__ import annotations

import os
import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path

DEFAULT_TIMEOUT_SECONDS = 120.0

_REPO_ROOT = Path(__file__).resolve().parents[2]
_BUILD_CANDIDATES = (
    _REPO_ROOT / "target" / "release" / "othello-engine.exe",
    _REPO_ROOT / "target" / "release" / "othello-engine",
    _REPO_ROOT / "target" / "debug" / "othello-engine.exe",
    _REPO_ROOT / "target" / "debug" / "othello-engine",
)


class EngineError(RuntimeError):
    """Raised when the engine rejects a command or the process dies."""


@dataclass(frozen=True)
class SearchInfo:
    """Parsed response to a ``go`` command."""

    move: str | None
    score: float | None = None
    depth: int = 0
    nodes: int = 0
    nps: int = 0
    pv: tuple[str, ...] = ()
    from_book: bool = False


def find_engine(explicit: str | Path | None = None) -> Path:
    """Locate the engine binary.

    Order: explicit argument, ``OTHELLO_ENGINE`` environment variable, build
    directories inside the repository, then ``PATH``.
    """
    if explicit is not None:
        path = Path(explicit)
        if not path.exists():
            raise FileNotFoundError(f"engine binary not found: {path}")
        return path

    from_env = os.environ.get("OTHELLO_ENGINE")
    if from_env:
        path = Path(from_env)
        if not path.exists():
            raise FileNotFoundError(f"OTHELLO_ENGINE points to a missing file: {path}")
        return path

    for candidate in _BUILD_CANDIDATES:
        if candidate.exists():
            return candidate

    on_path = shutil.which("othello-engine")
    if on_path:
        return Path(on_path)

    raise FileNotFoundError(
        "could not find the engine; build it with `cargo build --release` or set OTHELLO_ENGINE"
    )


class Engine:
    """A running engine process driven by the line protocol."""

    def __init__(
        self,
        binary: str | Path | None = None,
        *,
        book: str | Path | None = None,
        weights: str | Path | None = None,
        hash_mb: int = 64,
        solver_empties: int = 22,
        extra_args: tuple[str, ...] = (),
        timeout: float = DEFAULT_TIMEOUT_SECONDS,
    ) -> None:
        self.binary = find_engine(binary)
        args: list[str] = [str(self.binary), "--hash", str(hash_mb)]
        if solver_empties:
            args += ["--solver-empties", str(solver_empties)]
        if book:
            args += ["--book", str(book)]
        if weights:
            args += ["--weights", str(weights)]
        args.extend(extra_args)

        self._timeout = timeout
        self._process = subprocess.Popen(
            args,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
        )

    # -- lifecycle ---------------------------------------------------------

    def __enter__(self) -> Engine:
        return self

    def __exit__(self, *_exc_info: object) -> None:
        self.close()

    def close(self) -> None:
        process = self._process
        if process.poll() is not None:
            return
        try:
            if process.stdin:
                process.stdin.write("quit\n")
                process.stdin.flush()
            process.wait(timeout=5)
        except (OSError, subprocess.TimeoutExpired):
            process.kill()
            process.wait(timeout=5)

    def _request(self, command: str) -> str:
        process = self._process
        if process.poll() is not None:
            stderr = process.stderr.read() if process.stderr else ""
            raise EngineError(f"engine exited with {process.returncode}: {stderr.strip()}")
        assert process.stdin is not None and process.stdout is not None
        try:
            process.stdin.write(command + "\n")
            process.stdin.flush()
        except OSError as err:
            raise EngineError(f"cannot write to the engine: {err}") from err

        response = process.stdout.readline()
        if not response:
            stderr = process.stderr.read() if process.stderr else ""
            raise EngineError(f"engine stopped responding to {command!r}: {stderr.strip()}")
        response = response.rstrip("\r\n")
        if response.startswith("error"):
            raise EngineError(response)
        return response

    # -- commands ----------------------------------------------------------

    def name(self) -> str:
        return self._request("name")

    def new(self) -> None:
        self._request("new")

    def play(self, move: str) -> None:
        # Passing is its own protocol command; the engine rejects `play pass`.
        if move in {"pass", "ps"}:
            self._request("pass")
        else:
            self._request(f"play {move}")

    def set_board(self, board_string: str, black_to_move: bool = True) -> None:
        self._request(f"setboard {board_string} {'b' if black_to_move else 'w'}")

    def moves(self) -> tuple[str, ...]:
        response = self._request("gen")
        return tuple(response.split()[1:])

    def undo(self) -> None:
        self._request("undo")

    def evaluate(self) -> float:
        return float(self._request("eval").split()[1])

    def perft(self, depth: int) -> int:
        return int(self._request(f"perft {depth}").split()[1])

    def status(self) -> tuple[str, str, int, int, int]:
        """Board string, side to move, own discs, opponent discs, empties."""
        fields = self._request("status").split()
        return fields[1], fields[2], int(fields[3]), int(fields[4]), int(fields[5])

    def go(
        self,
        *,
        depth: int | None = None,
        movetime_ms: int | None = None,
        nodes: int | None = None,
    ) -> SearchInfo:
        parts = ["go"]
        if depth is not None:
            parts += ["depth", str(depth)]
        if movetime_ms is not None:
            parts += ["movetime", str(movetime_ms)]
        if nodes is not None:
            parts += ["nodes", str(nodes)]
        if len(parts) == 1:
            raise ValueError("go needs at least one limit")

        response = self._request(" ".join(parts))
        return parse_search_info(response)


def parse_search_info(response: str) -> SearchInfo:
    """Parse ``bestmove d3 score +0.43 depth 8 nodes 5700 nps 2850000 pv ...``."""
    if not response.startswith("bestmove"):
        raise EngineError(f"unexpected search response: {response!r}")

    tokens = response.split()
    move = tokens[1]
    if move in ("none", "pass"):
        move = None if move == "none" else move

    fields: dict[str, str] = {}
    pv: list[str] = []
    index = 2
    while index < len(tokens):
        key = tokens[index]
        if key == "pv":
            pv = tokens[index + 1 :]
            break
        if index + 1 >= len(tokens):
            break
        fields[key] = tokens[index + 1]
        index += 2

    score = float(fields["score"]) if "score" in fields else None
    return SearchInfo(
        move=move,
        score=score,
        depth=int(fields.get("depth", 0)),
        nodes=int(fields.get("nodes", 0)),
        nps=int(fields.get("nps", 0)),
        pv=tuple(pv),
        from_book="book" in tokens,
    )
