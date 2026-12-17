//! Local Markdown documentation link checker for the codec ports (issue #550).

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{Result, option, validate_args};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Codec {
    Jpeg,
    Webp,
    Jxl,
    All,
}

impl Codec {
    fn parse(name: &str) -> Result<Self> {
        match name {
            "jpeg" => Ok(Self::Jpeg),
            "webp" => Ok(Self::Webp),
            "jxl" => Ok(Self::Jxl),
            "all" => Ok(Self::All),
            other => {
                Err(format!("invalid --codec '{other}'; expected jpeg, webp, jxl, or all").into())
            }
        }
    }

    fn port_dir(self, workspace: &Path) -> PathBuf {
        workspace.join("codecs").join(match self {
            Self::Jpeg => "libjpeg-turbo-rs",
            Self::Webp => "libwebp-rs",
            Self::Jxl => "libjxl-rs",
            Self::All => unreachable!("expanded before port_dir"),
        })
    }

    fn root_documents(self) -> &'static [&'static str] {
        match self {
            Self::Jpeg => &["README.md", "AGENTS.md"],
            Self::Webp | Self::Jxl => &["README.md", "CONTRIBUTING.md", "AGENTS.md"],
            Self::All => unreachable!("expanded before root_documents"),
        }
    }

    fn expand(self) -> &'static [Self] {
        match self {
            Self::Jpeg => &[Self::Jpeg],
            Self::Webp => &[Self::Webp],
            Self::Jxl => &[Self::Jxl],
            Self::All => &[Self::Jpeg, Self::Webp, Self::Jxl],
        }
    }
}

/// Extracts Markdown inline link targets matching `\[[^\]]*\]\(([^)\s]+)\)`.
fn extract_link_targets(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut targets = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b']' && bytes[i + 1] == b'(' {
            // Confirm a matching `[` precedes `]` without another `]` in between.
            let mut has_open = false;
            let mut j = i;
            while j > 0 {
                j -= 1;
                if bytes[j] == b'[' {
                    has_open = true;
                    break;
                }
                if bytes[j] == b']' {
                    break;
                }
            }
            if has_open {
                let start = i + 2;
                let mut end = start;
                let mut closed = false;
                while end < bytes.len() {
                    let b = bytes[end];
                    if b == b')' {
                        closed = true;
                        break;
                    }
                    if b.is_ascii_whitespace() {
                        break;
                    }
                    end += 1;
                }
                if closed && end > start {
                    targets.push(&text[start..end]);
                    i = end + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    targets
}

fn should_skip_target(target: &str) -> bool {
    target.contains("://") || target.starts_with('#') || target.starts_with("mailto:")
}

fn collect_markdown_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
        .map(|e| e.map(|entry| entry.path()))
        .collect::<std::io::Result<_>>()?;
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_markdown_files(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
    Ok(())
}

fn check_documents(port_root: &Path, root_files: &[&str]) -> Result<Vec<String>> {
    let mut documents: Vec<PathBuf> = root_files.iter().map(|name| port_root.join(name)).collect();
    collect_markdown_files(&port_root.join("docs"), &mut documents)?;

    let mut problems = Vec::new();
    for document in documents {
        let text = fs::read_to_string(&document)
            .map_err(|err| format!("failed to read {}: {err}", document.display()))?;
        let parent = document
            .parent()
            .ok_or_else(|| format!("document has no parent directory: {}", document.display()))?;
        let rel = document.strip_prefix(port_root).unwrap_or(&document);
        for target in extract_link_targets(&text) {
            if should_skip_target(target) {
                continue;
            }
            let path = target.split('#').next().unwrap_or("");
            if !parent.join(path).exists() {
                problems.push(format!("Broken local link in {}: {target}", rel.display()));
            }
        }
    }
    Ok(problems)
}

pub(crate) fn check(workspace: &Path, codec: Codec) -> Result<()> {
    let mut problems = Vec::new();
    for &entry in codec.expand() {
        let port_root = entry.port_dir(workspace);
        problems.extend(check_documents(&port_root, entry.root_documents())?);
    }
    if !problems.is_empty() {
        return Err(problems.join("\n").into());
    }
    println!("Local documentation links verified");
    Ok(())
}

pub(crate) fn run_cli(workspace: &Path, args: &[String]) -> Result<()> {
    validate_args(args, &["--codec"], &[])?;
    let codec_arg = option(args, "--codec")?.ok_or("missing --codec")?;
    let codec = Codec::parse(&codec_arg)?;
    check(workspace, codec)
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
            "ferrisma-xtask-docs-links-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn extracts_markdown_links_matching_regex_contract() {
        let sample = "\
See [readme](README.md#top), [nested [a](inner.md), [web](https://example.com), \
[mail](mailto:a@b.c), [anchor](#sec), [prose](not a link), [empty](), ] (bad), \
[broken] text](ignored.md), and [ok](docs/guide.md).";
        assert_eq!(
            extract_link_targets(sample),
            vec![
                "README.md#top",
                "inner.md",
                "https://example.com",
                "mailto:a@b.c",
                "#sec",
                "docs/guide.md",
            ]
        );
    }

    #[test]
    fn detects_broken_local_links_and_allows_valid_or_external_ones() {
        let dir = unique_temp_dir("detect");
        fs::create_dir_all(dir.join("docs/sub")).unwrap();
        fs::write(dir.join("docs/target.md"), "# target\n").unwrap();
        fs::write(
            dir.join("README.md"),
            "[ok](docs/target.md#frag) [ext](https://ferrisma.dev) [m](mailto:x@y.z) [a](#h)\n",
        )
        .unwrap();
        fs::write(
            dir.join("docs/sub/page.md"),
            "[up](../target.md) [missing](../nope.md#sec)\n",
        )
        .unwrap();

        let problems = check_documents(&dir, &["README.md"]).unwrap();
        assert_eq!(
            problems,
            vec!["Broken local link in docs/sub/page.md: ../nope.md#sec"]
        );

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn validates_all_codec_docs_in_workspace() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        check(workspace, Codec::All).unwrap();
    }
}
