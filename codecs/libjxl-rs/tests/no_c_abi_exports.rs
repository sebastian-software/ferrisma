// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Regression checks for the Rust-only crate boundary (owner decision
//! 2026-11-08, issue #496; C ABI crate retired in issue #743): the
//! `ferrisma-libjxl` library exports zero unmangled C symbols, declares no
//! `abi-internals` feature, and emits neither `staticlib` nor `cdylib`.

use std::fs;
use std::path::{Path, PathBuf};

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("read source directory")
        .map(|entry| entry.expect("dir entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn published_library_contains_no_unmangled_c_abi_exports() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src_dir = manifest_dir.join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_dir, &mut files);
    assert!(!files.is_empty(), "expected Rust sources under src/");

    let mut violations = Vec::new();
    for file in files {
        let content = fs::read_to_string(&file).expect("read Rust source");
        for (idx, line) in content.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("no_mangle") || code.contains("export_name") {
                violations.push(format!(
                    "{}:{}: {}",
                    file.strip_prefix(manifest_dir).unwrap_or(&file).display(),
                    idx + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "ferrisma-libjxl must not export unmangled C ABI symbols (issue #496):\n{}",
        violations.join("\n")
    );
}

#[test]
fn published_library_manifest_emits_no_staticlib_or_cdylib() {
    let manifest = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .expect("read Cargo.toml");
    for line in manifest.lines() {
        let code = line.split('#').next().unwrap_or("");
        assert!(
            !code.contains("staticlib") && !code.contains("cdylib"),
            "ferrisma-libjxl Cargo.toml must not declare staticlib or cdylib (issue #496): {line}"
        );
        assert!(
            !code.contains("abi-internals"),
            "ferrisma-libjxl Cargo.toml must not declare abi-internals (issue #743): {line}"
        );
    }
}
