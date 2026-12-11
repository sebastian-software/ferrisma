//! Mechanical guard for the `ferrisma-kernels` `unsafe` budget and the
//! engine crate's `#![forbid(unsafe_code)]` invariant (ADR-0020, issue #508).
//!
//! `cargo xtask unsafe-kernels` fails when:
//!
//! - `crates/ferrisma-kernels/src/**/*.rs` contains any `unsafe fn`,
//!   `unsafe impl`, or `unsafe trait`, or any `unsafe {` block outside
//!   `src/lanes.rs` and `src/dispatch.rs`;
//! - the live non-comment, non-string `unsafe {` block counts (total,
//!   `src/lanes.rs`, and `src/dispatch.rs`) disagree with the counts recorded
//!   in `crates/ferrisma-kernels/README.md` or `docs/unsafe-review.md`;
//! - the engine crate (`src/lib.rs` and root `Cargo.toml`) drops
//!   `#![forbid(unsafe_code)]` / `unsafe_code = "forbid"`, or any file under
//!   `src/` contains an `unsafe` block, function, impl, or trait.

use std::{collections::BTreeMap, fs, path::Path};

use crate::Result;

pub const KERNELS_DIR: &str = "crates/ferrisma-kernels";
pub const KERNELS_README: &str = "crates/ferrisma-kernels/README.md";
pub const UNSAFE_REVIEW: &str = "docs/unsafe-review.md";
pub const ENGINE_SRC: &str = "src";
pub const ENGINE_LIB: &str = "src/lib.rs";
pub const ROOT_MANIFEST: &str = "Cargo.toml";

const ALLOWED_KERNEL_FILES: [&str; 2] = ["src/dispatch.rs", "src/lanes.rs"];

/// Lexical counts of `unsafe` constructs in Rust source text outside comments
/// and string/char literals.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UnsafeCounts {
    pub blocks: usize,
    pub fns: usize,
    pub impls: usize,
    pub traits: usize,
}

impl UnsafeCounts {
    pub fn total_non_block(self) -> usize {
        self.fns + self.impls + self.traits
    }

    pub fn is_empty(self) -> bool {
        self.blocks == 0 && self.total_non_block() == 0
    }
}

/// Recorded kernel `unsafe {` block counts extracted from a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordedKernelCounts {
    pub total: usize,
    pub lanes: usize,
    pub dispatch: usize,
}

/// Strip Rust line comments (`//...`), nested block comments (`/* ... */`),
/// string/byte-string/raw-string literals, and char/byte literals, replacing
/// their contents with spaces (preserving newlines) so lexical token matching
/// ignores comments and strings.
pub fn strip_comments_and_strings(text: &str) -> String {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = Vec::with_capacity(len);
    let mut i = 0;

    while i < len {
        // Line comment.
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                out.push(b' ');
                i += 1;
            }
            continue;
        }
        // Nested block comment.
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            out.push(b' ');
            out.push(b' ');
            i += 2;
            while i < len && depth > 0 {
                if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    out.push(b' ');
                    out.push(b' ');
                    i += 2;
                } else if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    out.push(b' ');
                    out.push(b' ');
                    i += 2;
                } else {
                    out.push(if bytes[i] == b'\n' { b'\n' } else { b' ' });
                    i += 1;
                }
            }
            continue;
        }
        // Raw string / raw byte string / raw C-string literals: r#"..."#, br#"..."#, cr#"..."#.
        if let Some((prefix_len, hashes)) = raw_string_start(bytes, i) {
            out.extend(std::iter::repeat_n(b' ', prefix_len));
            i += prefix_len;
            while i < len {
                if bytes[i] == b'"'
                    && i + hashes < len
                    && bytes[i + 1..=i + hashes].iter().all(|&b| b == b'#')
                {
                    out.extend(std::iter::repeat_n(b' ', hashes + 1));
                    i += 1 + hashes;
                    break;
                }
                out.push(if bytes[i] == b'\n' { b'\n' } else { b' ' });
                i += 1;
            }
            continue;
        }
        // Regular string / byte string / C-string literals: "...", b"...", c"...".
        if bytes[i] == b'"'
            || ((bytes[i] == b'b' || bytes[i] == b'c')
                && i + 1 < len
                && bytes[i + 1] == b'"'
                && (i == 0 || !is_ident(bytes[i - 1])))
        {
            if bytes[i] != b'"' {
                out.push(b' ');
                i += 1;
            }
            out.push(b' ');
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    out.push(b' ');
                    out.push(if bytes[i + 1] == b'\n' { b'\n' } else { b' ' });
                    i += 2;
                    continue;
                }
                let b = bytes[i];
                out.push(if b == b'\n' { b'\n' } else { b' ' });
                i += 1;
                if b == b'"' {
                    break;
                }
            }
            continue;
        }
        // Byte/char literals, avoiding lifetimes like `'a` or `'static`.
        if let Some(lit_len) = char_literal_len(bytes, i) {
            for &b in &bytes[i..i + lit_len] {
                out.push(if b == b'\n' { b'\n' } else { b' ' });
            }
            i += lit_len;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }

    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

fn raw_string_start(bytes: &[u8], i: usize) -> Option<(usize, usize)> {
    if i > 0 && is_ident(bytes[i - 1]) {
        return None;
    }
    let len = bytes.len();
    let mut j = i;
    if j < len && (bytes[j] == b'b' || bytes[j] == b'c') {
        j += 1;
    }
    if j >= len || bytes[j] != b'r' {
        return None;
    }
    j += 1;
    let hash_start = j;
    while j < len && bytes[j] == b'#' {
        j += 1;
    }
    let hashes = j - hash_start;
    if j < len && bytes[j] == b'"' {
        Some((j + 1 - i, hashes))
    } else {
        None
    }
}

fn char_literal_len(bytes: &[u8], i: usize) -> Option<usize> {
    let len = bytes.len();
    let mut j = i;
    if bytes[j] == b'b' {
        if i > 0 && is_ident(bytes[i - 1]) {
            return None;
        }
        if j + 1 >= len || bytes[j + 1] != b'\'' {
            return None;
        }
        j += 1;
    } else if bytes[j] != b'\'' {
        return None;
    }
    // `bytes[j] == b'\''`
    if j + 1 >= len {
        return None;
    }
    if bytes[j + 1] == b'\\' {
        // Escaped character: find closing quote on the same line.
        let mut k = j + 2;
        if k < len {
            k += 1;
        }
        while k < len && bytes[k] != b'\'' && bytes[k] != b'\n' {
            k += 1;
        }
        if k < len && bytes[k] == b'\'' {
            return Some(k + 1 - i);
        }
        return None;
    }
    // Unescaped single UTF-8 scalar value followed immediately by `'`.
    let rest = std::str::from_utf8(&bytes[j + 1..]).ok()?;
    let ch = rest.chars().next()?;
    let after_ch = j + 1 + ch.len_utf8();
    if ch != '\'' && ch != '\n' && after_ch < len && bytes[after_ch] == b'\'' {
        Some(after_ch + 1 - i)
    } else {
        None
    }
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn next_word(text: &str, i: usize) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    let start = skip_ws(bytes, i);
    if start >= bytes.len() || !is_ident(bytes[start]) {
        return None;
    }
    let mut end = start;
    while end < bytes.len() && is_ident(bytes[end]) {
        end += 1;
    }
    Some((&text[start..end], end))
}

/// Count `unsafe` blocks, functions, impls, and traits in Rust source text,
/// ignoring comments and string/char literals.
pub fn scan_unsafe(text: &str) -> UnsafeCounts {
    let code = strip_comments_and_strings(text);
    let bytes = code.as_bytes();
    let mut counts = UnsafeCounts::default();
    let mut i = 0;

    while i < bytes.len() {
        if is_ident(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_ident(bytes[i]) {
                i += 1;
            }
            if &code[start..i] != "unsafe" {
                continue;
            }
            let after = skip_ws(bytes, i);
            if after >= bytes.len() {
                continue;
            }
            if bytes[after] == b'{' {
                counts.blocks += 1;
                continue;
            }
            let Some((word, mut cursor)) = next_word(&code, after) else {
                continue;
            };
            match word {
                "fn" => counts.fns += 1,
                "impl" => counts.impls += 1,
                "trait" => counts.traits += 1,
                "extern" => {
                    // Could be `unsafe extern "C" fn`, `unsafe extern fn`, or `unsafe extern "C" {`.
                    // Strings were replaced with spaces by `strip_comments_and_strings`.
                    cursor = skip_ws(bytes, cursor);
                    if let Some((next, _)) = next_word(&code, cursor)
                        && next == "fn"
                    {
                        counts.fns += 1;
                    }
                }
                "async" | "const" => {
                    // `unsafe async fn` / `unsafe const fn` / `unsafe const extern "C" fn`
                    if let Some((w2, c2)) = next_word(&code, cursor) {
                        if w2 == "fn" {
                            counts.fns += 1;
                        } else if w2 == "extern"
                            && let Some((w3, _)) = next_word(&code, c2)
                            && w3 == "fn"
                        {
                            counts.fns += 1;
                        }
                    }
                }
                _ => {}
            }
        } else {
            i += 1;
        }
    }

    counts
}

fn collect_rs_files(
    dir: &Path,
    base: &Path,
    out: &mut BTreeMap<String, UnsafeCounts>,
) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, base, out)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let text = fs::read_to_string(&path)?;
            out.insert(rel, scan_unsafe(&text));
        }
    }
    Ok(())
}

/// Parse `<total> blocks (<lanes> in \`src/lanes.rs\`, <dispatch> in \`src/dispatch.rs\`)`
/// from a line or table cell.
pub fn parse_breakdown_phrase(text: &str) -> Option<RecordedKernelCounts> {
    let blocks_idx = text.find(" blocks (")?;
    let total_str = text[..blocks_idx].split_whitespace().next_back()?;
    let total = parse_count(total_str)?;

    let rest = &text[blocks_idx + " blocks (".len()..];
    let close_idx = rest.find(')')?;
    let inner = &rest[..close_idx];

    let mut lanes = None;
    let mut dispatch = None;
    for part in inner.split(',') {
        let part = part.trim();
        let (count_str, file_part) = part.split_once(" in ")?;
        let count = parse_count(count_str.trim())?;
        let file = file_part.trim().trim_matches('`');
        match file {
            "src/lanes.rs" => lanes = Some(count),
            "src/dispatch.rs" => dispatch = Some(count),
            _ => return None,
        }
    }
    Some(RecordedKernelCounts {
        total,
        lanes: lanes?,
        dispatch: dispatch?,
    })
}

fn parse_count(s: &str) -> Option<usize> {
    let cleaned: String = s.chars().filter(|&c| c != ',').collect();
    cleaned.parse().ok()
}

/// Extract the latest budget-table total and the explicit per-file breakdown
/// from `crates/ferrisma-kernels/README.md`.
pub fn parse_kernels_readme(text: &str) -> Result<RecordedKernelCounts> {
    let Some(section_start) = text.find("## `unsafe` budget") else {
        return Err(format!("{KERNELS_README}: missing `## \\`unsafe\\` budget` section").into());
    };
    let section = &text[section_start..];
    let section_end = section[1..]
        .find("\n## ")
        .map_or(section.len(), |idx| idx + 1);
    let section = &section[..section_end];

    let mut last_table_total: Option<usize> = None;
    let mut breakdown: Option<RecordedKernelCounts> = None;

    for line in section.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('|') && trimmed.ends_with('|') {
            let cells: Vec<&str> = trimmed
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            if cells.len() >= 3 && cells[0].chars().next().is_some_and(|c| c.is_ascii_digit()) {
                let count = parse_count(cells[1]).ok_or_else(|| {
                    format!(
                        "{KERNELS_README}: invalid count `{}` in budget table",
                        cells[1]
                    )
                })?;
                last_table_total = Some(count);
            }
        } else if let Some(parsed) = parse_breakdown_phrase(trimmed) {
            breakdown = Some(parsed);
        }
    }

    let table_total = last_table_total.ok_or_else(|| {
        format!("{KERNELS_README}: no dated rows found in `## \\`unsafe\\` budget` table")
    })?;
    let breakdown = breakdown.ok_or_else(|| {
        format!(
            "{KERNELS_README}: missing breakdown phrase `<N> blocks (<L> in `src/lanes.rs`, <D> in `src/dispatch.rs`)`"
        )
    })?;
    if table_total != breakdown.total {
        return Err(format!(
            "{KERNELS_README}: latest budget table row says {table_total}, but breakdown says {}",
            breakdown.total
        )
        .into());
    }
    if breakdown.lanes + breakdown.dispatch != breakdown.total {
        return Err(format!(
            "{KERNELS_README}: breakdown {} + {} != {}",
            breakdown.lanes, breakdown.dispatch, breakdown.total
        )
        .into());
    }
    Ok(breakdown)
}

/// Extract the recorded `ferrisma-kernels` counts from the boundaries table in
/// `docs/unsafe-review.md`.
pub fn parse_unsafe_review(text: &str) -> Result<RecordedKernelCounts> {
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("| `ferrisma-kernels` |") {
            continue;
        }
        let cells: Vec<&str> = trimmed
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cells.len() < 4 {
            return Err(format!("{UNSAFE_REVIEW}: malformed `ferrisma-kernels` table row").into());
        }
        let parsed = parse_breakdown_phrase(cells[2]).ok_or_else(|| {
            format!(
                "{UNSAFE_REVIEW}: `ferrisma-kernels` row missing `<N> blocks (<L> in `src/lanes.rs`, <D> in `src/dispatch.rs`)`"
            )
        })?;
        if parsed.lanes + parsed.dispatch != parsed.total {
            return Err(format!(
                "{UNSAFE_REVIEW}: `ferrisma-kernels` breakdown {} + {} != {}",
                parsed.lanes, parsed.dispatch, parsed.total
            )
            .into());
        }
        return Ok(parsed);
    }
    Err(format!("{UNSAFE_REVIEW}: missing `| `ferrisma-kernels` |` row").into())
}

/// Check that the root engine crate preserves `#![forbid(unsafe_code)]` in
/// `src/lib.rs`, `unsafe_code = "forbid"` under `[lints.rust]` in `Cargo.toml`,
/// and zero `unsafe` constructs across `src/**/*.rs`.
pub fn check_engine_forbid(root: &Path, problems: &mut Vec<String>) -> Result<()> {
    let lib_text = fs::read_to_string(root.join(ENGINE_LIB))?;
    let lib_code = strip_comments_and_strings(&lib_text);
    let compact_lib: String = lib_code.chars().filter(|c| !c.is_whitespace()).collect();
    if !compact_lib.contains("#![forbid(unsafe_code)]") {
        problems.push(format!("{ENGINE_LIB}: missing `#![forbid(unsafe_code)]`"));
    }

    let manifest_text = fs::read_to_string(root.join(ROOT_MANIFEST))?;
    let mut in_rust_lints = false;
    let mut found_forbid = false;
    for line in manifest_text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_rust_lints = trimmed == "[lints.rust]";
            continue;
        }
        if in_rust_lints {
            let no_comment = trimmed.split('#').next().unwrap_or("").trim();
            let compact: String = no_comment.chars().filter(|c| !c.is_whitespace()).collect();
            if compact == "unsafe_code=\"forbid\"" {
                found_forbid = true;
                break;
            }
        }
    }
    if !found_forbid {
        problems.push(format!(
            "{ROOT_MANIFEST}: missing `unsafe_code = \"forbid\"` under `[lints.rust]`"
        ));
    }

    let mut engine_files = BTreeMap::new();
    collect_rs_files(&root.join(ENGINE_SRC), root, &mut engine_files)?;
    for (path, counts) in engine_files {
        if !counts.is_empty() {
            problems.push(format!(
                "{path}: engine crate forbids unsafe code, found {} block(s), {} fn(s), {} impl(s), {} trait(s)",
                counts.blocks, counts.fns, counts.impls, counts.traits
            ));
        }
    }
    Ok(())
}

/// Collect all kernel-unsafe and engine-forbid violations at `root`.
pub fn problems(root: &Path) -> Result<(RecordedKernelCounts, Vec<String>)> {
    let mut problems = Vec::new();
    check_engine_forbid(root, &mut problems)?;

    let kernels_dir = root.join(KERNELS_DIR);
    let mut files = BTreeMap::new();
    collect_rs_files(&kernels_dir.join("src"), &kernels_dir, &mut files)?;

    let mut total_blocks = 0usize;
    let mut lanes_blocks = 0usize;
    let mut dispatch_blocks = 0usize;

    for (rel, counts) in &files {
        if counts.total_non_block() > 0 {
            problems.push(format!(
                "crates/ferrisma-kernels/{rel}: unexpected non-block unsafe ({} fn, {} impl, {} trait)",
                counts.fns, counts.impls, counts.traits
            ));
        }
        if counts.blocks > 0 && !ALLOWED_KERNEL_FILES.contains(&rel.as_str()) {
            problems.push(format!(
                "crates/ferrisma-kernels/{rel}: {} unsafe block(s) outside allowed files ({})",
                counts.blocks,
                ALLOWED_KERNEL_FILES.join(", ")
            ));
        }
        total_blocks += counts.blocks;
        match rel.as_str() {
            "src/lanes.rs" => lanes_blocks = counts.blocks,
            "src/dispatch.rs" => dispatch_blocks = counts.blocks,
            _ => {}
        }
    }

    let live = RecordedKernelCounts {
        total: total_blocks,
        lanes: lanes_blocks,
        dispatch: dispatch_blocks,
    };

    let readme_text = fs::read_to_string(root.join(KERNELS_README))?;
    match parse_kernels_readme(&readme_text) {
        Ok(recorded) => {
            if recorded != live {
                problems.push(format!(
                    "{KERNELS_README}: recorded {} blocks ({} in src/lanes.rs, {} in src/dispatch.rs), live source has {} blocks ({} in src/lanes.rs, {} in src/dispatch.rs)",
                    recorded.total,
                    recorded.lanes,
                    recorded.dispatch,
                    live.total,
                    live.lanes,
                    live.dispatch
                ));
            }
        }
        Err(err) => problems.push(err.to_string()),
    }

    let review_text = fs::read_to_string(root.join(UNSAFE_REVIEW))?;
    match parse_unsafe_review(&review_text) {
        Ok(recorded) => {
            if recorded != live {
                problems.push(format!(
                    "{UNSAFE_REVIEW}: recorded {} blocks ({} in src/lanes.rs, {} in src/dispatch.rs), live source has {} blocks ({} in src/lanes.rs, {} in src/dispatch.rs)",
                    recorded.total,
                    recorded.lanes,
                    recorded.dispatch,
                    live.total,
                    live.lanes,
                    live.dispatch
                ));
            }
        }
        Err(err) => problems.push(err.to_string()),
    }

    Ok((live, problems))
}

pub fn check(root: &Path) -> Result<()> {
    let (live, problems) = problems(root)?;
    if !problems.is_empty() {
        for problem in &problems {
            eprintln!("{problem}");
        }
        return Err(format!("{} unsafe-kernel check violation(s)", problems.len()).into());
    }
    println!(
        "ferrisma-kernels unsafe budget: {} blocks ({} in src/lanes.rs, {} in src/dispatch.rs); engine `#![forbid(unsafe_code)]` verified",
        live.total, live.lanes, live.dispatch
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanner_counts_code_and_ignores_comments_and_strings() {
        let src = r##"
            // unsafe { ignored_line_comment(); }
            /* unsafe { /* nested unsafe fn f() {} */ } */
            const DOC: &str = "unsafe { in_string() }";
            const RAW: &str = r#"unsafe impl Send for Foo {}"#;
            const CH: char = '{';
            fn ok<'a>(x: &'a u8) -> &'a u8 { x }
            fn has_blocks() {
                unsafe { let _ = 1; }
                unsafe
                {
                    let _ = 2;
                }
            }
            unsafe fn uf() {}
            unsafe extern "C" fn uef() {}
            unsafe impl Send for Bar {}
            unsafe trait Ut {}
            fn my_unsafe() {}
        "##;
        assert_eq!(
            scan_unsafe(src),
            UnsafeCounts {
                blocks: 2,
                fns: 2,
                impls: 1,
                traits: 1,
            }
        );
    }

    #[test]
    fn breakdown_and_doc_parsers_handle_valid_and_mismatched_docs() {
        let readme = "\
# ferrisma-kernels

## `unsafe` budget

| Date | `unsafe {` blocks | Change |
| --- | ---: | --- |
| 2026-11-06 | 21 | initial |
| 2026-12-11 | 232 | hdr |

Current breakdown: 232 blocks (193 in `src/lanes.rs`, 39 in `src/dispatch.rs`).

## Tests
";
        assert_eq!(
            parse_kernels_readme(readme).unwrap(),
            RecordedKernelCounts {
                total: 232,
                lanes: 193,
                dispatch: 39,
            }
        );

        let review = "\
| Package | Lint boundary | What is `unsafe` | Isolation |
| --- | --- | --- | --- |
| `ferrisma-kernels` | deny | 232 blocks (193 in `src/lanes.rs`, 39 in `src/dispatch.rs`), 0 unsafe fns/impls | safe |
";
        assert_eq!(
            parse_unsafe_review(review).unwrap(),
            RecordedKernelCounts {
                total: 232,
                lanes: 193,
                dispatch: 39,
            }
        );

        let bad_readme = readme.replace("| 2026-12-11 | 232 |", "| 2026-12-11 | 200 |");
        assert!(parse_kernels_readme(&bad_readme).is_err());
    }

    fn make_fixture(suffix: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ferrisma-xtask-unsafe-kernels-{}-{suffix}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let write = |rel: &str, content: &str| {
            let p = dir.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, content).unwrap();
        };
        write(
            ROOT_MANIFEST,
            "[package]\nname = \"ferrisma\"\n[lints.rust]\nunsafe_code = \"forbid\"\n",
        );
        write(ENGINE_LIB, "#![forbid(unsafe_code)]\npub fn ok() {}\n");
        write(
            "crates/ferrisma-kernels/src/lanes.rs",
            "fn a() { unsafe { } unsafe { } }\n",
        );
        write(
            "crates/ferrisma-kernels/src/dispatch.rs",
            "fn b() { unsafe { } }\n",
        );
        write("crates/ferrisma-kernels/src/lib.rs", "pub fn ok() {}\n");
        write(
            KERNELS_README,
            "## `unsafe` budget\n\n| Date | `unsafe {` blocks | Change |\n| --- | ---: | --- |\n| 2026-12-11 | 3 | init |\n\nCurrent breakdown: 3 blocks (2 in `src/lanes.rs`, 1 in `src/dispatch.rs`).\n",
        );
        write(
            UNSAFE_REVIEW,
            "| `ferrisma-kernels` | deny | 3 blocks (2 in `src/lanes.rs`, 1 in `src/dispatch.rs`) | safe |\n",
        );
        dir
    }

    #[test]
    fn fixture_passes_when_in_sync_and_catches_drift() {
        let dir = make_fixture("pass-and-drift");
        let (live, errs) = problems(&dir).unwrap();
        assert_eq!(
            live,
            RecordedKernelCounts {
                total: 3,
                lanes: 2,
                dispatch: 1,
            }
        );
        assert!(errs.is_empty(), "{errs:?}");

        // Drift in live kernel source fails both docs.
        fs::write(
            dir.join("crates/ferrisma-kernels/src/lanes.rs"),
            "fn a() { unsafe { } unsafe { } unsafe { } }\n",
        )
        .unwrap();
        let (_, errs) = problems(&dir).unwrap();
        assert_eq!(errs.len(), 2, "{errs:?}");
        assert!(errs.iter().any(|e| e.contains(KERNELS_README)));
        assert!(errs.iter().any(|e| e.contains(UNSAFE_REVIEW)));

        // Disallowed file and missing `#![forbid(unsafe_code)]` are caught.
        fs::write(
            dir.join("crates/ferrisma-kernels/src/body.rs"),
            "fn bad() { unsafe { } }\n",
        )
        .unwrap();
        fs::write(dir.join(ENGINE_LIB), "pub fn no_forbid() {}\n").unwrap();
        let (_, errs) = problems(&dir).unwrap();
        assert!(errs.iter().any(|e| e.contains("src/body.rs")));
        assert!(errs.iter().any(|e| e.contains(ENGINE_LIB)));

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_repository_matches_its_recorded_unsafe_counts() {
        check(&crate::root()).unwrap();
    }
}
