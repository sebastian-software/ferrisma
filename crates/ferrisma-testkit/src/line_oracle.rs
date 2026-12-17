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
    #[test]
    fn echoes_lines_with_env() {
        let requests = vec!["alpha".to_owned(), "beta".to_owned()];
        let responses = run_lines(
            Path::new("/bin/cat"),
            &requests,
            &[("FERRISMA_TK_LINE_TEST", "1")],
            "cat oracle",
        );
        assert_eq!(responses, requests);
    }

    #[cfg(unix)]
    #[test]
    fn reports_exit_status_before_broken_pipe() {
        // Feed enough data to overflow the pipe buffer while the child exits immediately
        // with non-zero status and an explicit stderr message.
        let requests: Vec<String> = (0..2048)
            .map(|i| format!("req-{i:04}-padding-0123456789"))
            .collect();
        let false_bin = if Path::new("/usr/bin/false").is_file() {
            Path::new("/usr/bin/false")
        } else {
            Path::new("/bin/false")
        };
        let panic = std::panic::catch_unwind(|| {
            let _ = run_lines(false_bin, &requests, &[], "crashing oracle");
        })
        .expect_err("expected panic on failing child");
        let message = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("");
        assert!(
            message.contains("crashing oracle") && message.contains("failed ("),
            "expected exit-status diagnostic first, got: {message}"
        );
    }
}
