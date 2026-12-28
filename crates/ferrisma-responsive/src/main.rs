//! One local request per process. Never emit a partial variant set on a planning or codec error.

use std::io::{self, Read, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Retain typed rejection reasons and cap malformed request diagnostics.
            eprintln!("ferrisma-responsive: {:.512}", format!("{error:?}"));
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    // Includes base64 overhead and room for the framing parameters.
    const MAX_JSON: u64 = 44 << 20;
    let mut json = Vec::new();
    io::stdin()
        .lock()
        .take(MAX_JSON + 1)
        .read_to_end(&mut json)?;
    if json.len() as u64 > MAX_JSON {
        return Err("responsive request exceeds 44 MiB".into());
    }
    let request = serde_json::from_slice(&json)?;
    drop(json);
    let response = match std::env::var_os("FERRISMA_CACHE_DIR") {
        Some(dir) => ferrisma_responsive::render_cached(request, std::path::Path::new(&dir))?,
        None => ferrisma_responsive::render(request)?,
    };
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &response)?;
    stdout.flush()?;
    Ok(())
}
