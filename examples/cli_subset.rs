//! The `ferrisma` command line with any feature subset, for benchmarks on
//! targets where the full `cli` feature set does not build (the AVIF ports
//! support only the native targets in `docs/supported-matrix.md`) or where a
//! benchmark leaves AVIF out.
//!
//! It runs exactly what `src/bin/ferrisma.rs` runs; formats whose features
//! are not enabled report `FeatureDisabled`. Example without AVIF:
//!
//! ```sh
//! cargo build --release -p ferrisma --example cli_subset \
//!   --no-default-features --features jpeg-read,webp-read,webp-write,jpeg-xl-read,jpeg-xl-write,icc
//! ```

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    ferrisma::cli::main(&args, None)
}
