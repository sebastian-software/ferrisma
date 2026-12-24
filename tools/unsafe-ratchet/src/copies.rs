//! Identical copies of one function or table in several modules.
//!
//! The translation of a C header left a copy of its inline functions and
//! tables in every module that includes it. The ratchet counts what is left
//! of them and lets no new one in. It also knows which copies a change has
//! merged: the one that remains may add its `unsafe` regions to the module
//! that now has it (ADR 0059, section "What the ratchet holds").
use std::collections::BTreeMap;

use crate::{measure::ModuleItem, record::Baseline, tree::Tree};

/// The items of a tree by kind, name and text, each with the modules that
/// have it. A module that has an item twice is listed twice.
type Standing<'a> = BTreeMap<(bool, &'a str, &'a str), Vec<(&'a str, &'a ModuleItem)>>;

fn standing(tree: &Tree) -> Standing<'_> {
    let mut found = Standing::new();
    for (path, module) in &tree.modules {
        for item in &module.items {
            found
                .entry((item.function, item.name.as_str(), item.text.as_str()))
                .or_default()
                .push((path.as_str(), item));
        }
    }
    found
}

/// The number of copies beyond the first of every item that has one, by
/// `fn name` or `static name`.
pub fn surplus(tree: &Tree) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for ((function, name, _), copies) in standing(tree) {
        if copies.len() > 1 {
            let kind = if function { "fn" } else { "static" };
            *found.entry(format!("{kind} {name}")).or_default() += copies.len() - 1;
        }
    }
    found
}

/// The functions of which `now` has fewer identical copies than `before`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Merged {
    pub functions: usize,
    /// By how many copies there are fewer.
    pub copies: usize,
    /// The functions of which a copy is in a module that had none.
    pub moved: usize,
}

/// The copies of `these` in modules that `those` do not have one in.
fn missing<'a, 'b>(
    these: &'b [(&'a str, &'a ModuleItem)],
    those: &'b [(&'a str, &'a ModuleItem)],
) -> impl Iterator<Item = (&'a str, &'a ModuleItem)> + 'b {
    let mut left: Vec<&str> = those.iter().map(|(path, _)| *path).collect();
    these.iter().copied().filter(move |(path, _)| {
        match left.iter().position(|other| other == path) {
            Some(at) => {
                left.swap_remove(at);
                false
            }
            None => true,
        }
    })
}

/// What the ratchet would hold of `before` if the identical copies that
/// `now` has merged had been merged already: the lines and regions of a copy
/// that is gone are taken from its module, and those of the one copy that
/// may have moved are given to its new module. If one of the copies had a
/// `SAFETY:` comment, the one that moved needs it too.
///
/// A function is merged when it has fewer copies than before, but at least
/// one, and at most one of them in a module that had none.
pub fn with_merges(before: &Tree, now: &Tree) -> (Baseline, Merged) {
    let mut expected = Baseline::of(before);
    let mut merged = Merged::default();
    let after = standing(now);
    for (key, copies) in standing(before) {
        let left = after.get(&key).map_or(&[][..], Vec::as_slice);
        if !key.0 || left.is_empty() || left.len() >= copies.len() {
            continue;
        }
        let come: Vec<_> = missing(left, &copies).collect();
        if come.len() > 1 {
            continue;
        }
        merged.functions += 1;
        merged.copies += copies.len() - left.len();
        merged.moved += come.len();
        for (path, copy) in missing(&copies, left) {
            let counts = expected.modules.get_mut(path).unwrap();
            counts.regions -= copy.regions;
            counts.undocumented -= copy.undocumented;
            expected.safe_lines -= copy.safe_lines;
            expected.unsafe_lines -= copy.unsafe_lines;
        }
        let undocumented = copies.iter().map(|(_, c)| c.undocumented).min().unwrap();
        for (path, copy) in come {
            let counts = expected.modules.entry(path.to_string()).or_default();
            counts.regions += copy.regions;
            counts.undocumented += undocumented;
            expected.safe_lines += copy.safe_lines;
            expected.unsafe_lines += copy.unsafe_lines;
        }
    }
    (expected, merged)
}
