use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

use crate::{Result, option, validate_args};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Codec {
    Jpeg,
    Webp,
    Jxl,
    Avif,
}

impl Codec {
    fn parse(name: &str) -> Result<Self> {
        match name {
            "jpeg" => Ok(Self::Jpeg),
            "webp" => Ok(Self::Webp),
            "jxl" => Ok(Self::Jxl),
            "avif" => Ok(Self::Avif),
            other => Err(format!(
                "invalid codec: {other} (expected jpeg, webp, jxl, avif, or all)"
            )
            .into()),
        }
    }

    fn port_dir(self, workspace: &Path) -> PathBuf {
        workspace.join("codecs").join(match self {
            Self::Jpeg => "libjpeg-turbo-rs",
            Self::Webp => "libwebp-rs",
            Self::Jxl => "libjxl-rs",
            Self::Avif => "libavif-rs",
        })
    }
}

pub(crate) fn run_cli(workspace: &Path, args: &[String]) -> Result<()> {
    validate_args(args, &["--codec"], &["--tracked"])?;
    let codec_arg = option(args, "--codec")?.ok_or("missing --codec")?;
    let tracked = args.iter().any(|arg| arg == "--tracked");
    if codec_arg == "all" {
        for codec in [Codec::Jpeg, Codec::Webp, Codec::Jxl, Codec::Avif] {
            check(workspace, codec, tracked && codec == Codec::Avif)?;
        }
        return Ok(());
    }
    let codec = Codec::parse(&codec_arg)?;
    if tracked && codec != Codec::Avif {
        return Err("--tracked is only supported for --codec avif or --codec all".into());
    }
    check(workspace, codec, tracked)
}

pub(crate) fn check(workspace: &Path, codec: Codec, tracked: bool) -> Result<()> {
    match codec {
        Codec::Jpeg => check_jpeg(workspace),
        Codec::Webp => check_webp(workspace),
        Codec::Jxl => check_jxl(workspace),
        Codec::Avif => check_avif(workspace, tracked),
    }
}

struct GitlinkSpec<'a> {
    name: &'a str,
    path: String,
    revision: String,
    repository: String,
    tag: Option<String>,
    sentinel: Option<&'a str>,
    exact_gitmodules_url: bool,
    status_args: &'a [&'a str],
}

fn check_jpeg(workspace: &Path) -> Result<()> {
    let port_root = Codec::Jpeg.port_dir(workspace);
    let root_obj = read_json_object(&port_root.join("upstream.json"))?;
    let pin = get_object(&root_obj, "libjpeg-turbo", "upstream.json")?;
    let spec = GitlinkSpec {
        name: "libjpeg-turbo",
        path: get_string(pin, "path", "upstream.json")?.to_owned(),
        revision: get_string(pin, "revision", "upstream.json")?.to_owned(),
        repository: get_string(pin, "repository", "upstream.json")?.to_owned(),
        tag: pin
            .get("tag")
            .map(|v| expect_string(v, "upstream.json tag").map(str::to_owned))
            .transpose()?,
        sentinel: Some("src/jpeglib.h"),
        exact_gitmodules_url: false,
        status_args: &["status", "--porcelain", "--untracked-files=all"],
    };
    let gitmodules = read_gitmodules(workspace)?;
    let mut problems = Vec::new();
    verify_gitlink(workspace, &port_root, &gitmodules, &spec, &mut problems)?;
    fail_if_problems(&problems)?;
    let label = spec.tag.as_deref().unwrap_or(spec.name);
    println!(
        "Upstream pin verified: {label} at {}, unmodified",
        spec.revision
    );
    Ok(())
}

fn check_webp(workspace: &Path) -> Result<()> {
    let port_root = Codec::Webp.port_dir(workspace);
    let root_obj = read_json_object(&port_root.join("upstream.json"))?;
    let gitmodules = read_gitmodules(workspace)?;
    let mut problems = Vec::new();
    let mut summaries = Vec::new();
    let mut libwebp_path = None;

    for (name, value) in &root_obj {
        let pin = expect_object(value, &format!("upstream.json[{name}]"))?;
        let path = get_string(pin, "path", "upstream.json")?.to_owned();
        let revision = get_string(pin, "revision", "upstream.json")?.to_owned();
        let repository = get_string(pin, "repository", "upstream.json")?.to_owned();
        let tag = pin
            .get("tag")
            .map(|v| expect_string(v, "upstream.json tag").map(str::to_owned))
            .transpose()?;
        if name == "libwebp" {
            libwebp_path = Some(path.clone());
        }
        let short_rev = revision.get(..12).unwrap_or(&revision);
        summaries.push(format!("{path} at {short_rev}"));
        let spec = GitlinkSpec {
            name,
            path,
            revision,
            repository,
            tag,
            sentinel: None,
            exact_gitmodules_url: true,
            status_args: &[
                "status",
                "--porcelain",
                "--untracked-files=all",
                "--ignored=no",
            ],
        };
        verify_gitlink(workspace, &port_root, &gitmodules, &spec, &mut problems)?;
    }

    let libwebp_dir = port_root
        .join(libwebp_path.ok_or("upstream.json in libwebp-rs is missing the libwebp entry")?);
    for (copy, original) in [
        ("LICENSE", "COPYING"),
        ("PATENTS", "PATENTS"),
        ("AUTHORS", "AUTHORS"),
    ] {
        verify_notice_copy(
            &port_root.join(copy),
            &libwebp_dir.join(original),
            copy,
            original,
            &mut problems,
        );
    }

    fail_if_problems(&problems)?;
    println!(
        "Upstream pins and notices verified: {}",
        summaries.join(", ")
    );
    Ok(())
}

fn check_jxl(workspace: &Path) -> Result<()> {
    let port_root = Codec::Jxl.port_dir(workspace);
    let pin = read_json_object(&port_root.join("upstream.json"))?;
    let path = get_string(&pin, "path", "upstream.json")?.to_owned();
    let revision = get_string(&pin, "revision", "upstream.json")?.to_owned();
    let repository = get_string(&pin, "repository", "upstream.json")?.to_owned();
    let gitmodules = read_gitmodules(workspace)?;
    let mut problems = Vec::new();
    let spec = GitlinkSpec {
        name: "libjxl",
        path: path.clone(),
        revision: revision.clone(),
        repository,
        tag: None,
        sentinel: None,
        exact_gitmodules_url: false,
        status_args: &[
            "status",
            "--porcelain",
            "--untracked-files=normal",
            "--ignore-submodules=none",
        ],
    };
    verify_gitlink(workspace, &port_root, &gitmodules, &spec, &mut problems)?;
    fail_if_problems(&problems)?;

    let source = port_root.join(&path);
    for (nested, sentinel, label) in [
        ("third_party/highway", "hwy/base.h", "Highway"),
        ("third_party/brotli", "c/include/brotli/encode.h", "Brotli"),
        ("third_party/skcms", "skcms.h", "skcms"),
    ] {
        let nested_dir = source.join(nested);
        let tree_line = git_stdout(&source, &["ls-tree", "HEAD", nested])?;
        let expected = tree_line
            .split_whitespace()
            .nth(2)
            .ok_or_else(|| format!("missing git tree entry for {nested}"))?;
        if !nested_dir.join(sentinel).is_file() {
            problems.push(format!(
                "Initialize upstream's {nested} submodule; see CONTRIBUTING.md"
            ));
            continue;
        }
        let actual = git_stdout(&nested_dir, &["rev-parse", "HEAD"])?;
        if actual != expected {
            problems.push(format!(
                "{label} revision does not match upstream's submodule pin ({actual} != {expected})"
            ));
        }
    }

    for (copy, original, description) in [
        (
            "LICENSE",
            "LICENSE",
            "LICENSE differs from the pinned upstream notice",
        ),
        (
            "PATENTS",
            "PATENTS",
            "PATENTS differs from the pinned upstream notice",
        ),
        (
            "licenses/HIGHWAY-BSD-3-Clause.txt",
            "third_party/highway/LICENSE-BSD3",
            "The translated Highway helper's notice differs from upstream",
        ),
        (
            "licenses/SKCMS-BSD-3-Clause.txt",
            "third_party/skcms/LICENSE",
            "The translated skcms notice differs from upstream",
        ),
        (
            "licenses/BROTLI-MIT.txt",
            "third_party/brotli/LICENSE",
            "The translated Brotli notice differs from upstream",
        ),
    ] {
        verify_notice_equal(
            &port_root.join(copy),
            &source.join(original),
            description,
            &mut problems,
        );
    }

    let sort_reference = port_root.join("tools/reference/libcxx");
    let sort_pin = read_json_object(&sort_reference.join("source.json"))?;
    let files = get_object(&sort_pin, "files", "tools/reference/libcxx/source.json")?;
    verify_listed_hashes(
        &sort_reference,
        files,
        "libc++ reference snapshot",
        &mut problems,
    )?;

    fail_if_problems(&problems)?;
    println!("Pinned source and notices verified: {revision}");
    Ok(())
}

fn check_avif(workspace: &Path, tracked: bool) -> Result<()> {
    let port_root = Codec::Avif.port_dir(workspace);
    let mut manifests = vec![port_root.join("UPSTREAM.json")];
    let provenance_dir = port_root.join("provenance");
    let mut extra = Vec::new();
    for entry in fs::read_dir(&provenance_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name
            .to_str()
            .ok_or_else(|| format!("non-UTF-8 filename in {}", provenance_dir.display()))?;
        if name_str.ends_with("-source.json") {
            extra.push(entry.path());
        }
    }
    extra.sort();
    manifests.extend(extra);
    verify_snapshot_manifests(&port_root, &manifests, tracked)
}

fn verify_snapshot_manifests(port_root: &Path, manifests: &[PathBuf], tracked: bool) -> Result<()> {
    let tracked_files = if tracked {
        Some(git_tracked_files(port_root)?)
    } else {
        None
    };

    for record in manifests {
        let label = record
            .strip_prefix(port_root)
            .unwrap_or(record)
            .display()
            .to_string();
        let manifest = read_json_object(record)?;
        let source_rel = match manifest.get("source_root") {
            Some(v) => expect_string(v, &format!("{label} source_root"))?,
            None => "upstream/libavif",
        };
        let revision = get_string(&manifest, "revision", &label)?;
        let files_obj = get_object(&manifest, "files", &label)?;
        let mut expected = BTreeMap::new();
        for (rel, val) in files_obj {
            expected.insert(
                rel.clone(),
                expect_string(val, &format!("{label} files[{rel}]"))?.to_owned(),
            );
        }
        let source = resolve_snapshot_root(port_root, source_rel)?;
        let mut actual = BTreeMap::new();
        collect_file_hashes(&source, &source, &mut actual)?;

        let mut differences = BTreeSet::new();
        for key in actual.keys().chain(expected.keys()) {
            if actual.get(key) != expected.get(key) {
                differences.insert(key.clone());
            }
        }
        if !differences.is_empty() {
            let list: Vec<String> = differences.into_iter().collect();
            return Err(format!(
                "Upstream snapshot {} differs:\n{}",
                source.display(),
                list.join("\n")
            )
            .into());
        }

        if let Some(tracked_set) = &tracked_files {
            let mut missing = Vec::new();
            for name in expected.keys() {
                let rel_path = join_slash(source_rel, name);
                if !tracked_set.contains(&rel_path) {
                    missing.push(rel_path);
                }
            }
            if !missing.is_empty() {
                return Err(format!(
                    "Original snapshot files are absent from the Git index:\n{}",
                    missing.join("\n")
                )
                .into());
            }
        }
        println!("Verified {} upstream files at {revision}", actual.len());
    }
    Ok(())
}

fn verify_listed_hashes(
    base_dir: &Path,
    files: &BTreeMap<String, json::Value>,
    label: &str,
    problems: &mut Vec<String>,
) -> Result<()> {
    for (name, val) in files {
        let expected = expect_string(val, label)?;
        let path = base_dir.join(name);
        match sha256_file(&path) {
            Ok(actual) if actual == expected => {}
            Ok(_) => problems.push(format!("{label} mismatch: {name}")),
            Err(err) => problems.push(format!("{label} unreadable ({name}): {err}")),
        }
    }
    Ok(())
}

fn verify_gitlink(
    workspace: &Path,
    port_root: &Path,
    gitmodules: &[(String, Option<String>)],
    spec: &GitlinkSpec<'_>,
    problems: &mut Vec<String>,
) -> Result<()> {
    let checkout = port_root.join(&spec.path);
    let workspace_path = to_slash_string(
        checkout
            .strip_prefix(workspace)
            .map_err(|_| format!("{} is outside workspace", checkout.display()))?,
    )?;
    let path_key = format!("submodule.{workspace_path}.path");
    let matching_paths: Vec<Option<&str>> = gitmodules
        .iter()
        .filter(|(k, _)| k == &path_key)
        .map(|(_, v)| v.as_deref())
        .collect();
    match matching_paths.as_slice() {
        [Some(p)] if *p == workspace_path => {}
        [..] if matching_paths.len() > 1 => {
            problems.push(format!(
                "{}: .gitmodules has {} duplicate path entries for {}",
                spec.name,
                matching_paths.len(),
                spec.path
            ));
        }
        _ => {
            problems.push(format!(
                "{}: .gitmodules has no submodule at {}",
                spec.name, spec.path
            ));
        }
    }
    let url_key = format!("submodule.{workspace_path}.url");
    let matching_urls: Vec<Option<&str>> = gitmodules
        .iter()
        .filter(|(k, _)| k == &url_key)
        .map(|(_, v)| v.as_deref())
        .collect();
    match matching_urls.as_slice() {
        [Some(url)] => {
            let url_matches = if spec.exact_gitmodules_url {
                *url == spec.repository
            } else {
                url.strip_suffix(".git").unwrap_or(url)
                    == spec
                        .repository
                        .strip_suffix(".git")
                        .unwrap_or(&spec.repository)
            };
            if !url_matches {
                problems.push(format!(
                    "{}: .gitmodules URL differs from {}",
                    spec.name, spec.repository
                ));
            }
        }
        [None] | [] => {
            problems.push(format!(
                "{}: .gitmodules URL differs from {}",
                spec.name, spec.repository
            ));
        }
        _ => {
            problems.push(format!(
                "{}: .gitmodules has {} duplicate URL entries for {}",
                spec.name,
                matching_urls.len(),
                spec.path
            ));
        }
    }

    let stage_line = git_stdout(port_root, &["ls-files", "--stage", "--", &spec.path])?;
    let entry: Vec<&str> = stage_line.split_whitespace().collect();
    if entry.len() < 3 || entry[0] != "160000" || entry[1] != spec.revision {
        problems.push(format!(
            "{}: the Git index does not record {} at {}",
            spec.name, spec.path, spec.revision
        ));
    }

    if let Some(sentinel) = spec.sentinel {
        if !checkout.join(sentinel).is_file() {
            problems.push(format!(
                "{}: {} is missing; run git submodule update --init",
                spec.name, spec.path
            ));
            return Ok(());
        }
    } else if !checkout.join(".git").exists() {
        problems.push(format!(
            "{}: {} is not initialized; run git submodule update --init {}",
            spec.name, spec.path, spec.path
        ));
        return Ok(());
    }

    let head = git_stdout(&checkout, &["rev-parse", "HEAD"])?;
    if head != spec.revision {
        problems.push(format!(
            "{}: {} is at {head}, expected {}",
            spec.name, spec.path, spec.revision
        ));
    }

    if let Some(tag) = &spec.tag {
        let rev_spec = format!("refs/tags/{tag}^{{commit}}");
        match git_stdout_optional(&checkout, &["rev-parse", &rev_spec])? {
            None => {
                println!(
                    "Note: tag {tag} is not available in {}; checked the commit only",
                    spec.path
                );
            }
            Some(tagged) if tagged != spec.revision => {
                problems.push(format!(
                    "{}: tag {tag} points at {tagged}, expected {}",
                    spec.name, spec.revision
                ));
            }
            Some(_) => {}
        }
    }

    let dirty = git_stdout(&checkout, spec.status_args)?;
    if !dirty.is_empty() {
        problems.push(format!(
            "{}: {} must stay unmodified:\n{dirty}",
            spec.name, spec.path
        ));
    }
    Ok(())
}

fn verify_notice_copy(
    copy: &Path,
    original: &Path,
    copy_name: &str,
    original_name: &str,
    problems: &mut Vec<String>,
) {
    verify_notice_equal(
        copy,
        original,
        &format!("{copy_name} differs from upstream {original_name}"),
        problems,
    );
}

fn verify_notice_equal(
    copy: &Path,
    original: &Path,
    mismatch_message: &str,
    problems: &mut Vec<String>,
) {
    let left = match fs::read(copy) {
        Ok(bytes) => bytes,
        Err(err) => {
            problems.push(format!("failed to read {}: {err}", copy.display()));
            return;
        }
    };
    let right = match fs::read(original) {
        Ok(bytes) => bytes,
        Err(err) => {
            problems.push(format!("failed to read {}: {err}", original.display()));
            return;
        }
    };
    if left != right {
        problems.push(mismatch_message.to_owned());
    }
}

fn fail_if_problems(problems: &[String]) -> Result<()> {
    if problems.is_empty() {
        return Ok(());
    }
    for problem in problems {
        eprintln!("{problem}");
    }
    Err(format!("{} upstream provenance problem(s)", problems.len()).into())
}

fn read_gitmodules(workspace: &Path) -> Result<Vec<(String, Option<String>)>> {
    let gitmodules = workspace.join(".gitmodules");
    let output = Command::new("git")
        .current_dir(workspace)
        .args([
            "config",
            "--null",
            "--file",
            gitmodules.to_str().ok_or("non-UTF-8 .gitmodules path")?,
            "--get-regexp",
            r"submodule\..*\.(path|url)",
        ])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "git config --get-regexp failed in {}: {}",
            workspace.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    parse_git_config_null(&output.stdout)
}

fn parse_git_config_null(raw: &[u8]) -> Result<Vec<(String, Option<String>)>> {
    let mut entries = Vec::new();
    for record in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let text =
            std::str::from_utf8(record).map_err(|_| "non-UTF-8 entry in .gitmodules config")?;
        match text.split_once('\n') {
            Some((key, val)) => entries.push((key.to_owned(), Some(val.to_owned()))),
            None => entries.push((text.to_owned(), None)),
        }
    }
    Ok(entries)
}

fn git_tracked_files(dir: &Path) -> Result<BTreeSet<String>> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(["ls-files", "-z"])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "git ls-files failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let mut set = BTreeSet::new();
    for entry in output.stdout.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let s = std::str::from_utf8(entry).map_err(|_| "non-UTF-8 path in git ls-files output")?;
        set.insert(s.to_owned());
    }
    Ok(set)
}

fn git_stdout(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git").current_dir(dir).args(args).output()?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed in {}: {}",
            args.join(" "),
            dir.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

fn git_stdout_optional(dir: &Path, args: &[&str]) -> Result<Option<String>> {
    let output = Command::new("git").current_dir(dir).args(args).output()?;
    if !output.status.success() {
        return Ok(None);
    }
    Ok(Some(String::from_utf8(output.stdout)?.trim().to_owned()))
}

fn resolve_snapshot_root(port_root: &Path, source_rel: &str) -> Result<PathBuf> {
    let rel = Path::new(source_rel);
    if rel.is_absolute() {
        return Err(format!("snapshot source_root must be relative: {source_rel}").into());
    }
    let mut cur = port_root.to_path_buf();
    let mut saw_component = false;
    for comp in rel.components() {
        match comp {
            std::path::Component::Normal(part) => {
                saw_component = true;
                cur.push(part);
                let meta = fs::symlink_metadata(&cur).map_err(|err| {
                    format!("snapshot directory is missing ({}): {err}", cur.display())
                })?;
                if meta.file_type().is_symlink() {
                    return Err(format!(
                        "unexpected symlink in upstream snapshot root: {}",
                        cur.display()
                    )
                    .into());
                }
            }
            std::path::Component::CurDir => {}
            _ => {
                return Err(format!("invalid snapshot source_root path: {source_rel}").into());
            }
        }
    }
    if !saw_component {
        return Err(format!("empty snapshot source_root path: {source_rel}").into());
    }
    let meta = fs::symlink_metadata(&cur)?;
    if !meta.file_type().is_dir() {
        return Err(format!("snapshot root is not a directory: {}", cur.display()).into());
    }
    Ok(cur)
}

fn collect_file_hashes(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<()> {
    let meta = fs::symlink_metadata(dir)
        .map_err(|err| format!("snapshot directory is missing ({}): {err}", dir.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("unexpected symlink in upstream snapshot: {}", dir.display()).into());
    }
    if !meta.file_type().is_dir() {
        return Err(format!("snapshot directory is missing: {}", dir.display()).into());
    }
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        entries.push(entry?);
    }
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            return Err(format!(
                "unexpected symlink in upstream snapshot: {}",
                path.display()
            )
            .into());
        }
        if file_type.is_dir() {
            collect_file_hashes(root, &path, out)?;
        } else if file_type.is_file() {
            let rel = to_slash_string(path.strip_prefix(root)?)?;
            out.insert(rel, sha256_file(&path)?);
        }
    }
    Ok(())
}

fn to_slash_string(path: &Path) -> Result<String> {
    let mut parts = Vec::new();
    for comp in path.components() {
        let s = comp
            .as_os_str()
            .to_str()
            .ok_or_else(|| format!("non-UTF-8 path component in {}", path.display()))?;
        parts.push(s.to_owned());
    }
    Ok(parts.join("/"))
}

fn join_slash(prefix: &str, suffix: &str) -> String {
    let prefix = prefix.trim_end_matches('/');
    let suffix = suffix.trim_start_matches('/');
    if prefix.is_empty() {
        suffix.to_owned()
    } else {
        format!("{prefix}/{suffix}")
    }
}

fn read_json_object(path: &Path) -> Result<BTreeMap<String, json::Value>> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let val = json::parse(&text).map_err(|e| format!("failed to parse {}: {e}", path.display()))?;
    match val {
        json::Value::Object(map) => Ok(map),
        _ => Err(format!("{}: expected top-level JSON object", path.display()).into()),
    }
}

fn get_object<'a>(
    obj: &'a BTreeMap<String, json::Value>,
    key: &str,
    context: &str,
) -> Result<&'a BTreeMap<String, json::Value>> {
    let val = obj
        .get(key)
        .ok_or_else(|| format!("{context}: missing key `{key}`"))?;
    expect_object(val, &format!("{context}.{key}"))
}

fn expect_object<'a>(
    val: &'a json::Value,
    context: &str,
) -> Result<&'a BTreeMap<String, json::Value>> {
    match val {
        json::Value::Object(map) => Ok(map),
        _ => Err(format!("{context}: expected JSON object").into()),
    }
}

fn get_string<'a>(
    obj: &'a BTreeMap<String, json::Value>,
    key: &str,
    context: &str,
) -> Result<&'a str> {
    let val = obj
        .get(key)
        .ok_or_else(|| format!("{context}: missing key `{key}`"))?;
    expect_string(val, &format!("{context}.{key}"))
}

fn expect_string<'a>(val: &'a json::Value, context: &str) -> Result<&'a str> {
    match val {
        json::Value::String(s) => Ok(s.as_str()),
        _ => Err(format!("{context}: expected JSON string").into()),
    }
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = sha256::Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

/// Pure standard-library FIPS 180-4 SHA-256 hasher (xtask stays std-only, ADR-0027).
mod sha256 {
    const H0: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    pub(super) struct Sha256 {
        state: [u32; 8],
        block: [u8; 64],
        block_len: usize,
        total_len: u64,
    }

    impl Sha256 {
        pub(super) fn new() -> Self {
            Self {
                state: H0,
                block: [0; 64],
                block_len: 0,
                total_len: 0,
            }
        }

        pub(super) fn update(&mut self, mut data: &[u8]) {
            self.total_len = self.total_len.wrapping_add(data.len() as u64);
            if self.block_len > 0 {
                let take = (64 - self.block_len).min(data.len());
                self.block[self.block_len..self.block_len + take].copy_from_slice(&data[..take]);
                self.block_len += take;
                data = &data[take..];
                if self.block_len == 64 {
                    let block = self.block;
                    self.compress(&block);
                    self.block_len = 0;
                }
            }
            let (chunks, rem) = data.as_chunks::<64>();
            for chunk in chunks {
                self.compress(chunk);
            }
            if !rem.is_empty() {
                self.block[..rem.len()].copy_from_slice(rem);
                self.block_len = rem.len();
            }
        }

        pub(super) fn finalize_hex(mut self) -> String {
            let bit_len = self.total_len.wrapping_mul(8);
            self.block[self.block_len] = 0x80;
            self.block_len += 1;
            if self.block_len > 56 {
                self.block[self.block_len..].fill(0);
                let block = self.block;
                self.compress(&block);
                self.block_len = 0;
            }
            self.block[self.block_len..56].fill(0);
            self.block[56..64].copy_from_slice(&bit_len.to_be_bytes());
            let block = self.block;
            self.compress(&block);

            const HEX: &[u8; 16] = b"0123456789abcdef";
            let mut out = String::with_capacity(64);
            for word in self.state {
                for byte in word.to_be_bytes() {
                    out.push(HEX[(byte >> 4) as usize] as char);
                    out.push(HEX[(byte & 0x0f) as usize] as char);
                }
            }
            out
        }

        fn compress(&mut self, chunk: &[u8; 64]) {
            let mut w = [0u32; 64];
            for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
                w[i] = u32::from_be_bytes(*word);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
            for i in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let temp1 = h
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let temp2 = s0.wrapping_add(maj);

                h = g;
                g = f;
                f = e;
                e = d.wrapping_add(temp1);
                d = c;
                c = b;
                b = a;
                a = temp1.wrapping_add(temp2);
            }
            self.state[0] = self.state[0].wrapping_add(a);
            self.state[1] = self.state[1].wrapping_add(b);
            self.state[2] = self.state[2].wrapping_add(c);
            self.state[3] = self.state[3].wrapping_add(d);
            self.state[4] = self.state[4].wrapping_add(e);
            self.state[5] = self.state[5].wrapping_add(f);
            self.state[6] = self.state[6].wrapping_add(g);
            self.state[7] = self.state[7].wrapping_add(h);
        }
    }

    #[cfg(test)]
    pub(super) fn hash_hex(data: &[u8]) -> String {
        let mut h = Sha256::new();
        h.update(data);
        h.finalize_hex()
    }
}

/// Minimal RFC 8259 JSON parser (std-only, rejects duplicate object keys).
mod json {
    use std::collections::BTreeMap;

    #[derive(Debug, PartialEq)]
    pub(super) enum Value {
        Null,
        Bool(bool),
        Number,
        String(String),
        Array(Vec<Value>),
        Object(BTreeMap<String, Value>),
    }

    const MAX_DEPTH: usize = 64;

    struct Parser<'a> {
        bytes: &'a [u8],
        pos: usize,
        depth: usize,
    }

    pub(super) fn parse(input: &str) -> std::result::Result<Value, String> {
        let mut p = Parser {
            bytes: input.as_bytes(),
            pos: 0,
            depth: 0,
        };
        let value = p.parse_value()?;
        p.skip_ws();
        if p.pos != p.bytes.len() {
            return Err(format!("unexpected trailing content at byte {}", p.pos));
        }
        Ok(value)
    }

    impl<'a> Parser<'a> {
        fn skip_ws(&mut self) {
            while let Some(&b) = self.bytes.get(self.pos) {
                if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        fn peek(&self) -> Option<u8> {
            self.bytes.get(self.pos).copied()
        }

        fn next(&mut self) -> std::result::Result<u8, String> {
            let b = self
                .bytes
                .get(self.pos)
                .copied()
                .ok_or_else(|| "unexpected EOF".to_owned())?;
            self.pos += 1;
            Ok(b)
        }

        fn parse_value(&mut self) -> std::result::Result<Value, String> {
            self.skip_ws();
            match self.peek() {
                Some(b'{') => self.parse_object(),
                Some(b'[') => self.parse_array(),
                Some(b'"') => self.parse_string().map(Value::String),
                Some(b't') => self.expect_literal(b"true").map(|()| Value::Bool(true)),
                Some(b'f') => self.expect_literal(b"false").map(|()| Value::Bool(false)),
                Some(b'n') => self.expect_literal(b"null").map(|()| Value::Null),
                Some(b'-' | b'0'..=b'9') => self.parse_number().map(|()| Value::Number),
                Some(other) => Err(format!(
                    "unexpected byte 0x{other:02x} at offset {}",
                    self.pos
                )),
                None => Err("unexpected EOF".to_owned()),
            }
        }

        fn expect_literal(&mut self, lit: &[u8]) -> std::result::Result<(), String> {
            if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
                self.pos += lit.len();
                Ok(())
            } else {
                Err(format!(
                    "expected `{}` at offset {}",
                    String::from_utf8_lossy(lit),
                    self.pos
                ))
            }
        }

        fn parse_object(&mut self) -> std::result::Result<Value, String> {
            self.depth += 1;
            if self.depth > MAX_DEPTH {
                return Err(format!("JSON nesting exceeds maximum depth {MAX_DEPTH}"));
            }
            self.pos += 1; // '{'
            self.skip_ws();
            let mut map = BTreeMap::new();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                self.depth -= 1;
                return Ok(Value::Object(map));
            }
            loop {
                self.skip_ws();
                if self.peek() != Some(b'"') {
                    return Err(format!("expected string key at offset {}", self.pos));
                }
                let key = self.parse_string()?;
                self.skip_ws();
                if self.next()? != b':' {
                    return Err(format!("expected ':' after key `{key}`"));
                }
                let val = self.parse_value()?;
                if map.insert(key.clone(), val).is_some() {
                    return Err(format!("duplicate JSON key `{key}`"));
                }
                self.skip_ws();
                match self.next()? {
                    b',' => continue,
                    b'}' => {
                        self.depth -= 1;
                        return Ok(Value::Object(map));
                    }
                    other => {
                        return Err(format!("expected ',' or '}}' in object, got 0x{other:02x}"));
                    }
                }
            }
        }

        fn parse_array(&mut self) -> std::result::Result<Value, String> {
            self.depth += 1;
            if self.depth > MAX_DEPTH {
                return Err(format!("JSON nesting exceeds maximum depth {MAX_DEPTH}"));
            }
            self.pos += 1; // '['
            self.skip_ws();
            let mut items = Vec::new();
            if self.peek() == Some(b']') {
                self.pos += 1;
                self.depth -= 1;
                return Ok(Value::Array(items));
            }
            loop {
                items.push(self.parse_value()?);
                self.skip_ws();
                match self.next()? {
                    b',' => continue,
                    b']' => {
                        self.depth -= 1;
                        return Ok(Value::Array(items));
                    }
                    other => {
                        return Err(format!("expected ',' or ']' in array, got 0x{other:02x}"));
                    }
                }
            }
        }

        fn parse_string(&mut self) -> std::result::Result<String, String> {
            self.pos += 1; // '"'
            let mut out = String::new();
            while self.pos < self.bytes.len() {
                let start = self.pos;
                while let Some(&b) = self.bytes.get(self.pos) {
                    if b == b'"' || b == b'\\' || b < 0x20 {
                        break;
                    }
                    self.pos += 1;
                }
                if self.pos > start {
                    let chunk = std::str::from_utf8(&self.bytes[start..self.pos])
                        .map_err(|_| "invalid UTF-8 in JSON string".to_owned())?;
                    out.push_str(chunk);
                }
                match self.next()? {
                    b'"' => return Ok(out),
                    b'\\' => {
                        let esc = self.next()?;
                        match esc {
                            b'"' => out.push('"'),
                            b'\\' => out.push('\\'),
                            b'/' => out.push('/'),
                            b'b' => out.push('\u{0008}'),
                            b'f' => out.push('\u{000c}'),
                            b'n' => out.push('\n'),
                            b'r' => out.push('\r'),
                            b't' => out.push('\t'),
                            b'u' => {
                                let code = self.parse_hex4()?;
                                if (0xD800..=0xDBFF).contains(&code) {
                                    if self.next()? != b'\\' || self.next()? != b'u' {
                                        return Err("unpaired UTF-16 high surrogate".to_owned());
                                    }
                                    let low = self.parse_hex4()?;
                                    if !(0xDC00..=0xDFFF).contains(&low) {
                                        return Err("invalid UTF-16 low surrogate".to_owned());
                                    }
                                    let cp = 0x10000
                                        + (((u32::from(code) - 0xD800) << 10)
                                            | (u32::from(low) - 0xDC00));
                                    let ch = char::from_u32(cp)
                                        .ok_or_else(|| "invalid Unicode scalar".to_owned())?;
                                    out.push(ch);
                                } else {
                                    let ch = char::from_u32(u32::from(code)).ok_or_else(|| {
                                        "unpaired UTF-16 low surrogate".to_owned()
                                    })?;
                                    out.push(ch);
                                }
                            }
                            other => {
                                return Err(format!("invalid JSON escape \\x{other:02x}"));
                            }
                        }
                    }
                    other => {
                        return Err(format!(
                            "unescaped control character 0x{other:02x} in string"
                        ));
                    }
                }
            }
            Err("unterminated JSON string".to_owned())
        }

        fn parse_hex4(&mut self) -> std::result::Result<u16, String> {
            let mut val = 0u16;
            for _ in 0..4 {
                let b = self.next()?;
                let digit = match b {
                    b'0'..=b'9' => u16::from(b - b'0'),
                    b'a'..=b'f' => u16::from(b - b'a' + 10),
                    b'A'..=b'F' => u16::from(b - b'A' + 10),
                    _ => return Err("invalid hex digit in \\u escape".to_owned()),
                };
                val = (val << 4) | digit;
            }
            Ok(val)
        }

        fn parse_number(&mut self) -> std::result::Result<(), String> {
            if self.peek() == Some(b'-') {
                self.pos += 1;
            }
            match self.peek() {
                Some(b'0') => self.pos += 1,
                Some(b'1'..=b'9') => {
                    self.pos += 1;
                    while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                        self.pos += 1;
                    }
                }
                _ => return Err(format!("invalid JSON number at offset {}", self.pos)),
            }
            if self.peek() == Some(b'.') {
                self.pos += 1;
                if !self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    return Err(format!("invalid fraction in number at offset {}", self.pos));
                }
                while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
            if matches!(self.peek(), Some(b'e' | b'E')) {
                self.pos += 1;
                if matches!(self.peek(), Some(b'+' | b'-')) {
                    self.pos += 1;
                }
                if !self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    return Err(format!("invalid exponent in number at offset {}", self.pos));
                }
                while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let id = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ferrisma-xtask-prov-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn init_repo(dir: &Path) {
        git(dir, &["init", "-q"]);
        configure_local_git(dir);
    }

    fn configure_local_git(dir: &Path) {
        git(dir, &["config", "commit.gpgsign", "false"]);
        git(dir, &["config", "tag.gpgsign", "false"]);
        git(dir, &["config", "user.name", "Test"]);
        git(dir, &["config", "user.email", "test@example.invalid"]);
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256::hash_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256::hash_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256::hash_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        let one_million_a = vec![b'a'; 1_000_000];
        assert_eq!(
            sha256::hash_hex(&one_million_a),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn json_parser_handles_escapes_surrogates_and_rejects_duplicates() {
        let parsed = json::parse(
            r#"{"a": "hi\n\"\\/\u0041\uD83D\uDE00", "b": [1, -2.5e+1, true, false, null]}"#,
        )
        .unwrap();
        let json::Value::Object(map) = parsed else {
            panic!("expected object");
        };
        assert_eq!(
            map.get("a"),
            Some(&json::Value::String("hi\n\"\\/A😀".to_owned()))
        );
        assert!(json::parse(r#"{"a": 1, "a": 2}"#).is_err());
        assert!(json::parse(r#"{"a": 1} trailing"#).is_err());
        assert!(json::parse(r#"{"a": "\uD800"}"#).is_err());
    }

    #[test]
    fn snapshot_manifest_detects_modified_missing_extra_and_untracked_files() {
        let dir = temp_dir("snapshot");
        init_repo(&dir);
        let src = dir.join("upstream/demo");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), b"alpha").unwrap();
        fs::write(src.join("sub/b.txt"), b"beta").unwrap();
        let hash_a = sha256::hash_hex(b"alpha");
        let hash_b = sha256::hash_hex(b"beta");
        let manifest_path = dir.join("UPSTREAM.json");
        fs::write(
            &manifest_path,
            format!(
                r#"{{"revision":"deadbeef","source_root":"upstream/demo","files":{{"a.txt":"{hash_a}","sub/b.txt":"{hash_b}"}}}}"#
            ),
        )
        .unwrap();

        // Untracked passes without --tracked, fails with --tracked.
        verify_snapshot_manifests(&dir, std::slice::from_ref(&manifest_path), false).unwrap();
        let err = verify_snapshot_manifests(&dir, std::slice::from_ref(&manifest_path), true)
            .unwrap_err();
        assert!(err.to_string().contains("absent from the Git index"));

        // Tracking both files makes --tracked pass.
        git(
            &dir,
            &["add", "upstream/demo/a.txt", "upstream/demo/sub/b.txt"],
        );
        verify_snapshot_manifests(&dir, std::slice::from_ref(&manifest_path), true).unwrap();

        // Extra file fails.
        fs::write(src.join("extra.txt"), b"boom").unwrap();
        let err = verify_snapshot_manifests(&dir, std::slice::from_ref(&manifest_path), false)
            .unwrap_err();
        assert!(err.to_string().contains("extra.txt"));
        fs::remove_file(src.join("extra.txt")).unwrap();

        // Modified file fails.
        fs::write(src.join("a.txt"), b"mutated").unwrap();
        let err = verify_snapshot_manifests(&dir, std::slice::from_ref(&manifest_path), false)
            .unwrap_err();
        assert!(err.to_string().contains("a.txt"));
        fs::write(src.join("a.txt"), b"alpha").unwrap();

        // Missing file fails.
        fs::remove_file(src.join("sub/b.txt")).unwrap();
        let err = verify_snapshot_manifests(&dir, std::slice::from_ref(&manifest_path), false)
            .unwrap_err();
        assert!(err.to_string().contains("sub/b.txt"));

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn gitlink_verification_checks_index_head_tag_dirty_and_gitmodules() {
        let root = temp_dir("gitlink");
        let upstream = root.join("upstream-origin");
        fs::create_dir_all(&upstream).unwrap();
        init_repo(&upstream);
        fs::write(upstream.join("header.h"), b"int x;\n").unwrap();
        git(&upstream, &["add", "."]);
        git(&upstream, &["commit", "-qm", "v1"]);
        git(&upstream, &["tag", "v1.0"]);
        let rev1 = git(&upstream, &["rev-parse", "HEAD"]);

        let ws = root.join("workspace");
        fs::create_dir_all(ws.join("codecs/demo")).unwrap();
        init_repo(&ws);
        let sub_rel = "codecs/demo/upstream/src";
        git(
            &ws,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                upstream.to_str().unwrap(),
                sub_rel,
            ],
        );
        git(&ws, &["commit", "-qm", "add sub"]);

        let port_root = ws.join("codecs/demo");
        let gitmodules = read_gitmodules(&ws).unwrap();
        let mut spec = GitlinkSpec {
            name: "demo",
            path: "upstream/src".to_owned(),
            revision: rev1.clone(),
            repository: upstream.to_string_lossy().into_owned(),
            tag: Some("v1.0".to_owned()),
            sentinel: Some("header.h"),
            exact_gitmodules_url: true,
            status_args: &["status", "--porcelain", "--untracked-files=all"],
        };

        // Clean baseline passes.
        let mut problems = Vec::new();
        verify_gitlink(&ws, &port_root, &gitmodules, &spec, &mut problems).unwrap();
        assert!(problems.is_empty(), "{problems:?}");

        // Dirty file inside submodule fails.
        fs::write(ws.join(sub_rel).join("stray.txt"), b"dirty").unwrap();
        let mut problems = Vec::new();
        verify_gitlink(&ws, &port_root, &gitmodules, &spec, &mut problems).unwrap();
        assert!(problems.iter().any(|p| p.contains("must stay unmodified")));
        fs::remove_file(ws.join(sub_rel).join("stray.txt")).unwrap();

        // Wrong tag fails.
        configure_local_git(&ws.join(sub_rel));
        git(&ws.join(sub_rel), &["tag", "v2.0"]);
        fs::write(ws.join(sub_rel).join("header.h"), b"int y;\n").unwrap();
        git(&ws.join(sub_rel), &["add", "."]);
        git(&ws.join(sub_rel), &["commit", "-qm", "v2"]);
        git(&ws.join(sub_rel), &["tag", "-f", "v2.0"]);
        git(&ws.join(sub_rel), &["checkout", "-q", &rev1]);
        spec.tag = Some("v2.0".to_owned());
        let mut problems = Vec::new();
        verify_gitlink(&ws, &port_root, &gitmodules, &spec, &mut problems).unwrap();
        assert!(problems.iter().any(|p| p.contains("tag v2.0 points at")));
        spec.tag = Some("v1.0".to_owned());

        // Wrong pinned revision fails both index and HEAD checks.
        spec.revision = "0000000000000000000000000000000000000000".to_owned();
        let mut problems = Vec::new();
        verify_gitlink(&ws, &port_root, &gitmodules, &spec, &mut problems).unwrap();
        assert!(problems.iter().any(|p| p.contains("Git index")));
        assert!(problems.iter().any(|p| p.contains("expected 0000")));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn cli_rejects_tracked_for_gitlink_codecs() {
        let args: Vec<String> = ["--codec", "jpeg", "--tracked"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let err = run_cli(&crate::root(), &args).unwrap_err();
        assert!(err.to_string().contains("--tracked is only supported"));
    }

    #[test]
    fn json_parser_enforces_nesting_depth_limit() {
        // Depth 64 succeeds for both arrays and objects.
        let ok_array = format!("{}{}", "[".repeat(64), "]".repeat(64));
        json::parse(&ok_array).unwrap();
        let ok_obj = format!(
            "{}{}",
            "{\"a\":".repeat(64),
            "0".to_owned() + &"}".repeat(64)
        );
        json::parse(&ok_obj).unwrap();

        // Depth 65 fails cleanly instead of overflowing the stack.
        let deep_array = format!("{}{}", "[".repeat(65), "]".repeat(65));
        assert!(
            json::parse(&deep_array)
                .unwrap_err()
                .contains("maximum depth")
        );
        let deep_obj = format!(
            "{}{}",
            "{\"a\":".repeat(65),
            "0".to_owned() + &"}".repeat(65)
        );
        assert!(
            json::parse(&deep_obj)
                .unwrap_err()
                .contains("maximum depth")
        );
    }

    #[cfg(unix)]
    #[test]
    fn snapshot_root_rejects_root_and_intermediate_symlinks() {
        use std::os::unix::fs::symlink;

        let dir = temp_dir("symlink-root");
        let real_src = dir.join("real");
        fs::create_dir_all(&real_src).unwrap();
        fs::write(real_src.join("a.txt"), b"alpha").unwrap();
        let hash_a = sha256::hash_hex(b"alpha");

        // Symlinked final root component (`upstream/demo -> ../real`).
        fs::create_dir_all(dir.join("upstream")).unwrap();
        symlink(&real_src, dir.join("upstream/demo")).unwrap();
        let manifest_path = dir.join("UPSTREAM.json");
        fs::write(
            &manifest_path,
            format!(
                r#"{{"revision":"deadbeef","source_root":"upstream/demo","files":{{"a.txt":"{hash_a}"}}}}"#
            ),
        )
        .unwrap();
        let err = verify_snapshot_manifests(&dir, std::slice::from_ref(&manifest_path), false)
            .unwrap_err();
        assert!(err.to_string().contains("unexpected symlink"), "{err}");

        // Symlinked intermediate component (`link_dir -> real_parent`).
        let real_parent = dir.join("real_parent/demo");
        fs::create_dir_all(&real_parent).unwrap();
        fs::write(real_parent.join("a.txt"), b"alpha").unwrap();
        symlink(dir.join("real_parent"), dir.join("link_dir")).unwrap();
        fs::write(
            &manifest_path,
            format!(
                r#"{{"revision":"deadbeef","source_root":"link_dir/demo","files":{{"a.txt":"{hash_a}"}}}}"#
            ),
        )
        .unwrap();
        let err = verify_snapshot_manifests(&dir, std::slice::from_ref(&manifest_path), false)
            .unwrap_err();
        assert!(err.to_string().contains("unexpected symlink"), "{err}");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn notice_check_preserves_io_error_and_duplicate_gitmodules_url_is_rejected() {
        let dir = temp_dir("notice-io");
        let present = dir.join("present.txt");
        let missing = dir.join("missing.txt");
        fs::write(&present, b"hello").unwrap();
        let mut problems = Vec::new();
        verify_notice_copy(
            &present,
            &missing,
            "present.txt",
            "missing.txt",
            &mut problems,
        );
        assert_eq!(problems.len(), 1);
        assert!(
            problems[0].contains("failed to read") && problems[0].contains("missing.txt"),
            "{problems:?}"
        );

        let port_root = dir.join("codecs/demo");
        fs::create_dir_all(&port_root).unwrap();
        init_repo(&dir);
        let gitmodules = vec![
            (
                "submodule.codecs/demo/upstream/src.path".to_owned(),
                Some("codecs/demo/upstream/src".to_owned()),
            ),
            (
                "submodule.codecs/demo/upstream/src.url".to_owned(),
                Some("https://example.invalid/repo.git".to_owned()),
            ),
            (
                "submodule.codecs/demo/upstream/src.url".to_owned(),
                Some("https://example.invalid/other.git".to_owned()),
            ),
        ];
        let spec = GitlinkSpec {
            name: "demo",
            path: "upstream/src".to_owned(),
            revision: "0000000000000000000000000000000000000000".to_owned(),
            repository: "https://example.invalid/repo".to_owned(),
            tag: None,
            sentinel: Some("missing.h"),
            exact_gitmodules_url: false,
            status_args: &["status", "--porcelain"],
        };
        let mut problems = Vec::new();
        verify_gitlink(&dir, &port_root, &gitmodules, &spec, &mut problems).unwrap();
        assert!(
            problems.iter().any(|p| p.contains("duplicate URL entries")),
            "{problems:?}"
        );

        // Duplicate URL where the second entry has an empty or valueless value
        // must also be caught as a duplicate key.
        let dup_empty = parse_git_config_null(
            b"submodule.codecs/demo/upstream/src.path\ncodecs/demo/upstream/src\0\
              submodule.codecs/demo/upstream/src.url\nhttps://example.invalid/repo.git\0\
              submodule.codecs/demo/upstream/src.url\n\0",
        )
        .unwrap();
        let mut problems = Vec::new();
        verify_gitlink(&dir, &port_root, &dup_empty, &spec, &mut problems).unwrap();
        assert!(
            problems.iter().any(|p| p.contains("duplicate URL entries")),
            "{problems:?}"
        );

        let dup_valueless = parse_git_config_null(
            b"submodule.codecs/demo/upstream/src.path\ncodecs/demo/upstream/src\0\
              submodule.codecs/demo/upstream/src.url\nhttps://example.invalid/repo.git\0\
              submodule.codecs/demo/upstream/src.url\0",
        )
        .unwrap();
        let mut problems = Vec::new();
        verify_gitlink(&dir, &port_root, &dup_valueless, &spec, &mut problems).unwrap();
        assert!(
            problems.iter().any(|p| p.contains("duplicate URL entries")),
            "{problems:?}"
        );

        // Double `.git.git` must NOT match `.git` (only one trailing `.git` is stripped).
        let double_git = vec![
            (
                "submodule.codecs/demo/upstream/src.path".to_owned(),
                Some("codecs/demo/upstream/src".to_owned()),
            ),
            (
                "submodule.codecs/demo/upstream/src.url".to_owned(),
                Some("https://example.invalid/repo.git.git".to_owned()),
            ),
        ];
        let mut problems = Vec::new();
        verify_gitlink(&dir, &port_root, &double_git, &spec, &mut problems).unwrap();
        assert!(
            problems
                .iter()
                .any(|p| p.contains(".gitmodules URL differs")),
            "{problems:?}"
        );

        fs::remove_dir_all(&dir).unwrap();
    }
}
