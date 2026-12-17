//! Key-value oracle discovery and subprocess probe execution.
//!
//! Used by the `libjpeg-turbo-rs` and `libwebp-rs` differential test suites to
//! locate a built C oracle variant, run probe executables without stdin/stdout
//! pipe deadlocks, and parse ordered `key=value` observations.

use std::ffi::{OsStr, OsString};
use std::fmt::Display;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use crate::digest::hex_encode;

/// Environment contract for locating a built oracle variant directory.
#[derive(Clone, Copy, Debug)]
pub struct OracleEnv<'a> {
    /// Environment variable naming the variant directory (e.g. `LIBJPEG_ORACLE_DIR`).
    pub env_var: &'a str,
    /// Command shown in skip/failure hints to build the oracle.
    pub build_hint: &'a str,
    /// Example variant path shown in skip/failure hints.
    pub default_dir: &'a str,
    /// Whether an unset `env_var` must fail (e.g. `cfg!(feature = "oracle")`)
    /// rather than print a skip message and return `None`.
    pub required: bool,
}

impl OracleEnv<'_> {
    /// Locates the oracle variant directory named by `self.env_var`, resolving
    /// relative paths against `root`.
    ///
    /// # Panics
    ///
    /// Panics if `self.env_var` is unset while `self.required` is true, or if
    /// the resolved directory does not contain `oracle.json`.
    #[must_use]
    pub fn locate(&self, test: &str, root: &Path) -> Option<PathBuf> {
        let Some(value) = std::env::var_os(self.env_var) else {
            let reason = format!(
                "{} is unset; build the oracle with `{}` and set {}={}",
                self.env_var, self.build_hint, self.env_var, self.default_dir
            );
            assert!(
                !self.required,
                "{test}: the oracle feature requires the oracle: {reason}"
            );
            eprintln!("skipped {test}: {reason}");
            return None;
        };
        let directory = root.join(value);
        assert!(
            directory.join("oracle.json").is_file(),
            "{}={} holds no oracle build; run {}",
            self.env_var,
            directory.display(),
            self.build_hint
        );
        Some(directory)
    }
}

/// Returns whether `<directory>/oracle.json` records a SIMD oracle build.
///
/// # Panics
///
/// Panics if `oracle.json` cannot be read.
#[must_use]
pub fn oracle_manifest_is_simd(directory: &Path) -> bool {
    let manifest =
        std::fs::read_to_string(directory.join("oracle.json")).expect("oracle.json is readable");
    manifest.contains("\"simd\": true")
}

/// One C oracle probe executable.
#[derive(Clone, Debug)]
pub struct Probe {
    path: PathBuf,
    default_env: Vec<(OsString, OsString)>,
}

impl Probe {
    /// Creates a handle for the probe binary at `path`.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            default_env: Vec::new(),
        }
    }

    /// Attaches a default environment variable passed to every invocation of
    /// this probe (can still be overridden or removed by [`Probe::run_env`]).
    #[must_use]
    pub fn with_env(mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.default_env.push((name.into(), value.into()));
        self
    }

    /// Path to the probe executable.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Runs the probe with `args` and `stdin` and collects its output.
    ///
    /// # Panics
    ///
    /// Panics if the probe executable cannot be spawned or waited on.
    #[must_use]
    pub fn run<A: AsRef<OsStr>>(&self, args: &[A], stdin: &[u8]) -> Output {
        self.run_env(args, stdin, &[])
    }

    /// Runs the probe like [`Probe::run`], applying `env` overrides on top of
    /// any default environment variables attached via [`Probe::with_env`]:
    /// `Some(value)` sets the variable and `None` removes it.
    ///
    /// # Panics
    ///
    /// Panics if the probe executable cannot be spawned or waited on.
    #[must_use]
    pub fn run_env<A: AsRef<OsStr>>(
        &self,
        args: &[A],
        stdin: &[u8],
        env: &[(&str, Option<&str>)],
    ) -> Output {
        let mut command = Command::new(&self.path);
        for (name, value) in &self.default_env {
            command.env(name, value);
        }
        for (name, value) in env {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        let mut child = command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("cannot run {}: {error}", self.path.display()));
        let mut input = child.stdin.take().expect("piped stdin");
        // Feed stdin from a second thread so that a probe that writes before it
        // has read everything cannot block on a full pipe.
        let output = std::thread::scope(|scope| {
            scope.spawn(move || {
                // A probe may exit without reading its input; that is not an error here.
                let _ = input.write_all(stdin);
            });
            child.wait_with_output()
        })
        .unwrap_or_else(|error| panic!("cannot wait for {}: {error}", self.path.display()));
        Output {
            probe: self.path.clone(),
            stdout: output.stdout,
            stderr: output.stderr,
            status: output.status,
        }
    }
}

/// The observable result of one probe run.
#[derive(Debug)]
pub struct Output {
    pub probe: PathBuf,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: ExitStatus,
}

impl Output {
    /// Asserts that the probe exited with status 0 and returns `self`.
    ///
    /// # Panics
    ///
    /// Panics if the probe exited with a non-zero status.
    #[allow(
        clippy::must_use_candidate,
        reason = "callers often assert success without chaining the returned reference"
    )]
    pub fn success(&self) -> &Self {
        assert!(
            self.status.success(),
            "{} failed with {}: {}",
            self.probe.display(),
            self.status,
            String::from_utf8_lossy(&self.stderr)
        );
        self
    }

    /// Parses standard output as `key=value` lines, in order.
    ///
    /// # Panics
    ///
    /// Panics if standard output is not UTF-8 or contains a line without `'='`.
    #[must_use]
    pub fn fields(&self) -> Fields {
        let text = std::str::from_utf8(&self.stdout)
            .unwrap_or_else(|_| panic!("{} printed non-UTF-8 output", self.probe.display()));
        let mut fields = Fields::new();
        for line in text.lines() {
            let (key, value) = line.split_once('=').unwrap_or_else(|| {
                panic!(
                    "{} printed a line without '=': {line:?}",
                    self.probe.display()
                )
            });
            fields.0.push((key.to_owned(), value.to_owned()));
        }
        fields
    }
}

/// Ordered `key=value` observations, as printed by a probe or built from the
/// Rust translation's results for comparison.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Fields(pub Vec<(String, String)>);

impl Fields {
    /// Creates an empty field list.
    #[must_use]
    pub fn new() -> Self {
        Self(Vec::new())
    }

    /// Appends a field whose value is printed with `Display`, as probes print integers.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Display) -> Self {
        self.0.push((key.to_owned(), value.to_string()));
        self
    }

    /// Appends a byte string in lowercase hex, as `ProbePrintHex` prints it.
    #[must_use]
    pub fn hex(mut self, key: &str, bytes: &[u8]) -> Self {
        self.0.push((key.to_owned(), hex_encode(bytes)));
        self
    }

    /// The value of the first field named `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// The value of the first field named `key`, parsed as an integer.
    ///
    /// # Panics
    ///
    /// Panics if `key` is absent or its value is not a base-10 `i64`.
    #[must_use]
    pub fn int(&self, key: &str) -> i64 {
        let value = self
            .get(key)
            .unwrap_or_else(|| panic!("missing field {key} in {self:?}"));
        value
            .parse()
            .unwrap_or_else(|_| panic!("field {key}={value} is not an integer"))
    }

    /// The field names, in order.
    #[must_use]
    pub fn keys(&self) -> Vec<&str> {
        self.0.iter().map(|(name, _)| name.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_builder_and_accessors() {
        let fields = Fields::new()
            .with("status", 0)
            .with("note", "a=b")
            .hex("bytes", &[0xde, 0xad, 0x05]);
        assert_eq!(fields.get("status"), Some("0"));
        assert_eq!(fields.int("status"), 0);
        assert_eq!(fields.get("note"), Some("a=b"));
        assert_eq!(fields.get("bytes"), Some("dead05"));
        assert_eq!(fields.get("missing"), None);
        assert_eq!(fields.keys(), vec!["status", "note", "bytes"]);
    }

    #[test]
    fn locate_skips_when_unset_and_optional() {
        let env = OracleEnv {
            env_var: "FERRISMA_TESTKIT_UNSET_ORACLE_VAR_1",
            build_hint: "python3 tools/build_oracle.py",
            default_dir: "build/oracle/release",
            required: false,
        };
        assert!(env.locate("test_case", Path::new(".")).is_none());
    }

    #[test]
    #[should_panic(expected = "the oracle feature requires the oracle")]
    fn locate_panics_when_unset_and_required() {
        let env = OracleEnv {
            env_var: "FERRISMA_TESTKIT_UNSET_ORACLE_VAR_2",
            build_hint: "python3 tools/build_oracle.py",
            default_dir: "build/oracle/release",
            required: true,
        };
        let _ = env.locate("test_case", Path::new("."));
    }

    #[cfg(unix)]
    #[test]
    fn probe_runs_with_default_and_override_env() {
        let probe = Probe::new(PathBuf::from("/bin/sh")).with_env("FERRISMA_TK_DEFAULT", "base");
        let output = probe.run_env(
            &[
                "-c",
                "read line; printf 'in=%s\\ndef=%s\\novr=%s\\n' \"$line\" \"$FERRISMA_TK_DEFAULT\" \"$FERRISMA_TK_OVR\"",
            ],
            b"hello\n",
            &[("FERRISMA_TK_OVR", Some("custom"))],
        );
        let fields = output.success().fields();
        assert_eq!(fields.get("in"), Some("hello"));
        assert_eq!(fields.get("def"), Some("base"));
        assert_eq!(fields.get("ovr"), Some("custom"));

        let removed = probe.run_env(
            &["-c", "printf 'def=%s\\n' \"${FERRISMA_TK_DEFAULT:-unset}\""],
            b"",
            &[("FERRISMA_TK_DEFAULT", None)],
        );
        assert_eq!(removed.success().fields().get("def"), Some("unset"));
    }
}
