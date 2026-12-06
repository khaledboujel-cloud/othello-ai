//! Line-based text protocol.
//!
//! The protocol is deliberately small: one command per line, one response per
//! command, no state hidden from the client. It is the only interface the Python
//! tooling (arena, arena book generator, human CLI) uses, which keeps the engine
//! free of bindings and makes it trivially scriptable from any language.
//!
//! See `docs/protocol.md` for the full command reference.

use std::io::{BufRead, Write};

use crate::bitboard::{square_name, squares, Position};
use crate::book::OpeningBook;
use crate::search::{Limits, Searcher};

const NAME: &str = "othello-engine 0.1.0";

/// One interactive game session.
pub struct Session {
    pos: Position,
    history: Vec<Position>,
    searcher: Searcher,
    book: Option<OpeningBook>,
    use_book: bool,
}

impl Session {
    pub fn new(searcher: Searcher, book: Option<OpeningBook>) -> Self {
        Session {
            pos: Position::start(),
            history: Vec::new(),
            searcher,
            book,
            use_book: true,
        }
    }

    /// Execute one request. Returns `None` when the session should end.
    pub fn handle(&mut self, request: &str) -> Option<String> {
        let request = request.trim();
        if request.is_empty() || request.starts_with('#') {
            return Some(String::new());
        }
        let mut fields = request.split_whitespace();
        let command = fields.next().unwrap_or_default().to_ascii_lowercase();

        match command.as_str() {
            "name" | "id" => Some(NAME.to_string()),
            "new" => {
                self.pos = Position::start();
                self.history.clear();
                Some("ok".into())
            }
            "setboard" => Some(self.set_board(fields)),
            "play" | "move" => Some(self.play(fields)),
            "pass" => {
                if !self.pos.must_pass() {
                    return Some("error pass is only legal when blocked".into());
                }
                self.history.push(self.pos);
                self.pos = self.pos.pass();
                Some("ok".into())
            }
            "gen" | "moves" => Some(format!("moves {}", self.moves_string())),
            "go" => Some(self.go(fields)),
            "eval" => {
                let score = self.searcher.eval.evaluate(&self.pos) as f32 / 100.0;
                Some(format!("eval {score:+.2}"))
            }
            "undo" => match self.history.pop() {
                Some(previous) => {
                    self.pos = previous;
                    Some("ok".into())
                }
                None => Some("error nothing to undo".into()),
            },
            "perft" => Some(self.perft(fields)),
            "book" => {
                self.use_book = match fields.next() {
                    Some("off") => false,
                    Some("on") | None => true,
                    Some(other) => return Some(format!("error book takes on or off, got {other}")),
                };
                Some("ok".into())
            }
            "status" => Some(self.status()),
            "help" => Some(
                "commands: name new setboard play pass gen go eval undo perft book status quit"
                    .into(),
            ),
            "quit" | "exit" => None,
            other => Some(format!("error unknown command {other:?}")),
        }
    }

    /// Serve requests until `quit` or end of input.
    pub fn run<R: BufRead, W: Write>(
        &mut self,
        mut input: R,
        output: &mut W,
    ) -> std::io::Result<()> {
        let mut line = String::new();
        loop {
            line.clear();
            if input.read_line(&mut line)? == 0 {
                return Ok(());
            }
            match self.handle(&line) {
                Some(response) => {
                    if !response.is_empty() {
                        writeln!(output, "{response}")?;
                        output.flush()?;
                    }
                }
                None => return Ok(()),
            }
        }
    }

    fn set_board<'a>(&mut self, mut fields: impl Iterator<Item = &'a str>) -> String {
        let board = fields.next().unwrap_or_default();
        let side = fields.next().unwrap_or("b");
        let black_to_move = match side.to_ascii_lowercase().as_str() {
            "b" | "black" | "x" => true,
            "w" | "white" | "o" => false,
            other => return format!("error side must be b or w, got {other}"),
        };
        match Position::from_board_string(board, black_to_move) {
            Ok(pos) => {
                self.pos = pos;
                self.history.clear();
                "ok".into()
            }
            Err(err) => format!("error {err}"),
        }
    }

    fn play<'a>(&mut self, mut fields: impl Iterator<Item = &'a str>) -> String {
        let Some(name) = fields.next() else {
            return "error play needs a square".into();
        };
        let mv = match Position::parse_square(name) {
            Ok(mv) => mv,
            Err(err) => return format!("error {err}"),
        };
        if self.pos.legal_moves() & mv == 0 {
            return format!("error illegal move {name}");
        }
        let next = self.pos.play(mv).expect("checked above");
        self.history.push(self.pos);
        self.pos = next;
        "ok".into()
    }

    fn moves_string(&self) -> String {
        squares(self.pos.legal_moves())
            .map(square_name)
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn go<'a>(&mut self, mut fields: impl Iterator<Item = &'a str>) -> String {
        let mut limits = Limits::default();
        while let Some(field) = fields.next() {
            let value = fields.next();
            match (field, value) {
                ("depth", Some(value)) => match value.parse() {
                    Ok(depth) => limits.depth = Some(depth),
                    Err(_) => return format!("error bad depth {value}"),
                },
                ("movetime", Some(value)) => match value.parse() {
                    Ok(ms) => limits.movetime_ms = Some(ms),
                    Err(_) => return format!("error bad movetime {value}"),
                },
                ("nodes", Some(value)) => match value.parse() {
                    Ok(nodes) => limits.nodes = Some(nodes),
                    Err(_) => return format!("error bad nodes {value}"),
                },
                _ => return format!("error bad go argument {field}"),
            }
        }

        if self.pos.legal_moves() == 0 {
            if self.pos.is_terminal() {
                return format!(
                    "bestmove none score {:+.2} depth 0 nodes 0 nps 0",
                    self.pos.disc_diff() as f32
                );
            }
            return "bestmove pass".into();
        }

        if self.use_book {
            if let Some(book) = self.book.as_mut() {
                if let Some(mv) = book.pick(&self.pos) {
                    return format!(
                        "bestmove {} book",
                        square_name(mv.trailing_zeros() as usize)
                    );
                }
            }
        }

        let result = self.searcher.search(&self.pos, limits);
        let Some(mv) = result.best_move.or_else(|| {
            // Defence in depth: a pass is only correct when no move exists.
            squares(self.pos.legal_moves())
                .next()
                .map(|square| 1u64 << square)
        }) else {
            return "bestmove pass".into();
        };
        let pv = Searcher::format_pv(&result.pv);
        format!(
            "bestmove {} score {:+.2} depth {} nodes {} nps {} pv {}",
            square_name(mv.trailing_zeros() as usize),
            result.score_discs(),
            result.depth,
            result.nodes,
            result.nps(),
            pv
        )
    }

    fn perft<'a>(&mut self, mut fields: impl Iterator<Item = &'a str>) -> String {
        let depth = fields
            .next()
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(1);
        if depth > 12 {
            return "error perft depth is capped at 12".into();
        }
        let nodes = crate::bitboard::perft(&self.pos, depth);
        format!("perft {nodes}")
    }

    fn status(&self) -> String {
        let (mine, theirs) = self.pos.disc_counts();
        let side = if self.pos.side == 0 { "b" } else { "w" };
        format!(
            "status {} {} {} {} {}",
            self.pos.to_board_string(),
            side,
            mine,
            theirs,
            self.pos.empties()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session::new(Searcher::new(2), None)
    }

    #[test]
    fn name_and_new_work() {
        let mut session = session();
        assert!(session
            .handle("name")
            .unwrap()
            .starts_with("othello-engine"));
        assert_eq!(session.handle("new").unwrap(), "ok");
        assert_eq!(session.handle("").unwrap(), "");
    }

    #[test]
    fn gen_lists_four_starting_moves() {
        let mut session = session();
        let response = session.handle("gen").unwrap();
        let moves: Vec<&str> = response.split_whitespace().skip(1).collect();
        assert_eq!(moves.len(), 4);
        for expected in ["d3", "c4", "f5", "e6"] {
            assert!(moves.contains(&expected), "missing {expected}");
        }
    }

    #[test]
    fn play_updates_the_position_and_rejects_illegal_moves() {
        let mut session = session();
        assert_eq!(session.handle("play d3").unwrap(), "ok");
        assert!(session.handle("play d3").unwrap().starts_with("error"));
        assert!(session.handle("play a1").unwrap().starts_with("error"));
        assert_eq!(session.handle("undo").unwrap(), "ok");
        assert_eq!(session.handle("gen").unwrap().split_whitespace().count(), 5);
        assert!(session.handle("undo").unwrap().starts_with("error"));
    }

    #[test]
    fn go_returns_a_legal_move() {
        let mut session = session();
        let response = session.handle("go depth 2").unwrap();
        let mv = response.split_whitespace().nth(1).unwrap();
        assert!(
            ["d3", "c4", "f5", "e6"].contains(&mv),
            "unexpected move {mv}"
        );
        assert!(response.contains("depth 2"));
    }

    #[test]
    fn setboard_round_trips_through_status() {
        let mut session = session();
        let board = Position::start().to_board_string();
        let response = session.handle(&format!("setboard {board} b")).unwrap();
        assert_eq!(response, "ok");
        let status = session.handle("status").unwrap();
        assert!(status.contains(&board), "board not preserved: {status}");
    }

    #[test]
    fn setboard_rejects_bad_input() {
        let mut session = session();
        assert!(session
            .handle("setboard abc b")
            .unwrap()
            .starts_with("error"));
        assert!(session
            .handle("setboard ............................................................. z")
            .unwrap()
            .starts_with("error"));
    }

    #[test]
    fn perft_matches_known_values() {
        let mut session = session();
        assert_eq!(session.handle("perft 1").unwrap(), "perft 4");
        assert_eq!(session.handle("perft 4").unwrap(), "perft 244");
        assert_eq!(session.handle("perft 6").unwrap(), "perft 8200");
        assert!(session.handle("perft 13").unwrap().starts_with("error"));
    }

    #[test]
    fn pass_is_rejected_when_moves_exist() {
        let mut session = session();
        assert!(session.handle("pass").unwrap().starts_with("error"));
        assert_eq!(session.handle("gen").unwrap().split_whitespace().count(), 5);
    }

    #[test]
    fn unknown_commands_are_reported() {
        let mut session = session();
        assert!(session
            .handle("frobnicate")
            .unwrap()
            .starts_with("error unknown command"));
        assert!(session.handle("quit").is_none());
    }
}
