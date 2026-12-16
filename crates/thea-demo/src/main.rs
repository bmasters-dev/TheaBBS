//! `thea-demo <board-folder> [--media <folder>] [--seed <n>]`: fills a new
//! board (made with `thea-admin init`, not running) with the Cloud Nine
//! demo's members, forums, files, chat and the rest.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;
use thea_demo::people::{ADMIN, DEMO, PASSWORD};

const USAGE: &str = "usage: thea-demo <board folder> [--media <folder>] [--seed <n>] [--verbose]

Fills a new board, made with `thea-admin init` and not running, with the
Cloud Nine BBS demo: half a year of members, forums, files, chat and the
rest. --media names the folder demo/cloud-nine/make_media.py makes (with
manifest.json); without it, a few pictures, tunes and notes are made here.
The same --seed makes the same board.";

fn parse(args: Vec<String>) -> Result<thea_demo::Options, String> {
    let mut board = None;
    let mut media = None;
    let mut seed = thea_demo::SEED;
    let mut verbose = false;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--media" => media = Some(PathBuf::from(it.next().ok_or("--media needs a folder")?)),
            "--seed" => {
                let n = it.next().ok_or("--seed needs a number")?;
                seed = n.parse().map_err(|_| format!("--seed {n:?} is not a number"))?;
            }
            "--verbose" | "-v" => verbose = true,
            "--help" | "-h" | "help" => return Err(USAGE.into()),
            other if other.starts_with("--") => return Err(format!("{other}: not an option\n\n{USAGE}")),
            other if board.is_none() => board = Some(PathBuf::from(other)),
            other => return Err(format!("{other}: one board folder only\n\n{USAGE}")),
        }
    }
    Ok(thea_demo::Options {
        board: board.ok_or(USAGE)?,
        media,
        seed,
        verbose,
        now: None,
    })
}

#[tokio::main]
async fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1).collect()) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let started = Instant::now();
    match thea_demo::run(&options).await {
        Ok(counts) => {
            println!(
                "Filled {} with the Cloud Nine demo (seed {}):",
                options.board.display(),
                options.seed
            );
            for (what, n) in &counts {
                println!("  {n:>6}  {what}");
            }
            println!(
                "\nTook {:.1} seconds.\n\nSign in as the admin {ADMIN:?} or the member {DEMO:?}, both with the password {PASSWORD:?}.",
                started.elapsed().as_secs_f64()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("thea-demo: {e}");
            ExitCode::FAILURE
        }
    }
}
