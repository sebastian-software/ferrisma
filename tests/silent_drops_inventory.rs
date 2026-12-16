//! Guards `docs/silent-drops-audit-2026-11-15.md` (the ADR-0042 inventory)
//! against drift: every active `module::fn` test citation must resolve to a
//! real `#[test]` function at that module path in the workspace, and the
//! summary class counts must match the inventory tables.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

#[derive(Debug, Clone, PartialEq, Eq)]
struct TestEntry {
    rel_path: String,
    file_mods: Vec<String>,
    inline_mods: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Ident(String),
    Hash,
    Bang,
    Colon,
    Comma,
    LBracket,
    RBracket,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Semi,
    Other,
}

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

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn skip_quoted_string(bytes: &[u8], mut i: usize) -> usize {
    // Assumes `bytes[i] == b'"'`.
    i += 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
        } else if bytes[i] == b'"' {
            return i + 1;
        } else {
            i += 1;
        }
    }
    bytes.len()
}

fn try_skip_raw_string(bytes: &[u8], i: usize) -> Option<usize> {
    let mut j = i;
    if matches!(bytes.get(j), Some(b'b' | b'c')) {
        j += 1;
    }
    if bytes.get(j) != Some(&b'r') {
        return None;
    }
    j += 1;
    let mut hashes = 0_usize;
    while bytes.get(j) == Some(&b'#') {
        hashes += 1;
        j += 1;
    }
    if bytes.get(j) != Some(&b'"') {
        return None;
    }
    j += 1;
    while j < bytes.len() {
        if bytes[j] == b'"'
            && j + 1 + hashes <= bytes.len()
            && bytes[j + 1..j + 1 + hashes].iter().all(|&b| b == b'#')
        {
            return Some(j + 1 + hashes);
        }
        j += 1;
    }
    Some(bytes.len())
}

fn try_skip_char_literal(bytes: &[u8], i: usize) -> Option<usize> {
    let start = if bytes.get(i) == Some(&b'b') && bytes.get(i + 1) == Some(&b'\'') {
        i + 1
    } else if bytes.get(i) == Some(&b'\'') {
        i
    } else {
        return None;
    };
    let mut j = start + 1;
    if j >= bytes.len() {
        return None;
    }
    if bytes[j] == b'\\' {
        j += 2;
        while j < bytes.len() && bytes[j] != b'\'' && bytes[j] != b'\n' {
            j += 1;
        }
        return (bytes.get(j) == Some(&b'\'')).then_some(j + 1);
    }
    // Single-character literal `'x'` (distinguished from lifetime `'a`).
    let ch = std::str::from_utf8(&bytes[j..]).ok()?.chars().next()?;
    let after = j + ch.len_utf8();
    (bytes.get(after) == Some(&b'\'')).then_some(after + 1)
}

fn tokenize_rust(source: &str) -> Vec<Token> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
        } else if bytes.get(i..i + 2) == Some(b"//") {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if bytes.get(i..i + 2) == Some(b"/*") {
            let mut depth = 1_usize;
            i += 2;
            while i + 1 < bytes.len() && depth > 0 {
                if &bytes[i..i + 2] == b"/*" {
                    depth += 1;
                    i += 2;
                } else if &bytes[i..i + 2] == b"*/" {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
        } else if let Some(next) = try_skip_raw_string(bytes, i) {
            i = next;
        } else if bytes[i] == b'"' {
            i = skip_quoted_string(bytes, i);
        } else if matches!(bytes[i], b'b' | b'c') && bytes.get(i + 1) == Some(&b'"') {
            i = skip_quoted_string(bytes, i + 1);
        } else if let Some(next) = try_skip_char_literal(bytes, i) {
            i = next;
        } else if is_ident_start(bytes[i]) {
            let start = i;
            i += 1;
            while i < bytes.len() && is_ident_continue(bytes[i]) {
                i += 1;
            }
            tokens.push(Token::Ident(source[start..i].to_string()));
        } else {
            let tok = match bytes[i] {
                b'#' => Token::Hash,
                b'!' => Token::Bang,
                b':' => Token::Colon,
                b',' => Token::Comma,
                b'[' => Token::LBracket,
                b']' => Token::RBracket,
                b'(' => Token::LParen,
                b')' => Token::RParen,
                b'{' => Token::LBrace,
                b'}' => Token::RBrace,
                b';' => Token::Semi,
                _ => Token::Other,
            };
            tokens.push(tok);
            i += 1;
        }
    }
    tokens
}

fn is_test_attr_path(tokens: &[Token]) -> bool {
    // Matches `test` or `a::b::test` (with optional leading `::`), with no args.
    let mut i = 0;
    if tokens.get(0..2) == Some(&[Token::Colon, Token::Colon]) {
        i = 2;
    }
    let mut last_ident: Option<&str> = None;
    while i < tokens.len() {
        let Some(Token::Ident(seg)) = tokens.get(i) else {
            return false;
        };
        last_ident = Some(seg.as_str());
        i += 1;
        if i == tokens.len() {
            break;
        }
        if tokens.get(i..i + 2) != Some(&[Token::Colon, Token::Colon]) {
            return false;
        }
        i += 2;
        if i == tokens.len() {
            return false;
        }
    }
    last_ident == Some("test")
}

fn attr_is_test(attr_tokens: &[Token]) -> bool {
    if is_test_attr_path(attr_tokens) {
        return true;
    }
    // Structurally match `cfg_attr(<predicate>, <attr1>, <attr2>, ...)`:
    // recursively inspect only the top-level attribute items after the first comma.
    if !matches!(attr_tokens.first(), Some(Token::Ident(kw)) if kw == "cfg_attr")
        || attr_tokens.get(1) != Some(&Token::LParen)
        || attr_tokens.last() != Some(&Token::RParen)
    {
        return false;
    }
    let inner = &attr_tokens[2..attr_tokens.len() - 1];
    let mut depth = 0_usize;
    let mut start = 0_usize;
    let mut item_idx = 0_usize;
    for (idx, tok) in inner.iter().enumerate() {
        match tok {
            Token::LParen | Token::LBracket | Token::LBrace => depth += 1,
            Token::RParen | Token::RBracket | Token::RBrace => depth = depth.saturating_sub(1),
            Token::Comma if depth == 0 => {
                if item_idx >= 1 && attr_is_test(&inner[start..idx]) {
                    return true;
                }
                start = idx + 1;
                item_idx += 1;
            }
            _ => {}
        }
    }
    item_idx >= 1 && start < inner.len() && attr_is_test(&inner[start..])
}

fn skip_balanced(tokens: &[Token], open_idx: usize, open: &Token, close: &Token) -> usize {
    let mut depth = 1_usize;
    let mut i = open_idx + 1;
    while i < tokens.len() && depth > 0 {
        if &tokens[i] == open {
            depth += 1;
        } else if &tokens[i] == close {
            depth -= 1;
        }
        i += 1;
    }
    i
}

/// Extract all `#[test]` functions and their enclosing inline `mod` stack from a
/// Rust source file, ignoring comments, string literals, and non-test helpers.
fn extract_test_fns(source: &str) -> Vec<(Vec<String>, String)> {
    let tokens = tokenize_rust(source);
    let mut out = Vec::new();
    let mut brace_depth = 0_usize;
    let mut mod_stack: Vec<(usize, String)> = Vec::new();
    let mut pending_test_attr = false;
    let mut i = 0;

    while i < tokens.len() {
        match &tokens[i] {
            Token::Hash if tokens.get(i + 1) == Some(&Token::LBracket) => {
                let end = skip_balanced(&tokens, i + 1, &Token::LBracket, &Token::RBracket);
                if attr_is_test(&tokens[i + 2..end.saturating_sub(1)]) {
                    pending_test_attr = true;
                }
                i = end;
            }
            Token::Ident(kw) if kw == "macro_rules" && tokens.get(i + 1) == Some(&Token::Bang) => {
                pending_test_attr = false;
                let body_idx = i + 3;
                match tokens.get(body_idx) {
                    Some(Token::LBrace) => {
                        i = skip_balanced(&tokens, body_idx, &Token::LBrace, &Token::RBrace);
                    }
                    Some(Token::LParen) => {
                        i = skip_balanced(&tokens, body_idx, &Token::LParen, &Token::RParen);
                    }
                    Some(Token::LBracket) => {
                        i = skip_balanced(&tokens, body_idx, &Token::LBracket, &Token::RBracket);
                    }
                    _ => i += 2,
                }
            }
            Token::Ident(kw) if kw == "mod" => {
                pending_test_attr = false;
                if let Some(Token::Ident(name)) = tokens.get(i + 1)
                    && tokens.get(i + 2) == Some(&Token::LBrace)
                {
                    brace_depth += 1;
                    mod_stack.push((brace_depth, name.clone()));
                    i += 3;
                    continue;
                }
                i += 1;
            }
            Token::Ident(kw) if kw == "fn" => {
                if pending_test_attr {
                    if let Some(Token::Ident(name)) = tokens.get(i + 1) {
                        let mods = mod_stack.iter().map(|(_, m)| m.clone()).collect();
                        out.push((mods, name.clone()));
                    }
                    pending_test_attr = false;
                }
                i += 1;
            }
            Token::Ident(kw)
                if matches!(kw.as_str(), "pub" | "async" | "unsafe" | "const" | "extern") =>
            {
                if kw == "pub" && tokens.get(i + 1) == Some(&Token::LParen) {
                    i = skip_balanced(&tokens, i + 1, &Token::LParen, &Token::RParen);
                } else {
                    i += 1;
                }
            }
            Token::LBrace => {
                pending_test_attr = false;
                brace_depth += 1;
                i += 1;
            }
            Token::RBrace => {
                pending_test_attr = false;
                brace_depth = brace_depth.saturating_sub(1);
                while mod_stack.last().is_some_and(|(d, _)| *d > brace_depth) {
                    mod_stack.pop();
                }
                i += 1;
            }
            Token::Semi => {
                pending_test_attr = false;
                i += 1;
            }
            _ => {
                if matches!(
                    &tokens[i],
                    Token::Ident(kw)
                        if matches!(kw.as_str(), "struct" | "enum" | "impl" | "trait" | "static" | "type" | "use")
                ) {
                    pending_test_attr = false;
                }
                i += 1;
            }
        }
    }

    out
}

fn file_module_segments(rel_path: &str) -> Vec<String> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    let mut segs = Vec::new();
    let rest = if parts.first() == Some(&"crates") && parts.len() >= 3 {
        segs.push(parts[1].replace('-', "_"));
        if matches!(parts.get(2), Some(&"src" | &"tests")) {
            &parts[3..]
        } else {
            &parts[2..]
        }
    } else if matches!(parts.first(), Some(&"src" | &"tests")) {
        &parts[1..]
    } else {
        &parts[..]
    };

    for (idx, part) in rest.iter().enumerate() {
        let is_last = idx + 1 == rest.len();
        let stem = if is_last {
            part.strip_suffix(".rs").unwrap_or(part)
        } else {
            part
        };
        if is_last && matches!(stem, "lib" | "mod" | "main") {
            continue;
        }
        segs.push(stem.replace('-', "_"));
    }
    segs
}

fn build_test_index(root: &Path) -> BTreeMap<String, Vec<TestEntry>> {
    let mut files = Vec::new();
    for dir in ["src", "tests", "crates"] {
        collect_rs_files(&root.join(dir), &mut files);
    }
    let mut index: BTreeMap<String, Vec<TestEntry>> = BTreeMap::new();
    for file in files {
        let Ok(source) = fs::read_to_string(&file) else {
            continue;
        };
        let rel_path = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let file_mods = file_module_segments(&rel_path);
        for (inline_mods, name) in extract_test_fns(&source) {
            index.entry(name).or_default().push(TestEntry {
                rel_path: rel_path.clone(),
                file_mods: file_mods.clone(),
                inline_mods,
            });
        }
    }
    index
}

fn entry_matches_prefix(prefix: &str, entry: &TestEntry) -> bool {
    let wanted: Vec<&str> = prefix.split("::").collect();
    if wanted.is_empty() {
        return false;
    }

    if Path::new(wanted[0])
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
    {
        if entry.rel_path != wanted[0] {
            return false;
        }
        let wanted_mods = &wanted[1..];
        let actual: Vec<&str> = entry.inline_mods.iter().map(String::as_str).collect();
        if actual == wanted_mods {
            return true;
        }
        return wanted_mods.is_empty() && actual == ["tests"];
    }

    let mut full: Vec<&str> = entry.file_mods.iter().map(String::as_str).collect();
    full.extend(entry.inline_mods.iter().map(String::as_str));

    if full.ends_with(&wanted) {
        return true;
    }
    // Allow omitting a conventional leaf `mod tests` (e.g., `ferrisma_avif_write::fn_name`
    // for a `#[test]` inside `crates/ferrisma-avif-write/src/lib.rs`'s `mod tests`).
    if entry.inline_mods.last().map(String::as_str) == Some("tests")
        && wanted.last() != Some(&"tests")
    {
        let without_leaf_tests = &full[..full.len() - 1];
        if without_leaf_tests.ends_with(&wanted) {
            return true;
        }
    }
    false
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

struct AuditChecker<'a> {
    root: &'a Path,
    test_index: BTreeMap<String, Vec<TestEntry>>,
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
            match self.test_index.get(last) {
                None => self.missing.push(format!(
                    "line {lineno} ({row_id}): missing cited test `{token}`"
                )),
                Some(entries) => {
                    let matched = entries.iter().any(|e| entry_matches_prefix(prefix, e));
                    if !matched {
                        self.missing.push(format!(
                            "line {lineno} ({row_id}): `{token}` did not match any test path in {entries:?}"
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
            if !self.test_index.contains_key(token) {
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
        test_index: build_test_index(root),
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

#[test]
fn citation_parser_ignores_comments_strings_and_helpers_and_checks_full_module_paths() {
    let fixture = r##"
        // #[test]
        // fn commented_out_test() {}

        /* nested /* #[test] fn block_comment_test() {} */ still comment */

        const FAKE: &str = "#[test] fn string_literal_test() {}";
        const RAW_FAKE: &str = r#"#[test] fn raw_string_test() {}"#;

        fn helper_not_a_test() {}

        #[cfg_attr(test, cfg(test))]
        fn cfg_attr_non_test_helper() {}

        macro_rules! unused_test_macro {
            () => {
                #[test]
                fn macro_definition_only_test() {}
            };
        }

        #[cfg(test)]
        mod avif {
            fn inner_helper() {}

            #[test]
            #[ignore = "not needed"]
            fn deeper_input_keeps_its_depth_and_an_explicit_lower_depth_is_reported() {}
        }

        #[cfg_attr(feature = "avif-read", test)]
        pub fn gated_test() {}

        #[core::prelude::v1::test]
        fn qualified_test() {}
    "##;

    let extracted = extract_test_fns(fixture);
    assert_eq!(
        extracted,
        vec![
            (
                vec!["avif".to_string()],
                "deeper_input_keeps_its_depth_and_an_explicit_lower_depth_is_reported".to_string(),
            ),
            (vec![], "gated_test".to_string()),
            (vec![], "qualified_test".to_string()),
        ]
    );

    let entry = TestEntry {
        rel_path: "tests/discarded_report.rs".to_string(),
        file_mods: file_module_segments("tests/discarded_report.rs"),
        inline_mods: vec!["avif".to_string()],
    };
    assert!(entry_matches_prefix("discarded_report::avif", &entry));
    assert!(entry_matches_prefix(
        "tests/discarded_report.rs::avif",
        &entry
    ));
    // Nested module mismatch and substring prefixes must fail closed.
    assert!(!entry_matches_prefix(
        "discarded_report::nonexistent",
        &entry
    ));
    assert!(!entry_matches_prefix("report::avif", &entry));
    assert!(!entry_matches_prefix("discarded_report", &entry));
    assert!(!entry_matches_prefix(
        "tests/discarded_report.rs::other",
        &entry
    ));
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
