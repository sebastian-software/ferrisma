use std::{env, process::ExitCode, time::Instant};

use ferrisma_unsafe_ratchet::{
    BASELINE, CHECK, REPORT, WRITE, against, check, measure_crate, repository, summary, write,
};

const USAGE: &str = "usage: ferrisma-unsafe-ratchet [--write] [--base REVISION]
  (no argument)    measure crates/aom/src and compare with the committed baseline and UNSAFE.md
  --write          record the measurement; refuses a regression
  --base REVISION  also require that the committed baseline is no worse than REVISION's";

fn run(args: &[String]) -> Result<(), String> {
    let mut record = false;
    let mut base = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--write" if !record => record = true,
            "--base" if base.is_none() => {
                base = Some(
                    args.next()
                        .filter(|revision| !revision.starts_with("--"))
                        .ok_or("missing value for --base")?,
                );
            }
            _ => return Err(format!("unknown or repeated argument: {arg}\n{USAGE}")),
        }
    }
    let root = repository();
    let start = Instant::now();
    let tree = measure_crate(&root)?;
    let seconds = start.elapsed().as_secs_f64();
    print!("{}", summary(&tree));
    println!(
        "  measured {} files in {seconds:.1} s; {} test-only files left out",
        tree.modules.len(),
        tree.test_files.len()
    );
    if record {
        let changed = write(&root, &tree)?;
        if changed.is_empty() {
            println!("{BASELINE} and {REPORT} are up to date");
        }
        for path in changed {
            println!("wrote {path}");
        }
    } else {
        check(&root, &tree)?;
        println!(
            "the source matches {BASELINE} and {REPORT} ({CHECK}; record progress with {WRITE})"
        );
    }
    if let Some(revision) = base {
        if against(&root, revision)? {
            println!("{BASELINE} is no worse than at {revision}");
        } else {
            println!("{revision} has no {BASELINE}: nothing to compare with");
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("unsafe-ratchet: {error}");
            ExitCode::FAILURE
        }
    }
}
