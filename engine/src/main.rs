//! Command line entry point.
//!
//! Usage:
//! ```text
//! othello-engine [--hash MEGABYTES] [--solver-empties N] [--book FILE]
//!                [--weights FILE] [--no-lmr] [--bench]
//! ```
//!
//! Without `--bench` the process speaks the text protocol on stdin/stdout.

use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use othello_engine::book::OpeningBook;
use othello_engine::eval::Weights;
use othello_engine::protocol::Session;
use othello_engine::search::{Limits, Searcher};
use othello_engine::{
    bitboard::{random_playout, Position},
    zobrist::{SplitMix64, Zobrist},
};

const USAGE: &str = "\
othello-engine 0.1.0

Options:
  --hash MB            transposition table size in megabytes (default 64)
  --solver-empties N   switch to the exact solver at N empty squares (default 22)
  --book FILE          load an opening book
  --weights FILE       load evaluation weights
  --no-lmr             disable late move reductions
  --bench              run a fixed benchmark instead of the protocol
  -h, --help           show this help
";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut hash_mb = 64usize;
    let mut solver_empties = 22u32;
    let mut book_path: Option<PathBuf> = None;
    let mut weights_path: Option<PathBuf> = None;
    let mut bench = false;
    let mut use_lmr = true;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--hash" => {
                let value = args.next().ok_or("--hash needs a value")?;
                hash_mb = value
                    .parse()
                    .map_err(|_| format!("bad hash size {value:?}"))?;
            }
            "--solver-empties" => {
                let value = args.next().ok_or("--solver-empties needs a value")?;
                solver_empties = value
                    .parse()
                    .map_err(|_| format!("bad solver size {value:?}"))?;
            }
            "--book" => book_path = Some(PathBuf::from(args.next().ok_or("--book needs a path")?)),
            "--weights" => {
                weights_path = Some(PathBuf::from(args.next().ok_or("--weights needs a path")?));
            }
            "--no-lmr" => use_lmr = false,
            "--bench" => bench = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(());
            }
            other => return Err(format!("unknown argument {other:?}\n\n{USAGE}")),
        }
    }

    let mut searcher = Searcher::new(hash_mb);
    searcher.solver_empties = solver_empties;
    searcher.use_lmr = use_lmr;
    if let Some(path) = &weights_path {
        searcher.eval = othello_engine::eval::Evaluator::new(Weights::load(path)?);
    }

    if bench {
        return run_bench(&mut searcher);
    }

    let book = match &book_path {
        Some(path) => Some(OpeningBook::load(path, Zobrist::new())?),
        None => None,
    };
    let mut session = Session::new(searcher, book);
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut output = BufWriter::new(stdout.lock());
    session
        .run(stdin.lock(), &mut output)
        .map_err(|err| format!("protocol error: {err}"))?;
    output.flush().map_err(|err| format!("cannot flush: {err}"))
}

fn run_bench(searcher: &mut Searcher) -> Result<(), String> {
    // Positions come from seeded random playouts, so the benchmark is
    // reproducible without shipping a game database.
    let cases: [(&str, usize, u32); 4] = [
        ("startpos", 0, 8),
        ("opening", 12, 8),
        ("midgame", 28, 9),
        ("late", 46, 12),
    ];
    let mut rng = SplitMix64::new(0xBEEF_CAFE_D00D_1234);
    println!("bench depth nodes nps ms score move");
    let mut total_nodes = 0u64;
    let mut total_ms = 0u128;
    for (name, plies, depth) in cases {
        let pos = random_playout(Position::start(), plies, &mut rng);
        let result = searcher.search(
            &pos,
            Limits {
                depth: Some(depth),
                ..Default::default()
            },
        );
        total_nodes += result.nodes;
        total_ms += result.elapsed_ms;
        println!(
            "{} {} {} {} {} {:+.2} {}",
            name,
            result.depth,
            result.nodes,
            result.nps(),
            result.elapsed_ms,
            result.score_discs(),
            result
                .best_move
                .map(Position::square_name)
                .unwrap_or_else(|| "pass".into())
        );
    }
    let nps = (total_nodes as u128 * 1000 / total_ms.max(1)) as u64;
    println!("total {} {} {}", total_nodes, total_ms, nps);
    Ok(())
}
