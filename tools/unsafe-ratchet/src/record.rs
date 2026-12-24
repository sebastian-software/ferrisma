//! What is committed of a measurement: the baseline the ratchet compares
//! with, and `UNSAFE.md`.
use std::{collections::BTreeMap, fmt::Write};

use crate::{
    copies::surplus,
    measure::{Kind, Region},
    tree::Tree,
};

/// What the ratchet holds of one module.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub regions: usize,
    /// Regions without a `SAFETY:` comment.
    pub undocumented: usize,
    /// The module is under `#![forbid(unsafe_code)]`.
    pub forbids: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Baseline {
    pub safe_lines: usize,
    pub unsafe_lines: usize,
    pub modules: BTreeMap<String, Counts>,
    /// The identical copies beyond the first, by `fn name` or `static name`.
    /// `None`: recorded before the ratchet counted them.
    pub copies: Option<BTreeMap<String, usize>>,
}

/// `1234567` as `1,234,567`.
pub fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

impl Baseline {
    pub fn of(tree: &Tree) -> Self {
        let mut baseline = Self {
            copies: Some(surplus(tree)),
            ..Self::default()
        };
        for (path, module) in &tree.modules {
            baseline.safe_lines += module.safe_lines;
            baseline.unsafe_lines += module.unsafe_lines;
            baseline.modules.insert(
                path.clone(),
                Counts {
                    regions: module.regions.len(),
                    undocumented: module.regions.iter().filter(|r| r.safety.is_none()).count(),
                    forbids: module.forbids_unsafe,
                },
            );
        }
        baseline
    }

    pub fn lines(&self) -> usize {
        self.safe_lines + self.unsafe_lines
    }

    pub fn regions(&self) -> usize {
        self.modules.values().map(|m| m.regions).sum()
    }

    pub fn undocumented(&self) -> usize {
        self.modules.values().map(|m| m.undocumented).sum()
    }

    pub fn surplus(&self) -> usize {
        self.copies.iter().flat_map(BTreeMap::values).sum()
    }

    /// The safe share in percent, rounded down to two decimals. A crate
    /// without function bodies is safe.
    pub fn share(&self) -> String {
        let hundredths = match self.lines() {
            0 => 10_000,
            lines => self.safe_lines as u128 * 10_000 / lines as u128,
        };
        format!("{}.{:02} %", hundredths / 100, hundredths % 100)
    }

    fn share_with_lines(&self) -> String {
        format!(
            "{} ({} of {} function-body lines)",
            self.share(),
            grouped(self.safe_lines),
            grouped(self.lines())
        )
    }

    /// The safe share is lower than `other`'s, compared exactly.
    fn share_below(&self, other: &Self) -> bool {
        let fraction = |b: &Self| match b.lines() {
            0 => (1, 1),
            lines => (b.safe_lines as u128, lines as u128),
        };
        let ((safe, lines), (other_safe, other_lines)) = (fraction(self), fraction(other));
        safe * other_lines < other_safe * lines
    }

    /// The text of the baseline file under its `header` of `#` lines.
    pub fn render(&self, header: &str) -> String {
        let mut out = String::from(header);
        writeln!(out, "lines {} {}", self.safe_lines, self.unsafe_lines).unwrap();
        for (path, counts) in &self.modules {
            write!(
                out,
                "module {path} {} {}",
                counts.regions, counts.undocumented
            )
            .unwrap();
            out.push_str(if counts.forbids { " forbid\n" } else { "\n" });
        }
        if let Some(copies) = &self.copies {
            writeln!(out, "copies {}", self.surplus()).unwrap();
            for (item, count) in copies {
                writeln!(out, "copy {item} {count}").unwrap();
            }
        }
        out
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut baseline = Self::default();
        let mut lines = false;
        let mut total = None;
        let mut copies = BTreeMap::new();
        for (number, line) in text.lines().enumerate() {
            let error = |what: &str| format!("line {}: {what}", number + 1);
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split_whitespace().collect();
            let count = |field: &str| {
                field
                    .parse::<usize>()
                    .map_err(|_| error(&format!("`{field}` is not a count")))
            };
            match fields.as_slice() {
                ["lines", safe, unsafe_] if !lines => {
                    baseline.safe_lines = count(safe)?;
                    baseline.unsafe_lines = count(unsafe_)?;
                    lines = true;
                }
                ["module", path, regions, undocumented, rest @ ..]
                    if matches!(rest, [] | ["forbid"]) =>
                {
                    let counts = Counts {
                        regions: count(regions)?,
                        undocumented: count(undocumented)?,
                        forbids: !rest.is_empty(),
                    };
                    if counts.undocumented > counts.regions {
                        return Err(error("more regions without a comment than regions"));
                    }
                    if baseline.modules.insert(path.to_string(), counts).is_some() {
                        return Err(error(&format!("{path} is listed twice")));
                    }
                }
                ["copies", number] if total.is_none() => total = Some(count(number)?),
                ["copy", kind @ ("fn" | "static"), name, number] => {
                    let item = format!("{kind} {name}");
                    if copies.insert(item, count(number)?).is_some() {
                        return Err(error(&format!("{kind} {name} is listed twice")));
                    }
                }
                _ => {
                    return Err(error(
                        "expected `lines` once, `copies` once, a `module` or a `copy` entry",
                    ));
                }
            }
        }
        if !lines {
            return Err("no `lines` entry".to_string());
        }
        if copies.values().sum::<usize>() != total.unwrap_or(0) {
            return Err("`copies` is not the sum of the `copy` entries".to_string());
        }
        baseline.copies = total.map(|_| copies);
        Ok(baseline)
    }

    /// What `now` has made worse than `self`: the things the ratchet of ADR
    /// 0059 holds. A module the record does not know starts at zero, and so
    /// does a function or table that had no identical copy.
    pub fn regressions(&self, now: &Self) -> Vec<String> {
        let mut found = Vec::new();
        if now.share_below(self) {
            found.push(format!(
                "the safe share fell from {} to {}",
                self.share_with_lines(),
                now.share_with_lines()
            ));
        }
        for (path, counts) in &now.modules {
            let recorded = self.modules.get(path).copied().unwrap_or_default();
            if counts.regions > recorded.regions {
                found.push(format!(
                    "{path}: {} `unsafe` regions, {} recorded",
                    counts.regions, recorded.regions
                ));
            }
            if counts.undocumented > recorded.undocumented {
                found.push(format!(
                    "{path}: {} regions without a `SAFETY:` comment, {} recorded",
                    counts.undocumented, recorded.undocumented
                ));
            }
            if recorded.forbids && !counts.forbids {
                found.push(format!("{path}: no longer under `#![forbid(unsafe_code)]`"));
            }
        }
        if let (Some(recorded), Some(copies)) = (&self.copies, &now.copies) {
            for (item, count) in copies {
                let before = recorded.get(item).copied().unwrap_or_default();
                if *count > before {
                    found.push(format!(
                        "`{item}`: {count} identical copies beyond the first, {before} recorded"
                    ));
                }
            }
        }
        found
    }

    /// How `now` differs from `self`, for a reader.
    pub fn differences(&self, now: &Self) -> Vec<String> {
        let mut found = Vec::new();
        if (self.safe_lines, self.unsafe_lines) != (now.safe_lines, now.unsafe_lines) {
            found.push(format!(
                "safe share: {} recorded, now {}",
                self.share_with_lines(),
                now.share_with_lines()
            ));
        }
        for (path, counts) in &now.modules {
            match self.modules.get(path) {
                None => found.push(format!("{path}: not recorded")),
                Some(recorded) if recorded != counts => found.push(format!(
                    "{path}: {} regions ({} without `SAFETY:`) recorded, now {} ({}){}",
                    recorded.regions,
                    recorded.undocumented,
                    counts.regions,
                    counts.undocumented,
                    match (recorded.forbids, counts.forbids) {
                        (false, true) => ", now under `#![forbid(unsafe_code)]`",
                        (true, false) => ", no longer under `#![forbid(unsafe_code)]`",
                        _ => "",
                    }
                )),
                Some(_) => {}
            }
        }
        for path in self.modules.keys() {
            if !now.modules.contains_key(path) {
                found.push(format!("{path}: recorded, but no longer a module"));
            }
        }
        if self.copies != now.copies {
            found.push(match self.copies {
                Some(_) => format!(
                    "identical copies beyond the first: {} recorded, now {}",
                    grouped(self.surplus()),
                    grouped(now.surplus())
                ),
                None => "identical copies: not recorded".to_string(),
            });
        }
        found
    }
}

/// Where a region comes from, as far as the tree tells. It is not a
/// reviewed reason: a reviewed region states its reason in its `SAFETY:`
/// comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    Foreign,
    Dispatch,
    Simd,
    Translated,
    Unclassified,
}

impl Category {
    pub const ALL: [Self; 5] = [
        Self::Foreign,
        Self::Dispatch,
        Self::Simd,
        Self::Translated,
        Self::Unclassified,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Foreign => "foreign call",
            Self::Dispatch => "CPU feature dispatch",
            Self::Simd => "SIMD kernel",
            Self::Translated => "translated C",
            Self::Unclassified => "unclassified",
        }
    }

    fn rule(self) -> &'static str {
        match self {
            Self::Foreign => {
                "A region in a handwritten module that names a function or static of an `extern` block, or a `libc::` item."
            }
            Self::Dispatch => {
                "A region in a translated RTCD unit (`libaom/**/*_rtcd.rs`) or in the CPU detection (`simd/aom_ports/`)."
            }
            Self::Simd => {
                "Any other region below `simd/`: the intrinsics kernels, which keep the raw-pointer signatures of the original. Not reviewed."
            }
            Self::Translated => {
                "Any other region below `libaom/`: the owned translation of the C sources, raw pointers and C calling conventions throughout. Not reviewed."
            }
            Self::Unclassified => {
                "A region in a handwritten module that names nothing foreign. It needs a reviewed reason."
            }
        }
    }
}

/// The category of a region of the libaom crate, by the rules `rule` states.
pub fn category(module: &str, region: &Region) -> Category {
    if module.starts_with("libaom/") {
        if module.ends_with("_rtcd.rs") {
            Category::Dispatch
        } else {
            Category::Translated
        }
    } else if module.starts_with("simd/aom_ports/") {
        Category::Dispatch
    } else if module.starts_with("simd/") {
        Category::Simd
    } else if region.foreign {
        Category::Foreign
    } else {
        Category::Unclassified
    }
}

fn region_name(region: &Region) -> String {
    match region.kind {
        Kind::Function => format!("`fn {}`", region.name),
        Kind::Impl => format!("`unsafe impl {}`", region.name),
        Kind::MacroBlock => format!("block given to `{}`", region.name),
        Kind::Block if region.name.is_empty() => "`unsafe` block outside a function".to_string(),
        Kind::Block => format!("`unsafe` block in `{}`", region.name),
    }
}

/// The text of `UNSAFE.md`: `intro` (title and what the file is), then the
/// totals, the categories, the regions that state their invariant, and
/// every module.
pub fn report(tree: &Tree, intro: &str) -> String {
    let baseline = Baseline::of(tree);
    let mut out = String::from(intro);
    let quiet: Vec<&String> = baseline
        .modules
        .iter()
        .filter(|(_, counts)| counts.regions == 0)
        .map(|(path, _)| path)
        .collect();
    let forbidding = baseline.modules.values().filter(|c| c.forbids).count();
    out.push_str("\n## Totals\n\n| Measure | Value |\n| --- | ---: |\n");
    for (measure, value) in [
        ("Safe share of function-body lines", baseline.share()),
        ("Function-body lines", grouped(baseline.lines())),
        ("Safe function-body lines", grouped(baseline.safe_lines)),
        (
            "`unsafe` function-body lines",
            grouped(baseline.unsafe_lines),
        ),
        ("`unsafe` regions", grouped(baseline.regions())),
        (
            "Regions without a `SAFETY:` comment",
            grouped(baseline.undocumented()),
        ),
        ("Modules", grouped(baseline.modules.len())),
        ("Modules without an `unsafe` region", grouped(quiet.len())),
        (
            "Modules under `#![forbid(unsafe_code)]`",
            grouped(forbidding),
        ),
    ] {
        writeln!(out, "| {measure} | {value} |").unwrap();
    }

    let mut by_category = BTreeMap::new();
    let mut of_module: BTreeMap<&String, Vec<Category>> = BTreeMap::new();
    for (path, module) in &tree.modules {
        for region in &module.regions {
            let category = category(path, region);
            let entry: &mut (usize, usize) = by_category.entry(category).or_default();
            entry.0 += 1;
            entry.1 += usize::from(region.safety.is_none());
            let categories = of_module.entry(path).or_default();
            if !categories.contains(&category) {
                categories.push(category);
            }
        }
    }
    out.push_str(
        "\n## Categories\n\nA category says where a region comes from, as far as the tree tells. It is not a\nreviewed reason. ADR 0059 keeps `unsafe` for foreign calls, CPU feature dispatch,\nthe memory accesses of SIMD intrinsics and measured exceptions; whether a region\nis one of these is decided when it is reviewed and gets its `SAFETY:` comment.\nNo region is a measured exception so far.\n\n| Category | Regions | Without `SAFETY:` | Rule |\n| --- | ---: | ---: | --- |\n",
    );
    for category in Category::ALL {
        let (regions, undocumented) = by_category.get(&category).copied().unwrap_or_default();
        writeln!(
            out,
            "| {} | {} | {} | {} |",
            category.name(),
            grouped(regions),
            grouped(undocumented),
            category.rule()
        )
        .unwrap();
    }

    out.push_str(
        "\n## Regions with a `SAFETY:` comment\n\nThese regions state their invariant in the source. The others are counted per\nmodule below and have no reason listed: nobody has reviewed them yet.\n\n| Module | Region | Category | `SAFETY:` |\n| --- | --- | --- | --- |\n",
    );
    for (path, module) in &tree.modules {
        for region in &module.regions {
            if let Some(safety) = &region.safety {
                writeln!(
                    out,
                    "| `{path}` | {} | {} | {} |",
                    region_name(region),
                    category(path, region).name(),
                    safety.replace('|', "\\|")
                )
                .unwrap();
            }
        }
    }

    out.push_str(
        "\n## Modules with `unsafe` regions\n\n| Module | Regions | Without `SAFETY:` | Safe lines | `unsafe` lines | Category |\n| --- | ---: | ---: | ---: | ---: | --- |\n",
    );
    for (path, module) in &tree.modules {
        let counts = baseline.modules[path];
        if counts.regions == 0 {
            continue;
        }
        let categories: Vec<&str> = of_module[path].iter().map(|c| c.name()).collect();
        writeln!(
            out,
            "| `{path}` | {} | {} | {} | {} | {} |",
            grouped(counts.regions),
            grouped(counts.undocumented),
            grouped(module.safe_lines),
            grouped(module.unsafe_lines),
            categories.join(", ")
        )
        .unwrap();
    }

    out.push_str(
        "\n## Modules without an `unsafe` region\n\n| Module | Safe lines | `#![forbid(unsafe_code)]` |\n| --- | ---: | --- |\n",
    );
    for path in quiet {
        writeln!(
            out,
            "| `{path}` | {} | {} |",
            grouped(tree.modules[path].safe_lines),
            if baseline.modules[path].forbids {
                "yes"
            } else {
                "no"
            }
        )
        .unwrap();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A module's path, regions, regions without a comment, and forbid.
    type Module = (&'static str, usize, usize, bool);

    fn baseline(safe: usize, unsafe_: usize, modules: &[Module]) -> Baseline {
        Baseline {
            safe_lines: safe,
            unsafe_lines: unsafe_,
            modules: modules
                .iter()
                .map(|&(path, regions, undocumented, forbids)| {
                    (
                        path.to_string(),
                        Counts {
                            regions,
                            undocumented,
                            forbids,
                        },
                    )
                })
                .collect(),
            copies: None,
        }
    }

    #[test]
    fn the_baseline_file_round_trips() {
        let recorded = baseline(
            316,
            511_511,
            &[("a.rs", 0, 0, true), ("b/c.rs", 7, 5, false)],
        );
        let text = recorded.render("# header\n");
        assert_eq!(
            text,
            "# header\nlines 316 511511\nmodule a.rs 0 0 forbid\nmodule b/c.rs 7 5\n"
        );
        assert_eq!(Baseline::parse(&text).unwrap(), recorded);
        let counted = Baseline {
            copies: Some([("fn a".to_string(), 2), ("static b".to_string(), 1)].into()),
            ..recorded
        };
        let text = counted.render("");
        assert!(text.ends_with("copies 3\ncopy fn a 2\ncopy static b 1\n"));
        assert_eq!(Baseline::parse(&text).unwrap(), counted);
    }

    #[test]
    fn a_malformed_baseline_is_refused() {
        for text in [
            "",
            "module a.rs 1 0\n",
            "lines 1 2\nlines 1 2\n",
            "lines 1\n",
            "lines one 2\n",
            "lines 1 2\nmodule a.rs 1\n",
            "lines 1 2\nmodule a.rs 1 2\n",
            "lines 1 2\nmodule a.rs 1 0 allow\n",
            "lines 1 2\nmodule a.rs 1 0\nmodule a.rs 1 0\n",
            "lines 1 2\nother\n",
            "lines 1 2\ncopy fn a 1\n",
            "lines 1 2\ncopies 2\ncopy fn a 1\n",
            "lines 1 2\ncopies 2\ncopy fn a 1\ncopy fn a 1\n",
            "lines 1 2\ncopies 1\ncopy type a 1\n",
            "lines 1 2\ncopies 0\ncopies 0\n",
        ] {
            assert!(Baseline::parse(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn the_share_is_rounded_down_and_compared_exactly() {
        assert_eq!(baseline(316, 511_511, &[]).share(), "0.06 %");
        assert_eq!(baseline(95, 5, &[]).share(), "95.00 %");
        assert_eq!(baseline(9_999, 1, &[]).share(), "99.99 %");
        assert_eq!(baseline(0, 0, &[]).share(), "100.00 %");
        // One line less of a million is a lower share, though it prints alike.
        let recorded = baseline(316, 511_511, &[]);
        let worse = baseline(315, 511_511, &[]);
        assert_eq!(recorded.share(), worse.share());
        assert_eq!(recorded.regressions(&worse).len(), 1);
        assert!(recorded.regressions(&worse)[0].contains("315 of 511,826"));
        // The same share with other numbers, and a higher one, pass.
        assert_eq!(
            baseline(1, 3, &[]).regressions(&baseline(2, 6, &[])),
            [""; 0]
        );
        assert_eq!(
            baseline(1, 3, &[]).regressions(&baseline(2, 5, &[])),
            [""; 0]
        );
        // Removing the last body lines is not a lower share.
        assert_eq!(
            baseline(1, 3, &[]).regressions(&baseline(0, 0, &[])),
            [""; 0]
        );
        assert_eq!(
            baseline(0, 0, &[]).regressions(&baseline(1, 1, &[])).len(),
            1
        );
    }

    #[test]
    fn each_thing_the_ratchet_holds_is_checked_per_module() {
        let recorded = baseline(10, 10, &[("a.rs", 2, 1, false), ("b.rs", 0, 0, true)]);
        let same = recorded.clone();
        assert_eq!(recorded.regressions(&same), [""; 0]);
        assert_eq!(recorded.differences(&same), [""; 0]);
        let cases: [(&[Module], &str); 6] = [
            (
                &[("a.rs", 3, 1, false), ("b.rs", 0, 0, true)],
                "a.rs: 3 `unsafe` regions, 2 recorded",
            ),
            (
                &[("a.rs", 2, 2, false), ("b.rs", 0, 0, true)],
                "a.rs: 2 regions without a `SAFETY:` comment, 1 recorded",
            ),
            (
                &[("a.rs", 2, 1, false), ("b.rs", 0, 0, false)],
                "b.rs: no longer under `#![forbid(unsafe_code)]`",
            ),
            // A region moved to a module with fewer is a rise there.
            (
                &[("a.rs", 1, 1, false), ("b.rs", 1, 0, true)],
                "b.rs: 1 `unsafe` regions, 0 recorded",
            ),
            // A module the record does not know starts at zero.
            (
                &[
                    ("a.rs", 2, 1, false),
                    ("b.rs", 0, 0, true),
                    ("c.rs", 1, 0, false),
                ],
                "c.rs: 1 `unsafe` regions, 0 recorded",
            ),
            (
                &[
                    ("a.rs", 2, 1, false),
                    ("b.rs", 0, 0, true),
                    ("c.rs", 1, 1, false),
                ],
                "c.rs: 1 `unsafe` regions, 0 recorded",
            ),
        ];
        for (modules, message) in cases {
            let found = recorded.regressions(&baseline(10, 10, modules));
            assert!(found.iter().any(|m| m == message), "{found:?}");
        }
    }

    #[test]
    fn progress_is_a_difference_and_no_regression() {
        let recorded = baseline(10, 10, &[("a.rs", 2, 1, false), ("b.rs", 0, 0, false)]);
        let better = baseline(12, 8, &[("a.rs", 1, 0, false), ("b.rs", 0, 0, true)]);
        assert_eq!(recorded.regressions(&better), [""; 0]);
        let differences = recorded.differences(&better);
        assert_eq!(differences.len(), 3, "{differences:?}");
        assert!(differences[2].ends_with("now under `#![forbid(unsafe_code)]`"));
        // A removed module and a new one without regions.
        let moved = baseline(10, 10, &[("a.rs", 2, 1, false), ("c.rs", 0, 0, false)]);
        assert_eq!(recorded.regressions(&moved), [""; 0]);
        assert_eq!(
            recorded.differences(&moved),
            [
                "c.rs: not recorded",
                "b.rs: recorded, but no longer a module"
            ]
        );
    }

    #[test]
    fn numbers_are_grouped() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1_000), "1,000");
        assert_eq!(grouped(511_827), "511,827");
        assert_eq!(grouped(1_234_567), "1,234,567");
    }

    #[test]
    fn the_category_follows_the_place_and_the_foreign_names() {
        let region = |foreign| Region {
            kind: Kind::Function,
            name: "f".to_string(),
            line: 1,
            safety: None,
            foreign,
        };
        for (module, foreign, category_) in [
            ("libaom/aom_dsp/aom_dsp_rtcd.rs", false, Category::Dispatch),
            ("libaom/av1/encoder/rdopt.rs", true, Category::Translated),
            (
                "simd/aom_ports/aarch64_cpudetect.rs",
                true,
                Category::Dispatch,
            ),
            ("simd/aom_dsp/arm/sse_neon.rs", false, Category::Simd),
            ("platform.rs", true, Category::Foreign),
            ("platform.rs", false, Category::Unclassified),
        ] {
            assert_eq!(category(module, &region(foreign)), category_, "{module}");
        }
    }
}
