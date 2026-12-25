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

/// The copies by their module, unless a module has two: then nothing tells
/// which of them is gone.
fn by_module<'a>(copies: &[(&'a str, &'a ModuleItem)]) -> Option<Copies<'a>> {
    let found: Copies = copies.iter().copied().collect();
    (found.len() == copies.len()).then_some(found)
}

type Copies<'a> = BTreeMap<&'a str, &'a ModuleItem>;

/// The copies of `these` in modules where `those` has none.
fn missing<'a>(these: &Copies<'a>, those: &Copies<'a>) -> Copies<'a> {
    let mut these = these.clone();
    these.retain(|path, _| !those.contains_key(path));
    these
}

/// What the ratchet would hold of `before` if the identical copies that
/// `now` has merged had been merged already: the lines and regions of a copy
/// that is gone are taken from its module, and those of the one copy that
/// may have moved are given to its new module.
///
/// A function is merged when it has fewer copies than before, but at least
/// one, and at most one of them in a module that had none. It gets no credit
/// when the numbers of a copy are not its own: when a module has two copies,
/// or a copy shares a line with other code.
///
/// The error lists the functions that moved without a `SAFETY:` comment that
/// one of the copies had.
pub fn with_merges(before: &Tree, now: &Tree) -> Result<(Baseline, Merged), Vec<String>> {
    let mut expected = Baseline::of(before);
    let mut merged = Merged::default();
    let mut lost = Vec::new();
    let after = standing(now);
    for (key, copies) in standing(before) {
        let left = after.get(&key).map_or(&[][..], Vec::as_slice);
        if !key.0 || left.is_empty() || left.len() >= copies.len() {
            continue;
        }
        let (Some(copies), Some(left)) = (by_module(&copies), by_module(left)) else {
            continue;
        };
        let (gone, come) = (missing(&copies, &left), missing(&left, &copies));
        if come.len() > 1 || gone.values().chain(come.values()).any(|copy| !copy.apart) {
            continue;
        }
        merged.functions += 1;
        merged.copies += copies.len() - left.len();
        merged.moved += come.len();
        let undocumented = |copy: &ModuleItem| copy.documented.iter().filter(|d| !**d).count();
        for (path, copy) in gone {
            let counts = expected.modules.get_mut(path).unwrap();
            counts.regions -= copy.documented.len();
            counts.undocumented -= undocumented(copy);
            expected.safe_lines -= copy.safe_lines;
            expected.unsafe_lines -= copy.unsafe_lines;
        }
        for (path, copy) in come {
            // The text is the same, so the regions are as well.
            let had = |region: usize| copies.values().any(|old| old.documented[region]);
            if (0..copy.documented.len()).any(|region| had(region) && !copy.documented[region]) {
                lost.push(format!(
                    "{path}: `fn {}` has no `SAFETY:` comment where a copy of it had one",
                    copy.name
                ));
            }
            let counts = expected.modules.entry(path.to_string()).or_default();
            counts.regions += copy.documented.len();
            counts.undocumented += undocumented(copy);
            expected.safe_lines += copy.safe_lines;
            expected.unsafe_lines += copy.unsafe_lines;
        }
    }
    if lost.is_empty() {
        Ok((expected, merged))
    } else {
        Err(lost)
    }
}
