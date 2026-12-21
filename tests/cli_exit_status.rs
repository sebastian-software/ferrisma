//! The command's error output and exit status (since 2026-11-16, ADR-0040
//! amendment of that date): `--help` prints the usage on standard output and
//! exits 0; every usage error exits 2 and every processing error 1, each
//! with one `error: <message>` line on standard error, and an error the
//! engine returned adds a `failure: kind=… reason=…` line.
#![cfg(feature = "cli")]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use ferrisma::pipeline::{ImageFormat, InspectionLimits, inspect};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn temp(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("cli-exit-{}-{name}", std::process::id()))
}

fn ferrisma(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ferrisma"))
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn help_prints_the_usage_on_standard_output_and_succeeds() {
    for flag in ["--help", "-h"] {
        for args in [&[flag][..], &["missing.jpg", "out.webp", "8", "8", flag]] {
            let result = ferrisma(args);
            assert_eq!(result.status.code(), Some(0), "{args:?}");
            let stdout = text(&result.stdout);
            assert!(stdout.starts_with("usage: "), "{stdout}");
            assert!(stdout.contains("--kernel-level=scalar|neon|avx2|avx512"));
            assert!(stdout.contains("--help|-h"));
            assert!(stdout.contains("--jpeg-shrink-on-load"));
            assert!(result.stderr.is_empty(), "{}", text(&result.stderr));
        }
    }
    // `--version` keeps its precedence and output.
    let version = ferrisma(&["--help", "--version"]);
    assert_eq!(version.status.code(), Some(0));
    assert!(text(&version.stdout).starts_with("ferrisma "));
}

#[test]
fn jpeg_shrink_on_load_reports_requested_and_achieved_scales() {
    let input = format!("{ROOT}/tests/fixtures/orientation/jpeg-6.jpg");
    let output = temp("jpeg-shrink.webp");
    for (width, achieved) in [("4", "jpeg-half"), ("5", "full-resolution")] {
        let result = ferrisma(&[
            &input,
            output.to_str().unwrap(),
            width,
            "6",
            "--assume-srgb",
            "--jpeg-shrink-on-load",
        ]);
        assert_eq!(result.status.code(), Some(0), "{}", text(&result.stderr));
        let stdout = text(&result.stdout);
        let report = stdout
            .lines()
            .find(|line| line.starts_with("decoder_work: "))
            .unwrap();
        assert!(
            report.contains("decode_scaling_requested=jpeg-half"),
            "{report}"
        );
        assert!(
            report.contains(&format!("decode_scaling_achieved={achieved}")),
            "{report}"
        );
    }
    fs::remove_file(output).unwrap();
}

#[test]
fn usage_errors_exit_with_status_2() {
    let jpeg = format!("{ROOT}/tests/fixtures/sample.jpg");
    let webp = temp("usage.webp");
    let webp = webp.to_str().unwrap();
    let avif = temp("usage.avif");
    let avif = avif.to_str().unwrap();
    // Too few positional arguments print the usage after the error line.
    for args in [&[][..], &[jpeg.as_str(), webp, "8"]] {
        let result = ferrisma(args);
        assert_eq!(result.status.code(), Some(2), "{args:?}");
        let stderr = text(&result.stderr);
        assert!(
            stderr.starts_with(
                "error: missing arguments; INPUT OUTPUT WIDTH HEIGHT are required\nusage: "
            ),
            "{stderr}"
        );
        assert!(result.stdout.is_empty(), "{args:?}");
    }
    for (output, flags, message) in [
        (webp, &["--fast"][..], "error: unknown option: --fast\n"),
        (
            webp,
            &["--filter=area", "--filter=lanczos3"],
            "error: --filter may only be given once\n",
        ),
        (
            webp,
            &["--assume-srgb", "--use-rendered-icc"],
            "error: --assume-srgb and --use-rendered-icc are mutually exclusive\n",
        ),
        (
            webp,
            &["--transform-threads=x"],
            "error: invalid value in --transform-threads=x: invalid digit found in string\n",
        ),
        (
            webp,
            &["--crop=0,0,4"],
            "error: crop must be x,y,width,height\n",
        ),
        (
            webp,
            &["--avif-quality=80"],
            "error: --avif-quality requires .avif output\n",
        ),
        // A value the engine refuses as out of range is a usage error too;
        // its `failure:` line names the kind.
        (
            avif,
            &["--assume-srgb", "--avif-depth=9"],
            "error: the requested output depth is not one this encoder writes\n\
             failure: kind=invalid-options reason=none\n",
        ),
        (
            webp,
            &["--assume-srgb", "--max-input-mpx=0"],
            "error: input byte/pixel limits must be nonzero\n\
             failure: kind=invalid-options reason=none\n",
        ),
        (
            webp,
            &["--assume-srgb", "--max-input-mb=0"],
            "error: input byte/pixel limits must be nonzero\n\
             failure: kind=invalid-options reason=none\n",
        ),
    ] {
        let mut args = vec![jpeg.as_str(), output, "8", "8"];
        args.extend_from_slice(flags);
        let result = ferrisma(&args);
        assert_eq!(result.status.code(), Some(2), "{flags:?}");
        assert_eq!(text(&result.stderr), message, "{flags:?}");
        assert!(result.stdout.is_empty(), "{flags:?}");
    }
    for (args, message) in [
        (
            [jpeg.as_str(), webp, "x", "8"],
            "error: invalid WIDTH \"x\": invalid digit found in string\n",
        ),
        (
            [jpeg.as_str(), "out.bmp", "8", "8"],
            "error: output must have a .avif, .webp, .png, .jpg, .jpeg or .jxl extension\n",
        ),
        (
            ["in.bmp", webp, "8", "8"],
            "error: unsupported input file extension; expected .jpg, .jpeg, .webp, .png, .jxl or .avif\n",
        ),
        (
            [jpeg.as_str(), webp, "0", "8"],
            "error: image dimensions must be nonzero\nfailure: kind=invalid-options reason=none\n",
        ),
    ] {
        let result = ferrisma(&args);
        assert_eq!(result.status.code(), Some(2), "{args:?}");
        assert_eq!(text(&result.stderr), message, "{args:?}");
    }
}

#[test]
fn processing_errors_exit_with_status_1() {
    let jpeg = format!("{ROOT}/tests/fixtures/sample.jpg");
    let webp = temp("processing.webp");
    let webp = webp.to_str().unwrap();
    let run = |input: &str, size: &str, flags: &[&str]| {
        let mut args = vec![input, webp, size, size];
        args.extend_from_slice(flags);
        ferrisma(&args)
    };
    // A refused input: an untagged JPEG under the strict policy.
    let refused = run(&jpeg, "8", &[]);
    assert_eq!(refused.status.code(), Some(1));
    let stderr = text(&refused.stderr);
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(lines[0].starts_with("error: "), "{stderr}");
    assert_eq!(
        lines[1],
        "failure: kind=unsupported-color reason=color-signal-missing"
    );
    // Malformed input.
    let broken = temp("broken.jpg");
    std::fs::write(&broken, b"not a jpeg").unwrap();
    let malformed = run(broken.to_str().unwrap(), "8", &["--assume-srgb"]);
    assert_eq!(malformed.status.code(), Some(1));
    assert!(
        text(&malformed.stderr).ends_with("\nfailure: kind=malformed-input reason=none\n"),
        "{}",
        text(&malformed.stderr)
    );
    // A resource limit: the output frame does not fit a 1 MiB budget.
    let exhausted = run(&jpeg, "4000", &["--assume-srgb", "--budget-mb=1"]);
    assert_eq!(exhausted.status.code(), Some(1));
    assert!(
        text(&exhausted.stderr).ends_with("\nfailure: kind=resource-exhausted reason=none\n"),
        "{}",
        text(&exhausted.stderr)
    );
    // Over-limit compressed input exits 1 with `failure: kind=input-limit-exceeded`.
    let oversized = temp("oversized.jpg");
    std::fs::write(&oversized, vec![0_u8; 1024 * 1024 + 1]).unwrap();
    let too_large = run(
        oversized.to_str().unwrap(),
        "8",
        &["--assume-srgb", "--max-input-mb=1"],
    );
    assert_eq!(too_large.status.code(), Some(1));
    assert!(
        text(&too_large.stderr).ends_with("\nfailure: kind=input-limit-exceeded reason=none\n"),
        "{}",
        text(&too_large.stderr)
    );
    std::fs::remove_file(oversized).unwrap();
    // An unreadable input is a processing error without a `failure:` line.
    let missing = temp("missing.jpg");
    let unreadable = run(missing.to_str().unwrap(), "8", &["--assume-srgb"]);
    assert_eq!(unreadable.status.code(), Some(1));
    let stderr = text(&unreadable.stderr);
    assert!(
        stderr.starts_with(&format!("error: cannot read {}: ", missing.display())),
        "{stderr}"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    std::fs::remove_file(broken).unwrap();
    // Success still exits 0, with nothing but the memory note on stderr.
    let success = run(&jpeg, "8", &["--assume-srgb"]);
    assert_eq!(success.status.code(), Some(0), "{}", text(&success.stderr));
    assert!(!text(&success.stderr).contains("error"));
    std::fs::remove_file(webp).unwrap();
}

#[test]
fn replaces_an_existing_image_and_can_convert_in_place() {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    let jpeg = format!("{ROOT}/tests/fixtures/sample.jpg");
    let directory = temp("overwrite");
    fs::create_dir(&directory).unwrap();
    let destination = directory.join("image.webp");
    fs::write(&destination, b"previous image").unwrap();
    #[cfg(unix)]
    let alias = {
        fs::set_permissions(&destination, fs::Permissions::from_mode(0o640)).unwrap();
        let alias = directory.join("previous.webp");
        fs::hard_link(&destination, &alias).unwrap();
        alias
    };

    let run = |input: &str, size: &str, profile: &str| {
        let result = Command::new(env!("CARGO_BIN_EXE_ferrisma"))
            .current_dir(&directory)
            .args([input, "image.webp", size, size, profile])
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(0), "{}", text(&result.stderr));
        let bytes = fs::read(&destination).unwrap();
        inspect(&bytes, ImageFormat::WebP, &InspectionLimits::default()).unwrap()
    };

    let first = run(&jpeg, "8", "--assume-srgb");
    assert_eq!((first.width, first.height), (8, 8));
    let second = run("image.webp", "4", "--use-rendered-icc");
    assert_eq!((second.width, second.height), (4, 4));
    #[cfg(unix)]
    {
        assert_eq!(
            fs::metadata(&destination).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(fs::read(&alias).unwrap(), b"previous image");
        fs::remove_file(alias).unwrap();
    }
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
    fs::remove_dir_all(&directory).unwrap();
}

#[cfg(unix)]
#[test]
fn replaces_the_target_of_an_existing_symlink() {
    use std::os::unix::fs::symlink;

    let jpeg = format!("{ROOT}/tests/fixtures/sample.jpg");
    let directory = temp("linked");
    let targets = directory.join("targets");
    fs::create_dir_all(&targets).unwrap();
    let target = targets.join("original.webp");
    let link = directory.join("link.webp");
    fs::write(&target, b"previous image").unwrap();
    symlink("targets/original.webp", &link).unwrap();

    let result = ferrisma(&[&jpeg, link.to_str().unwrap(), "8", "8", "--assume-srgb"]);

    assert_eq!(result.status.code(), Some(0), "{}", text(&result.stderr));
    assert_eq!(
        fs::read_link(&link).unwrap(),
        PathBuf::from("targets/original.webp")
    );
    let bytes = fs::read(&target).unwrap();
    let image = inspect(&bytes, ImageFormat::WebP, &InspectionLimits::default()).unwrap();
    assert_eq!((image.width, image.height), (8, 8));
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 2);
    assert_eq!(fs::read_dir(&targets).unwrap().count(), 1);
    fs::remove_dir_all(&directory).unwrap();
}

#[cfg(unix)]
#[test]
fn refuses_dangling_symlinks_and_unwritable_destinations() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let jpeg = format!("{ROOT}/tests/fixtures/sample.jpg");
    let directory = temp("unwritable");
    fs::create_dir(&directory).unwrap();
    let original = directory.join("original.webp");
    let link = directory.join("link.webp");
    fs::write(&original, b"previous image").unwrap();
    fs::set_permissions(&original, fs::Permissions::from_mode(0o444)).unwrap();
    symlink("missing.webp", &link).unwrap();

    let refuse = |destination: &std::path::Path| {
        let result = ferrisma(&[
            &jpeg,
            destination.to_str().unwrap(),
            "8",
            "8",
            "--assume-srgb",
        ]);
        assert_eq!(result.status.code(), Some(1));
        assert!(
            text(&result.stderr)
                .starts_with(&format!("error: cannot write {}: ", destination.display()))
        );
        assert_eq!(result.stdout.as_slice(), b"");
    };
    refuse(&link);
    assert!(!directory.join("missing.webp").exists());
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());

    // A privileged test process can have write access to mode 0444.
    if fs::File::options().write(true).open(&original).is_err() {
        refuse(&original);
    }
    assert_eq!(fs::read(&original).unwrap(), b"previous image");
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 2);
    fs::remove_dir_all(&directory).unwrap();
}
