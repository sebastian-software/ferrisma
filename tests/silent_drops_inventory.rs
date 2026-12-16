//! Guards `docs/silent-drops-audit-2026-11-15.md` (the ADR-0042 inventory)
//! against drift: every active `module::fn` test citation must resolve to a
//! real function in the workspace, and the summary class counts must match the
//! inventory tables.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(name, "target" | "upstream" | "node_modules" | ".git") {
                continue;
            }
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Extract all `fn <ident>(` or `fn <ident><` names defined in a Rust file.
fn extract_fn_names(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let mut names = Vec::new();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if &bytes[i..i + 2] == b"fn"
            && (i == 0 || !is_ident_char(bytes[i - 1]))
            && bytes[i + 2].is_ascii_whitespace()
        {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let start = j;
            while j < bytes.len() && is_ident_char(bytes[j]) {
                j += 1;
            }
            if j > start {
                let mut k = j;
                while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                    k += 1;
                }
                if k < bytes.len() && matches!(bytes[k], b'(' | b'<') {
                    names.push(source[start..j].to_string());
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    names
}

fn build_fn_index(root: &Path) -> BTreeMap<String, Vec<String>> {
    let mut files = Vec::new();
    for dir in ["src", "tests", "crates"] {
        collect_rs_files(&root.join(dir), &mut files);
    }
    let mut index: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in files {
        let Ok(source) = fs::read_to_string(&file) else {
            continue;
        };
        let rel = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        for name in extract_fn_names(&source) {
            index.entry(name).or_default().push(rel.clone());
        }
    }
    index
}

/// Strip parenthetical clauses that explicitly record historical or removed
/// test names (e.g., `(until 2026-11-15 ...)`).
fn strip_historical_parentheticals(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    let chars: Vec<char> = cell.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '(' {
            let mut depth = 1_usize;
            let mut j = i + 1;
            while j < chars.len() && depth > 0 {
                match chars[j] {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                j += 1;
            }
            let group: String = chars[i..j].iter().collect();
            let lower = group.to_ascii_lowercase();
            let is_historical =
                lower.contains("until ") || lower.contains("removed") || lower.contains("former ");
            if !is_historical {
                out.push_str(&group);
            }
            i = j;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn backticked_tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('`') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('`') else {
            break;
        };
        tokens.push(&after[..end]);
        rest = &after[end + 1..];
    }
    tokens
}

fn module_matches_path(module: &str, rel_path: &str) -> bool {
    let normalized_path = rel_path.replace('-', "_");
    let module_stem = module.trim_end_matches(".rs");
    if normalized_path.contains(module_stem) {
        return true;
    }
    // `tests/foo.rs` or `codecs::jpeg`
    let slash_form = module_stem.replace("::", "/");
    normalized_path.contains(&slash_form)
}

struct AuditChecker<'a> {
    root: &'a Path,
    fn_index: BTreeMap<String, Vec<String>>,
    checked: usize,
    missing: Vec<String>,
}

impl AuditChecker<'_> {
    fn check_token(&mut self, section: &str, lineno: usize, row_id: &str, token: &str) {
        if token.contains(' ') || token.contains('{') || token.contains('…') {
            return;
        }
        if Path::new(token)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
        {
            self.checked += 1;
            if !self.root.join(token).is_file() {
                self.missing
                    .push(format!("line {lineno} ({row_id}): missing file `{token}`"));
            }
            return;
        }
        if token.contains("::") {
            let Some((prefix, last)) = token.rsplit_once("::") else {
                return;
            };
            if last == "*" || last == "tests" {
                return;
            }
            if token.starts_with(|c: char| c.is_ascii_uppercase())
                || last.starts_with(|c: char| c.is_ascii_uppercase())
            {
                return;
            }
            if prefix == "std::io" || prefix.starts_with("ProcessingError") {
                return;
            }
            self.checked += 1;
            match self.fn_index.get(last) {
                None => self.missing.push(format!(
                    "line {lineno} ({row_id}): missing cited test `{token}`"
                )),
                Some(paths) => {
                    let top_module = prefix.split("::").next().unwrap_or(prefix);
                    let matched = paths.iter().any(|p| module_matches_path(top_module, p));
                    if !matched {
                        self.missing.push(format!(
                            "line {lineno} ({row_id}): `{token}` found only in {paths:?}"
                        ));
                    }
                }
            }
        } else if section != "caught"
            && !token.contains('.')
            && !token.contains('/')
            && token
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            && token.matches('_').count() >= 2
            && !matches!(
                token,
                "entropy_rows" | "supported_matrix" | "pipeline_tests"
            )
        {
            self.checked += 1;
            if !self.fn_index.contains_key(token) {
                self.missing.push(format!(
                    "line {lineno} ({row_id}): missing bare test `{token}`"
                ));
            }
        }
    }
}

#[test]
fn cited_tests_in_silent_drops_audit_exist() {
    let root = Path::new(ROOT);
    let doc_path = root.join("docs/silent-drops-audit-2026-11-15.md");
    let doc = fs::read_to_string(&doc_path).expect("read silent-drops audit");
    let mut checker = AuditChecker {
        root,
        fn_index: build_fn_index(root),
        checked: 0,
        missing: Vec::new(),
    };

    let mut section = "";

    for (idx, line) in doc.lines().enumerate() {
        let lineno = idx + 1;
        if line.starts_with("## Inputs") {
            section = "inputs";
            continue;
        } else if line.starts_with("## Outputs") {
            section = "outputs";
            continue;
        } else if line.starts_with("## Pipeline") {
            section = "pipeline";
            continue;
        } else if line.starts_with("## Options") {
            section = "options";
            continue;
        } else if line.starts_with("## Caught errors") {
            section = "caught";
            continue;
        } else if line.starts_with("## Update") || line.starts_with("## Part ") {
            section = "";
            continue;
        }

        if section.is_empty() || !line.starts_with('|') {
            continue;
        }
        let cols: Vec<&str> = line.split('|').map(str::trim).collect();
        if cols.len() < 5 {
            continue;
        }
        let row_id = cols[1];
        if row_id == "#" || row_id == "Hit" || row_id.starts_with("---") {
            continue;
        }
        let class_col = cols[cols.len() - 2];
        if class_col == "removed" {
            continue;
        }
        let test_col = cols[cols.len() - 3];
        let active = strip_historical_parentheticals(test_col);

        for token in backticked_tokens(&active) {
            checker.check_token(section, lineno, row_id, token);
        }
    }

    assert!(
        checker.checked >= 60,
        "expected at least 60 cited tests in silent-drops audit, parsed only {}",
        checker.checked
    );
    assert!(
        checker.missing.is_empty(),
        "stale test citations in docs/silent-drops-audit-2026-11-15.md:\n{}",
        checker.missing.join("\n")
    );
}

fn parse_final_count(cell: &str) -> usize {
    cell.rsplit('→')
        .next()
        .expect("non-empty count cell")
        .trim()
        .parse::<usize>()
        .unwrap_or_else(|err| panic!("invalid count cell `{cell}`: {err}"))
}

#[test]
fn summary_class_counts_match_audit_tables() {
    let root = Path::new(ROOT);
    let doc = fs::read_to_string(root.join("docs/silent-drops-audit-2026-11-15.md"))
        .expect("read silent-drops audit");

    // 1. Parse the summary table near the top of the document.
    let mut summary: BTreeMap<String, [usize; 5]> = BTreeMap::new();
    let mut in_summary = false;
    for line in doc.lines() {
        if line.starts_with("| Class | Items |") {
            in_summary = true;
            continue;
        }
        if in_summary {
            if !line.starts_with('|') {
                break;
            }
            let cols: Vec<&str> = line.split('|').map(str::trim).collect();
            if cols.len() < 7 || cols[1].starts_with("---") {
                continue;
            }
            let class = cols[1].to_string();
            let counts = [
                parse_final_count(cols[2]),
                parse_final_count(cols[3]),
                parse_final_count(cols[4]),
                parse_final_count(cols[5]),
                parse_final_count(cols[6]),
            ];
            summary.insert(class, counts);
        }
    }
    assert_eq!(
        summary.len(),
        6,
        "expected 6 summary rows (A, B, C, D, resolved by decision, resolved by removal)"
    );

    // 2. Recount every row in the four inventory sections.
    let mut section_idx: Option<usize> = None;
    let mut actual: BTreeMap<String, [usize; 5]> = BTreeMap::new();
    let mut seen_ids = BTreeSet::new();
    for line in doc.lines() {
        if line.starts_with("## Inputs") {
            section_idx = Some(1);
            continue;
        } else if line.starts_with("## Outputs") {
            section_idx = Some(2);
            continue;
        } else if line.starts_with("## Pipeline") {
            section_idx = Some(3);
            continue;
        } else if line.starts_with("## Options") {
            section_idx = Some(4);
            continue;
        } else if line.starts_with("## Caught errors") {
            section_idx = None;
            continue;
        }

        let Some(sec) = section_idx else {
            continue;
        };
        if !line.starts_with('|') {
            continue;
        }
        let cols: Vec<&str> = line.split('|').map(str::trim).collect();
        if cols.len() < 7 {
            continue;
        }
        let row_id = cols[1];
        if row_id == "#" || row_id.starts_with("---") {
            continue;
        }
        assert!(
            seen_ids.insert(row_id.to_string()),
            "duplicate audit row id `{row_id}`"
        );
        let raw_class = cols[cols.len() - 2];
        if raw_class.starts_with("outside ") {
            continue;
        }
        let key = match raw_class {
            "A" | "B" | "C" | "D" => raw_class.to_string(),
            "resolved" => "resolved by decision".to_string(),
            "removed" => "resolved by removal".to_string(),
            other => panic!("unexpected class `{other}` on row `{row_id}`"),
        };
        let entry = actual.entry(key).or_insert([0; 5]);
        entry[0] += 1;
        entry[sec] += 1;
    }

    assert_eq!(
        summary, actual,
        "summary class counts in docs/silent-drops-audit-2026-11-15.md must match the tables"
    );
}
