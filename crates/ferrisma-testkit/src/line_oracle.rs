//! Line-oriented request/response oracle subprocess runner.
//!
//! Feeds newline-delimited requests on stdin from a background thread while
//! draining stdout/stderr so large request corpora cannot deadlock on pipe
//! capacity, and checks the child's exit status **before** reporting any stdin
//! write error so an oracle crash or signal is never masked by `EPIPE`
//! (issue #252).

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// Runs `requests` (one per line) through the oracle executable at `path`,
/// returning one response line per request.
///
/// `env` holds extra environment variables applied to the child process.
/// `what` is a human-readable label included in failure diagnostics.
///
/// # Panics
///
/// Panics if the executable cannot be started, exits with a non-zero status,
/// fails to accept all requests, prints non-UTF-8 output, or returns a
/// different number of lines than `requests.len()`.
#[must_use]
pub fn run_lines(
    path: &Path,
    requests: &[String],
    env: &[(&str, &str)],
    what: &str,
) -> Vec<String> {
    if requests.is_empty() {
        return Vec::new();
    }
    let mut command = Command::new(path);
    for &(key, value) in env {
        command.env(key, value);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("start the {what} {}: {e}", path.display()));
    let mut input = child.stdin.take().expect("piped stdin");
    let mut payload = requests.join("\n");
    payload.push('\n');
    let (output, write_result) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || input.write_all(payload.as_bytes()));
        let output = child
            .wait_with_output()
            .unwrap_or_else(|e| panic!("wait for the {what} {}: {e}", path.display()));
        let write_result = writer
            .join()
            .unwrap_or_else(|_| panic!("join the {what} input writer"));
        (output, write_result)
    });
    // Check exit status first: an oracle that dies early (signal, exception,
    // assertion) also breaks the request pipe, and the write error alone would
    // hide the cause (#252).
    let response_lines = output
        .stdout
        .iter()
        .copied()
        .fold(0usize, |count, b| count + usize::from(b == b'\n'));
    assert!(
        output.status.success(),
        "{what} {} failed ({}) after {response_lines} response lines; write: {:?}; stderr: {}",
        path.display(),
        output.status,
        write_result.as_ref().err(),
        String::from_utf8_lossy(&output.stderr)
    );
    write_result.unwrap_or_else(|e| panic!("write the {what} requests: {e}"));
    let text = String::from_utf8(output.stdout)
        .unwrap_or_else(|e| panic!("{what} printed non-UTF-8 output: {e}"));
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    assert_eq!(lines.len(), requests.len(), "{what} response count");
    lines
}

#[cfg(test)]
mod tests {
    use super::run_lines;
    use std::path::Path;

    #[test]
    fn empty_requests_does_not_spawn() {
        let lines = run_lines(
            Path::new("/nonexistent/oracle/binary"),
            &[],
            &[],
            "unused oracle",
        );
        assert_eq!(lines, Vec::<String>::new());
    }

    #[cfg(unix)]
    struct TempScript {
        path: std::path::PathBuf,
    }

    #[cfg(unix)]
    impl TempScript {
        fn new(name: &str, body: &str) -> Self {
            use std::io::Write as _;
            use std::os::unix::fs::OpenOptionsExt as _;
            use std::sync::atomic::{AtomicU64, Ordering};

            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let pid = std::process::id();
            for _ in 0..64 {
                let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
                let unique = format!("ferrisma-testkit-{name}-{pid}-{seq}.sh");
                let path = std::env::temp_dir().join(unique);
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o700)
                    .open(&path)
                {
                    Ok(mut file) => {
                        file.write_all(format!("#!/bin/sh\n{body}\n").as_bytes())
                            .expect("write temp script");
                        return Self { path };
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(err) => panic!("create temp script {}: {err}", path.display()),
                }
            }
            panic!("exhausted unique temp script names for {name}");
        }
    }

    #[cfg(unix)]
    impl Drop for TempScript {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    #[cfg(unix)]
    #[test]
    fn echoes_lines_with_env() {
        let script = TempScript::new(
            "echo-env",
            "while IFS= read -r line; do printf '%s:%s\\n' \"$FERRISMA_TK_LINE_TEST\" \"$line\"; done",
        );
        let requests = vec!["alpha".to_owned(), "beta".to_owned()];
        let responses = run_lines(
            &script.path,
            &requests,
            &[("FERRISMA_TK_LINE_TEST", "env-ok")],
            "echo-env oracle",
        );
        assert_eq!(responses, vec!["env-ok:alpha", "env-ok:beta"]);
    }

    #[cfg(unix)]
    #[test]
    fn reports_exit_status_before_broken_pipe() {
        // Exit immediately with a distinct stderr marker without reading stdin,
        // while the parent feeds >256 KiB to force an EPIPE on the writer thread.
        let script = TempScript::new(
            "fail-early",
            "printf 'fatal: oracle crashed\\n' >&2\nexit 42",
        );
        let requests: Vec<String> = (0..8192)
            .map(|i| format!("req-{i:04}-padding-0123456789abcdef0123456789abcdef"))
            .collect();
        let panic = std::panic::catch_unwind(|| {
            let _ = run_lines(&script.path, &requests, &[], "crashing oracle");
        })
        .expect_err("expected panic on failing child");
        let message = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("");
        assert!(
            message.contains("crashing oracle")
                && message.contains("failed (")
                && message.contains("fatal: oracle crashed"),
            "expected exit-status and stderr diagnostic first, got: {message}"
        );
    }
}
