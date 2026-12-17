//! Runs the C oracle probes for differential tests (WP0, ADR 0002).
//!
//! `tools/build_oracle.py` builds the pinned libwebp in the reference
//! configuration and compiles every `tools/oracle/probes/<wp>/<name>.c` into
//! `build/oracle/<variant>/probes/<wp>/<name>`. `LIBWEBP_ORACLE_DIR` names that
//! variant directory, for example `build/oracle/release`; a relative path is
//! resolved against the repository root.
//!
//! A test that needs the oracle starts with [`Oracle::locate`]. When the
//! variable is unset the test prints why it is skipped and returns, unless the
//! `oracle` Cargo feature is enabled (as `tools/check.py --oracle` does), in
//! which case it fails. Probes run in separate processes; they print one
//! `key=value` line per observation, integers in decimal and byte strings in
//! lowercase hex, and [`Output::fields`] parses those lines for comparison
//! with the Rust translation's results.
//!
//! Include this file from a test crate with
//! `#[path = "support/oracle.rs"] mod oracle;` (from the C ABI crate's tests
//! in `abi/tests`: `#[path = "../../tests/support/oracle.rs"]`).

#![allow(
    dead_code,
    reason = "each test crate uses a different subset of the helpers"
)]

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

#[allow(
    unused_imports,
    reason = "each test crate uses a different subset of the re-exported helpers"
)]
pub use ferrisma_testkit::oracle::{Fields, Output, Probe};
use ferrisma_testkit::oracle::{OracleEnv, oracle_manifest_is_simd};

/// The environment variable that names the oracle variant directory.
pub const ORACLE_DIR: &str = "LIBWEBP_ORACLE_DIR";

const ORACLE_ENV: OracleEnv<'static> = OracleEnv {
    env_var: ORACLE_DIR,
    build_hint: "python3 tools/build_oracle.py",
    default_dir: "build/oracle/release",
    required: cfg!(feature = "oracle"),
};

/// The port's root directory: the library's package directory, which is also
/// the parent of the C ABI crate's (`abi/`), whose tests include this file.
pub fn repository() -> PathBuf {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = if package.join("upstream.json").is_file() {
        package
    } else {
        package.parent().expect("the C ABI crate lies in the port")
    };
    assert!(
        root.join("upstream.json").is_file(),
        "{} is not the port's root directory",
        root.display()
    );
    root.to_path_buf()
}

/// The pinned `libwebp-test-data` checkout.
pub fn test_data() -> PathBuf {
    repository().join("upstream/libwebp-test-data")
}

/// Every `.webp` file of the pinned test data, sorted by file name.
pub fn test_vectors() -> Vec<PathBuf> {
    let directory = test_data();
    let entries = std::fs::read_dir(&directory).unwrap_or_else(|error| {
        panic!(
            "cannot read {}: {error}; run git submodule update --init",
            directory.display()
        )
    });
    let mut vectors: Vec<PathBuf> = entries
        .map(|entry| entry.expect("test data directory entry").path())
        .filter(|path| path.extension() == Some(OsStr::new("webp")))
        .collect();
    vectors.sort();
    vectors
}

/// A built oracle variant.
pub struct Oracle {
    directory: PathBuf,
}

impl Oracle {
    /// Returns the oracle named by `LIBWEBP_ORACLE_DIR`.
    ///
    /// Without the variable, returns `None` after printing that `test` is
    /// skipped, or panics when the `oracle` feature requires the oracle.
    /// Panics when the variable names a directory that holds no oracle build.
    pub fn locate(test: &str) -> Option<Oracle> {
        let directory = ORACLE_ENV.locate(test, &repository())?;
        Some(Oracle { directory })
    }

    /// The variant directory.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Whether the variant is upstream with its SIMD code (`release-simd`,
    /// ADR 0008), from `"simd": true` in its `oracle.json`. Against such a
    /// variant a test compares the port's dispatch functions, which select
    /// the SIMD variants of the same level, also where it compares the `_c`
    /// translations against the scalar reference because upstream's SIMD
    /// differs from upstream's C outside the valid input domain.
    pub fn simd(&self) -> bool {
        oracle_manifest_is_simd(&self.directory)
    }

    /// The probe built from `tools/oracle/probes/<package>/<name>.c`.
    ///
    /// Panics when the probe is missing, which means the oracle predates the
    /// probe and must be rebuilt.
    pub fn probe(&self, package: &str, name: &str) -> Probe {
        let path = self.directory.join("probes").join(package).join(name);
        assert!(
            path.is_file(),
            "missing probe {}; rebuild the oracle with python3 tools/build_oracle.py",
            path.display()
        );
        Probe::new(path).with_env("ASAN_OPTIONS", asan_options())
    }

    /// An upstream tool of the oracle build: `dwebp`, `cwebp` or `webpinfo`.
    pub fn tool(&self, name: &str) -> PathBuf {
        let path = self.directory.join("libwebp").join(name);
        assert!(path.is_file(), "missing oracle tool {}", path.display());
        path
    }
}

/// The AddressSanitizer setting every probe runs with: an allocation the
/// host cannot satisfy returns NULL, as it does in the original's own
/// sanitized runs (OSS-Fuzz, whose runner sets `allocator_may_return_null=1`)
/// and in the uninstrumented oracle, instead of aborting the probe. Probes
/// such as `wp1/safe_alloc` request blocks up to `WEBP_MAX_ALLOCABLE_MEMORY`
/// on purpose; whether the host grants them depends on its memory and
/// overcommit policy, and the Rust side sees the same refusal as `None`.
/// The variable is ignored by the uninstrumented variants.
const ASAN_ALLOCATOR_MAY_RETURN_NULL: &str = "allocator_may_return_null=1";

/// `ASAN_OPTIONS` for a probe: the setting above, then the caller's own
/// options, which ASan reads later and therefore lets win.
fn asan_options() -> OsString {
    let mut options = OsString::from(ASAN_ALLOCATOR_MAY_RETURN_NULL);
    if let Some(caller) = std::env::var_os("ASAN_OPTIONS").filter(|value| !value.is_empty()) {
        options.push(":");
        options.push(caller);
    }
    options
}
