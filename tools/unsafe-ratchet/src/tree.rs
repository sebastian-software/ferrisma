//! The files of a crate, found the way the compiler finds them.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

use crate::measure::{Child, Measured, measure};

/// A file of the crate: its path below `src`, the directory its `mod name;`
/// declarations are looked up in, and whether only test builds compile it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    path: PathBuf,
    module_dir: PathBuf,
    test_only: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tree {
    /// The measured files, by their path below `src` (with `/`).
    pub modules: BTreeMap<String, Measured>,
    /// The files only test builds compile.
    pub test_files: BTreeSet<String>,
}

fn normal(path: &Path) -> Result<PathBuf, String> {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => out.push(name),
            Component::CurDir => {}
            Component::ParentDir if out.pop() => {}
            _ => return Err(format!("{}: leaves the source directory", path.display())),
        }
    }
    Ok(out)
}

fn key(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// The file a child declaration of `parent` names.
fn resolve(src: &Path, parent: &Entry, child: &Child) -> Result<Entry, String> {
    let file_dir = parent.path.parent().unwrap_or(Path::new(""));
    match child {
        Child::Include { path, test_only } => {
            let path = normal(&file_dir.join(path))?;
            Ok(Entry {
                module_dir: path.parent().unwrap_or(Path::new("")).to_path_buf(),
                path,
                test_only: parent.test_only || *test_only,
            })
        }
        Child::Module {
            path: Some(path),
            test_only,
            ..
        } => {
            let path = normal(&file_dir.join(path))?;
            Ok(Entry {
                module_dir: path.parent().unwrap_or(Path::new("")).to_path_buf(),
                path,
                test_only: parent.test_only || *test_only,
            })
        }
        Child::Module {
            name,
            path: None,
            parents,
            beside_file,
            test_only,
        } => {
            let start = if *beside_file {
                file_dir
            } else {
                &parent.module_dir
            };
            let dir = normal(
                &parents
                    .iter()
                    .fold(start.to_path_buf(), |dir, p| dir.join(p)),
            )?;
            let flat = dir.join(format!("{name}.rs"));
            let nested = dir.join(name).join("mod.rs");
            let path = match (src.join(&flat).is_file(), src.join(&nested).is_file()) {
                (true, false) => flat,
                (false, true) => nested,
                (false, false) => {
                    return Err(format!(
                        "{}: no file for `mod {name};`",
                        parent.path.display()
                    ));
                }
                (true, true) => {
                    return Err(format!(
                        "{}: two files for `mod {name};`",
                        parent.path.display()
                    ));
                }
            };
            Ok(Entry {
                path,
                module_dir: dir.join(name),
                test_only: parent.test_only || *test_only,
            })
        }
    }
}

fn rust_files(dir: &Path, below: &Path, found: &mut BTreeSet<String>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = entry.path();
        let name = below.join(entry.file_name());
        if path.is_dir() {
            rust_files(&path, &name, found)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.insert(key(&name));
        }
    }
    Ok(())
}

/// Measures the crate whose root file is `src/root`: every file its module
/// tree reaches through `mod` and `include!`. A `.rs` file below `src` that
/// the tree does not reach is an error, so no file escapes the measurement.
pub fn measure_tree(src: &Path, root: &str, test_features: &[&str]) -> Result<Tree, String> {
    let mut tree = Tree::default();
    let mut seen = BTreeSet::new();
    let mut level = vec![Entry {
        path: PathBuf::from(root),
        module_dir: PathBuf::new(),
        test_only: false,
    }];
    seen.insert(key(&level[0].path));
    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    while !level.is_empty() {
        let next = AtomicUsize::new(0);
        let results: Vec<(usize, Result<Measured, String>)> = thread::scope(|scope| {
            let handles: Vec<_> = (0..workers.min(level.len()))
                .map(|_| {
                    scope.spawn(|| {
                        let mut done = Vec::new();
                        loop {
                            let index = next.fetch_add(1, Ordering::Relaxed);
                            let Some(entry) = level.get(index) else {
                                return done;
                            };
                            let result = fs::read_to_string(src.join(&entry.path))
                                .map_err(|e| e.to_string())
                                .and_then(|text| measure(&text, entry.test_only, test_features))
                                .map_err(|e| format!("{}: {e}", key(&entry.path)));
                            done.push((index, result));
                        }
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|handle| handle.join().expect("a measuring thread panicked"))
                .collect()
        });
        let mut children = Vec::new();
        let mut measured: Vec<_> = results.into_iter().collect();
        measured.sort_by_key(|(index, _)| *index);
        for (index, result) in measured {
            let entry = &level[index];
            let result = result?;
            for child in &result.children {
                let child = resolve(src, entry, child)?;
                if !seen.insert(key(&child.path)) {
                    return Err(format!(
                        "{}: part of the crate more than once",
                        key(&child.path)
                    ));
                }
                children.push(child);
            }
            if entry.test_only {
                tree.test_files.insert(key(&entry.path));
            } else {
                tree.modules.insert(key(&entry.path), result);
            }
        }
        level = children;
    }
    let mut files = BTreeSet::new();
    rust_files(src, Path::new(""), &mut files)?;
    if let Some(orphan) = files.difference(&seen).next() {
        return Err(format!(
            "{orphan}: not reached from {root} through `mod` or `include!`, so it is not measured"
        ));
    }
    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A source directory with the given files; removed when dropped.
    struct Fixture(PathBuf);

    impl Fixture {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "ferrisma-unsafe-ratchet-tree-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            for (path, text) in files {
                let path = dir.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
            Self(dir)
        }

        fn measure(&self) -> Result<Tree, String> {
            measure_tree(&self.0, "lib.rs", &["bridges"])
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const UNSAFE_FN: &str = "unsafe fn f(p: *mut u8) {\n    *p = 1;\n}\n";

    #[test]
    fn modules_are_found_as_the_compiler_finds_them() {
        let fixture = Fixture::new(
            "found",
            &[
                (
                    "lib.rs",
                    "mod flat;\nmod nested;\n#[path = \"units/a/b.rs\"]\nmod a__b;\nmod inline {\n    mod inner;\n}\ninclude!(\"modules.rs\");\n#[cfg(test)]\nmod tests;\n#[cfg(feature = \"bridges\")]\nmod bridge;\n",
                ),
                (
                    "flat.rs",
                    "mod child;\n#[path = \"units/e\"]\nmod inline {\n    mod f;\n    mod g {\n        mod h;\n    }\n}\nfn f() {\n    g();\n}\n",
                ),
                // The path of an inline module starts at the directory of the file.
                ("units/e/f.rs", UNSAFE_FN),
                ("units/e/g/h.rs", UNSAFE_FN),
                ("flat/child.rs", UNSAFE_FN),
                ("nested/mod.rs", "mod child;\n"),
                ("nested/child.rs", UNSAFE_FN),
                // A file loaded by path looks for its modules next to itself.
                ("units/a/b.rs", "mod c;\n"),
                ("units/a/c.rs", UNSAFE_FN),
                ("inline/inner.rs", UNSAFE_FN),
                ("modules.rs", "#[path = \"units/d.rs\"]\nmod d;\n"),
                ("units/d.rs", UNSAFE_FN),
                ("tests.rs", "mod helper;\nunsafe fn t() {\n    g();\n}\n"),
                ("tests/helper.rs", UNSAFE_FN),
                ("bridge.rs", "include!(\"bridge-body.rs\");\n"),
                ("bridge-body.rs", UNSAFE_FN),
            ],
        );
        let tree = fixture.measure().unwrap();
        let modules: Vec<(&str, usize)> = tree
            .modules
            .iter()
            .map(|(path, module)| (path.as_str(), module.regions.len()))
            .collect();
        assert_eq!(
            modules,
            [
                ("flat.rs", 0),
                ("flat/child.rs", 1),
                ("inline/inner.rs", 1),
                ("lib.rs", 0),
                ("modules.rs", 0),
                ("nested/child.rs", 1),
                ("nested/mod.rs", 0),
                ("units/a/b.rs", 0),
                ("units/a/c.rs", 1),
                ("units/d.rs", 1),
                ("units/e/f.rs", 1),
                ("units/e/g/h.rs", 1),
            ]
        );
        assert_eq!(tree.modules["flat.rs"].safe_lines, 1);
        // What only test builds compile is listed and not measured.
        assert_eq!(
            tree.test_files.iter().collect::<Vec<_>>(),
            ["bridge-body.rs", "bridge.rs", "tests.rs", "tests/helper.rs"]
        );
    }

    #[test]
    fn a_file_outside_the_module_tree_is_an_error() {
        let fixture = Fixture::new(
            "orphan",
            &[
                ("lib.rs", "mod a;\n"),
                ("a.rs", ""),
                ("left/over.rs", UNSAFE_FN),
            ],
        );
        let error = fixture.measure().unwrap_err();
        assert!(error.starts_with("left/over.rs: not reached"), "{error}");
    }

    #[test]
    fn a_tree_that_does_not_resolve_is_an_error() {
        for (name, files, message) in [
            (
                "missing",
                &[("lib.rs", "mod a;\n")][..],
                "no file for `mod a;`",
            ),
            (
                "double",
                &[("lib.rs", "mod a;\n"), ("a.rs", ""), ("a/mod.rs", "")][..],
                "two files for `mod a;`",
            ),
            (
                "twice",
                &[
                    ("lib.rs", "mod a;\n#[path = \"a.rs\"]\nmod b;\n"),
                    ("a.rs", ""),
                ][..],
                "a.rs: part of the crate more than once",
            ),
            (
                "outside",
                &[("lib.rs", "#[path = \"../a.rs\"]\nmod a;\n")][..],
                "leaves the source directory",
            ),
            (
                "syntax",
                &[("lib.rs", "mod a;\n"), ("a.rs", "fn f( {\n")][..],
                "a.rs: line 1",
            ),
        ] {
            let error = Fixture::new(name, files).measure().unwrap_err();
            assert!(error.contains(message), "{name}: {error}");
        }
    }
}
