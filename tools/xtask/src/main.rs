use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::Instant,
};

mod assembly;
mod docs_links;
mod json;
mod lint;
mod partition;
mod provenance;
mod unsafe_kernels;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Default, Debug, PartialEq, Eq)]
struct Selection {
    engine: bool,
    kernels: bool,
    adapter: bool,
    jpeg: bool,
    webp: bool,
    jxl: bool,
    avif: bool,
    workspace: bool,
}
impl Selection {
    fn all(&mut self) {
        *self = Self {
            engine: true,
            kernels: true,
            adapter: true,
            jpeg: true,
            webp: true,
            jxl: true,
            avif: true,
            workspace: true,
        };
    }
    fn classify(&mut self, path: &str) {
        if path.starts_with("codecs/libjpeg-turbo-rs/") || path == "codecs/libjpeg-turbo-rs" {
            self.jpeg = true;
            // The engine's optional JPEG source consumes this workspace port.
            self.engine = true;
            self.workspace = true;
        } else if path.starts_with("codecs/libwebp-rs/") || path == "codecs/libwebp-rs" {
            self.webp = true;
            self.engine = true;
            self.workspace = true;
        } else if path.starts_with("codecs/libjxl-rs/") || path == "codecs/libjxl-rs" {
            self.jxl = true;
            self.engine = true;
            self.workspace = true;
        } else if path.starts_with("codecs/libavif-rs/") || path == "codecs/libavif-rs" {
            self.avif = true;
            self.engine = true;
            self.adapter = true;
            self.workspace = true;
        } else if path.starts_with("crates/ferrisma-kernels/") {
            self.kernels = true;
            self.engine = true;
            self.adapter = true;
        } else if path.starts_with("crates/ferrisma-libavif/") {
            self.adapter = true;
        } else if path.starts_with("crates/ferrisma-avif-read/")
            || path.starts_with("crates/ferrisma-avif-write/")
        {
            self.avif = true;
            self.engine = true;
            self.adapter = true;
            self.workspace = true;
        } else if path.starts_with("crates/ferrisma-jxl-decoder/") {
            self.jxl = true;
            self.engine = true;
            self.workspace = true;
        } else if path.starts_with("crates/ferrisma-simd/") {
            // Shared SIMD load/store and CPU feature snapshot leaf crate.
            self.all();
        } else if path.starts_with("crates/ferrisma-testkit/") {
            // Shared dev-only test helper crate consumed by engine and codec tests.
            self.all();
        } else if path.starts_with("crates/libsharpyuv-core/") {
            self.webp = true;
            self.avif = true;
            self.engine = true;
            self.adapter = true;
            self.workspace = true;
        } else if ["src/", "tests/", "examples/"]
            .iter()
            .any(|p| path.starts_with(p))
            || [
                "scripts/audit-licenses.py",
                "scripts/test_audit_licenses.py",
                "scripts/bench-m1.sh",
                "scripts/m1-performance-smoke.sh",
                "scripts/m1-sharp-smoke.cjs",
            ]
            .contains(&path)
            || path.starts_with("scripts/bench/")
        {
            self.engine = true;
            self.adapter = true;
        } else if path.starts_with("homepage/") || path == ".github/workflows/homepage.yml" {
            // The standalone website workflow validates this separate dependency graph.
        } else if (path.starts_with("docs/")
            && [".md", ".png", ".jpg", ".jpeg", ".svg", ".webp"]
                .iter()
                .any(|suffix| path.ends_with(suffix)))
            || (!path.contains('/') && path.ends_with(".md"))
        {
        } else {
            self.all();
        }
    }
    fn output(&self) -> String {
        let mut rows = Vec::new();
        for (name, selected) in [
            ("jpeg", self.jpeg),
            ("webp", self.webp),
            ("jxl", self.jxl),
            ("avif", self.avif),
        ] {
            if selected && name == "jxl" {
                // JXL's per-change checks run as three jobs per architecture
                // so that each stays within the tier-1 budget of 15 minutes
                // (ADR-0027, amendment 2026-11-17): the pinned nightly's
                // stage (`pr`), and the checked-profile tests at the port's
                // rust-version (`msrv`) and on current stable (`stable`),
                // each building in its own target directory.
                for runner in ["ubuntu-24.04", "ubuntu-24.04-arm"] {
                    for part in JXL_PARTS {
                        rows.push(format!(
                            "{{\"codec\":\"jxl\",\"runner\":\"{runner}\",\"part\":\"{part}\"}}"
                        ));
                    }
                }
            } else if selected {
                rows.push(format!(
                    "{{\"codec\":\"{name}\",\"runner\":\"ubuntu-24.04\"}}"
                ));
                if name != "avif" {
                    rows.push(format!(
                        "{{\"codec\":\"{name}\",\"runner\":\"ubuntu-24.04-arm\"}}"
                    ));
                }
            }
        }
        let has = !rows.is_empty();
        if !has {
            rows.push("{\"codec\":\"none\",\"runner\":\"ubuntu-24.04\"}".into());
        }
        format!(
            "engine={}\nkernels={}\nadapter={}\njpeg={}\nwebp={}\njxl={}\navif={}\nworkspace={}\nhas-codecs={}\nmatrix={{\"include\":[{}]}}\n",
            self.engine,
            self.kernels,
            self.adapter,
            self.jpeg,
            self.webp,
            self.jxl,
            self.avif,
            self.workspace,
            has,
            rows.join(",")
        )
    }
}
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}
fn option(args: &[String], flag: &str) -> Result<Option<String>> {
    let mut values = args.iter().enumerate().filter(|(_, a)| a.as_str() == flag);
    let Some((i, _)) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(format!("duplicate {flag}").into());
    }
    Ok(Some(
        args.get(i + 1)
            .filter(|v| !v.starts_with("--"))
            .ok_or(format!("missing value for {flag}"))?
            .clone(),
    ))
}
fn validate_args(args: &[String], valued: &[&str], switches: &[&str]) -> Result<()> {
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if valued.contains(&flag) {
            i += 1;
            if i == args.len() || args[i].starts_with("--") {
                return Err(format!("missing value for {flag}").into());
            }
        } else if !switches.contains(&flag) {
            return Err(format!("unknown argument: {flag}").into());
        }
        i += 1;
    }
    Ok(())
}
fn selection_from_git(dir: &Path, base: &str, head: &str) -> Result<Selection> {
    let result = Command::new("git")
        .current_dir(dir)
        .args([
            "diff",
            "--no-renames",
            "--name-only",
            "-z",
            base,
            head,
            "--",
        ])
        .output()?;
    if !result.status.success() {
        return Err(format!(
            "git diff failed: {}",
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    let mut selection = Selection::default();
    for path in result.stdout.split(|b| *b == 0).filter(|p| !p.is_empty()) {
        match std::str::from_utf8(path) {
            Ok(p) => selection.classify(p),
            Err(_) => selection.all(),
        }
    }
    Ok(selection)
}
fn affected(args: &[String]) -> Result<()> {
    validate_args(args, &["--base", "--head", "--output"], &["--all"])?;
    let mut selection = Selection::default();
    let all = args.iter().any(|a| a == "--all");
    let base = option(args, "--base")?;
    let head = option(args, "--head")?;
    let output = option(args, "--output")?;
    if all {
        if base.is_some() || head.is_some() {
            return Err("--all cannot be combined with --base or --head".into());
        }
        selection.all();
    } else {
        let base = base.ok_or("missing --base")?;
        let head = head.ok_or("missing --head")?;
        selection = selection_from_git(&root(), &base, &head)?;
    }
    let result = selection.output();
    print!("{result}");
    if let Some(path) = output {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        file.write_all(result.as_bytes())?;
    }
    Ok(())
}
/// The jobs of JXL's per-change checks on each architecture (ci.yml's
/// codecs job reads `part`).
const JXL_PARTS: [&str; 3] = ["pr", "msrv", "stable"];
fn run(dir: &Path, command: &[&str]) -> Result<()> {
    let start = Instant::now();
    println!("[{}] {}", dir.display(), command.join(" "));
    let status = Command::new(command[0])
        .args(&command[1..])
        .current_dir(dir)
        .status()?;
    println!(
        "[{}] completed in {:.1}s ({status})",
        command[0],
        start.elapsed().as_secs_f64()
    );
    if !status.success() {
        return Err(format!("command failed: {}", command.join(" ")).into());
    }
    Ok(())
}
/// The safety ratchet of libavif-rs ADR 0059 for the libaom translation.
/// The measurement needs a Rust parser, so it is a tool of its own
/// (`tools/unsafe-ratchet`) and this runner, which stays on the standard
/// library (ADR-0027), only starts it. An optimized build measures the crate
/// in seconds; an unoptimized one takes about ten times as long.
fn aom_unsafe(args: &[String], offline: bool) -> Result<()> {
    validate_args(args, &["--base"], &["--write"])?;
    let mut command = vec!["cargo", "run", "--locked"];
    if offline {
        command.push("--offline");
    }
    command.extend(["--release", "-p", "ferrisma-unsafe-ratchet", "--"]);
    command.extend(args.iter().map(String::as_str));
    run(&root(), &command)
}
fn codecs(args: &[String]) -> Result<()> {
    validate_args(
        args,
        &["--codec", "--stage", "--base"],
        &["--tests-only", "--force-replay"],
    )?;
    let codec = option(args, "--codec")?.ok_or("missing --codec")?;
    let stage = option(args, "--stage")?.ok_or("missing --stage")?;
    let base = option(args, "--base")?;
    let tests_only = args.iter().any(|x| x == "--tests-only");
    let force_replay = args.iter().any(|x| x == "--force-replay");
    let dir = root().join("codecs").join(match codec.as_str() {
        "jpeg" => "libjpeg-turbo-rs",
        "webp" => "libwebp-rs",
        "jxl" => "libjxl-rs",
        "avif" => "libavif-rs",
        _ => return Err("invalid codec".into()),
    });
    if !["pr", "static", "test", "oracle"].contains(&stage.as_str()) {
        return Err("invalid stage".into());
    }
    if tests_only && stage != "pr" {
        return Err("--tests-only requires --stage pr".into());
    }
    if base.is_some() && codec != "avif" {
        return Err("--base is only supported for --codec avif".into());
    }
    if force_replay && (codec != "avif" || (stage != "static" && (stage != "pr" || tests_only))) {
        return Err("--force-replay requires --codec avif with --stage static or pr".into());
    }
    if stage != "pr" && codec != "avif" {
        let wrapper_stage = if stage == "oracle" { "test" } else { &stage };
        let mut cmd = vec!["python3", "tools/check.py", "--stage", wrapper_stage];
        if stage == "oracle" && codec != "jxl" {
            cmd.push("--oracle");
        }
        run(&dir, &cmd)?;
        if stage == "oracle" && codec == "webp" {
            cmd.push("--no-simd");
            run(&dir, &cmd)?;
        }
        return Ok(());
    }
    if codec == "avif" {
        if stage == "static" || (stage == "pr" && !tests_only) {
            let replay_base = base
                .clone()
                .or_else(|| {
                    env::var("FERRISMA_AVIF_REPLAY_BASE")
                        .ok()
                        .filter(|v| !v.is_empty())
                })
                .unwrap_or_else(|| "HEAD".into());
            provenance::check(&root(), provenance::Codec::Avif, true)?;
            for cmd in [
                &["python3", "tools/check_translation.py"][..],
                &["python3", "-I", "tools/stable_rust.py", "--check"],
                &["python3", "-I", "tools/aom_codec_features.py", "--check"],
                &[
                    "python3",
                    "-I",
                    "tools/optimize_aom_overheads.py",
                    "--check",
                ],
                &["python3", "-I", "tools/enable_aom_dispatch.py", "--check"],
                &[
                    "python3",
                    "-I",
                    "tools/enable_aom_dispatch.py",
                    "--linux",
                    "--check",
                ],
                &["python3", "-I", "tools/enable_dav1d_dispatch.py", "--check"],
                &["python3", "-I", "tools/prefix_c_abi_symbols.py", "--check"],
                &["python3", "tools/generate_licenses.py", "--check"],
                &[
                    "python3",
                    "-m",
                    "unittest",
                    "discover",
                    "-s",
                    "tests/ports",
                    "-p",
                    "*_test.py",
                ],
            ] {
                run(&dir, cmd)?;
            }
            let mut replay_cmd = vec![
                "python3",
                "-I",
                "tools/check_owned_sources_replay.py",
                "--base",
                replay_base.as_str(),
            ];
            if force_replay {
                replay_cmd.push("--force-replay");
            }
            run(&dir, &replay_cmd)?;
            let unsafe_args = match base {
                Some(rev) => vec!["--base".into(), rev],
                None => Vec::new(),
            };
            aom_unsafe(&unsafe_args, true)?;
        }
        if stage == "test" || stage == "pr" {
            run(
                &dir,
                &[
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "--release",
                    "-p",
                    "ferrisma-libavif",
                    "-p",
                    "ferrisma-libaom",
                    "-p",
                    "ferrisma-dav1d",
                    "-p",
                    "ferrisma-dav1d-kernels",
                    "-p",
                    "ferrisma-libavif-sharpyuv",
                ],
            )?;
            // Validate AOM encode-only and decode-only configurations (issue #152)
            // in the fast dev profile (reuses the same ferrisma-libaom build per mode).
            for cmd in [
                &[
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "-p",
                    "ferrisma-libavif",
                    "--no-default-features",
                    "--features",
                    "codec-aom-encode",
                    "--test",
                    "aom_feature_configs",
                ][..],
                &[
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "-p",
                    "ferrisma-libaom",
                    "--no-default-features",
                    "--features",
                    "encode",
                    "--test",
                    "feature_configs",
                ],
                &[
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "-p",
                    "ferrisma-libavif",
                    "--no-default-features",
                    "--features",
                    "codec-aom-decode",
                    "--test",
                    "aom_feature_configs",
                ],
                &[
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "-p",
                    "ferrisma-libaom",
                    "--no-default-features",
                    "--features",
                    "decode",
                    "--test",
                    "feature_configs",
                ],
            ] {
                run(&dir, cmd)?;
            }
        }
        if stage == "pr" {
            // dav1d's test-only feature (libavif-rs ADR 0062) still compiles.
            run(
                &dir,
                &[
                    "cargo",
                    "check",
                    "--locked",
                    "--offline",
                    "--release",
                    "-p",
                    "ferrisma-dav1d",
                    "--all-targets",
                    "--features",
                    "port-test-bridges",
                ],
            )?;
            run(
                &dir,
                &[
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "--profile",
                    "checked",
                    "-p",
                    "ferrisma-libavif-sharpyuv",
                    "--test",
                    "cross_port",
                ],
            )?;
            run(
                &dir,
                &[
                    "python3",
                    "tools/check_aom_golden.py",
                    "--implementation",
                    "rust",
                ],
            )?;
        }
        if stage == "oracle" {
            for cmd in [
                &["python3", "tools/build_sharpyuv.py"][..],
                &[
                    "cargo",
                    "rustc",
                    "--release",
                    "--locked",
                    "--offline",
                    "-p",
                    "ferrisma-libavif-sharpyuv",
                    "--lib",
                    "--features",
                    "c-abi",
                    "--crate-type",
                    "staticlib,cdylib",
                ],
                &["python3", "tools/check_sharpyuv.py"],
                &[
                    "cargo",
                    "test",
                    "--release",
                    "--locked",
                    "--offline",
                    "-p",
                    "ferrisma-libavif-sharpyuv",
                    "--test",
                    "cross_port",
                ],
                &["python3", "tools/check_aom_golden.py"],
            ] {
                run(&dir, cmd)?;
            }
        }
        return Ok(());
    }
    // The WebP and JPEG XL ports each have a second package: the C ABI crate
    // for their upstream test harnesses (WebP ADR 0004, issue #496). Each
    // package is tested by itself, so the library is tested as it ships,
    // without the `abi-internals` feature that the C ABI crate enables.
    let packages: &[&str] = match codec.as_str() {
        "jpeg" => &["ferrisma-libjpeg-turbo"],
        "webp" => &["ferrisma-libwebp", "ferrisma-libwebp-abi"],
        _ => &["ferrisma-libjxl", "ferrisma-libjxl-abi"],
    };
    let package = packages[0];
    if !tests_only {
        run(
            &dir,
            &["python3", "tools/check.py", "--stage", "static", "--msrv"],
        )?;
    }
    for package in packages {
        run(
            &dir,
            &[
                "cargo",
                "test",
                "--locked",
                "--offline",
                "-p",
                package,
                "--profile",
                "checked",
            ],
        )?;
    }
    if codec != "jxl" {
        for package in packages {
            run(
                &dir,
                &[
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "-p",
                    package,
                    "--profile",
                    "checked",
                    "--no-default-features",
                ],
            )?;
        }
    } else if tests_only {
        for name in lint::jxl_release_only_tests(&root())? {
            run(
                &dir,
                &[
                    "cargo",
                    "test",
                    "--locked",
                    "--offline",
                    "-p",
                    package,
                    "--release",
                    "--test",
                    &name,
                ],
            )?;
        }
    }
    Ok(())
}
fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("affected") => affected(&args[1..]),
        Some("codecs") => codecs(&args[1..]),
        Some("assembly") => {
            validate_args(&args[1..], &[], &[]).and_then(|()| assembly::check(&root()))
        }
        Some("unsafe-kernels") => {
            validate_args(&args[1..], &[], &[]).and_then(|()| unsafe_kernels::check(&root()))
        }
        Some("aom-unsafe") => aom_unsafe(&args[1..], false),
        Some("docs-links") => docs_links::run_cli(&root(), &args[1..]),
        Some("lint") => lint::run_cli(&root(), &args[1..]),
        Some("partition") => partition::run_cli(&args[1..]),
        Some("provenance") => provenance::run_cli(&root(), &args[1..]),
        _ => Err("usage: cargo xtask affected --base SHA --head SHA [--output PATH] | affected --all | codecs --codec NAME --stage pr|static|test|oracle [--tests-only] [--base REVISION] [--force-replay] | docs-links --codec jpeg|webp|jxl|all | lint --codec jpeg|webp|jxl|sharpyuv|all [--msrv|--canary] [--target TRIPLE] [--print-msrv|--print-release-tests] | partition plan|run|verify|check-heavy --granularity target|name ... | provenance --codec NAME|all [--tracked] | assembly | unsafe-kernels | aom-unsafe [--write] [--base REVISION]".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dependencies_and_docs() {
        let mut s = Selection::default();
        s.classify("docs/architecture.md");
        assert_eq!(s, Selection::default());
        s.classify("homepage/app/routes/home.tsx");
        s.classify("homepage/pnpm-lock.yaml");
        s.classify(".github/workflows/homepage.yml");
        assert_eq!(s, Selection::default());
        s.classify("crates/ferrisma-kernels/src/lib.rs");
        assert!(s.kernels && s.engine && s.adapter && !s.jpeg);
        s.classify("codecs/libavif-rs/src/lib.rs");
        assert!(s.avif && s.adapter);
    }
    #[test]
    fn conservative_and_webp() {
        let mut s = Selection::default();
        s.classify("codecs/libwebp-rs/src/lib.rs");
        assert!(s.webp && s.engine && s.workspace && !s.adapter && !s.avif);
        s.classify("new-config.toml");
        assert_eq!(s, {
            let mut all = Selection::default();
            all.all();
            all
        });
    }
    #[test]
    fn shared_sharpyuv_changes_select_both_codecs_and_consumers() {
        let mut selection = Selection::default();
        selection.classify("crates/libsharpyuv-core/src/sharpyuv.rs");
        assert!(selection.webp && selection.avif && selection.engine);
        assert!(selection.adapter && selection.workspace);
        assert!(!selection.jxl && !selection.jpeg && !selection.kernels);
    }
    #[test]
    fn avif_boundaries_and_port_changes_select_native_consumers() {
        for path in [
            "crates/ferrisma-avif-read/src/lib.rs",
            "crates/ferrisma-avif-write/src/lib.rs",
            "codecs/libavif-rs/src/read_sample_access.rs",
        ] {
            let mut selection = Selection::default();
            selection.classify(path);
            assert!(selection.avif && selection.engine && selection.adapter && selection.workspace);
            assert!(!selection.jxl && !selection.webp && !selection.jpeg);
        }
    }
    #[test]
    fn jxl_adapter_changes_select_engine_and_jxl() {
        for path in [
            "crates/ferrisma-jxl-decoder/src/lib.rs",
            "codecs/libjxl-rs/src/lib.rs",
            "codecs/libjxl-rs/abi/src/lib.rs",
        ] {
            let mut selection = Selection::default();
            selection.classify(path);
            assert!(selection.jxl && selection.engine && selection.workspace);
            assert!(!selection.avif && !selection.webp && !selection.jpeg);
        }
    }
    #[test]
    fn git_diff_selects_both_sides_of_rename_and_deletion() {
        let dir = std::env::temp_dir().join(format!("ferrisma-xtask-test-{}", std::process::id()));
        fs::create_dir_all(dir.join("codecs/libjpeg-turbo-rs")).unwrap();
        fs::create_dir_all(dir.join("codecs/libjxl-rs")).unwrap();
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .current_dir(&dir)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(&["init", "-q"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["config", "user.name", "Test"]);
        git(&["config", "user.email", "test@example.invalid"]);
        fs::write(dir.join("codecs/libjpeg-turbo-rs/old.rs"), "same content").unwrap();
        fs::write(dir.join("codecs/libjpeg-turbo-rs/deleted.rs"), "deleted").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "initial"]);
        fs::rename(
            dir.join("codecs/libjpeg-turbo-rs/old.rs"),
            dir.join("codecs/libjxl-rs/new.rs"),
        )
        .unwrap();
        fs::remove_file(dir.join("codecs/libjpeg-turbo-rs/deleted.rs")).unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-qm", "move"]);
        let selection = selection_from_git(&dir, "HEAD~1", "HEAD").unwrap();
        assert!(
            selection.jpeg
                && selection.jxl
                && selection.engine
                && !selection.webp
                && selection.workspace
        );
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn docs_code_is_conservative() {
        let mut selection = Selection::default();
        selection.classify("docs/example.rs");
        assert!(selection.jpeg && selection.engine && selection.workspace);
    }
    #[test]
    fn known_engine_scripts_are_scoped_and_unknown_scripts_fail_closed() {
        let mut selection = Selection::default();
        selection.classify("scripts/audit-licenses.py");
        assert!(selection.engine && selection.adapter && !selection.jpeg);
        selection.classify("scripts/new-shared-tool.py");
        assert!(
            selection.jpeg
                && selection.webp
                && selection.jxl
                && selection.avif
                && selection.workspace
        );
    }
    #[test]
    fn aom_unsafe_refuses_arguments_the_tool_does_not_have() {
        for args in [&["--check"][..], &["--base"], &["--base", "--write"]] {
            let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            assert!(aom_unsafe(&args, true).is_err(), "{args:?}");
        }
    }
    #[test]
    fn codecs_rejects_base_for_non_avif_codec() {
        let args: Vec<String> = ["--codec", "webp", "--stage", "static", "--base", "HEAD"]
            .iter()
            .map(|a| a.to_string())
            .collect();
        let err = codecs(&args).unwrap_err();
        assert!(
            err.to_string()
                .contains("--base is only supported for --codec avif")
        );
    }
    #[test]
    fn codecs_rejects_force_replay_outside_avif_static() {
        for raw in [
            &["--codec", "webp", "--stage", "static", "--force-replay"][..],
            &["--codec", "avif", "--stage", "test", "--force-replay"][..],
            &[
                "--codec",
                "avif",
                "--stage",
                "pr",
                "--tests-only",
                "--force-replay",
            ][..],
        ] {
            let args: Vec<String> = raw.iter().map(|a| a.to_string()).collect();
            let err = codecs(&args).unwrap_err();
            assert!(
                err.to_string().contains("--force-replay"),
                "unexpected error for {raw:?}: {err}"
            );
        }
    }
    #[test]
    fn failed_subcommand_propagates() {
        assert!(run(&root(), &["git", "--not-a-valid-git-option"]).is_err());
    }
    #[test]
    fn jxl_runs_three_parts_per_architecture() {
        let mut s = Selection::default();
        s.classify("codecs/libjxl-rs/src/lib.rs");
        let out = s.output();
        for runner in ["ubuntu-24.04", "ubuntu-24.04-arm"] {
            for part in JXL_PARTS {
                assert!(out.contains(&format!(
                    "{{\"codec\":\"jxl\",\"runner\":\"{runner}\",\"part\":\"{part}\"}}"
                )));
            }
        }
        assert_eq!(out.matches("\"codec\":\"jxl\"").count(), 6);
    }
    #[test]
    fn ferrisma_simd_selects_all_consumers() {
        let mut selection = Selection::default();
        selection.classify("crates/ferrisma-simd/src/x86.rs");
        assert!(
            selection.engine
                && selection.kernels
                && selection.adapter
                && selection.jpeg
                && selection.webp
                && selection.jxl
                && selection.avif
                && selection.workspace
        );
    }
    #[test]
    fn ferrisma_testkit_selects_all_consumers() {
        let mut selection = Selection::default();
        selection.classify("crates/ferrisma-testkit/src/oracle.rs");
        assert!(
            selection.engine
                && selection.adapter
                && selection.jpeg
                && selection.webp
                && selection.jxl
                && selection.avif
                && selection.workspace
        );
    }
    #[test]
    fn sentinel_matrix() {
        let out = Selection::default().output();
        assert!(out.contains("has-codecs=false"));
        assert!(out.contains("\"codec\":\"none\""));
    }
}
