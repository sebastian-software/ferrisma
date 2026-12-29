use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Codec {
    Jpeg,
    Webp,
    Jxl,
    Sharpyuv,
    All,
}

impl Codec {
    fn parse(name: &str) -> Result<Self> {
        match name {
            "jpeg" => Ok(Self::Jpeg),
            "webp" => Ok(Self::Webp),
            "jxl" => Ok(Self::Jxl),
            "sharpyuv" => Ok(Self::Sharpyuv),
            "all" => Ok(Self::All),
            other => Err(format!(
                "invalid --codec '{other}'; expected jpeg, webp, jxl, sharpyuv, or all"
            )
            .into()),
        }
    }

    fn manifest_path(self, workspace: &Path) -> Option<PathBuf> {
        match self {
            Self::Jpeg => Some(workspace.join("codecs/libjpeg-turbo-rs/Cargo.toml")),
            Self::Webp => Some(workspace.join("codecs/libwebp-rs/Cargo.toml")),
            Self::Jxl => Some(workspace.join("codecs/libjxl-rs/Cargo.toml")),
            Self::Sharpyuv => Some(workspace.join("crates/libsharpyuv-core/Cargo.toml")),
            Self::All => None,
        }
    }

    fn packages(self) -> &'static [&'static str] {
        match self {
            Self::Jpeg => &["ferrisma-libjpeg-turbo"],
            Self::Webp => &["ferrisma-libwebp", "ferrisma-libwebp-abi"],
            Self::Jxl => &["ferrisma-libjxl"],
            Self::Sharpyuv => &["ferrisma-sharpyuv"],
            Self::All => &[],
        }
    }

    fn lint_codecs(self) -> Result<&'static [Self]> {
        match self {
            Self::Jpeg => Ok(&[Self::Jpeg]),
            Self::Webp => Ok(&[Self::Webp]),
            Self::Jxl => Ok(&[Self::Jxl]),
            Self::All => Ok(&[Self::Jpeg, Self::Webp, Self::Jxl]),
            Self::Sharpyuv => Err("--codec sharpyuv only supports --print-msrv".into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Standard { msrv: bool },
    Canary,
}

#[derive(Debug, PartialEq, Eq)]
struct CliOptions {
    codec: Codec,
    msrv: bool,
    canary: bool,
    print_msrv: bool,
    print_release_tests: bool,
    target: Option<String>,
}

fn parse_args(args: &[String]) -> Result<CliOptions> {
    let mut codec: Option<Codec> = None;
    let mut msrv = false;
    let mut canary = false;
    let mut print_msrv = false;
    let mut print_release_tests = false;
    let mut target: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--codec" => {
                if codec.is_some() {
                    return Err("duplicate --codec".into());
                }
                let value = args
                    .get(i + 1)
                    .filter(|v| !v.starts_with("--"))
                    .ok_or("missing value for --codec")?;
                codec = Some(Codec::parse(value)?);
                i += 2;
            }
            "--target" => {
                if target.is_some() {
                    return Err("duplicate --target".into());
                }
                let value = args
                    .get(i + 1)
                    .filter(|v| !v.starts_with("--"))
                    .ok_or("missing value for --target")?;
                target = Some(value.clone());
                i += 2;
            }
            "--msrv" => {
                if msrv {
                    return Err("duplicate --msrv".into());
                }
                msrv = true;
                i += 1;
            }
            "--canary" => {
                if canary {
                    return Err("duplicate --canary".into());
                }
                canary = true;
                i += 1;
            }
            "--print-msrv" => {
                if print_msrv {
                    return Err("duplicate --print-msrv".into());
                }
                print_msrv = true;
                i += 1;
            }
            "--print-release-tests" => {
                if print_release_tests {
                    return Err("duplicate --print-release-tests".into());
                }
                print_release_tests = true;
                i += 1;
            }
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }

    let codec = codec.ok_or("missing --codec")?;
    if msrv && canary {
        return Err("--msrv and --canary cannot be combined".into());
    }
    if print_msrv && (msrv || canary || target.is_some() || print_release_tests) {
        return Err("--print-msrv cannot be combined with other lint options".into());
    }
    if print_msrv && codec == Codec::All {
        return Err("--print-msrv requires a single codec (not all)".into());
    }
    if print_release_tests && (msrv || canary || target.is_some() || print_msrv) {
        return Err("--print-release-tests cannot be combined with other lint options".into());
    }
    if print_release_tests && codec != Codec::Jxl {
        return Err("--print-release-tests is only supported for --codec jxl".into());
    }

    Ok(CliOptions {
        codec,
        msrv,
        canary,
        print_msrv,
        print_release_tests,
        target,
    })
}

/// Reads the workspace's single pinned Clippy toolchain from `tools/lint-toolchain`
/// (ADR-0027, amendment 2026-11-15).
pub(crate) fn lint_toolchain(workspace: &Path) -> Result<String> {
    let path = workspace.join("tools/lint-toolchain");
    let raw = fs::read_to_string(&path)
        .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return Err(format!("invalid toolchain in {}", path.display()).into());
    }
    Ok(trimmed.to_owned())
}

/// Strips an unquoted `# ...` comment from a TOML line while preserving `#`
/// inside basic (`"..."`) and literal (`'...'`) strings.
fn strip_toml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(b'"') if b == b'\\' => {
                i += 2;
                continue;
            }
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'#' => return line[..i].trim_end(),
            None => {}
        }
        i += 1;
    }
    line.trim_end()
}

/// Parses `rust-version = "..."` from the `[package]` table of a `Cargo.toml`.
fn parse_package_rust_version(toml: &str, manifest: &Path) -> Result<String> {
    let mut in_package = false;
    let mut found: Option<String> = None;

    for raw_line in toml.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            let header = strip_toml_comment(line);
            if header.ends_with(']') {
                in_package = header == "[package]";
                continue;
            }
        }
        if !in_package {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "rust-version" {
            continue;
        }
        let value = value.trim();
        let Some((quote, rest)) = value
            .strip_prefix('"')
            .map(|r| ('"', r))
            .or_else(|| value.strip_prefix('\'').map(|r| ('\'', r)))
        else {
            return Err(format!(
                "expected quoted string for rust-version in {}",
                manifest.display()
            )
            .into());
        };
        let Some((version, trailing)) = rest.split_once(quote) else {
            return Err(
                format!("unterminated rust-version string in {}", manifest.display()).into(),
            );
        };
        let trailing = trailing.trim();
        if !trailing.is_empty() && !trailing.starts_with('#') {
            return Err(format!(
                "unexpected trailing tokens after rust-version in {}",
                manifest.display()
            )
            .into());
        }
        if version.is_empty() || version.chars().any(char::is_whitespace) {
            return Err(
                format!("invalid rust-version '{version}' in {}", manifest.display()).into(),
            );
        }
        if found.replace(version.to_owned()).is_some() {
            return Err(format!("duplicate rust-version in {}", manifest.display()).into());
        }
    }

    found.ok_or_else(|| format!("missing [package].rust-version in {}", manifest.display()).into())
}

/// Reads a codec or shared crate's declared `rust-version` from its `Cargo.toml`.
pub(crate) fn rust_version(workspace: &Path, codec: Codec) -> Result<String> {
    let manifest = codec
        .manifest_path(workspace)
        .ok_or("rust-version lookup requires a single codec")?;
    let content = fs::read_to_string(&manifest)
        .map_err(|err| format!("failed to read {}: {err}", manifest.display()))?;
    parse_package_rust_version(&content, &manifest)
}

/// Discovers `codecs/libjxl-rs/tests/*.rs` binaries gated on `cfg(not(debug_assertions))`.
///
/// Tests compiled only without debug assertions are absent from the checked
/// profile, so their whole binaries also run in an ordinary release build.
pub(crate) fn jxl_release_only_tests(workspace: &Path) -> Result<Vec<String>> {
    let tests_dir = workspace.join("codecs/libjxl-rs/tests");
    let mut names = Vec::new();
    for entry in fs::read_dir(&tests_dir)
        .map_err(|err| format!("failed to read {}: {err}", tests_dir.display()))?
    {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "rs")
            && fs::read_to_string(&path)?.contains("cfg(not(debug_assertions))")
        {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| format!("non-UTF-8 test filename: {}", path.display()))?;
            names.push(stem.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

fn push_packages(cmd: &mut Vec<String>, codec: Codec) {
    for package in codec.packages() {
        cmd.push("-p".into());
        cmd.push((*package).into());
    }
}

fn push_target(cmd: &mut Vec<String>, target: Option<&str>) {
    if let Some(triple) = target {
        cmd.push("--target".into());
        cmd.push(triple.into());
    }
}

fn clippy_commands(codec: Codec, toolchain: &str, target: Option<&str>) -> Vec<Vec<String>> {
    let mut first = vec![
        "cargo".into(),
        format!("+{toolchain}"),
        "clippy".into(),
        "--locked".into(),
        "--offline".into(),
    ];
    push_packages(&mut first, codec);
    push_target(&mut first, target);
    first.extend([
        "--all-targets".into(),
        "--all-features".into(),
        "--".into(),
        "-D".into(),
        "warnings".into(),
    ]);

    let mut commands = vec![first];
    if codec == Codec::Jpeg {
        let mut second = vec![
            "cargo".into(),
            format!("+{toolchain}"),
            "clippy".into(),
            "--locked".into(),
            "--offline".into(),
        ];
        push_packages(&mut second, codec);
        push_target(&mut second, target);
        second.extend([
            "--all-targets".into(),
            "--no-default-features".into(),
            "--features".into(),
            "oracle".into(),
            "--".into(),
            "-D".into(),
            "warnings".into(),
        ]);
        commands.push(second);
    }
    commands
}

fn plan_commands(
    workspace: &Path,
    codec: Codec,
    mode: Mode,
    target: Option<&str>,
) -> Result<Vec<Vec<String>>> {
    let codecs = codec.lint_codecs()?;
    let pinned = match mode {
        Mode::Standard { .. } => Some(lint_toolchain(workspace)?),
        Mode::Canary => None,
    };
    let mut commands = Vec::new();
    for &entry in codecs {
        match mode {
            Mode::Standard { msrv } => {
                let mut fmt = vec!["cargo".into(), "fmt".into()];
                push_packages(&mut fmt, entry);
                fmt.extend(["--".into(), "--check".into()]);
                commands.push(fmt);

                let tc = pinned.as_deref().expect("pinned lint toolchain loaded");
                commands.extend(clippy_commands(entry, tc, target));

                if msrv {
                    let version = rust_version(workspace, entry)?;
                    let mut check = vec![
                        "cargo".into(),
                        format!("+{version}"),
                        "check".into(),
                        "--locked".into(),
                        "--offline".into(),
                    ];
                    push_packages(&mut check, entry);
                    push_target(&mut check, target);
                    check.extend(["--all-targets".into(), "--all-features".into()]);
                    commands.push(check);
                }
            }
            Mode::Canary => {
                commands.extend(clippy_commands(entry, "stable", target));
            }
        }
    }
    Ok(commands)
}

fn run_command(dir: &Path, command: &[String]) -> Result<()> {
    let start = Instant::now();
    println!("[{}] {}", dir.display(), command.join(" "));
    let status = Command::new(&command[0])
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

pub(crate) fn run_cli(workspace: &Path, args: &[String]) -> Result<()> {
    let opts = parse_args(args)?;
    if opts.print_msrv {
        println!("{}", rust_version(workspace, opts.codec)?);
        return Ok(());
    }
    if opts.print_release_tests {
        for name in jxl_release_only_tests(workspace)? {
            println!("{name}");
        }
        return Ok(());
    }
    let mode = if opts.canary {
        Mode::Canary
    } else {
        Mode::Standard { msrv: opts.msrv }
    };
    let commands = plan_commands(workspace, opts.codec, mode, opts.target.as_deref())?;
    let mut failures = Vec::new();
    for command in commands {
        match run_command(workspace, &command) {
            Ok(()) => {}
            Err(err) if opts.canary => failures.push(err.to_string()),
            Err(err) => return Err(err),
        }
    }
    if !failures.is_empty() {
        return Err(failures.join("; ").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf()
    }

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_owned()).collect()
    }

    #[test]
    fn reads_workspace_lint_toolchain_and_all_declared_msrvs() {
        let root = workspace_root();
        let tc = lint_toolchain(&root).unwrap();
        assert!(!tc.is_empty());
        assert!(tc.starts_with("1."));

        for codec in [Codec::Jpeg, Codec::Webp, Codec::Jxl, Codec::Sharpyuv] {
            let msrv = rust_version(&root, codec).unwrap();
            assert!(
                msrv.starts_with("1."),
                "unexpected MSRV for {codec:?}: {msrv}"
            );
        }
    }

    #[test]
    fn parses_rust_version_only_from_package_table() {
        let manifest = Path::new("Cargo.toml");
        let valid = r#"
[package] # header comment
name = "demo"
rust-version = "1.94" # comment

[package.metadata] # another table with comment
rust-version = "1.80"

[package.metadata."build#1"] # quoted key containing '#'
rust-version = "1.70"

[package.metadata.'tag#2']
rust-version = "1.60"
"#;
        assert_eq!(parse_package_rust_version(valid, manifest).unwrap(), "1.94");

        let single_quoted = "[package]\nrust-version = '1.95' # literal string\n[package.metadata.\"build#1\"]\nrust-version = \"1.70\"\n";
        assert_eq!(
            parse_package_rust_version(single_quoted, manifest).unwrap(),
            "1.95"
        );

        let only_other_table = "[dependencies] # comment\nrust-version = \"1.90\"\n";
        assert!(parse_package_rust_version(only_other_table, manifest).is_err());

        let duplicate = "[package]\nrust-version = \"1.93\"\nrust-version = \"1.94\"\n";
        assert!(parse_package_rust_version(duplicate, manifest).is_err());

        let trailing = "[package]\nrust-version = \"1.93\" garbage\n";
        assert!(parse_package_rust_version(trailing, manifest).is_err());

        let empty = "[package]\nrust-version = \"\"\n";
        assert!(parse_package_rust_version(empty, manifest).is_err());
    }

    #[test]
    fn validates_cli_argument_combinations() {
        assert!(parse_args(&[]).is_err());
        assert!(parse_args(&s(&["--codec", "avif"])).is_err());
        assert!(parse_args(&s(&["--codec", "jpeg", "--msrv", "--canary"])).is_err());
        assert!(parse_args(&s(&["--codec", "all", "--print-msrv"])).is_err());
        assert!(parse_args(&s(&["--codec", "jpeg", "--print-msrv", "--msrv"])).is_err());
        assert!(parse_args(&s(&["--codec", "webp", "--print-release-tests"])).is_err());
        assert!(parse_args(&s(&["--codec", "jxl", "--print-release-tests", "--canary"])).is_err());
        assert!(parse_args(&s(&["--codec", "jpeg", "--msrv", "--msrv"])).is_err());

        let ok = parse_args(&s(&["--codec", "sharpyuv", "--print-msrv"])).unwrap();
        assert_eq!(ok.codec, Codec::Sharpyuv);
        assert!(ok.print_msrv);
    }

    #[test]
    fn plans_exact_commands_for_each_codec_and_mode() {
        let root = workspace_root();
        let tc = lint_toolchain(&root).unwrap();
        let jpeg_msrv = rust_version(&root, Codec::Jpeg).unwrap();
        let webp_msrv = rust_version(&root, Codec::Webp).unwrap();

        let jpeg = plan_commands(
            &root,
            Codec::Jpeg,
            Mode::Standard { msrv: true },
            Some("x86_64-apple-darwin"),
        )
        .unwrap();
        assert_eq!(
            jpeg,
            vec![
                s(&[
                    "cargo",
                    "fmt",
                    "-p",
                    "ferrisma-libjpeg-turbo",
                    "--",
                    "--check"
                ]),
                s(&[
                    "cargo",
                    &format!("+{tc}"),
                    "clippy",
                    "--locked",
                    "--offline",
                    "-p",
                    "ferrisma-libjpeg-turbo",
                    "--target",
                    "x86_64-apple-darwin",
                    "--all-targets",
                    "--all-features",
                    "--",
                    "-D",
                    "warnings",
                ]),
                s(&[
                    "cargo",
                    &format!("+{tc}"),
                    "clippy",
                    "--locked",
                    "--offline",
                    "-p",
                    "ferrisma-libjpeg-turbo",
                    "--target",
                    "x86_64-apple-darwin",
                    "--all-targets",
                    "--no-default-features",
                    "--features",
                    "oracle",
                    "--",
                    "-D",
                    "warnings",
                ]),
                s(&[
                    "cargo",
                    &format!("+{jpeg_msrv}"),
                    "check",
                    "--locked",
                    "--offline",
                    "-p",
                    "ferrisma-libjpeg-turbo",
                    "--target",
                    "x86_64-apple-darwin",
                    "--all-targets",
                    "--all-features",
                ]),
            ]
        );

        let webp = plan_commands(&root, Codec::Webp, Mode::Standard { msrv: true }, None).unwrap();
        assert_eq!(
            webp,
            vec![
                s(&[
                    "cargo",
                    "fmt",
                    "-p",
                    "ferrisma-libwebp",
                    "-p",
                    "ferrisma-libwebp-abi",
                    "--",
                    "--check",
                ]),
                s(&[
                    "cargo",
                    &format!("+{tc}"),
                    "clippy",
                    "--locked",
                    "--offline",
                    "-p",
                    "ferrisma-libwebp",
                    "-p",
                    "ferrisma-libwebp-abi",
                    "--all-targets",
                    "--all-features",
                    "--",
                    "-D",
                    "warnings",
                ]),
                s(&[
                    "cargo",
                    &format!("+{webp_msrv}"),
                    "check",
                    "--locked",
                    "--offline",
                    "-p",
                    "ferrisma-libwebp",
                    "-p",
                    "ferrisma-libwebp-abi",
                    "--all-targets",
                    "--all-features",
                ]),
            ]
        );

        let canary = plan_commands(&root, Codec::All, Mode::Canary, None).unwrap();
        assert_eq!(canary.len(), 4);
        assert!(
            canary
                .iter()
                .all(|cmd| cmd[1] == "+stable" && cmd[2] == "clippy")
        );
        assert!(canary[2].contains(&"ferrisma-libwebp-abi".to_owned()));
        assert!(canary[3].contains(&"ferrisma-libjxl".to_owned()));
        assert!(!canary[3].contains(&"ferrisma-libjxl-abi".to_owned()));

        assert!(plan_commands(&root, Codec::Sharpyuv, Mode::Canary, None).is_err());
    }

    #[test]
    fn discovers_jxl_release_only_tests() {
        let root = workspace_root();
        let tests = jxl_release_only_tests(&root).unwrap();
        assert!(
            tests.contains(&"from_linear".to_owned()),
            "expected from_linear in release-only tests: {tests:?}"
        );
        let mut sorted = tests.clone();
        sorted.sort();
        assert_eq!(tests, sorted);
    }
}
