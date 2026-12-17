//! Runs the C oracle probes for differential tests (WP0, ADR 0002).
//!
//! `tools/build_oracle.py` builds the pinned libjpeg-turbo in the reference
//! configuration and compiles every `tools/oracle/probes/<wp>/<name>.c` into
//! `build/oracle/<variant>/probes/<wp>/<name>`. `LIBJPEG_ORACLE_DIR` names that
//! variant directory, for example `build/oracle/release`; a relative path is
//! resolved against the repository root.
//!
//! A test that needs the oracle starts with [`Oracle::locate`], which also
//! requires the oracle's `WITH_SIMD` to be the crate's (ADR 0007). When the
//! variable is unset the test prints why it is skipped and returns, unless the
//! `oracle` Cargo feature is enabled (as `tools/check.py --oracle` does), in
//! which case it fails. Probes run in separate processes; they print one
//! `key=value` line per observation, integers in decimal and byte strings in
//! lowercase hex, and [`Output::fields`] parses those lines for comparison
//! with the Rust translation's results.
//!
//! Include this file from a test crate with
//! `#[path = "support/oracle.rs"] mod oracle;`.

#![allow(
    dead_code,
    reason = "each test crate uses a different subset of the helpers"
)]

use std::path::{Path, PathBuf};

#[allow(
    unused_imports,
    reason = "each test crate uses a different subset of the re-exported helpers"
)]
pub use ferrisma_testkit::oracle::{Fields, Output, Probe};
use ferrisma_testkit::oracle::{OracleEnv, oracle_manifest_is_simd};

/// The environment variable that names the oracle variant directory.
pub const ORACLE_DIR: &str = "LIBJPEG_ORACLE_DIR";

const ORACLE_ENV: OracleEnv<'static> = OracleEnv {
    env_var: ORACLE_DIR,
    build_hint: "python3 tools/build_oracle.py",
    default_dir: "build/oracle/release",
    required: cfg!(feature = "oracle"),
};

/// The repository root.
pub fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The test images of the pinned upstream checkout.
pub fn test_images() -> PathBuf {
    repository().join("upstream/libjpeg-turbo/testimages")
}

/// The test image `name` of the pinned upstream checkout.
///
/// Panics when it is missing, which means the submodule is not initialized.
pub fn test_image(name: &str) -> PathBuf {
    let path = test_images().join(name);
    assert!(
        path.is_file(),
        "missing {}; run git submodule update --init",
        path.display()
    );
    path
}

/// A built oracle variant.
pub struct Oracle {
    directory: PathBuf,
}

impl Oracle {
    /// Returns the oracle named by `LIBJPEG_ORACLE_DIR`.
    ///
    /// Without the variable, returns `None` after printing that `test` is
    /// skipped, or panics when the `oracle` feature requires the oracle.
    /// Panics when the variable names a directory that holds no oracle build.
    pub fn locate(test: &str) -> Option<Oracle> {
        let directory = ORACLE_ENV.locate(test, &repository())?;
        // ADR 0007: the SIMD configuration matches the simd oracle, the
        // reference configuration the others.
        let simd = oracle_manifest_is_simd(&directory);
        assert_eq!(
            simd,
            jpeg::jconfig::WITH_SIMD,
            "{test}: {ORACLE_DIR}={} is {} oracle, but the crate is built {} WITH_SIMD; \
             build the tests with{} default features (tools/check.py chooses them)",
            directory.display(),
            if simd { "a SIMD" } else { "a reference" },
            if jpeg::jconfig::WITH_SIMD {
                "with"
            } else {
                "without"
            },
            if simd { "" } else { "out" },
        );
        Some(Oracle { directory })
    }

    /// The variant directory.
    pub fn directory(&self) -> &Path {
        &self.directory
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
        Probe::new(path)
    }

    /// An upstream tool of the oracle build: `djpeg`, `cjpeg` or `jpegtran`,
    /// statically linked against the oracle library.
    pub fn tool(&self, name: &str) -> PathBuf {
        let path = self
            .directory
            .join("libjpeg-turbo")
            .join(format!("{name}-static"));
        assert!(path.is_file(), "missing oracle tool {}", path.display());
        path
    }
}
