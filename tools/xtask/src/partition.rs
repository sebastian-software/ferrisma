//! Test partitioning (`target` and `name` granularities), counted execution,
//! and completeness verification for the codec ports (issue #550, ADR-0027).

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::{Result, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Granularity {
    Target,
    Name,
}

impl Granularity {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "target" => Ok(Self::Target),
            "name" => Ok(Self::Name),
            other => {
                Err(format!("invalid --granularity '{other}'; expected target or name").into())
            }
        }
    }
}

/// Parses `K/N` with `1 <= K <= N` and no leading zeros.
pub(crate) fn parse_partition(value: &str) -> Result<(usize, usize)> {
    let Some((left, right)) = value.split_once('/') else {
        return Err(format!("expected K/N with 1 <= K <= N, not '{value}'").into());
    };
    if right.contains('/') {
        return Err(format!("expected K/N with 1 <= K <= N, not '{value}'").into());
    }
    let valid_num =
        |s: &str| !s.is_empty() && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit());
    if !valid_num(left) || !valid_num(right) {
        return Err(format!("expected K/N with 1 <= K <= N, not '{value}'").into());
    }
    let index: usize = left
        .parse()
        .map_err(|_| format!("expected K/N with 1 <= K <= N, not '{value}'"))?;
    let count: usize = right
        .parse()
        .map_err(|_| format!("expected K/N with 1 <= K <= N, not '{value}'"))?;
    if index == 0 || index > count {
        return Err(format!("expected K/N with 1 <= K <= N, not '{value}'").into());
    }
    Ok((index, count))
}

/// Validates a target-granularity entry: `'lib'`, `'doc'`, or `'KIND:NAME'`.
pub(crate) fn validate_target_key(text: &str) -> Result<()> {
    if text == "lib" || text == "doc" {
        return Ok(());
    }
    if let Some((kind, name)) = text.split_once(':')
        && matches!(kind, "bin" | "test" | "example" | "bench")
        && !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Ok(());
    }
    Err(format!("not a test target 'lib', 'doc' or 'test:NAME': '{text}'").into())
}

fn target_order_key(key: &str) -> (u8, &str) {
    let kind = key.split(':').next().unwrap_or("");
    let rank = match kind {
        "lib" => 0,
        "bin" => 1,
        "test" => 2,
        "example" => 3,
        "bench" => 4,
        "doc" => 5,
        _ => 6,
    };
    (rank, key)
}

/// Deals items in alternating direction (`1..N`, `N..1`, ...), shifted by `rotation`.
fn deal_ordered(order: &[String], index: usize, count: usize, rotation: usize) -> Vec<String> {
    let mut selected = Vec::new();
    for (position, entry) in order.iter().enumerate() {
        let mut slot = position % count;
        if (position / count) % 2 == 1 {
            slot = count - 1 - slot;
        }
        if (slot + rotation) % count == index - 1 {
            selected.push(entry.clone());
        }
    }
    selected
}

/// Deals test targets for partition `index` of `count`: listed `heavy` targets in
/// their order, then the rest sorted lexicographically; returned in Cargo kind order.
pub(crate) fn deal_targets(
    targets: &[String],
    heavy: &[String],
    index: usize,
    count: usize,
    rotation: usize,
) -> Vec<String> {
    let listed: BTreeSet<&str> = targets.iter().map(String::as_str).collect();
    let mut seen_heavy = BTreeSet::new();
    let mut order = Vec::with_capacity(listed.len());
    for entry in heavy {
        let s = entry.as_str();
        if listed.contains(s) && seen_heavy.insert(s) {
            order.push(entry.clone());
        }
    }
    for &entry in &listed {
        if !seen_heavy.contains(entry) {
            order.push(entry.to_owned());
        }
    }
    let mut selected = deal_ordered(&order, index, count, rotation);
    selected.sort_by(|a, b| target_order_key(a).cmp(&target_order_key(b)));
    selected
}

/// Deals test names for partition `index` of `count`: `heavy` names present in
/// `names` in their order, then remaining `names` in their original order.
pub(crate) fn deal_names(
    names: &[String],
    heavy: &[String],
    index: usize,
    count: usize,
    rotation: usize,
) -> Vec<String> {
    let present: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let mut seen_heavy = BTreeSet::new();
    let mut order = Vec::with_capacity(names.len());
    for entry in heavy {
        let s = entry.as_str();
        if present.contains(s) && seen_heavy.insert(s) {
            order.push(entry.clone());
        }
    }
    for entry in names {
        if !seen_heavy.contains(entry.as_str()) {
            order.push(entry.clone());
        }
    }
    deal_ordered(&order, index, count, rotation)
}

/// Extracts sorted unique test names from libtest `--list --format terse` output.
pub(crate) fn parse_terse_names(listing: &str) -> Vec<String> {
    let mut found = BTreeSet::new();
    for line in listing.lines() {
        if let Some(name) = line
            .strip_suffix(": test")
            .or_else(|| line.strip_suffix(": bench"))
        {
            found.insert(name.to_owned());
        }
    }
    found.into_iter().collect()
}

/// Parses test executables from `cargo test --no-run --message-format=json*` output.
/// Fails closed on malformed JSON lines or incomplete test compiler artifacts.
pub(crate) fn parse_cargo_test_targets(messages: &str) -> Result<Vec<(String, String)>> {
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    for line in messages.lines() {
        if !line.starts_with('{') {
            continue;
        }
        let parsed =
            json::parse(line).map_err(|err| format!("malformed cargo JSON message: {err}"))?;
        let json::Value::Object(message) = parsed else {
            return Err("cargo JSON message must be an object".into());
        };
        if message.get("reason") != Some(&json::Value::String("compiler-artifact".into())) {
            continue;
        }
        let executable = match message.get("executable") {
            Some(json::Value::String(path)) if !path.is_empty() => path,
            Some(json::Value::Null) | None => continue,
            _ => return Err("compiler-artifact has non-string executable".into()),
        };
        let is_test = match message.get("profile") {
            Some(json::Value::Object(profile)) => {
                profile.get("test") == Some(&json::Value::Bool(true))
            }
            None => false,
            _ => return Err("compiler-artifact has non-object profile".into()),
        };
        if !is_test {
            continue;
        }
        let Some(json::Value::Object(target)) = message.get("target") else {
            return Err("test compiler-artifact missing target object".into());
        };
        let Some(json::Value::String(target_name)) = target.get("name") else {
            return Err("test compiler-artifact missing target.name".into());
        };
        if target_name.is_empty() {
            return Err("test compiler-artifact has empty target.name".into());
        }
        let Some(json::Value::Array(kind_vals)) = target.get("kind") else {
            return Err(format!(
                "test compiler-artifact `{target_name}` missing target.kind array"
            )
            .into());
        };
        if kind_vals.is_empty() {
            return Err(
                format!("test compiler-artifact `{target_name}` has empty target.kind").into(),
            );
        }
        let mut kinds = Vec::with_capacity(kind_vals.len());
        for v in kind_vals {
            let json::Value::String(s) = v else {
                return Err(format!(
                    "test compiler-artifact `{target_name}` has non-string target.kind"
                )
                .into());
            };
            kinds.push(s.as_str());
        }
        let key = if kinds.iter().any(|k| {
            matches!(
                *k,
                "lib" | "rlib" | "staticlib" | "cdylib" | "dylib" | "proc-macro"
            )
        }) {
            "lib".to_owned()
        } else if let Some(&first) = kinds.first()
            && matches!(first, "bin" | "test" | "example" | "bench")
        {
            format!("{first}:{target_name}")
        } else {
            return Err(format!("unknown test target kind {kinds:?} of {target_name}").into());
        };
        found.insert(key, executable.clone());
    }
    let mut entries: Vec<(String, String)> = found.into_iter().collect();
    entries.sort_by(|a, b| target_order_key(&a.0).cmp(&target_order_key(&b.0)));
    Ok(entries)
}

fn target_selector(key: &str) -> Result<Vec<String>> {
    validate_target_key(key)?;
    if key == "lib" || key == "doc" {
        return Ok(vec![format!("--{key}")]);
    }
    let (kind, name) = key.split_once(':').expect("validated target key has ':'");
    Ok(vec![format!("--{kind}"), name.to_owned()])
}

/// Parses a `test result:` summary line according to granularity rules:
/// - `Target` matches `partition.py`: `test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured;`
/// - `Name` matches JXL's `check.py`: `^test result: \w+\. (\d+) passed; \d+ failed; (\d+) ignored;`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TestCounts {
    pub(crate) passed: usize,
    pub(crate) failed: usize,
    pub(crate) ignored: usize,
    pub(crate) measured: usize,
}

impl TestCounts {
    fn total(self) -> usize {
        self.passed + self.failed + self.ignored + self.measured
    }
}

fn parse_test_result_line(line: &str, granularity: Granularity) -> Option<TestCounts> {
    let rest = match granularity {
        Granularity::Target => {
            let idx = line.find("test result: ")?;
            &line[idx + "test result: ".len()..]
        }
        Granularity::Name => line.strip_prefix("test result: ")?,
    };
    let (status, rest) = rest.split_once(". ")?;
    match granularity {
        Granularity::Target => {
            if status != "ok" && status != "FAILED" {
                return None;
            }
        }
        Granularity::Name => {
            if status.is_empty()
                || !status
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return None;
            }
        }
    }
    let mut parts = rest.split(';');
    let parse_field = |segment: Option<&str>, label: &str| -> Option<usize> {
        let mut tokens = segment?.split_whitespace();
        let num = tokens.next()?.parse::<usize>().ok()?;
        let word = tokens.next()?;
        if word == label && tokens.next().is_none() {
            Some(num)
        } else {
            None
        }
    };
    let passed = parse_field(parts.next(), "passed")?;
    let failed = parse_field(parts.next(), "failed")?;
    let ignored = parse_field(parts.next(), "ignored")?;
    let measured = match granularity {
        Granularity::Target => parse_field(parts.next(), "measured")?,
        Granularity::Name => parse_field(parts.next(), "measured").unwrap_or(0),
    };
    Some(TestCounts {
        passed,
        failed,
        ignored,
        measured,
    })
}

/// Matches Python's `f"{sys.platform}-{platform.machine()}"` group prefix.
fn host_group_prefix() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let arch = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "arm64",
        (_, other) => other,
    };
    format!("{os}-{arch}")
}

fn show_command(program: &str, args: &[String]) {
    let mut line = format!("+ {program}");
    for arg in args {
        line.push(' ');
        line.push_str(arg);
    }
    println!("{line}");
    let _ = io::stdout().flush();
}

fn list_target_items(cargo_args: &[String], root: &Path) -> Result<Vec<(String, String)>> {
    let mut build_args = vec!["test".to_owned()];
    build_args.extend(cargo_args.iter().cloned());
    build_args.push("--no-run".to_owned());
    build_args.push("--message-format=json-render-diagnostics".to_owned());
    show_command("cargo", &build_args);
    let built = Command::new("cargo")
        .args(&build_args)
        .current_dir(root)
        .output()?;
    if !built.status.success() {
        let _ = io::stderr().write_all(&built.stderr);
        return Err(format!("cargo test --no-run failed with {}", built.status).into());
    }
    let built_stdout = String::from_utf8_lossy(&built.stdout);
    let executables = parse_cargo_test_targets(&built_stdout)?;
    let mut items = Vec::new();
    let has_lib = executables.iter().any(|(key, _)| key == "lib");
    for (key, executable) in executables {
        let out = Command::new(&executable)
            .args(["--list", "--format", "terse"])
            .current_dir(root)
            .output()?;
        if !out.status.success() {
            let _ = io::stderr().write_all(&out.stderr);
            return Err(format!("{executable} --list failed with {}", out.status).into());
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        for name in parse_terse_names(&stdout) {
            items.push((key.clone(), name));
        }
    }
    if has_lib {
        let mut doc_args = vec!["test".to_owned()];
        doc_args.extend(cargo_args.iter().cloned());
        doc_args.extend([
            "--doc".to_owned(),
            "--".to_owned(),
            "--list".to_owned(),
            "--format".to_owned(),
            "terse".to_owned(),
        ]);
        show_command("cargo", &doc_args);
        let out = Command::new("cargo")
            .args(&doc_args)
            .current_dir(root)
            .output()?;
        if !out.status.success() {
            let _ = io::stderr().write_all(&out.stderr);
            return Err(format!("cargo test --doc --list failed with {}", out.status).into());
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        for name in parse_terse_names(&stdout) {
            items.push(("doc".to_owned(), name));
        }
    }
    Ok(items)
}

fn run_counted_command(
    program: &str,
    args: &[String],
    root: &Path,
    granularity: Granularity,
) -> Result<(i32, TestCounts)> {
    show_command(program, args);
    let mut child = Command::new(program)
        .args(args)
        .current_dir(root)
        .stdout(Stdio::piped())
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or("failed to capture child stdout")?;
    let mut reader = BufReader::new(stdout);
    let mut totals = TestCounts::default();
    let mut line_bytes = Vec::new();
    let mut out = io::stdout();
    loop {
        line_bytes.clear();
        let n = reader.read_until(b'\n', &mut line_bytes)?;
        if n == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&line_bytes);
        let _ = out.write_all(line.as_bytes());
        let _ = out.flush();
        if let Some(counts) = parse_test_result_line(&line, granularity) {
            totals.passed += counts.passed;
            totals.failed += counts.failed;
            totals.ignored += counts.ignored;
            totals.measured += counts.measured;
        }
    }
    let status = child.wait()?;
    let code = status.code().unwrap_or(1);
    Ok((code, totals))
}

fn git_head_commit(root: &Path) -> Result<String> {
    let out = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "git rev-parse HEAD failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TargetRunRecord {
    items: Vec<(String, String)>,
    selected: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TargetRecord {
    group: String,
    partition: (usize, usize),
    commit: String,
    runs: BTreeMap<String, TargetRunRecord>,
}

impl TargetRecord {
    fn to_json(&self) -> json::Value {
        let mut root = BTreeMap::new();
        root.insert("commit".into(), json::Value::String(self.commit.clone()));
        root.insert("group".into(), json::Value::String(self.group.clone()));
        root.insert(
            "partition".into(),
            json::Value::Array(vec![
                json::Value::Number(self.partition.0.to_string()),
                json::Value::Number(self.partition.1.to_string()),
            ]),
        );
        let mut runs_map = BTreeMap::new();
        for (label, run) in &self.runs {
            let mut run_obj = BTreeMap::new();
            let encode_pairs = |pairs: &[(String, String)]| {
                json::Value::Array(
                    pairs
                        .iter()
                        .map(|(k, n)| {
                            json::Value::Array(vec![
                                json::Value::String(k.clone()),
                                json::Value::String(n.clone()),
                            ])
                        })
                        .collect(),
                )
            };
            run_obj.insert("items".into(), encode_pairs(&run.items));
            run_obj.insert("selected".into(), encode_pairs(&run.selected));
            runs_map.insert(label.clone(), json::Value::Object(run_obj));
        }
        root.insert("runs".into(), json::Value::Object(runs_map));
        json::Value::Object(root)
    }

    fn from_json(val: &json::Value, context: &str) -> Result<Self> {
        let json::Value::Object(map) = val else {
            return Err(format!("{context}: expected JSON object").into());
        };
        let get_str = |key: &str| -> Result<String> {
            match map.get(key) {
                Some(json::Value::String(s)) => Ok(s.clone()),
                _ => Err(format!("{context}: missing or non-string '{key}'").into()),
            }
        };
        let group = get_str("group")?;
        let commit = get_str("commit")?;
        let partition = match map.get("partition") {
            Some(json::Value::Array(arr)) if arr.len() == 2 => {
                let k = arr[0]
                    .as_usize()
                    .ok_or_else(|| format!("{context}: invalid partition index"))?;
                let n = arr[1]
                    .as_usize()
                    .ok_or_else(|| format!("{context}: invalid partition count"))?;
                (k, n)
            }
            _ => return Err(format!("{context}: missing or invalid 'partition'").into()),
        };
        let Some(json::Value::Object(runs_obj)) = map.get("runs") else {
            return Err(format!("{context}: missing or invalid 'runs'").into());
        };
        let mut runs = BTreeMap::new();
        for (label, run_val) in runs_obj {
            let json::Value::Object(run_map) = run_val else {
                return Err(format!("{context}: run '{label}' is not an object").into());
            };
            let parse_pairs = |field: &str| -> Result<Vec<(String, String)>> {
                let Some(json::Value::Array(entries)) = run_map.get(field) else {
                    return Err(format!("{context}: run '{label}' missing '{field}'").into());
                };
                let mut pairs = Vec::with_capacity(entries.len());
                for entry in entries {
                    let json::Value::Array(pair) = entry else {
                        return Err(format!("{context}: invalid pair in '{field}'").into());
                    };
                    if pair.len() != 2 {
                        return Err(format!("{context}: pair length != 2 in '{field}'").into());
                    }
                    let (json::Value::String(k), json::Value::String(n)) = (&pair[0], &pair[1])
                    else {
                        return Err(format!("{context}: non-string pair in '{field}'").into());
                    };
                    pairs.push((k.clone(), n.clone()));
                }
                Ok(pairs)
            };
            runs.insert(
                label.clone(),
                TargetRunRecord {
                    items: parse_pairs("items")?,
                    selected: parse_pairs("selected")?,
                },
            );
        }
        Ok(Self {
            group,
            partition,
            commit,
            runs,
        })
    }
}

fn verify_target_records(records: &[TargetRecord], expected: Option<&[String]>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut groups: BTreeMap<&str, Vec<&TargetRecord>> = BTreeMap::new();
    for record in records {
        groups
            .entry(record.group.as_str())
            .or_default()
            .push(record);
    }
    if groups.is_empty() {
        problems.push("no partition records".into());
    }
    if let Some(expected_groups) = expected {
        let expected_set: BTreeSet<&str> = expected_groups.iter().map(String::as_str).collect();
        let actual_set: BTreeSet<&str> = groups.keys().copied().collect();
        let missing: Vec<&str> = expected_set.difference(&actual_set).copied().collect();
        let unexpected: Vec<&str> = actual_set.difference(&expected_set).copied().collect();
        if !missing.is_empty() {
            problems.push(format!("no records of the groups {missing:?}"));
        }
        if !unexpected.is_empty() {
            problems.push(format!("records of unexpected groups {unexpected:?}"));
        }
    }
    for (group, members) in groups {
        let counts: BTreeSet<usize> = members.iter().map(|m| m.partition.1).collect();
        let commits: BTreeSet<&str> = members.iter().map(|m| m.commit.as_str()).collect();
        if counts.len() != 1 {
            let sorted: Vec<usize> = counts.into_iter().collect();
            problems.push(format!(
                "{group}: records of different partition counts {sorted:?}"
            ));
            continue;
        }
        if commits.len() != 1 {
            let sorted: Vec<&str> = commits.into_iter().collect();
            problems.push(format!("{group}: records of different commits {sorted:?}"));
        }
        let count = *counts.iter().next().unwrap();
        let mut indices: Vec<usize> = members.iter().map(|m| m.partition.0).collect();
        indices.sort();
        if count == 0 || indices.len() != count || !(1..=count).eq(indices.iter().copied()) {
            problems.push(format!(
                "{group}: partitions {indices:?} of {count}, expected each of 1..{count} once"
            ));
            continue;
        }
        let label_sets: BTreeSet<Vec<&str>> = members
            .iter()
            .map(|m| m.runs.keys().map(String::as_str).collect())
            .collect();
        if label_sets.len() != 1 {
            problems.push(format!("{group}: the partitions ran different invocations"));
            continue;
        }
        let labels = label_sets.into_iter().next().unwrap();
        for label in labels {
            let listed_sets: BTreeSet<&[(String, String)]> = members
                .iter()
                .map(|m| m.runs[label].items.as_slice())
                .collect();
            if listed_sets.len() != 1 {
                problems.push(format!(
                    "{group}, {label}: the partitions listed different tests"
                ));
                continue;
            }
            let items: BTreeSet<&(String, String)> =
                listed_sets.into_iter().next().unwrap().iter().collect();
            let mut seen: BTreeMap<&(String, String), usize> = BTreeMap::new();
            for member in &members {
                for entry in &member.runs[label].selected {
                    if !items.contains(entry) {
                        problems.push(format!(
                            "{group}, {label}: {}::{} selected but not listed",
                            entry.0, entry.1
                        ));
                    }
                    *seen.entry(entry).or_insert(0) += 1;
                }
            }
            let mut twice: Vec<String> = seen
                .iter()
                .filter(|(_, times)| **times > 1)
                .map(|(entry, _)| format!("{}::{}", entry.0, entry.1))
                .collect();
            twice.sort();
            let mut never: Vec<String> = items
                .iter()
                .filter(|entry| !seen.contains_key(**entry))
                .map(|entry| format!("{}::{}", entry.0, entry.1))
                .collect();
            never.sort();
            if !twice.is_empty() {
                problems.push(format!(
                    "{group}, {label}: selected by several partitions: {twice:?}"
                ));
            }
            if !never.is_empty() {
                problems.push(format!(
                    "{group}, {label}: selected by no partition: {never:?}"
                ));
            }
        }
    }
    problems
}

fn collect_matching_files(dir: &Path, suffix: &str, out: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<(PathBuf, fs::FileType)> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        entries.push((entry.path(), entry.file_type()?));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    for (path, file_type) in entries {
        // Match Python's `Path.rglob`: do not recurse through symlinked directories.
        if file_type.is_symlink() {
            if path.is_file()
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(suffix))
            {
                out.push(path);
            }
            continue;
        }
        if file_type.is_dir() {
            collect_matching_files(&path, suffix, out)?;
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(suffix))
        {
            out.push(path);
        }
    }
    Ok(())
}

fn load_target_records(paths: &[String]) -> Result<Vec<TargetRecord>> {
    let mut files = Vec::new();
    for raw in paths {
        let path = Path::new(raw);
        if path.is_dir() {
            let mut found = Vec::new();
            collect_matching_files(path, ".json", &mut found)?;
            for file in found {
                if file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.contains("-of-"))
                {
                    files.push(file);
                }
            }
        } else {
            files.push(path.to_path_buf());
        }
    }
    let mut records = Vec::with_capacity(files.len());
    for file in files {
        let content = fs::read_to_string(&file)
            .map_err(|err| format!("failed to read {}: {err}", file.display()))?;
        let val = json::parse(&content)
            .map_err(|err| format!("invalid JSON in {}: {err}", file.display()))?;
        records.push(TargetRecord::from_json(&val, &file.display().to_string())?);
    }
    Ok(records)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NameRecord {
    group: String,
    tier: String,
    partition: (usize, usize),
    tier_names: Vec<String>,
    selected: Vec<String>,
    passed: usize,
    ignored: usize,
    expected: usize,
}

impl NameRecord {
    fn from_json(val: &json::Value, context: &str) -> Result<Self> {
        let json::Value::Object(map) = val else {
            return Err(format!("{context}: expected JSON object").into());
        };
        let get_str = |key: &str| -> Result<String> {
            match map.get(key) {
                Some(json::Value::String(s)) => Ok(s.clone()),
                _ => Err(format!("{context}: missing or non-string '{key}'").into()),
            }
        };
        let get_usize = |key: &str| -> Result<usize> {
            map.get(key)
                .and_then(json::Value::as_usize)
                .ok_or_else(|| format!("{context}: missing or non-integer '{key}'").into())
        };
        let get_str_vec = |key: &str| -> Result<Vec<String>> {
            let Some(json::Value::Array(arr)) = map.get(key) else {
                return Err(format!("{context}: missing or non-array '{key}'").into());
            };
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                let json::Value::String(s) = item else {
                    return Err(format!("{context}: non-string element in '{key}'").into());
                };
                out.push(s.clone());
            }
            Ok(out)
        };
        let partition = match map.get("partition") {
            Some(json::Value::Array(arr)) if arr.len() == 2 => {
                let k = arr[0]
                    .as_usize()
                    .ok_or_else(|| format!("{context}: invalid partition index"))?;
                let n = arr[1]
                    .as_usize()
                    .ok_or_else(|| format!("{context}: invalid partition count"))?;
                (k, n)
            }
            _ => return Err(format!("{context}: missing or invalid 'partition'").into()),
        };
        Ok(Self {
            group: get_str("group")?,
            tier: get_str("tier")?,
            partition,
            tier_names: get_str_vec("tier_names")?,
            selected: get_str_vec("selected")?,
            passed: get_usize("passed")?,
            ignored: get_usize("ignored")?,
            expected: get_usize("expected")?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NamePlanGroup {
    group: String,
    tier: String,
    shards: usize,
}

fn parse_name_plan(content: &str, context: &str) -> Result<Vec<NamePlanGroup>> {
    let val = json::parse(content).map_err(|err| format!("{context}: {err}"))?;
    let rows = match &val {
        json::Value::Array(arr) => arr.as_slice(),
        json::Value::Object(obj) => match obj.get("parity") {
            Some(json::Value::Array(arr)) => arr.as_slice(),
            _ => return Err(format!("{context}: expected array or object with 'parity'").into()),
        },
        _ => return Err(format!("{context}: expected JSON array or object").into()),
    };
    let mut seen: BTreeMap<String, (String, usize)> = BTreeMap::new();
    let mut ordered = Vec::new();
    for row in rows {
        let json::Value::Object(map) = row else {
            return Err(format!("{context}: plan entry must be an object").into());
        };
        let Some(json::Value::String(group)) = map.get("group") else {
            return Err(format!("{context}: plan entry missing string 'group'").into());
        };
        let Some(json::Value::String(tier)) = map.get("tier") else {
            return Err(format!("{context}: plan entry missing string 'tier'").into());
        };
        let shards = map
            .get("shards")
            .and_then(json::Value::as_usize)
            .filter(|&n| n >= 1)
            .ok_or_else(|| format!("{context}: plan entry missing positive integer 'shards'"))?;
        if let Some(existing) = seen.get(group) {
            if existing != &(tier.clone(), shards) {
                return Err(format!("{context}: conflicting plan entries for '{group}'").into());
            }
        } else {
            seen.insert(group.clone(), (tier.clone(), shards));
            ordered.push(NamePlanGroup {
                group: group.clone(),
                tier: tier.clone(),
                shards,
            });
        }
    }
    Ok(ordered)
}

fn verify_name_records(records: Vec<NameRecord>, plan: &[NamePlanGroup]) -> Result<Vec<String>> {
    let mut by_key: BTreeMap<(String, usize, usize), NameRecord> = BTreeMap::new();
    for record in records {
        let key = (record.group.clone(), record.partition.0, record.partition.1);
        if by_key.contains_key(&key) {
            return Err(format!("Two selection records for {key:?}").into());
        }
        by_key.insert(key, record);
    }
    let mut problems = Vec::new();
    let mut summaries = Vec::new();
    for planned in plan {
        if planned.shards == 0 {
            problems.push(format!("{}: plan requires at least 1 shard", planned.group));
            continue;
        }
        // Extract matching keys lazily without allocating `planned.shards` upfront.
        let matching_keys: Vec<(String, usize, usize)> = by_key
            .keys()
            .filter(|(g, idx, cnt)| {
                g == &planned.group && *cnt == planned.shards && *idx >= 1 && *idx <= planned.shards
            })
            .cloned()
            .collect();
        let mut parts: Vec<NameRecord> = Vec::with_capacity(matching_keys.len());
        for key in matching_keys {
            if let Some(rec) = by_key.remove(&key) {
                parts.push(rec);
            }
        }
        parts.sort_by_key(|p| p.partition.0);
        let complete = parts.len() == planned.shards
            && (1..=planned.shards).eq(parts.iter().map(|p| p.partition.0));
        if !complete {
            if planned.shards <= 1024 {
                let present: BTreeSet<usize> = parts.iter().map(|p| p.partition.0).collect();
                let missing: Vec<usize> = (1..=planned.shards)
                    .filter(|idx| !present.contains(idx))
                    .collect();
                problems.push(format!(
                    "{}: partitions without a record: {missing:?}",
                    planned.group
                ));
            } else {
                problems.push(format!(
                    "{}: found {} of {} planned partitions",
                    planned.group,
                    parts.len(),
                    planned.shards
                ));
            }
            continue;
        }
        let names = &parts[0].tier_names;
        if parts
            .iter()
            .any(|part| part.tier != planned.tier || &part.tier_names != names)
        {
            problems.push(format!(
                "{}: the partitions disagree on the tier or its names",
                planned.group
            ));
            continue;
        }
        let mut ran: Vec<&str> = parts
            .iter()
            .flat_map(|part| part.selected.iter().map(String::as_str))
            .collect();
        let mut expected_names: Vec<&str> = names.iter().map(String::as_str).collect();
        ran.sort();
        expected_names.sort();
        if ran != expected_names {
            problems.push(format!(
                "{}: the partitions ran {} names, the tier has {}",
                planned.group,
                ran.len(),
                names.len()
            ));
        }
        if parts
            .iter()
            .any(|part| part.passed + part.ignored != part.expected)
        {
            problems.push(format!(
                "{}: a partition did not account for every selected test",
                planned.group
            ));
        }
        let passed: usize = parts.iter().map(|p| p.passed).sum();
        let ignored: usize = parts.iter().map(|p| p.ignored).sum();
        summaries.push(format!(
            "{}: tier {}, {} names in {} partitions, {} passed, {} ignored",
            planned.group,
            planned.tier,
            names.len(),
            planned.shards,
            passed,
            ignored
        ));
    }
    if !by_key.is_empty() {
        let extras: Vec<_> = by_key.keys().collect();
        problems.push(format!("Records outside the plan: {extras:?}"));
    }
    if !problems.is_empty() {
        return Err(format!(
            "Selection records do not cover the tier:\n{}",
            problems.join("\n")
        )
        .into());
    }
    Ok(summaries)
}

fn split_at_double_dash(args: &[String]) -> (&[String], Option<&[String]>) {
    match args.iter().position(|a| a == "--") {
        Some(pos) => (&args[..pos], Some(&args[pos + 1..])),
        None => (args, None),
    }
}

fn read_lines_source(path: Option<&str>) -> Result<Vec<String>> {
    let text = match path {
        Some(p) => fs::read_to_string(p).map_err(|err| format!("failed to read {p}: {err}"))?,
        None => {
            let mut buf = String::new();
            io::stdin().read_to_string(&mut buf)?;
            buf
        }
    };
    Ok(text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

fn take_flag_value<'a>(flags: &'a [String], i: usize, flag: &str) -> Result<&'a str> {
    flags
        .get(i + 1)
        .map(String::as_str)
        .filter(|v| !v.starts_with("--"))
        .ok_or_else(|| format!("missing value for {flag}").into())
}

fn set_singleton<T>(slot: &mut Option<T>, value: T, flag: &str) -> Result<()> {
    if slot.replace(value).is_some() {
        return Err(format!("duplicate {flag}").into());
    }
    Ok(())
}

fn set_switch(slot: &mut bool, flag: &str) -> Result<()> {
    if *slot {
        return Err(format!("duplicate {flag}").into());
    }
    *slot = true;
    Ok(())
}

fn run_plan_cli(args: &[String]) -> Result<()> {
    let (flags, tail) = split_at_double_dash(args);
    let mut granularity: Option<Granularity> = None;
    let mut partition: Option<(usize, usize)> = None;
    let mut rotation: Option<usize> = None;
    let mut root: Option<PathBuf> = None;
    let mut heavy: Vec<String> = Vec::new();
    let mut heavy_file: Option<String> = None;
    let mut names_file: Option<String> = None;

    let mut i = 0;
    while i < flags.len() {
        match flags[i].as_str() {
            "--granularity" => {
                let val = take_flag_value(flags, i, "--granularity")?;
                set_singleton(&mut granularity, Granularity::parse(val)?, "--granularity")?;
                i += 2;
            }
            "--partition" => {
                let val = take_flag_value(flags, i, "--partition")?;
                set_singleton(&mut partition, parse_partition(val)?, "--partition")?;
                i += 2;
            }
            "--rotation" => {
                let val = take_flag_value(flags, i, "--rotation")?;
                let parsed = val
                    .parse()
                    .map_err(|_| format!("invalid --rotation '{val}'"))?;
                set_singleton(&mut rotation, parsed, "--rotation")?;
                i += 2;
            }
            "--root" => {
                let val = take_flag_value(flags, i, "--root")?;
                set_singleton(&mut root, PathBuf::from(val), "--root")?;
                i += 2;
            }
            "--heavy" => {
                let val = take_flag_value(flags, i, "--heavy")?;
                heavy.push(val.to_owned());
                i += 2;
            }
            "--heavy-file" => {
                let val = take_flag_value(flags, i, "--heavy-file")?;
                set_singleton(&mut heavy_file, val.to_owned(), "--heavy-file")?;
                i += 2;
            }
            "--names-file" => {
                let val = take_flag_value(flags, i, "--names-file")?;
                set_singleton(&mut names_file, val.to_owned(), "--names-file")?;
                i += 2;
            }
            other => return Err(format!("unknown argument for partition plan: {other}").into()),
        }
    }

    let granularity = granularity.ok_or("missing --granularity")?;
    let (index, count) = partition.ok_or("missing --partition")?;
    let rotation = rotation.unwrap_or(0);
    if let Some(path) = heavy_file.as_deref() {
        heavy.extend(read_lines_source(Some(path))?);
    }

    match granularity {
        Granularity::Target => {
            if names_file.is_some() {
                return Err("--names-file is only supported for --granularity name".into());
            }
            for entry in &heavy {
                validate_target_key(entry)?;
            }
            let cargo_args =
                tail.ok_or("partition plan --granularity target requires `-- <cargo test args>`")?;
            let workdir = match root {
                Some(dir) => dir,
                None => std::env::current_dir()?,
            };
            let items = list_target_items(cargo_args, &workdir)?;
            let target_keys: Vec<String> = items
                .into_iter()
                .map(|(k, _)| k)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            for key in deal_targets(&target_keys, &heavy, index, count, rotation) {
                println!("{key}");
            }
        }
        Granularity::Name => {
            if root.is_some() {
                return Err("--root is only supported for --granularity target".into());
            }
            if tail.is_some() {
                return Err("unexpected `--` arguments for --granularity name".into());
            }
            let names = read_lines_source(names_file.as_deref())?;
            for name in deal_names(&names, &heavy, index, count, rotation) {
                println!("{name}");
            }
        }
    }
    Ok(())
}

const EXECUTE_FLAG_NAMES: &[&str] = &[
    "--granularity",
    "--partition",
    "--group",
    "--raw-group",
    "--label",
    "--rotation",
    "--root",
    "--record",
    "--append",
    "--heavy",
    "--test-arg",
    "--counts-file",
];

fn is_execute_flag(token: &str) -> bool {
    EXECUTE_FLAG_NAMES.contains(&token) || token.starts_with("--label=")
}

#[derive(Debug, Default, PartialEq, Eq)]
struct ExecuteFlags {
    granularity: Option<Granularity>,
    partition: Option<(usize, usize)>,
    group: Option<String>,
    raw_group: bool,
    label: Option<String>,
    rotation: Option<usize>,
    root: Option<PathBuf>,
    record_path: Option<PathBuf>,
    append: bool,
    heavy: Vec<String>,
    test_args: Vec<String>,
    counts_file: Option<PathBuf>,
}

fn parse_execute_flags(flags: &[String]) -> Result<ExecuteFlags> {
    let mut parsed = ExecuteFlags::default();

    let mut i = 0;
    while i < flags.len() {
        match flags[i].as_str() {
            "--granularity" => {
                let val = take_flag_value(flags, i, "--granularity")?;
                set_singleton(
                    &mut parsed.granularity,
                    Granularity::parse(val)?,
                    "--granularity",
                )?;
                i += 2;
            }
            "--partition" => {
                let val = take_flag_value(flags, i, "--partition")?;
                set_singleton(&mut parsed.partition, parse_partition(val)?, "--partition")?;
                i += 2;
            }
            "--group" => {
                let val = take_flag_value(flags, i, "--group")?;
                set_singleton(&mut parsed.group, val.to_owned(), "--group")?;
                i += 2;
            }
            "--raw-group" => {
                set_switch(&mut parsed.raw_group, "--raw-group")?;
                i += 1;
            }
            "--label" => {
                // Labels are free-form run identifiers and legitimately start with `--`
                // (e.g. JPEG's `check.py` passes `--release` and `--profile checked`),
                // while recognized `partition run` flags are rejected as separate values
                // to catch missing labels; literal collisions can still use `--label=...`.
                let val = flags
                    .get(i + 1)
                    .map(String::as_str)
                    .filter(|v| !v.is_empty() && !is_execute_flag(v))
                    .ok_or("missing value for --label")?;
                set_singleton(&mut parsed.label, val.to_owned(), "--label")?;
                i += 2;
            }
            arg if let Some(val) = arg.strip_prefix("--label=") => {
                if val.is_empty() {
                    return Err("missing value for --label".into());
                }
                set_singleton(&mut parsed.label, val.to_owned(), "--label")?;
                i += 1;
            }
            "--rotation" => {
                let val = take_flag_value(flags, i, "--rotation")?;
                let rot = val
                    .parse()
                    .map_err(|_| format!("invalid --rotation '{val}'"))?;
                set_singleton(&mut parsed.rotation, rot, "--rotation")?;
                i += 2;
            }
            "--root" => {
                let val = take_flag_value(flags, i, "--root")?;
                set_singleton(&mut parsed.root, PathBuf::from(val), "--root")?;
                i += 2;
            }
            "--record" => {
                let val = take_flag_value(flags, i, "--record")?;
                set_singleton(&mut parsed.record_path, PathBuf::from(val), "--record")?;
                i += 2;
            }
            "--append" => {
                set_switch(&mut parsed.append, "--append")?;
                i += 1;
            }
            "--heavy" => {
                let val = take_flag_value(flags, i, "--heavy")?;
                parsed.heavy.push(val.to_owned());
                i += 2;
            }
            "--test-arg" => {
                let val = flags.get(i + 1).ok_or("missing value for --test-arg")?;
                parsed.test_args.push(val.clone());
                i += 2;
            }
            "--counts-file" => {
                let val = take_flag_value(flags, i, "--counts-file")?;
                set_singleton(&mut parsed.counts_file, PathBuf::from(val), "--counts-file")?;
                i += 2;
            }
            other => return Err(format!("unknown argument for partition run: {other}").into()),
        }
    }
    Ok(parsed)
}

fn run_execute_cli(args: &[String]) -> Result<()> {
    let (flags, tail) = split_at_double_dash(args);
    let ExecuteFlags {
        granularity,
        partition,
        group,
        raw_group,
        label,
        rotation,
        root,
        record_path,
        append,
        heavy,
        test_args,
        counts_file,
    } = parse_execute_flags(flags)?;

    let granularity = granularity.ok_or("missing --granularity")?;
    let workdir = match root {
        Some(dir) => dir,
        None => std::env::current_dir()?,
    };

    match granularity {
        Granularity::Target => {
            if counts_file.is_some() {
                return Err("--counts-file is only supported for --granularity name".into());
            }
            let (index, count) = partition.ok_or("missing --partition")?;
            let group_base = group.ok_or("missing --group")?;
            let full_group = if raw_group {
                group_base
            } else {
                format!("{}-{group_base}", host_group_prefix())
            };
            let label = label.ok_or("missing --label")?;
            for entry in &heavy {
                validate_target_key(entry)?;
            }
            let cargo_args =
                tail.ok_or("partition run --granularity target requires `-- <cargo test args>`")?;
            let path = record_path.unwrap_or_else(|| {
                workdir
                    .join("build/partitions")
                    .join(&full_group)
                    .join(format!("{index}-of-{count}.json"))
            });
            let commit = git_head_commit(&workdir)?;
            let mut record = if append && path.exists() {
                let existing = fs::read_to_string(&path)
                    .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
                let val = json::parse(&existing)
                    .map_err(|err| format!("invalid JSON in {}: {err}", path.display()))?;
                let parsed = TargetRecord::from_json(&val, &path.display().to_string())?;
                if parsed.group != full_group
                    || parsed.partition != (index, count)
                    || parsed.commit != commit
                {
                    return Err(format!(
                        "existing partition record {} does not match group/partition/commit",
                        path.display()
                    )
                    .into());
                }
                parsed
            } else {
                TargetRecord {
                    group: full_group,
                    partition: (index, count),
                    commit,
                    runs: BTreeMap::new(),
                }
            };
            if record.runs.contains_key(&label) {
                return Err(format!("partition run '{label}' appears twice").into());
            }
            let rot = rotation.unwrap_or(record.runs.len());
            let mut items = list_target_items(cargo_args, &workdir)?;
            items.sort();
            let target_keys: Vec<String> = items
                .iter()
                .map(|(k, _)| k.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let dealt = deal_targets(&target_keys, &heavy, index, count, rot);
            let dealt_set: BTreeSet<&str> = dealt.iter().map(String::as_str).collect();
            let selected: Vec<(String, String)> = items
                .iter()
                .filter(|(k, _)| dealt_set.contains(k.as_str()))
                .cloned()
                .collect();
            println!(
                "Partition {index}/{count} of {label}: {} targets, {} of {} tests: {}",
                dealt.len(),
                selected.len(),
                items.len(),
                dealt.join(", ")
            );
            let _ = io::stdout().flush();

            record.runs.insert(
                label,
                TargetRunRecord {
                    items,
                    selected: selected.clone(),
                },
            );
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, record.to_json().to_pretty_string(1))?;

            let mut expected: BTreeMap<&str, usize> = BTreeMap::new();
            for (k, _) in &selected {
                *expected.entry(k.as_str()).or_insert(0) += 1;
            }
            let mut run_keys: Vec<&str> = expected.keys().copied().collect();
            run_keys.sort_by(|a, b| target_order_key(a).cmp(&target_order_key(b)));

            let mut problems = Vec::new();
            for key in run_keys {
                let mut cmd_args = vec!["test".to_owned()];
                cmd_args.extend(cargo_args.iter().cloned());
                cmd_args.extend(target_selector(key)?);
                if !test_args.is_empty() {
                    cmd_args.push("--".to_owned());
                    cmd_args.extend(test_args.iter().cloned());
                }
                let (status, counts) =
                    run_counted_command("cargo", &cmd_args, &workdir, Granularity::Target)?;
                let exp = expected[key];
                if status != 0 {
                    problems.push(format!("{key}: cargo test exited with {status}"));
                } else if counts.total() != exp {
                    problems.push(format!(
                        "{key}: {exp} tests listed, {} reported",
                        counts.total()
                    ));
                }
            }
            if !problems.is_empty() {
                return Err(problems.join("\n").into());
            }
            Ok(())
        }
        Granularity::Name => {
            if partition.is_some()
                || group.is_some()
                || raw_group
                || label.is_some()
                || rotation.is_some()
                || record_path.is_some()
                || append
                || !heavy.is_empty()
                || !test_args.is_empty()
            {
                return Err(
                    "target-only options are not supported for partition run --granularity name"
                        .into(),
                );
            }
            let cmd = tail.ok_or("partition run --granularity name requires `-- <command...>`")?;
            let (program, cmd_args) = cmd
                .split_first()
                .ok_or("missing command after `--` for partition run --granularity name")?;
            let counts_path = counts_file.ok_or("missing --counts-file for --granularity name")?;
            let (exit_code, counts) =
                run_counted_command(program, cmd_args, &workdir, Granularity::Name)?;
            let mut obj = BTreeMap::new();
            obj.insert(
                "exit_code".into(),
                json::Value::Number(exit_code.to_string()),
            );
            obj.insert(
                "failed".into(),
                json::Value::Number(counts.failed.to_string()),
            );
            obj.insert(
                "ignored".into(),
                json::Value::Number(counts.ignored.to_string()),
            );
            obj.insert(
                "measured".into(),
                json::Value::Number(counts.measured.to_string()),
            );
            obj.insert(
                "passed".into(),
                json::Value::Number(counts.passed.to_string()),
            );
            if let Some(parent) = counts_path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            fs::write(&counts_path, json::Value::Object(obj).to_pretty_string(1))?;
            Ok(())
        }
    }
}

fn run_check_heavy_cli(args: &[String]) -> Result<()> {
    let mut record_path: Option<PathBuf> = None;
    let mut root: Option<PathBuf> = None;
    let mut group: Option<String> = None;
    let mut partition: Option<(usize, usize)> = None;
    let mut heavy: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--record" => {
                let val = take_flag_value(args, i, "--record")?;
                set_singleton(&mut record_path, PathBuf::from(val), "--record")?;
                i += 2;
            }
            "--root" => {
                let val = take_flag_value(args, i, "--root")?;
                set_singleton(&mut root, PathBuf::from(val), "--root")?;
                i += 2;
            }
            "--group" => {
                let val = take_flag_value(args, i, "--group")?;
                set_singleton(&mut group, val.to_owned(), "--group")?;
                i += 2;
            }
            "--partition" => {
                let val = take_flag_value(args, i, "--partition")?;
                set_singleton(&mut partition, parse_partition(val)?, "--partition")?;
                i += 2;
            }
            "--heavy" => {
                let val = take_flag_value(args, i, "--heavy")?;
                validate_target_key(val)?;
                heavy.push(val.to_owned());
                i += 2;
            }
            other => {
                return Err(format!("unknown argument for partition check-heavy: {other}").into());
            }
        }
    }
    let path = match record_path {
        Some(path) => {
            if root.is_some() || group.is_some() || partition.is_some() {
                return Err(
                    "--record cannot be combined with --root, --group, or --partition".into(),
                );
            }
            path
        }
        None => {
            let (index, count) = partition.ok_or("missing --record or --partition")?;
            let group_base = group.ok_or("missing --record or --group")?;
            let workdir = match root {
                Some(dir) => dir,
                None => std::env::current_dir()?,
            };
            let full_group = format!("{}-{group_base}", host_group_prefix());
            workdir
                .join("build/partitions")
                .join(full_group)
                .join(format!("{index}-of-{count}.json"))
        }
    };
    let content = fs::read_to_string(&path)
        .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
    let val = json::parse(&content)
        .map_err(|err| format!("invalid JSON in {}: {err}", path.display()))?;
    let record = TargetRecord::from_json(&val, &path.display().to_string())?;
    if record.runs.is_empty() {
        return Ok(());
    }
    let listed: BTreeSet<&str> = record
        .runs
        .values()
        .flat_map(|run| run.items.iter().map(|(k, _)| k.as_str()))
        .collect();
    let missing: Vec<&str> = heavy
        .iter()
        .map(String::as_str)
        .filter(|entry| !listed.contains(entry))
        .collect();
    if !missing.is_empty() {
        return Err(format!("HEAVY names test targets that no run lists: {missing:?}").into());
    }
    Ok(())
}

fn run_verify_cli(args: &[String]) -> Result<()> {
    let mut granularity: Option<Granularity> = None;
    let mut expect: Option<Vec<String>> = None;
    let mut plan_json: Option<String> = None;
    let mut paths: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--granularity" => {
                let val = take_flag_value(args, i, "--granularity")?;
                set_singleton(&mut granularity, Granularity::parse(val)?, "--granularity")?;
                i += 2;
            }
            "--expect" => {
                let val = take_flag_value(args, i, "--expect")?;
                let groups: Vec<String> = val
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                set_singleton(&mut expect, groups, "--expect")?;
                i += 2;
            }
            "--plan-json" => {
                let val = take_flag_value(args, i, "--plan-json")?;
                set_singleton(&mut plan_json, val.to_owned(), "--plan-json")?;
                i += 2;
            }
            flag if flag.starts_with("--") => {
                return Err(format!("unknown argument for partition verify: {flag}").into());
            }
            positional => {
                paths.push(positional.to_owned());
                i += 1;
            }
        }
    }

    let granularity = granularity.ok_or("missing --granularity")?;
    if paths.is_empty() {
        return Err("partition verify requires at least one record file or directory".into());
    }

    match granularity {
        Granularity::Target => {
            if plan_json.is_some() {
                return Err("--plan-json is only supported for --granularity name".into());
            }
            let records = load_target_records(&paths)?;
            let problems = verify_target_records(&records, expect.as_deref());
            if !problems.is_empty() {
                return Err(problems.join("\n").into());
            }
            let groups: Vec<&str> = records
                .iter()
                .map(|r| r.group.as_str())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            println!(
                "Partition records complete: {} records, groups {}",
                records.len(),
                groups.join(", ")
            );
            Ok(())
        }
        Granularity::Name => {
            if expect.is_some() {
                return Err("--expect is only supported for --granularity target".into());
            }
            let plan_text = match plan_json.as_deref() {
                Some(path) => fs::read_to_string(path)
                    .map_err(|err| format!("failed to read {path}: {err}"))?,
                None => {
                    let mut buf = String::new();
                    io::stdin().read_to_string(&mut buf)?;
                    buf
                }
            };
            let plan = parse_name_plan(&plan_text, plan_json.as_deref().unwrap_or("<stdin>"))?;
            let mut files = Vec::new();
            for raw in &paths {
                let p = Path::new(raw);
                if p.is_dir() {
                    collect_matching_files(p, ".json", &mut files)?;
                } else {
                    files.push(p.to_path_buf());
                }
            }
            let mut records = Vec::with_capacity(files.len());
            for file in files {
                let content = fs::read_to_string(&file)
                    .map_err(|err| format!("failed to read {}: {err}", file.display()))?;
                let val = json::parse(&content)
                    .map_err(|err| format!("invalid JSON in {}: {err}", file.display()))?;
                records.push(NameRecord::from_json(&val, &file.display().to_string())?);
            }
            let summaries = verify_name_records(records, &plan)?;
            for line in summaries {
                println!("{line}");
            }
            Ok(())
        }
    }
}

pub(crate) fn run_cli(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("plan") => run_plan_cli(&args[1..]),
        Some("run") => run_execute_cli(&args[1..]),
        Some("verify") => run_verify_cli(&args[1..]),
        Some("check-heavy") => run_check_heavy_cli(&args[1..]),
        _ => Err(
            "usage: cargo xtask partition plan|run|verify|check-heavy --granularity target|name ..."
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ferrisma-xtask-part-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn keys(count: usize) -> Vec<String> {
        let mut out = vec!["lib".to_owned(), "doc".to_owned()];
        for n in 0..count.saturating_sub(2) {
            out.push(format!("test:wp{n}"));
        }
        out
    }

    fn items(count: usize, per_target: usize) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for key in keys(count) {
            for n in 0..per_target {
                out.push((key.clone(), format!("t{n}")));
            }
        }
        out.sort();
        out
    }

    fn make_records(
        all_items: &[(String, String)],
        count: usize,
        heavy: &[&str],
        commit: &str,
        group: &str,
        label: &str,
    ) -> Vec<TargetRecord> {
        let heavy_owned: Vec<String> = heavy.iter().map(|s| (*s).to_owned()).collect();
        let target_keys: Vec<String> = all_items
            .iter()
            .map(|(k, _)| k.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        (1..=count)
            .map(|index| {
                let dealt: BTreeSet<String> =
                    deal_targets(&target_keys, &heavy_owned, index, count, 0)
                        .into_iter()
                        .collect();
                let mut selected: Vec<(String, String)> = all_items
                    .iter()
                    .filter(|(k, _)| dealt.contains(k))
                    .cloned()
                    .collect();
                selected.sort();
                let mut sorted_items = all_items.to_vec();
                sorted_items.sort();
                let mut runs = BTreeMap::new();
                runs.insert(
                    label.to_owned(),
                    TargetRunRecord {
                        items: sorted_items,
                        selected,
                    },
                );
                TargetRecord {
                    group: group.to_owned(),
                    partition: (index, count),
                    commit: commit.to_owned(),
                    runs,
                }
            })
            .collect()
    }

    #[test]
    fn parses_k_of_n_and_target_keys() {
        assert_eq!(parse_partition("2/5").unwrap(), (2, 5));
        assert_eq!(parse_partition("1/1").unwrap(), (1, 1));
        for bad in ["0/3", "4/3", "1/0", "a/b", "1", "1/2/3", " 1/2", "01/2"] {
            assert!(parse_partition(bad).is_err(), "{bad}");
        }
        for good in ["lib", "doc", "test:wp13_tools", "bin:cwebp-rs"] {
            assert!(validate_target_key(good).is_ok(), "{good}");
        }
        for bad in ["wp13_tools", "test:", "test:a b", "test:wp13::x", "lib::x"] {
            assert!(validate_target_key(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn deals_targets_disjointly_with_heavy_alternation_and_rotation() {
        for count in 1..=7 {
            for size in [2, 3, count, count + 1, 3 * count + 1, 40] {
                let listed = keys(size);
                let heavy: Vec<String> = listed.iter().rev().take(5).cloned().collect();
                for rotation in [0, 1, count + 2] {
                    let mut flat = Vec::new();
                    for index in 1..=count {
                        let share = deal_targets(&listed, &heavy, index, count, rotation);
                        let mut sorted_share = share.clone();
                        sorted_share.sort_by(|a, b| target_order_key(a).cmp(&target_order_key(b)));
                        assert_eq!(share, sorted_share);
                        flat.extend(share);
                    }
                    let mut sorted_listed = listed.clone();
                    sorted_listed.sort();
                    flat.sort();
                    assert_eq!(flat, sorted_listed);
                }
            }
        }

        // Heavy positions 0, 1, 2 -> 1, 2, 3; positions 3, 4, 5 -> 3, 2, 1.
        let listed = keys(14);
        let heavy: Vec<String> = [
            "test:wp11",
            "test:wp10",
            "test:wp9",
            "test:wp8",
            "test:wp7",
            "test:wp6",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let shares: Vec<Vec<String>> = (1..=3)
            .map(|i| deal_targets(&listed, &heavy, i, 3, 0))
            .collect();
        assert!(shares[0].contains(&heavy[0]) && shares[0].contains(&heavy[5]));
        assert!(shares[1].contains(&heavy[1]) && shares[1].contains(&heavy[4]));
        assert!(shares[2].contains(&heavy[2]) && shares[2].contains(&heavy[3]));

        // Rotation advances ownership by one partition per run.
        let listed20 = keys(20);
        let owners: Vec<Vec<usize>> = (0..6)
            .map(|rot| {
                (1..=4)
                    .filter(|&idx| {
                        deal_targets(&listed20, &["test:wp13".into()], idx, 4, rot)
                            .contains(&"test:wp13".to_owned())
                    })
                    .collect()
            })
            .collect();
        assert_eq!(
            owners,
            vec![vec![1], vec![2], vec![3], vec![4], vec![1], vec![2]]
        );

        // Unlisted heavy target is not dealt.
        assert!(
            !deal_targets(&keys(6), &["test:gone".into()], 1, 1, 0)
                .contains(&"test:gone".to_owned())
        );
    }

    #[test]
    fn parses_terse_listings_cargo_artifacts_and_test_result_lines() {
        let listing =
            "a::b: test\nsrc/lib.rs - f (line 3): test\nbench_x: bench\n\n2 tests, 1 benchmark\n";
        assert_eq!(
            parse_terse_names(listing),
            vec!["a::b", "bench_x", "src/lib.rs - f (line 3)"]
        );

        let messages = [
            r#"{"reason":"compiler-artifact","executable":"/t/wp2","profile":{"test":true},"target":{"kind":["test"],"name":"wp2"}}"#,
            r#"{"reason":"compiler-artifact","executable":"/t/webp","profile":{"test":true},"target":{"kind":["lib","staticlib","cdylib"],"name":"webp"}}"#,
            r#"{"reason":"compiler-artifact","executable":"/t/bench","profile":{"test":false},"target":{"kind":["example"],"name":"bench"}}"#,
            r#"{"reason":"compiler-artifact","executable":null,"profile":{"test":true},"target":{"kind":["lib"],"name":"webp"}}"#,
            r#"{"reason":"compiler-artifact","executable":"/t/wp10","profile":{"test":true},"target":{"kind":["test"],"name":"wp10"}}"#,
            r#"{"reason":"build-finished","success":true}"#,
            "Compiling not json",
        ]
        .join("\n");
        assert_eq!(
            parse_cargo_test_targets(&messages).unwrap(),
            vec![
                ("lib".into(), "/t/webp".into()),
                ("test:wp10".into(), "/t/wp10".into()),
                ("test:wp2".into(), "/t/wp2".into()),
            ]
        );

        // Malformed Cargo JSON and incomplete test compiler artifacts fail closed.
        assert!(parse_cargo_test_targets("{not json").is_err());
        assert!(
            parse_cargo_test_targets(
                r#"{"reason":"compiler-artifact","executable":"/t/wp2","profile":{"test":true}}"#
            )
            .is_err()
        );
        assert!(
            parse_cargo_test_targets(
                r#"{"reason":"compiler-artifact","executable":"/t/wp2","profile":{"test":true},"target":{"name":"wp2","kind":[]}}"#
            )
            .is_err()
        );
        assert!(
            parse_cargo_test_targets(
                r#"{"reason":"compiler-artifact","executable":"/t/wp2","profile":{"test":true},"target":{"name":"","kind":["test"]}}"#
            )
            .is_err()
        );
        assert!(
            parse_cargo_test_targets(
                r#"{"reason":"compiler-artifact","executable":"/t/lib","profile":{"test":true},"target":{"name":"","kind":["lib"]}}"#
            )
            .is_err()
        );

        let ok = parse_test_result_line(
            "test result: ok. 5 passed; 0 failed; 1 ignored; 0 measured; 12 filtered out; finished in 0.1s",
            Granularity::Target,
        )
        .unwrap();
        assert_eq!(ok.total(), 6);
        let failed = parse_test_result_line(
            "test result: FAILED. 3 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1s",
            Granularity::Target,
        )
        .unwrap();
        assert_eq!(failed.total(), 5);
        // Target mode requires ok/FAILED and measured; Name mode anchors at start of line.
        assert!(
            parse_test_result_line(
                "test result: ok. 3 passed; 0 failed; 2 ignored;",
                Granularity::Target
            )
            .is_none()
        );
        assert!(
            parse_test_result_line(
                "test result: weird. 3 passed; 0 failed; 2 ignored; 0 measured;",
                Granularity::Target
            )
            .is_none()
        );
        let short = parse_test_result_line(
            "test result: ok. 3 passed; 0 failed; 2 ignored;",
            Granularity::Name,
        )
        .unwrap();
        assert_eq!(
            (short.passed, short.failed, short.ignored, short.measured),
            (3, 0, 2, 0)
        );
        assert!(
            parse_test_result_line(
                "prefix: test result: ok. 3 passed; 0 failed; 2 ignored; 0 measured;",
                Granularity::Name
            )
            .is_none()
        );
        assert!(parse_test_result_line("test foo ... ok", Granularity::Target).is_none());
        assert!(parse_test_result_line("test foo ... ok", Granularity::Name).is_none());
    }

    #[test]
    fn target_record_verification_and_json_roundtrip() {
        let complete = make_records(&items(12, 3), 4, &["test:wp1"], "c0", "g", "dev");
        assert!(verify_target_records(&complete, None).is_empty());

        // Round-trip through JSON serializer/parser.
        for rec in &complete {
            let serialized = rec.to_json().to_pretty_string(1);
            let reparsed =
                TargetRecord::from_json(&json::parse(&serialized).unwrap(), "test").unwrap();
            assert_eq!(&reparsed, rec);
        }

        // Missing partition fails.
        let probs = verify_target_records(&complete[..3], None);
        assert!(
            probs
                .iter()
                .any(|p| p.contains("partitions [1, 2, 3] of 4"))
        );

        // Duplicate partition fails.
        let mut dup = make_records(&items(12, 3), 3, &[], "c0", "g", "dev");
        dup.push(dup[0].clone());
        assert!(!verify_target_records(&dup, None).is_empty());

        // Selected twice / never fails.
        let mut skew = make_records(&items(6, 3), 2, &[], "c0", "g", "dev");
        let first_sel = skew[0].runs["dev"].selected[0].clone();
        skew[1]
            .runs
            .get_mut("dev")
            .unwrap()
            .selected
            .push(first_sel);
        let moved = skew[0].runs.get_mut("dev").unwrap().selected.remove(1);
        let probs = verify_target_records(&skew, None);
        assert!(probs.iter().any(|p| p.contains("several partitions")));
        assert!(
            probs
                .iter()
                .any(|p| p.contains("no partition") && p.contains(&moved.1))
        );

        // Different listings, commits, and invocations fail.
        let mut diff_list = make_records(&items(6, 3), 2, &[], "c0", "g", "dev");
        diff_list[1].runs.get_mut("dev").unwrap().items.pop();
        assert!(
            verify_target_records(&diff_list, None)
                .iter()
                .any(|p| p.contains("listed different tests"))
        );

        let mut diff_commit = make_records(&items(6, 3), 2, &[], "c0", "g", "dev");
        diff_commit[1].commit = "c1".into();
        assert!(
            verify_target_records(&diff_commit, None)
                .iter()
                .any(|p| p.contains("different commits"))
        );

        let mut diff_runs = make_records(&items(6, 3), 2, &[], "c0", "g", "dev");
        let run = diff_runs[1].runs.remove("dev").unwrap();
        diff_runs[1].runs.insert("release".into(), run);
        assert!(
            verify_target_records(&diff_runs, None)
                .iter()
                .any(|p| p.contains("different invocations"))
        );

        // Expected groups and separate groups.
        let mut both = make_records(&items(6, 3), 2, &[], "c0", "linux", "dev");
        both.extend(make_records(&items(8, 3), 3, &[], "c0", "darwin", "dev"));
        assert!(verify_target_records(&both, Some(&["darwin".into(), "linux".into()])).is_empty());
        assert!(
            verify_target_records(
                &both,
                Some(&["darwin".into(), "linux".into(), "windows".into()])
            )
            .iter()
            .any(|p| p.contains("no records of the groups") && p.contains("windows"))
        );
        assert!(
            verify_target_records(&both, Some(&["darwin".into()]))
                .iter()
                .any(|p| p.contains("unexpected groups") && p.contains("linux"))
        );
        assert!(!verify_target_records(&[], None).is_empty());
    }

    #[test]
    fn name_granularity_deal_and_verify_records() {
        let names: Vec<String> = (0..10).map(|i| format!("suite::t{i}")).collect();
        let heavy = vec!["suite::t9".into(), "suite::t8".into(), "suite::t7".into()];
        let mut all_selected = Vec::new();
        let mut recs = Vec::new();
        for index in 1..=3 {
            let selected = deal_names(&names, &heavy, index, 3, 0);
            all_selected.extend(selected.clone());
            recs.push(NameRecord {
                group: "ubuntu-latest-ordinary".into(),
                tier: "nightly".into(),
                partition: (index, 3),
                tier_names: names.clone(),
                expected: selected.len(),
                passed: selected.len(),
                ignored: 0,
                selected,
            });
        }
        all_selected.sort();
        let mut sorted_names = names.clone();
        sorted_names.sort();
        assert_eq!(all_selected, sorted_names);

        let plan = vec![NamePlanGroup {
            group: "ubuntu-latest-ordinary".into(),
            tier: "nightly".into(),
            shards: 3,
        }];
        let summaries = verify_name_records(recs.clone(), &plan).unwrap();
        assert_eq!(summaries.len(), 1);
        assert!(summaries[0].contains("10 names in 3 partitions, 10 passed, 0 ignored"));

        // Missing partition fails.
        assert!(verify_name_records(recs[..2].to_vec(), &plan).is_err());

        // Unaccounted test fails.
        let mut bad_count = recs.clone();
        bad_count[0].passed -= 1;
        assert!(verify_name_records(bad_count, &plan).is_err());

        // Zero shards and huge shard counts fail cleanly without panic or OOM.
        assert!(parse_name_plan(r#"[{"group":"g","tier":"nightly","shards":0}]"#, "test").is_err());
        assert!(
            verify_name_records(
                Vec::new(),
                &[NamePlanGroup {
                    group: "g".into(),
                    tier: "nightly".into(),
                    shards: 0,
                }]
            )
            .is_err()
        );
        assert!(
            verify_name_records(
                Vec::new(),
                &[NamePlanGroup {
                    group: "g".into(),
                    tier: "nightly".into(),
                    shards: usize::MAX,
                }]
            )
            .is_err()
        );
        let mut huge_target = make_records(&items(4, 1), 1, &[], "c0", "g", "dev");
        huge_target[0].partition = (1, usize::MAX);
        assert!(!verify_target_records(&huge_target, None).is_empty());

        // Strict CLI validation rejects duplicate singletons, flags-as-values, and cross-mode flags.
        let to_vec =
            |raw: &[&str]| -> Vec<String> { raw.iter().map(|s| (*s).to_owned()).collect() };
        for bad in [
            &[
                "plan",
                "--granularity",
                "name",
                "--granularity",
                "name",
                "--partition",
                "1/1",
            ][..],
            &["plan", "--granularity", "--partition", "1/1"],
            &[
                "plan",
                "--granularity",
                "name",
                "--partition",
                "1/1",
                "--root",
                ".",
            ],
            &[
                "run",
                "--granularity",
                "name",
                "--group",
                "g",
                "--counts-file",
                "c.json",
                "--",
                "true",
            ],
            &[
                "run",
                "--granularity",
                "target",
                "--partition",
                "1/1",
                "--append",
                "--append",
            ],
            &[
                "verify",
                "--granularity",
                "target",
                "--expect",
                "a",
                "--expect",
                "b",
                "dir",
            ],
            &["check-heavy", "--record", "a.json", "--group", "g"],
        ] {
            assert!(run_cli(&to_vec(bad)).is_err(), "expected error for {bad:?}");
        }

        // Verify CLI end-to-end with temp directory (including symlinked directory cycle).
        let dir = unique_temp_dir("verify-target");
        for rec in make_records(&items(6, 2), 2, &[], "c0", "linux", "dev") {
            let file = dir.join(format!("{}-of-{}.json", rec.partition.0, rec.partition.1));
            fs::write(file, rec.to_json().to_pretty_string(1)).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, dir.join("cycle")).unwrap();
        run_cli(&[
            "verify".into(),
            "--granularity".into(),
            "target".into(),
            "--expect".into(),
            " linux ,".into(),
            dir.to_string_lossy().into_owned(),
        ])
        .unwrap();
        assert!(
            run_cli(&[
                "verify".into(),
                "--granularity".into(),
                "target".into(),
                "--expect".into(),
                "linux,darwin".into(),
                dir.to_string_lossy().into_owned(),
            ])
            .is_err()
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn execute_flags_accept_dash_prefixed_labels_and_reject_empty_or_duplicate() {
        let to_vec =
            |raw: &[&str]| -> Vec<String> { raw.iter().map(|s| (*s).to_owned()).collect() };

        // Exact invocation shapes produced by `codecs/libjpeg-turbo-rs/tools/check.py` (#631-#634).
        let release_flags = parse_execute_flags(&to_vec(&[
            "--granularity",
            "target",
            "--partition",
            "1/1",
            "--group",
            "release",
            "--label",
            "--release",
            "--rotation",
            "1",
            "--append",
            "--heavy",
            "test:wp2_header",
        ]))
        .unwrap();
        assert_eq!(release_flags.label.as_deref(), Some("--release"));
        assert_eq!(release_flags.rotation, Some(1));
        assert!(release_flags.append);

        let checked_flags = parse_execute_flags(&to_vec(&[
            "--granularity",
            "target",
            "--partition",
            "2/2",
            "--group",
            "release",
            "--label",
            "--profile checked",
            "--rotation",
            "2",
            "--append",
        ]))
        .unwrap();
        assert_eq!(checked_flags.label.as_deref(), Some("--profile checked"));

        let equals_flags = parse_execute_flags(&to_vec(&[
            "--granularity",
            "target",
            "--partition",
            "1/1",
            "--group",
            "release",
            "--label=--release",
        ]))
        .unwrap();
        assert_eq!(equals_flags.label.as_deref(), Some("--release"));

        let colliding_equals_flags = parse_execute_flags(&to_vec(&[
            "--granularity",
            "target",
            "--partition",
            "1/1",
            "--group",
            "release",
            "--label=--append",
            "--append",
        ]))
        .unwrap();
        assert_eq!(colliding_equals_flags.label.as_deref(), Some("--append"));
        assert!(colliding_equals_flags.append);

        for bad in [
            &["--granularity", "target", "--label"][..],
            &["--granularity", "target", "--label", ""],
            &["--granularity", "target", "--label="],
            &["--granularity", "target", "--label", "--append"],
            &["--granularity", "target", "--label", "--rotation", "1"],
            &["--granularity", "target", "--label", "--label=foo"],
            &[
                "--granularity",
                "target",
                "--label",
                "--release",
                "--label",
                "other",
            ],
            &[
                "--granularity",
                "target",
                "--label=--release",
                "--label=--profile checked",
            ],
        ] {
            assert!(
                parse_execute_flags(&to_vec(bad)).is_err(),
                "expected error for {bad:?}"
            );
        }
    }
}
