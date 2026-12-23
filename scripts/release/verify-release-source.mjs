// Validate a Release Please tag, its published GitHub release, and the exact
// workspace manifests and secondary lockfiles at that tag's commit.
//
// Invoked by `.github/workflows/publish.yml` (`validate-release` job) on both
// automatic Release Please runs and manual `workflow_dispatch` retries.

import { execFileSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { EXACT_PINS } from "./preserve-exact-pins.mjs";

/** Published crates in dependency-first upload order (docs/publishing.md). */
export const PUBLISHED_CRATES = [
  "ferrisma-simd",
  "ferrisma-sharpyuv",
  "ferrisma-kernels",
  "ferrisma-png",
  "ferrisma-libjpeg-turbo",
  "ferrisma-jpeg-enc",
  "ferrisma-libjxl",
  "ferrisma-libaom",
  "ferrisma-dav1d-kernels",
  "ferrisma-dav1d",
  "ferrisma-libwebp",
  "ferrisma-libavif-sharpyuv",
  "ferrisma-libavif",
  "ferrisma-avif-read",
  "ferrisma-avif-write",
  "ferrisma-jxl-decoder",
  "ferrisma-jxl-encoder",
  "ferrisma",
];

/** Secondary lockfiles that reference workspace crates by path. */
export const SECONDARY_LOCKFILES = [
  "bindings/node/Cargo.lock",
  "fuzz/Cargo.lock",
  "codecs/libjpeg-turbo-rs/fuzz/Cargo.lock",
  "codecs/libjxl-rs/fuzz/Cargo.lock",
  "codecs/libwebp-rs/fuzz/Cargo.lock",
  "codecs/libavif-rs/crates/dav1d/fuzz/Cargo.lock",
  "experiments/gpu-resample/Cargo.lock",
  "scripts/bench/ci-perf/jxl_decode_bench/Cargo.lock",
  "scripts/bench/quality-match/Cargo.lock",
];

const TAG_PATTERN = /^ferrisma-v(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)$/;

export function parseReleaseTag(tag) {
  if (!tag || typeof tag !== "string") {
    throw new Error("missing release tag");
  }
  const match = tag.trim().match(TAG_PATTERN);
  if (!match) {
    throw new Error(`release tag "${tag}" does not match ferrisma-v<version>`);
  }
  return { tag: tag.trim(), version: match[1] };
}

export function verifyGitHubRelease(tag, release) {
  if (!release || release.tagName !== tag) {
    throw new Error(`GitHub release for "${tag}" was not found or mismatched`);
  }
  if (release.isDraft) {
    throw new Error(`GitHub release for "${tag}" is still a draft; refusing to publish`);
  }
}

/**
 * Verify that `publishOrder` has no duplicates and is a valid topological
 * order for every workspace `path` dependency that crates.io resolves when
 * publishing each crate — including normal, build, and versioned
 * `dev-dependencies`.
 *
 * In `cargo metadata --format-version 1`, Cargo emits `req === "*"` when a
 * path dependency omits `version`. For `kind === "dev"`, Cargo strips
 * path-only entries without a version during packaging, so `dep.kind === "dev"
 * && dep.req === "*"` is skipped (crates.io separately rejects an explicit
 * wildcard `version = "*"`). Normal and build `path` dependencies are never
 * skipped, even when `req === "*"`. Registry-only dependencies (`!dep.path`),
 * such as a renamed dev-dependency pinned to an already-published version of
 * the same crate, are ignored because they resolve against existing crates.io
 * versions rather than the release being uploaded.
 */
export function verifyPublishOrder(packages, publishOrder = PUBLISHED_CRATES) {
  const byName = new Map(packages.map((pkg) => [pkg.name, pkg]));
  const earlier = new Set();

  for (const name of publishOrder) {
    if (earlier.has(name)) {
      throw new Error(`duplicate crate ${name} in publish order`);
    }
    const pkg = byName.get(name);
    if (!pkg) {
      throw new Error(`missing expected publishable package ${name}`);
    }
    if (!Array.isArray(pkg.dependencies)) {
      throw new Error(`package ${name} metadata is missing dependencies list`);
    }
    for (const dep of pkg.dependencies) {
      if (!dep.path) continue;
      if (dep.kind === "dev" && dep.req === "*") continue;
      if (!earlier.has(dep.name)) {
        const kindLabel = dep.kind ?? "normal";
        throw new Error(
          `publish order violation: ${name} has ${kindLabel} dependency on ${dep.name} (${dep.req ?? "*"}), which must appear earlier in PUBLISHED_CRATES`,
        );
      }
    }
    earlier.add(name);
  }
}

export function verifyWorkspaceMetadata(metadata, expectedVersion) {
  const packages = metadata?.packages ?? [];
  const byName = new Map(packages.map((pkg) => [pkg.name, pkg]));

  for (const pkg of packages) {
    if (pkg.version !== expectedVersion) {
      throw new Error(
        `workspace package ${pkg.name} is at ${pkg.version}, expected ${expectedVersion}`,
      );
    }
  }

  const publishedActual = packages
    .filter((pkg) => Array.isArray(pkg.publish) && pkg.publish.includes("crates-io"))
    .map((pkg) => pkg.name)
    .sort();
  const publishedExpected = [...PUBLISHED_CRATES].sort();

  if (JSON.stringify(publishedActual) !== JSON.stringify(publishedExpected)) {
    throw new Error(
      `publishable crate set mismatch: actual=[${publishedActual.join(", ")}] expected=[${publishedExpected.join(", ")}]`,
    );
  }

  for (const name of PUBLISHED_CRATES) {
    const pkg = byName.get(name);
    if (!pkg) throw new Error(`missing expected publishable package ${name}`);
    if (
      !Array.isArray(pkg.publish) ||
      pkg.publish.length !== 1 ||
      pkg.publish[0] !== "crates-io"
    ) {
      throw new Error(`${name} has publish=${JSON.stringify(pkg.publish)}, expected ["crates-io"]`);
    }
  }

  verifyPublishOrder(packages, PUBLISHED_CRATES);
}

export function verifyExactPins(rootCargoToml, expectedVersion) {
  const escape = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  for (const [name, path] of Object.entries(EXACT_PINS)) {
    const pattern = new RegExp(
      `^${escape(name)} = \\{ path = "${escape(path)}", version = "([^"]+)"`,
      "m",
    );
    const match = rootCargoToml.match(pattern);
    if (!match) {
      throw new Error(`missing exact dependency entry for ${name} in Cargo.toml`);
    }
    if (match[1] !== `=${expectedVersion}`) {
      throw new Error(
        `Cargo.toml requires ${name} ${match[1]}, expected =${expectedVersion}`,
      );
    }
  }
}

export function parseLocalLockfileVersions(lockfileText, workspaceNames) {
  const blocks = lockfileText.split(/(?=^\[\[package\]\]$)/m);
  const found = [];
  for (const block of blocks) {
    if (/^source = /m.test(block)) continue;
    const name = block.match(/^name = "([^"]+)"$/m)?.[1];
    const version = block.match(/^version = "([^"]+)"$/m)?.[1];
    if (name && workspaceNames.has(name)) {
      found.push({ name, version });
    }
  }
  return found;
}

export function verifySecondaryLockfiles(rootDir, workspaceNames, expectedVersion) {
  for (const relPath of SECONDARY_LOCKFILES) {
    const text = readFileSync(resolve(rootDir, relPath), "utf8");
    const entries = parseLocalLockfileVersions(text, workspaceNames);
    if (entries.length === 0) {
      throw new Error(`${relPath} contains no local workspace packages`);
    }
    for (const { name, version } of entries) {
      if (version !== expectedVersion) {
        throw new Error(
          `${relPath} records ${name} ${version}, expected ${expectedVersion}`,
        );
      }
    }
  }
}

function runCommand(cmd, args, cwd) {
  return execFileSync(cmd, args, { cwd, encoding: "utf8" }).trim();
}

function main() {
  const mode = process.argv[2] || "--all";
  const rawTag = process.env.RELEASE_TAG;
  const sourceDir = resolve(process.env.RELEASE_SOURCE_DIR || ".");
  const { tag, version } = parseReleaseTag(rawTag);

  if (mode === "--resolve-only" || mode === "--all") {
    const sourceSha = runCommand("git", ["rev-parse", `refs/tags/${tag}^{commit}`], sourceDir);
    const pointsAt = runCommand("git", ["tag", "--points-at", sourceSha], sourceDir)
      .split(/\r?\n/)
      .filter(Boolean);
    if (!pointsAt.includes(tag)) {
      throw new Error(`tag ${tag} does not point at resolved commit ${sourceSha}`);
    }

    if (process.env.SKIP_GITHUB_RELEASE_CHECK !== "true") {
      const releaseJson = runCommand(
        "gh",
        ["release", "view", tag, "--json", "tagName,isDraft,isPrerelease"],
        sourceDir,
      );
      verifyGitHubRelease(tag, JSON.parse(releaseJson));
    }

    if (process.env.GITHUB_OUTPUT) {
      appendFileSync(
        process.env.GITHUB_OUTPUT,
        `tag_name=${tag}\nversion=${version}\nsource_sha=${sourceSha}\n`,
      );
    }
    if (mode === "--resolve-only") {
      console.log(`resolved release ${tag} (${version}) at ${sourceSha}`);
      return;
    }
  }

  if (mode === "--verify-tree" || mode === "--all") {
    const metadataJson = runCommand(
      "cargo",
      ["metadata", "--no-deps", "--format-version", "1", "--locked"],
      sourceDir,
    );
    const metadata = JSON.parse(metadataJson);
    verifyWorkspaceMetadata(metadata, version);

    const rootCargoToml = readFileSync(resolve(sourceDir, "Cargo.toml"), "utf8");
    verifyExactPins(rootCargoToml, version);

    const workspaceNames = new Set(metadata.packages.map((pkg) => pkg.name));
    verifySecondaryLockfiles(sourceDir, workspaceNames, version);

    console.log(`verified release tree for ${tag} (${version}) in ${sourceDir}`);
    return;
  }

  throw new Error(`unknown mode "${mode}"; expected --resolve-only, --verify-tree, or --all`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    main();
  } catch (error) {
    console.error(`error: ${error.message}`);
    process.exit(1);
  }
}
