//! The safety ratchet of libavif-rs ADR 0059 for the libaom translation
//! (`codecs/libavif-rs/crates/aom`).
//!
//! It measures the crate's non-test sources (`measure` holds the
//! definitions), and compares the result with what is committed:
//!
//! - `unsafe-baseline.txt`: the safe and `unsafe` function-body lines of the
//!   crate and, per module (source file), the number of `unsafe` regions, of
//!   regions without a `SAFETY:` comment, and whether the module forbids
//!   `unsafe`; and the functions and tables that stand identically in more
//!   than one module;
//! - `UNSAFE.md`: the same for readers, with the regions that state their
//!   invariant.
//!
//! `check` fails when the source is worse than the baseline (a lower safe
//! share; in a module more regions, more regions without a comment, or a
//! lost `#![forbid(unsafe_code)]`; a new identical copy of a function or
//! table), and also when it is better or the report
//! is stale: then `write` records the progress, which makes it permanent.
//! `write` never records a regression. `against` compares the committed
//! baseline with the one of another revision, so a pull request cannot lower
//! the baseline it is checked against.
//!
//! One change may raise a module's count and lower the safe share: merging
//! identical copies of a function (`copies`). A baseline file does not say
//! what was merged, so this needs the sources of a revision to compare with:
//! `write` with a revision, and `against`.
pub mod comments;
pub mod copies;
pub mod measure;
pub mod record;
pub mod tree;

use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

use copies::{Merged, with_merges};
use record::{Baseline, grouped, report};
use tree::{Tree, measure_tree};

/// The crate, from the repository root.
pub const CRATE: &str = "codecs/libavif-rs/crates/aom";
pub const BASELINE: &str = "codecs/libavif-rs/crates/aom/unsafe-baseline.txt";
pub const REPORT: &str = "codecs/libavif-rs/crates/aom/UNSAFE.md";
/// The crate's features that exist for its tests: what they gate is not
/// measured. `measure_crate` fails on a feature this list does not decide.
pub const TEST_FEATURES: [&str; 3] = ["port-test-bridges", "port-macro-tests", "fault-injection"];
/// The crate's production features that gate measured code: every module they
/// gate remains part of the measured non-test tree.
pub const MEASURED_FEATURES: [&str; 3] = ["default", "encode", "decode"];
/// What a contributor runs.
pub const CHECK: &str = "cargo xtask aom-unsafe";
pub const WRITE: &str = "cargo xtask aom-unsafe --write";
pub const WRITE_MERGE: &str = "cargo xtask aom-unsafe --write --base origin/main";

const RULE: &str = "libavif-rs ADR 0059 lets no change lower the safe share, add an `unsafe` region to a module, leave a region without its `SAFETY:` comment where it had one, take `#![forbid(unsafe_code)]` from a module, or add an identical copy of a function or table.";
const MERGE: &str = "Merging identical copies of a function into one module is the exception; the tool finds the merged copies itself when it can compare with the sources before the change";

const BASELINE_HEADER: &str = "\
# The safety ratchet of libavif-rs ADR 0059 for crates/aom/src.
# Written by `cargo xtask aom-unsafe --write`; never edit it by hand.
# `cargo xtask aom-unsafe` fails when the source no longer gives these numbers,
# and no change may make them worse.
#
# lines <safe> <unsafe>: the function-body lines of the non-test sources.
# module <file below src> <unsafe regions> <of these without a SAFETY: comment>
#   [forbid]: the file is under #![forbid(unsafe_code)].
# copies <n>: the functions and statics that stand identically in more than one
#   place, counted without the first of each; copy <kind> <name> <n> lists them.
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
        "{CRATE}/src (libavif-rs ADR 0059):\n  safe share {} ({} of {} function-body lines)\n  {} `unsafe` regions in {} modules, {} without a `SAFETY:` comment\n  {} modules without an `unsafe` region, {} under `#![forbid(unsafe_code)]`\n  {} identical copies of functions and tables beyond the first of each\n",
        baseline.share(),
        grouped(baseline.safe_lines),
        grouped(baseline.lines()),
        grouped(baseline.regions()),
        grouped(baseline.modules.len()),
        grouped(baseline.undocumented()),
        grouped(quiet),
        grouped(forbidding),
        grouped(baseline.surplus()),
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
            "the source is worse than {BASELINE}:\n{}{RULE}\nWrite the new code without `unsafe`. {MERGE}: {WRITE_MERGE}",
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

/// Records the measurement, unless it is worse than what is recorded; with
/// a `revision`, unless it is worse than what that revision allows, merged
/// copies considered. Returns the files it changed.
pub fn write(
    root: &Path,
    tree: &Tree,
    revision: Option<&str>,
) -> Result<Vec<&'static str>, String> {
    let now = Baseline::of(tree);
    let at_revision = match revision {
        Some(revision) => baseline_at(root, revision)?.map(|before| (revision, before)),
        None => None,
    };
    if let Some((revision, before)) = at_revision {
        no_worse(root, revision, &before, &now, tree)
            .map_err(|e| format!("nothing written: {e}"))?;
    } else if let Some(recorded) = recorded(root)? {
        let worse = recorded.regressions(&now);
        if !worse.is_empty() {
            return Err(format!(
                "nothing written: the source is worse than {BASELINE}:\n{}{RULE}\n{MERGE}: {WRITE_MERGE}",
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

/// The baseline committed at `revision`; `None` when it has none yet.
fn baseline_at(root: &Path, revision: &str) -> Result<Option<Baseline>, String> {
    let commit = format!("{revision}^{{commit}}");
    if !git(root, &["cat-file", "-e", &commit])?.status.success() {
        return Err(format!("`{revision}` is not a commit of this checkout"));
    }
    let object = format!("{revision}:{BASELINE}");
    if !git(root, &["cat-file", "-e", &object])?.status.success() {
        return Ok(None);
    }
    let shown = git(root, &["show", &object])?;
    if !shown.status.success() {
        return Err(format!(
            "git show {object}: {}",
            String::from_utf8_lossy(&shown.stderr)
        ));
    }
    Baseline::parse(&String::from_utf8_lossy(&shown.stdout))
        .map(Some)
        .map_err(|e| format!("{object}: {e}"))
}

/// A directory of its own, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ferrisma-unsafe-ratchet-base-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Measures the crate's sources as they are at `revision`.
fn measure_at(root: &Path, revision: &str) -> Result<Tree, String> {
    let scratch = Scratch::new()?;
    let archive = scratch.0.join("src.tar");
    let output = format!("--output={}", archive.display());
    let source = format!("{CRATE}/src");
    let made = git(
        root,
        &["archive", "--format=tar", &output, revision, "--", &source],
    )?;
    if !made.status.success() {
        return Err(format!(
            "git archive {revision}: {}",
            String::from_utf8_lossy(&made.stderr)
        ));
    }
    let unpacked = Command::new("tar")
        .current_dir(&scratch.0)
        .args(["-xf", "src.tar"])
        .output()
        .map_err(|e| format!("tar: {e}"))?;
    if !unpacked.status.success() {
        return Err(format!(
            "tar: {}",
            String::from_utf8_lossy(&unpacked.stderr)
        ));
    }
    measure_tree(&scratch.0.join(source), "lib.rs", &TEST_FEATURES)
}

/// Fails when `now`, which `tree` gives, is worse than the baseline `before`
/// of `revision`, or when a function lost a `SAFETY:` comment as its copies
/// were merged. If the plain comparison finds something worse, the copies
/// that the change has merged are merged in `before` too, provided that the
/// crate has fewer `unsafe` regions than at `revision`.
fn no_worse(
    root: &Path,
    revision: &str,
    before: &Baseline,
    now: &Baseline,
    tree: &Tree,
) -> Result<Option<Merged>, String> {
    let refused = |worse: &[String], why: &str| {
        Err(format!(
            "worse than {BASELINE} at `{revision}`{why}:\n{}{RULE}",
            listed(worse)
        ))
    };
    let sources = measure_at(root, revision)?;
    let measured = Baseline::of(&sources);
    let mut before = before.clone();
    // An older baseline does not list the copies; its sources have them.
    if before.copies.is_none() {
        before.copies.clone_from(&measured.copies);
    }
    let worse = before.regressions(now);
    // The totals of a module can hide a lost comment, so this comes first.
    let (mut allowed, merged) = match with_merges(&sources, tree) {
        Ok(result) => result,
        Err(mut lost) => {
            lost.extend(worse);
            return refused(&lost, "");
        }
    };
    if worse.is_empty() {
        return Ok(None);
    }
    if merged.functions == 0 || now.regions() >= before.regions() {
        return refused(&worse, "");
    }
    // The credit starts from the sources, so they must give the baseline.
    if (
        measured.safe_lines,
        measured.unsafe_lines,
        &measured.modules,
    ) != (before.safe_lines, before.unsafe_lines, &before.modules)
    {
        return Err(format!(
            "the sources at `{revision}` do not give its {BASELINE}, so merged copies cannot be credited"
        ));
    }
    allowed.copies.clone_from(&before.copies);
    let worse = allowed.regressions(now);
    if !worse.is_empty() {
        return refused(
            &worse,
            ", also with the identical copies merged that this change merges",
        );
    }
    Ok(Some(merged))
}

/// How the committed baseline compares with the one of another revision.
#[derive(Debug, PartialEq, Eq)]
pub enum Against {
    /// The revision has no baseline yet.
    Nothing,
    NoWorse,
    /// No worse once the copies that the change has merged are merged in that
    /// revision too.
    Merges(Merged),
}

/// Compares the committed baseline, which `check` has found to be what
/// `tree` gives, with the one of `revision`.
pub fn against(root: &Path, tree: &Tree, revision: &str) -> Result<Against, String> {
    let Some(before) = baseline_at(root, revision)? else {
        return Ok(Against::Nothing);
    };
    let Some(now) = recorded(root)? else {
        return Err(format!("{BASELINE} is gone; `{revision}` has it"));
    };
    Ok(match no_worse(root, revision, &before, &now, tree)? {
        None => Against::NoWorse,
        Some(merged) => Against::Merges(merged),
    })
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
            write(&self.0, &measure_crate(&self.0)?, None)
        }

        fn write_from(&self, revision: &str) -> Result<Vec<&'static str>, String> {
            write(&self.0, &measure_crate(&self.0)?, Some(revision))
        }

        fn against(&self, revision: &str) -> Result<Against, String> {
            against(&self.0, &measure_crate(&self.0)?, revision)
        }

        /// A repository whose first commit records the present sources.
        fn repository(&self) {
            self.git(&["init", "-q"]);
            self.git(&["config", "commit.gpgsign", "false"]);
            self.git(&["config", "user.name", "Test"]);
            self.git(&["config", "user.email", "test@example.invalid"]);
            self.write().unwrap();
            self.commit("record");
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
            "lines 1 2\nmodule lib.rs 0 0\nmodule raw.rs 2 1\nmodule safe.rs 0 0 forbid\ncopies 0\n"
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
        assert_eq!(fixture.against("HEAD"), Ok(Against::Nothing));
        fixture.commit("record");
        assert_eq!(fixture.against("HEAD"), Ok(Against::NoWorse));
        assert!(fixture.against("no-such-revision").is_err());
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
        let error = fixture.against("HEAD").unwrap_err();
        assert!(
            error.contains("raw.rs: 3 `unsafe` regions, 2 recorded"),
            "{error}"
        );
        assert!(error.contains("the safe share fell"), "{error}");
        // Progress is no regression against the earlier revision.
        fixture.put("src/raw.rs", "pub fn load(p: &u8) -> u8 {\n    *p\n}\n");
        fs::remove_file(&path).unwrap();
        fixture.write().unwrap();
        assert_eq!(fixture.against("HEAD"), Ok(Against::NoWorse));
        fs::remove_file(&path).unwrap();
        assert!(fixture.against("HEAD").unwrap_err().contains("is gone"));
    }

    /// Three modules with the same `unsafe` function, and safe ones as well.
    const COPY: &str = "unsafe fn twice(p: *mut u8, by: u8) {\n    *p = by;\n    *p = by;\n}\n";
    const SAFE_COPY: &str = "fn half(a: u8) -> u8 {\n    a / 2\n}\n";

    fn copied(name: &str) -> Fixture {
        let fixture = Fixture::new(name);
        fixture.put(
            "src/lib.rs",
            "mod a;\nmod b;\nmod c;\nmod raw;\nmod safe;\n",
        );
        fixture.put("src/a.rs", &format!("{COPY}{SAFE_COPY}"));
        fixture.put("src/b.rs", &format!("{COPY}{SAFE_COPY}"));
        fixture.put("src/c.rs", &format!("{COPY}{SAFE_COPY}"));
        fixture.repository();
        fixture
    }

    /// Moves the copies of `copied` to a module of their own.
    fn merge(fixture: &Fixture) {
        fixture.put(
            "src/lib.rs",
            "mod a;\nmod b;\nmod c;\nmod raw;\nmod safe;\nmod shared;\n",
        );
        fixture.put("src/a.rs", "use crate::shared::{half, twice};\n");
        fixture.put("src/b.rs", "use crate::shared::{half, twice};\n");
        fixture.put("src/c.rs", "use crate::shared::{half, twice};\n");
        // Exported, documented and broken over lines, but the same function.
        fixture.put(
            "src/shared.rs",
            "/// Stores twice.\n#[inline]\npub(crate) unsafe fn twice(\n    p: *mut u8,\n    by: u8,\n) {\n    *p = by; // first\n    *p = by;\n}\npub(crate) fn half(a: u8) -> u8 {\n    a / 2\n}\n",
        );
    }

    #[test]
    fn merging_identical_copies_is_the_exception() {
        let fixture = copied("merge");
        let recorded = fs::read_to_string(fixture.0.join(BASELINE)).unwrap();
        assert!(
            recorded.ends_with("copies 4\ncopy fn half 2\ncopy fn twice 2\n"),
            "{recorded}"
        );
        merge(&fixture);
        // The committed baseline alone does not tell a merge from new code.
        for error in [fixture.check().unwrap_err(), fixture.write().unwrap_err()] {
            assert!(error.contains("shared.rs: 1 `unsafe` regions, 0 recorded"));
            assert!(error.contains(WRITE_MERGE), "{error}");
        }
        assert_eq!(fixture.write_from("HEAD").unwrap(), [BASELINE, REPORT]);
        fixture.check().unwrap();
        assert_eq!(
            fixture.against("HEAD"),
            Ok(Against::Merges(Merged {
                functions: 2,
                copies: 4,
                moved: 2
            }))
        );
        fixture.commit("merge");
        assert_eq!(fixture.against("HEAD"), Ok(Against::NoWorse));
    }

    #[test]
    fn a_merge_carries_nothing_else() {
        let shared = "pub(crate) unsafe fn twice(p: *mut u8, by: u8) {\n    *p = by;\n    *p = by;\n}\npub(crate) fn half(a: u8) -> u8 {\n    a / 2\n}\n";
        let more = "pub unsafe fn more(p: *mut u8) {\n    *p = 1;\n}\n";
        let cases: [(&str, String, &str); 5] = [
            // New `unsafe` code next to the merged function.
            (
                "src/shared.rs",
                format!("{shared}{more}"),
                "shared.rs: 2 `unsafe` regions, 1 recorded",
            ),
            // New `unsafe` code in place of a copy that is gone.
            (
                "src/a.rs",
                more.to_string(),
                "a.rs: 1 `unsafe` regions, 0 recorded",
            ),
            // The merged function is not the one that was copied.
            (
                "src/shared.rs",
                shared.replacen("*p = by;", "*p = by + 1;", 1),
                "shared.rs: 1 `unsafe` regions, 0 recorded",
            ),
            // More `unsafe` lines in a region that was there before.
            (
                "src/raw.rs",
                RAW.replace("*p = 1;\n", "*p = 1;\n    *p = 2;\n    *p = 3;\n"),
                "the safe share fell",
            ),
            // Safe code that had no copy is gone.
            ("src/safe.rs", String::new(), "the safe share fell"),
        ];
        for (index, (path, text, message)) in cases.into_iter().enumerate() {
            let fixture = copied(&format!("merge-only-{index}"));
            merge(&fixture);
            fixture.put(path, &text);
            let error = fixture.write_from("HEAD").unwrap_err();
            assert!(error.contains("nothing written"), "{error}");
            assert!(error.contains(message), "{index}: {error}");
        }
    }

    #[test]
    fn a_merge_leaves_fewer_copies_and_fewer_regions() {
        // One of three copies moves: nothing is merged.
        let fixture = copied("moved");
        fixture.put("src/a.rs", "");
        fixture.put("src/raw.rs", &format!("{RAW}{COPY}{SAFE_COPY}"));
        let error = fixture.write_from("HEAD").unwrap_err();
        assert!(
            error.contains("raw.rs: 3 `unsafe` regions, 2 recorded"),
            "{error}"
        );
        // Two of three copies are one now, in another module: merged.
        let fixture = copied("two-of-three");
        merge(&fixture);
        fixture.put("src/c.rs", &format!("{COPY}use crate::shared::half;\n"));
        fixture.write_from("HEAD").unwrap();
        // Two new homes: one of the regions is not covered.
        let fixture = copied("two-homes");
        merge(&fixture);
        fixture.put("src/raw.rs", &format!("{RAW}{COPY}"));
        let error = fixture.write_from("HEAD").unwrap_err();
        assert!(error.contains("shared.rs: 1 `unsafe` regions, 0 recorded"));
        assert!(error.contains("raw.rs: 3 `unsafe` regions, 2 recorded"));
        // Only safe copies are merged, so no region is gone.
        let fixture = copied("safe-only");
        for path in ["src/b.rs", "src/c.rs"] {
            fixture.put(path, &format!("use crate::a::half;\n{COPY}"));
        }
        let error = fixture.write_from("HEAD").unwrap_err();
        assert!(error.contains("the safe share fell"), "{error}");
    }

    #[test]
    fn a_merge_keeps_every_safety_comment() {
        // Two blocks; one comment in one copy, the other in another.
        let blocks = |first: &str, second: &str| {
            format!(
                "fn both(p: *mut u8) {{\n    {first}\n    unsafe {{ *p = 1 }};\n    {second}\n    unsafe {{ *p = 2 }};\n}}\n"
            )
        };
        let said = "// SAFETY: the caller's.";
        let fixture = Fixture::new("comment");
        fixture.put(
            "src/lib.rs",
            "mod a;\nmod b;\nmod c;\nmod raw;\nmod safe;\n",
        );
        fixture.put("src/a.rs", &blocks(said, "//"));
        fixture.put("src/b.rs", &blocks("//", said));
        // The module that takes the function has an undocumented region.
        let other = "fn other(p: *mut u8) {\n    unsafe { *p = 3 };\n}\n";
        fixture.put("src/c.rs", other);
        fixture.repository();
        fixture.put("src/a.rs", "use crate::c::both;\n");
        fixture.put("src/b.rs", "use crate::c::both;\n");
        // Documenting that region does not make up for the lost comment.
        let documented = other.replacen("    unsafe", "    // SAFETY: too.\n    unsafe", 1);
        for (first, second) in [("//", "//"), (said, "//"), ("//", said)] {
            fixture.put(
                "src/c.rs",
                &format!("{documented}{}", blocks(first, second)),
            );
            let error = fixture.write_from("HEAD").unwrap_err();
            assert!(
                error.contains(
                    "c.rs: `fn both` has no `SAFETY:` comment where a copy of it had one"
                ),
                "{error}"
            );
        }
        // Neither do regions that are gone from that module.
        fixture.put(
            "src/c.rs",
            &format!("{other}{}", other.replace("other", "more")),
        );
        fixture.put("src/a.rs", &blocks(said, "//"));
        fixture.put("src/b.rs", &blocks("//", said));
        fs::remove_file(fixture.0.join(BASELINE)).unwrap();
        fixture.write().unwrap();
        fixture.commit("more to remove");
        fixture.put("src/a.rs", "use crate::c::both;\n");
        fixture.put("src/b.rs", "use crate::c::both;\n");
        fixture.put("src/c.rs", &blocks("//", "//"));
        fixture.write().unwrap();
        for error in [
            fixture.write_from("HEAD").unwrap_err(),
            fixture.against("HEAD").unwrap_err(),
        ] {
            assert!(error.contains("where a copy of it had one"), "{error}");
        }
        fixture.put("src/c.rs", &blocks(said, said));
        fixture.write_from("HEAD").unwrap();
    }

    #[test]
    fn a_copy_whose_numbers_are_not_its_own_gets_no_credit() {
        // Two variants in one module: nothing tells which of them is gone.
        let fixture = copied("variants");
        let long = SAFE_COPY.replacen("a / 2", "a\n        / 2", 1);
        fixture.put(
            "src/raw.rs",
            &format!("{RAW}#[cfg(x)]\n{SAFE_COPY}#[cfg(not(x))]\n{long}"),
        );
        fixture.write_from("HEAD").unwrap_err();
        fs::remove_file(fixture.0.join(BASELINE)).unwrap();
        fixture.write().unwrap();
        fixture.commit("variants");
        merge(&fixture);
        fixture.put("src/raw.rs", &format!("{RAW}{long}"));
        let error = fixture.write_from("HEAD").unwrap_err();
        assert!(error.contains("the safe share fell"), "{error}");
        // Three functions on one line, which counts once.
        let fixture = Fixture::new("one-line");
        fixture.put(
            "src/lib.rs",
            "mod a;\nmod b;\nmod raw;\nmod safe;\nmod shared;\n",
        );
        let line = "unsafe fn f() { g() } fn g() {} fn h() {}\n";
        fixture.put("src/a.rs", line);
        fixture.put("src/b.rs", line);
        fixture.put("src/shared.rs", "");
        fixture.repository();
        fixture.put("src/a.rs", "");
        fixture.put("src/b.rs", "");
        fixture.put("src/shared.rs", line);
        let error = fixture.write_from("HEAD").unwrap_err();
        assert!(error.contains("shared.rs: 1 `unsafe` regions, 0 recorded"));
    }

    #[test]
    fn a_new_identical_copy_is_refused() {
        let fixture = copied("new-copy");
        let table = "static TABLE: [u8; 2] = [1, 2];\n";
        fixture.put("src/a.rs", &format!("{COPY}{SAFE_COPY}{table}"));
        fixture.write().unwrap();
        fixture.put("src/b.rs", &format!("{COPY}{SAFE_COPY}pub {table}"));
        assert!(
            fixture
                .check()
                .unwrap_err()
                .contains("`static TABLE`: 1 identical copies beyond the first, 0 recorded")
        );
        // Safe code raises the share and is still refused as a copy.
        fixture.put("src/b.rs", &format!("{COPY}{SAFE_COPY}"));
        fixture.put("src/safe.rs", &format!("{SAFE}{SAFE_COPY}"));
        assert!(
            fixture
                .write_from("HEAD")
                .unwrap_err()
                .contains("`fn half`: 3 identical copies beyond the first, 2 recorded")
        );
        // Methods, nested functions and test code are not compared.
        fixture.put(
            "src/safe.rs",
            &format!("{SAFE}struct S;\nimpl S {{\n{SAFE_COPY}}}\nfn outer() -> u8 {{\n{SAFE_COPY}half(2)\n}}\n#[cfg(test)]\nmod tests {{\n{SAFE_COPY}}}\n"),
        );
        fixture.write().unwrap();
    }

    #[test]
    fn a_baseline_without_copies_starts_counting() {
        let fixture = copied("older");
        let path = fixture.0.join(BASELINE);
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, &text[..text.find("\ncopies ").unwrap() + 1]).unwrap();
        fixture.commit("the older form");
        assert!(
            fixture
                .check()
                .unwrap_err()
                .contains("identical copies: not recorded")
        );
        assert_eq!(fixture.write().unwrap(), [BASELINE]);
        assert_eq!(fixture.against("HEAD"), Ok(Against::NoWorse));
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        // The sources of that revision say which copies are new since.
        fixture.put("src/safe.rs", &format!("{SAFE}{SAFE_COPY}"));
        fs::remove_file(&path).unwrap();
        fixture.write().unwrap();
        for error in [
            fixture.write_from("HEAD").unwrap_err(),
            fixture.against("HEAD").unwrap_err(),
        ] {
            assert!(
                error.contains("`fn half`: 3 identical copies beyond the first, 2 recorded"),
                "{error}"
            );
        }
    }
}
