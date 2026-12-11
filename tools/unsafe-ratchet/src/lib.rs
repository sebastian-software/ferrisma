//! The safety ratchet of libavif-rs ADR 0059 for the libaom translation
//! (`codecs/libavif-rs/crates/aom`).
//!
//! It measures the crate's non-test sources (`measure` holds the
//! definitions), and compares the result with what is committed:
//!
//! - `unsafe-baseline.txt`: the safe and `unsafe` function-body lines of the
//!   crate and, per module (source file), the number of `unsafe` regions, of
//!   regions without a `SAFETY:` comment, and whether the module forbids
//!   `unsafe`;
//! - `UNSAFE.md`: the same for readers, with the regions that state their
//!   invariant.
//!
//! `check` fails when the source is worse than the baseline (a lower safe
//! share; in a module more regions, more regions without a comment, or a
//! lost `#![forbid(unsafe_code)]`), and also when it is better or the report
//! is stale: then `write` records the progress, which makes it permanent.
//! `write` never records a regression. `against` compares the committed
//! baseline with the one of another revision, so a pull request cannot lower
//! the baseline it is checked against.
pub mod comments;
pub mod measure;
pub mod record;
pub mod tree;

use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use record::{Baseline, grouped, report};
use tree::{Tree, measure_tree};

/// The crate, from the repository root.
pub const CRATE: &str = "codecs/libavif-rs/crates/aom";
pub const BASELINE: &str = "codecs/libavif-rs/crates/aom/unsafe-baseline.txt";
pub const REPORT: &str = "codecs/libavif-rs/crates/aom/UNSAFE.md";
/// The crate's features that exist for its tests: what they gate is not
/// measured. `measure_crate` fails on a feature this list does not decide.
pub const TEST_FEATURES: [&str; 2] = ["port-test-bridges", "port-macro-tests"];
/// The crate's production features that gate measured code: every module they
/// gate remains part of the measured non-test tree.
pub const MEASURED_FEATURES: [&str; 4] = ["default", "encode", "decode", "c-abi"];
/// What a contributor runs.
pub const CHECK: &str = "cargo xtask aom-unsafe";
pub const WRITE: &str = "cargo xtask aom-unsafe --write";

const RULE: &str = "libavif-rs ADR 0059 lets no change lower the safe share, add an `unsafe` region to a module, leave a region without its `SAFETY:` comment where it had one, or take `#![forbid(unsafe_code)]` from a module.";

const BASELINE_HEADER: &str = "\
# The safety ratchet of libavif-rs ADR 0059 for crates/aom/src.
# Written by `cargo xtask aom-unsafe --write`; never edit it by hand.
# `cargo xtask aom-unsafe` fails when the source no longer gives these numbers,
# and no change may make them worse.
#
# lines <safe> <unsafe>: the function-body lines of the non-test sources.
# module <file below src> <unsafe regions> <of these without a SAFETY: comment>
#   [forbid]: the file is under #![forbid(unsafe_code)].
";

const REPORT_INTRO: &str = "\
# `unsafe` in `ferrisma-libaom`

Generated from `src` by `cargo xtask aom-unsafe --write`. Do not edit it:
`cargo xtask aom-unsafe` fails when this file or `unsafe-baseline.txt` differs
from what the source gives.

libavif-rs [ADR 0059](../../docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)
sets the goal of at least 95 % safe Rust for this crate and the ratchet towards
it; its amendment of 2026-12-03 defines what is counted. In short:

- The safe share is taken over function-body lines of the non-test sources:
  the lines with code between the braces of a function. Tables, types and
  declarations do not count.
- An `unsafe` region is the body of an `unsafe fn`, an `unsafe` block that is
  not inside another region, or an `unsafe impl`.
- A module is a source file.
- Macros are counted as written, not as expanded: a function in a macro
  definition counts once, there. Where a macro writes a function around a
  block of its caller, the block counts as that function's body at each call.
- A region has a `SAFETY:` comment when one stands inside it or directly above
  it.
";

/// The names of the `[features]` table of a manifest.
fn features(manifest: &str) -> Vec<String> {
    manifest
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "[features]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .map(|(name, _)| name.trim().trim_matches('"').to_string())
        .collect()
}

/// Measures the crate in the checkout at `root`.
pub fn measure_crate(root: &Path) -> Result<Tree, String> {
    let manifest = root.join(CRATE).join("Cargo.toml");
    let text = fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    for feature in features(&text) {
        if !TEST_FEATURES.contains(&feature.as_str())
            && !MEASURED_FEATURES.contains(&feature.as_str())
        {
            return Err(format!(
                "{CRATE}/Cargo.toml: the ratchet does not know the feature `{feature}`. Decide in tools/unsafe-ratchet whether it is test-only (TEST_FEATURES) or gates code to measure (MEASURED_FEATURES)."
            ));
        }
    }
    let tree = measure_tree(&root.join(CRATE).join("src"), "lib.rs", &TEST_FEATURES)?;
    for (path, module) in &tree.modules {
        if module.forbids_unsafe && !module.regions.is_empty() {
            return Err(format!(
                "{path}: under `#![forbid(unsafe_code)]`, but with {} `unsafe` region(s)",
                module.regions.len()
            ));
        }
    }
    Ok(tree)
}

/// The totals and the per-module counts, as CI reports them.
pub fn summary(tree: &Tree) -> String {
    let baseline = Baseline::of(tree);
    let quiet = baseline.modules.values().filter(|c| c.regions == 0).count();
    let forbidding = baseline.modules.values().filter(|c| c.forbids).count();
    let mut out = format!(
        "{CRATE}/src (libavif-rs ADR 0059):\n  safe share {} ({} of {} function-body lines)\n  {} `unsafe` regions in {} modules, {} without a `SAFETY:` comment\n  {} modules without an `unsafe` region, {} under `#![forbid(unsafe_code)]`\n",
        baseline.share(),
        grouped(baseline.safe_lines),
        grouped(baseline.lines()),
        grouped(baseline.regions()),
        grouped(baseline.modules.len()),
        grouped(baseline.undocumented()),
        grouped(quiet),
        grouped(forbidding),
    );
    let width = baseline.modules.keys().map(String::len).max().unwrap_or(0);
    writeln!(
        out,
        "  {:width$}  regions  no SAFETY  safe lines  unsafe lines",
        "module"
    )
    .unwrap();
    for (path, module) in &tree.modules {
        let counts = baseline.modules[path];
        writeln!(
            out,
            "  {path:width$}  {:>7}  {:>9}  {:>10}  {:>12}",
            counts.regions, counts.undocumented, module.safe_lines, module.unsafe_lines
        )
        .unwrap();
    }
    out
}

fn listed(items: &[String]) -> String {
    const SHOWN: usize = 40;
    let mut out = String::new();
    for item in items.iter().take(SHOWN) {
        writeln!(out, "  {item}").unwrap();
    }
    if items.len() > SHOWN {
        writeln!(out, "  and {} more", items.len() - SHOWN).unwrap();
    }
    out
}

fn recorded(root: &Path) -> Result<Option<Baseline>, String> {
    let path = root.join(BASELINE);
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("{BASELINE}: {e}"))?;
    Baseline::parse(&text)
        .map(Some)
        .map_err(|e| format!("{BASELINE}: {e}"))
}

/// Compares the source with the committed baseline and report.
pub fn check(root: &Path, tree: &Tree) -> Result<(), String> {
    let now = Baseline::of(tree);
    let Some(recorded) = recorded(root)? else {
        return Err(format!(
            "{BASELINE} is missing. Record the measurement: {WRITE}"
        ));
    };
    let worse = recorded.regressions(&now);
    if !worse.is_empty() {
        return Err(format!(
            "the source is worse than {BASELINE}:\n{}{RULE}\nWrite the new code without `unsafe`.",
            listed(&worse)
        ));
    }
    let different = recorded.differences(&now);
    if !different.is_empty() {
        return Err(format!(
            "the source no longer gives the numbers of {BASELINE}, and none is worse:\n{}Record them so that they hold from here on: {WRITE}\nThen commit {BASELINE} and {REPORT}.",
            listed(&different)
        ));
    }
    let committed = fs::read_to_string(root.join(REPORT)).unwrap_or_default();
    if committed != report(tree, REPORT_INTRO) {
        return Err(format!(
            "{REPORT} is not what the source gives. Write it again and commit it: {WRITE}"
        ));
    }
    Ok(())
}

/// Records the measurement, unless it is worse than what is recorded.
/// Returns the files it changed.
pub fn write(root: &Path, tree: &Tree) -> Result<Vec<&'static str>, String> {
    let now = Baseline::of(tree);
    if let Some(recorded) = recorded(root)? {
        let worse = recorded.regressions(&now);
        if !worse.is_empty() {
            return Err(format!(
                "nothing written: the source is worse than {BASELINE}:\n{}{RULE}",
                listed(&worse)
            ));
        }
    }
    let mut changed = Vec::new();
    for (path, text) in [
        (BASELINE, now.render(BASELINE_HEADER)),
        (REPORT, report(tree, REPORT_INTRO)),
    ] {
        let file = root.join(path);
        if fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
            fs::write(&file, text).map_err(|e| format!("{path}: {e}"))?;
            changed.push(path);
        }
    }
    Ok(changed)
}

fn git(root: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))
}

/// Compares the committed baseline with the one of `revision`: `Ok(false)`
/// when that revision has none yet.
pub fn against(root: &Path, revision: &str) -> Result<bool, String> {
    let commit = format!("{revision}^{{commit}}");
    if !git(root, &["cat-file", "-e", &commit])?.status.success() {
        return Err(format!("`{revision}` is not a commit of this checkout"));
    }
    let object = format!("{revision}:{BASELINE}");
    if !git(root, &["cat-file", "-e", &object])?.status.success() {
        return Ok(false);
    }
    let shown = git(root, &["show", &object])?;
    if !shown.status.success() {
        return Err(format!(
            "git show {object}: {}",
            String::from_utf8_lossy(&shown.stderr)
        ));
    }
    let before = Baseline::parse(&String::from_utf8_lossy(&shown.stdout))
        .map_err(|e| format!("{object}: {e}"))?;
    let Some(now) = recorded(root)? else {
        return Err(format!("{BASELINE} is gone; `{revision}` has it"));
    };
    let worse = before.regressions(&now);
    if !worse.is_empty() {
        return Err(format!(
            "{BASELINE} is worse than at `{revision}`:\n{}{RULE}",
            listed(&worse)
        ));
    }
    Ok(true)
}

/// The repository this tool is part of.
pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A checkout with a small crate in the place of the real one.
    struct Fixture(PathBuf);

    const SAFE: &str =
        "//! Safe code.\n#![forbid(unsafe_code)]\npub fn double(a: u8) -> u8 {\n    a * 2\n}\n";
    const RAW: &str = "pub unsafe fn store(p: *mut u8) {\n    *p = 1;\n}\npub unsafe fn load(p: *mut u8) -> u8 {\n    // SAFETY: the caller passes a valid pointer.\n    *p\n}\n";

    impl Fixture {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "ferrisma-unsafe-ratchet-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            let fixture = Self(dir);
            fixture.put(
                "Cargo.toml",
                "[package]\nname = \"x\"\n\n[features]\nport-test-bridges = []\nport-macro-tests = []\n\n[lints.rust]\nunused = \"warn\"\n",
            );
            fixture.put("src/lib.rs", "mod raw;\nmod safe;\n");
            fixture.put("src/raw.rs", RAW);
            fixture.put("src/safe.rs", SAFE);
            fixture
        }

        fn put(&self, path: &str, text: &str) {
            let path = self.0.join(CRATE).join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn check(&self) -> Result<(), String> {
            check(&self.0, &measure_crate(&self.0)?)
        }

        fn write(&self) -> Result<Vec<&'static str>, String> {
            write(&self.0, &measure_crate(&self.0)?)
        }

        fn git(&self, args: &[&str]) {
            let out = git(&self.0, args).unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }

        fn commit(&self, message: &str) {
            self.git(&["add", "."]);
            self.git(&["commit", "-qm", message]);
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_record_is_written_once_and_then_matches() {
        let fixture = Fixture::new("record");
        assert!(fixture.check().unwrap_err().contains("is missing"));
        assert_eq!(fixture.write().unwrap(), [BASELINE, REPORT]);
        fixture.check().unwrap();
        assert_eq!(fixture.write().unwrap(), [""; 0]);
        let baseline = fs::read_to_string(fixture.0.join(BASELINE)).unwrap();
        assert!(baseline.ends_with(
            "lines 1 2\nmodule lib.rs 0 0\nmodule raw.rs 2 1\nmodule safe.rs 0 0 forbid\n"
        ));
        let report = fs::read_to_string(fixture.0.join(REPORT)).unwrap();
        for line in [
            "| Safe share of function-body lines | 33.33 % |",
            "| `unsafe` regions | 2 |",
            "| Regions without a `SAFETY:` comment | 1 |",
            "| Modules under `#![forbid(unsafe_code)]` | 1 |",
            "| `raw.rs` | `fn load` | unclassified | the caller passes a valid pointer. |",
            "| `raw.rs` | 2 | 1 | 0 | 2 | unclassified |",
            "| `safe.rs` | 1 | yes |",
            "| `lib.rs` | 0 | no |",
        ] {
            assert!(report.contains(line), "{line}\n{report}");
        }
        // A report edited by hand no longer matches.
        fs::write(fixture.0.join(REPORT), report.replace("33.33", "95.00")).unwrap();
        assert!(
            fixture
                .check()
                .unwrap_err()
                .contains("is not what the source gives")
        );
    }

    #[test]
    fn a_regression_fails_and_is_not_recorded() {
        let fixture = Fixture::new("regression");
        fixture.write().unwrap();
        let before = fs::read_to_string(fixture.0.join(BASELINE)).unwrap();
        let cases = [
            // A new region in a module.
            (
                "src/raw.rs",
                format!("{RAW}pub fn zero(p: *mut u8) {{\n    unsafe {{ *p = 0 }};\n}}\n"),
                "raw.rs: 3 `unsafe` regions, 2 recorded",
            ),
            // A safety comment removed.
            (
                "src/raw.rs",
                RAW.replace("    // SAFETY: the caller passes a valid pointer.\n", ""),
                "raw.rs: 2 regions without a `SAFETY:` comment, 1 recorded",
            ),
            // More unsafe lines in an existing region: a lower share.
            (
                "src/raw.rs",
                RAW.replace("    *p = 1;\n", "    *p = 1;\n    *p = 2;\n"),
                "the safe share fell from 33.33 % (1 of 3 function-body lines) to 25.00 % (1 of 4 function-body lines)",
            ),
            // The forbid taken away.
            (
                "src/safe.rs",
                SAFE.replace("#![forbid(unsafe_code)]\n", ""),
                "safe.rs: no longer under `#![forbid(unsafe_code)]`",
            ),
        ];
        for (path, text, message) in cases {
            fixture.put(path, &text);
            for error in [fixture.check().unwrap_err(), fixture.write().unwrap_err()] {
                assert!(error.contains(message), "{error}");
                assert!(error.contains("ADR 0059"), "{error}");
            }
            assert_eq!(
                fs::read_to_string(fixture.0.join(BASELINE)).unwrap(),
                before
            );
            fixture.put("src/raw.rs", RAW);
            fixture.put("src/safe.rs", SAFE);
            fixture.check().unwrap();
        }
        // A new module with a region.
        fixture.put("src/lib.rs", "mod more;\nmod raw;\nmod safe;\n");
        fixture.put("src/more.rs", "unsafe impl Send for S {}\nstruct S;\n");
        let error = fixture.check().unwrap_err();
        assert!(
            error.contains("more.rs: 1 `unsafe` regions, 0 recorded"),
            "{error}"
        );
        // A module under forbid that has a region contradicts itself.
        fixture.put(
            "src/safe.rs",
            &format!("{SAFE}unsafe impl Send for S {{}}\n"),
        );
        assert!(
            fixture
                .check()
                .unwrap_err()
                .contains("but with 1 `unsafe` region")
        );
    }

    #[test]
    fn progress_must_be_recorded_and_then_holds() {
        let fixture = Fixture::new("progress");
        fixture.write().unwrap();
        // The second region becomes safe code.
        let better = "pub unsafe fn store(p: *mut u8) {\n    *p = 1;\n}\npub fn load(p: &u8) -> u8 {\n    *p\n}\n";
        fixture.put("src/raw.rs", better);
        let error = fixture.check().unwrap_err();
        assert!(error.contains("none is worse"), "{error}");
        assert!(error.contains("raw.rs: 2 regions (1 without `SAFETY:`) recorded, now 1 (1)"));
        assert!(error.contains(WRITE), "{error}");
        assert_eq!(fixture.write().unwrap(), [BASELINE, REPORT]);
        fixture.check().unwrap();
        // Going back is now a regression.
        fixture.put("src/raw.rs", RAW);
        let error = fixture.write().unwrap_err();
        assert!(
            error.contains("raw.rs: 2 `unsafe` regions, 1 recorded"),
            "{error}"
        );
    }

    #[test]
    fn an_undecided_feature_is_an_error() {
        let fixture = Fixture::new("feature");
        fixture.put(
            "Cargo.toml",
            "[features]\nport-test-bridges = []\nfast = []\n",
        );
        let error = fixture.check().unwrap_err();
        assert!(
            error.contains("does not know the feature `fast`"),
            "{error}"
        );
    }

    #[test]
    fn the_baseline_of_another_revision_is_a_floor() {
        let fixture = Fixture::new("against");
        fixture.git(&["init", "-q"]);
        fixture.git(&["config", "commit.gpgsign", "false"]);
        fixture.git(&["config", "user.name", "Test"]);
        fixture.git(&["config", "user.email", "test@example.invalid"]);
        fixture.commit("before the ratchet");
        fixture.write().unwrap();
        // The revision that introduces the baseline has nothing to compare with.
        assert_eq!(against(&fixture.0, "HEAD"), Ok(false));
        fixture.commit("record");
        assert_eq!(against(&fixture.0, "HEAD"), Ok(true));
        assert!(against(&fixture.0, "no-such-revision").is_err());
        // A baseline edited to let a regression pass matches the source, and
        // is still worse than the committed one.
        fixture.put(
            "src/raw.rs",
            &format!("{RAW}pub fn zero(p: *mut u8) {{\n    unsafe {{ *p = 0 }};\n}}\n"),
        );
        let path = fixture.0.join(BASELINE);
        let edited = fs::read_to_string(&path)
            .unwrap()
            .replace("lines 1 2", "lines 1 3")
            .replace("module raw.rs 2 1", "module raw.rs 3 2");
        fs::write(&path, edited).unwrap();
        let tree = measure_crate(&fixture.0).unwrap();
        fs::write(fixture.0.join(REPORT), report(&tree, REPORT_INTRO)).unwrap();
        check(&fixture.0, &tree).unwrap();
        let error = against(&fixture.0, "HEAD").unwrap_err();
        assert!(
            error.contains("raw.rs: 3 `unsafe` regions, 2 recorded"),
            "{error}"
        );
        assert!(error.contains("the safe share fell"), "{error}");
        // Progress is no regression against the earlier revision.
        fixture.put("src/raw.rs", "pub fn load(p: &u8) -> u8 {\n    *p\n}\n");
        fs::remove_file(&path).unwrap();
        fixture.write().unwrap();
        assert_eq!(against(&fixture.0, "HEAD"), Ok(true));
        fs::remove_file(&path).unwrap();
        assert!(against(&fixture.0, "HEAD").unwrap_err().contains("is gone"));
    }
}
