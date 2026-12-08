import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join, posix, relative, resolve } from "node:path";
import test from "node:test";
import { EXACT_PINS, preserveExactPins } from "./preserve-exact-pins.mjs";
import {
  PUBLISHED_CRATES,
  SECONDARY_LOCKFILES,
  parseLocalLockfileVersions,
  parseReleaseTag,
  verifyExactPins,
  verifyGitHubRelease,
  verifySecondaryLockfiles,
  verifyWorkspaceMetadata,
} from "./verify-release-source.mjs";

const root = resolve(import.meta.dirname, "..", "..");
const readRoot = (relPath) => readFileSync(resolve(root, relPath), "utf8");

function parseWorkspaceMetadataFromManifests() {
  const rootManifest = readRoot("Cargo.toml");
  const membersBlock = rootManifest.match(/^members = \[([\s\S]*?)^\]$/m)?.[1] ?? "";
  const memberPaths = [...membersBlock.matchAll(/"([^"]+)"/g)]
    .map((m) => m[1])
    .filter((m) => m !== ".");
  const manifestPaths = ["Cargo.toml", ...memberPaths.map((m) => `${m}/Cargo.toml`)];
  const packages = manifestPaths.map((relPath) => {
    const text = readRoot(relPath);
    const pkgStart = text.indexOf("[package]");
    assert.ok(pkgStart !== -1, `missing [package] in ${relPath}`);
    const afterPkg = text.slice(pkgStart + "[package]".length);
    const nextSection = afterPkg.search(/\n\[/);
    const pkgSection = nextSection === -1 ? afterPkg : afterPkg.slice(0, nextSection);
    const name = pkgSection.match(/^name = "([^"]+)"$/m)?.[1];
    const version = pkgSection.match(/^version = "([^"]+)"$/m)?.[1];
    const publishLine = pkgSection.match(/^publish = (.+)$/m)?.[1]?.trim();
    let publish = null;
    if (publishLine === "false") {
      publish = [];
    } else if (publishLine?.startsWith("[")) {
      publish = [...publishLine.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    }
    return { name, version, publish };
  });
  return { packages };
}

function findTrackedCargoLockfiles(dir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (
      entry.name === ".git" ||
      entry.name === ".claude" ||
      entry.name === "target" ||
      entry.name === "node_modules" ||
      entry.name === "upstream"
    ) {
      continue;
    }
    const full = join(dir, entry.name);
    if (entry.isDirectory()) {
      findTrackedCargoLockfiles(full, out);
    } else if (entry.name === "Cargo.lock") {
      const rel = relative(root, full).split("\\").join(posix.sep);
      if (rel !== "Cargo.lock" && !rel.startsWith("publishing/ferrisma/")) {
        out.push(rel);
      }
    }
  }
  return out;
}

test("preserveExactPins restores stripped '=' pins and is idempotent", () => {
  const rootManifest = readRoot("Cargo.toml");
  const stripped = rootManifest.replace(/version = "=/g, 'version = "');
  const { content, changed } = preserveExactPins(stripped, readRoot);
  assert.deepEqual(changed, Object.keys(EXACT_PINS));
  assert.equal(content, rootManifest);

  const second = preserveExactPins(content, readRoot);
  assert.deepEqual(second.changed, []);
  assert.equal(second.content, rootManifest);
});

test("preserveExactPins refuses a version mismatch instead of silently rewriting it", () => {
  const rootManifest = readRoot("Cargo.toml");
  const mismatched = rootManifest.replace(
    /ferrisma-kernels = \{ path = "crates\/ferrisma-kernels", version = "=[^"]+"/,
    'ferrisma-kernels = { path = "crates/ferrisma-kernels", version = "9.9.9"',
  );
  assert.throws(
    () => preserveExactPins(mismatched, readRoot),
    /requires ferrisma-kernels 9\.9\.9/,
  );
});

test("parseReleaseTag validates component tags and extracts versions", () => {
  assert.deepEqual(parseReleaseTag("ferrisma-v0.2.0"), {
    tag: "ferrisma-v0.2.0",
    version: "0.2.0",
  });
  assert.deepEqual(parseReleaseTag("ferrisma-v1.0.0-rc.1"), {
    tag: "ferrisma-v1.0.0-rc.1",
    version: "1.0.0-rc.1",
  });
  assert.throws(() => parseReleaseTag("v0.2.0"), /does not match ferrisma-v/);
  assert.throws(() => parseReleaseTag(""), /missing release tag/);
});

test("verifyGitHubRelease rejects drafts and mismatched tags", () => {
  verifyGitHubRelease("ferrisma-v0.2.0", {
    tagName: "ferrisma-v0.2.0",
    isDraft: false,
    isPrerelease: true,
  });
  assert.throws(
    () =>
      verifyGitHubRelease("ferrisma-v0.2.0", {
        tagName: "ferrisma-v0.2.0",
        isDraft: true,
        isPrerelease: true,
      }),
    /still a draft/,
  );
  assert.throws(
    () =>
      verifyGitHubRelease("ferrisma-v0.2.0", {
        tagName: "ferrisma-v0.1.0",
        isDraft: false,
        isPrerelease: true,
      }),
    /mismatched/,
  );
});

test("workspace manifests, exact pins, secondary lockfiles, release-please config, and publish.yml agree", () => {
  const metadata = parseWorkspaceMetadataFromManifests();
  const rootPkg = metadata.packages.find((pkg) => pkg.name === "ferrisma");
  assert.ok(rootPkg, "root ferrisma package must exist in workspace manifests");

  verifyWorkspaceMetadata(metadata, rootPkg.version);
  verifyExactPins(readRoot("Cargo.toml"), rootPkg.version);

  const workspaceNames = new Set(metadata.packages.map((pkg) => pkg.name));

  // Discover every secondary Cargo.lock referencing any workspace crate so a
  // newly added fuzz or bench lockfile cannot be silently omitted.
  const discoveredSecondary = findTrackedCargoLockfiles(root)
    .filter((relPath) => parseLocalLockfileVersions(readRoot(relPath), workspaceNames).length > 0)
    .sort();
  assert.deepEqual(discoveredSecondary, [...SECONDARY_LOCKFILES].sort());

  verifySecondaryLockfiles(root, workspaceNames, rootPkg.version);

  // Every local workspace crate referenced in any secondary lockfile must be
  // covered by `release-please-config.json` extra-files.
  const config = JSON.parse(readRoot("release-please-config.json"));
  const extraFiles = config.packages["."]["extra-files"];
  assert.equal(config["release-type"], "rust");
  assert.equal(config["include-component-in-tag"], true);
  assert.equal(config["bump-minor-pre-major"], true);

  const configuredPairs = new Set(
    extraFiles.map((entry) => {
      const match = entry.jsonpath.match(/@\.name\.value=='([^']+)'/);
      assert.ok(match, `unexpected jsonpath in release-please-config.json: ${entry.jsonpath}`);
      return `${entry.path}::${match[1]}`;
    }),
  );

  const expectedPairs = new Set();
  for (const relPath of SECONDARY_LOCKFILES) {
    const entries = parseLocalLockfileVersions(readRoot(relPath), workspaceNames);
    for (const { name } of entries) {
      expectedPairs.add(`${relPath}::${name}`);
    }
  }
  assert.deepEqual([...configuredPairs].sort(), [...expectedPairs].sort());

  // `.release-please-manifest.json` must carry a valid SemVer entry for ".".
  const manifest = JSON.parse(readRoot(".release-please-manifest.json"));
  assert.match(manifest["."], /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/);

  // `.github/workflows/publish.yml` must package and publish the exact same
  // ordered 15-crate list as `PUBLISHED_CRATES`.
  const workflow = readRoot(".github/workflows/publish.yml");
  const packageSection = workflow.match(
    /cargo package --locked --no-verify --registry crates-io([\s\S]*?)\n\s*\n/,
  )?.[1];
  assert.ok(packageSection, "publish.yml must pre-package all crates");
  const packagedCrates = [...packageSection.matchAll(/-p\s+([a-z0-9-]+)/g)].map((m) => m[1]);
  assert.deepEqual(packagedCrates, PUBLISHED_CRATES);

  const cratesBlock = workflow.match(/crates:\s*\|\n((?:\s+[a-z0-9-]+\n?)+)/)?.[1];
  assert.ok(cratesBlock, "publish.yml must list crates in publish-crates action");
  const publishedCrates = cratesBlock
    .trim()
    .split(/\r?\n/)
    .map((line) => line.trim());
  assert.deepEqual(publishedCrates, PUBLISHED_CRATES);
});
