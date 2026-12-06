//! A fast Othello (Reversi, 8x8) engine.
//!
//! The crate is built around four pieces:
//!
//! * [`bitboard::Position`] — two 64-bit boards, shift-based move generation;
//! * [`eval::Evaluator`] — handcrafted evaluation with tunable weights;
//! * [`search::Searcher`] — iterative deepening PVS with a transposition table,
//!   late move reductions and an exact endgame solver;
//! * [`protocol::Session`] — the line-based text protocol used by the tooling.
//!
//! Everything is dependency-free so the engine builds with a single
//! `cargo build --release`.

pub mod bitboard;
pub mod book;
pub mod eval;
pub mod protocol;
pub mod search;
pub mod tt;
pub mod zobrist;

pub use bitboard::Position;
pub use book::OpeningBook;
pub use eval::{Evaluator, Weights};
pub use search::{Limits, SearchResult, Searcher};
