import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join, posix, relative, resolve } from "node:path";
import test from "node:test";
import { EXACT_PINS, preserveExactPins } from "./preserve-exact-pins.mjs";
import {
  ALLOWED_TYPES,
  isValidConventionalSubject,
  validatePullRequestCommits,
} from "./check-conventional-commits.mjs";
import {
  PUBLISHED_CRATES,
  SECONDARY_LOCKFILES,
  parseLocalLockfileVersions,
  parseReleaseTag,
  verifyExactPins,
  verifyGitHubRelease,
  verifyPublishOrder,
  verifySecondaryLockfiles,
  verifyWorkspaceMetadata,
} from "./verify-release-source.mjs";
import {
  REQUIRED_WORKFLOWS,
  buildReleaseMetadataAllowlist,
  evaluateReleaseValidation,
  evaluateWorkflowRunsForSha,
  isFullWorkflowRun,
  resolveValidationCandidatesForCommit,
  resolveValidationCandidatesForPr,
  selectPushReleaseTargets,
} from "./verify-release-validation.mjs";

const root = resolve(import.meta.dirname, "..", "..");
const readRoot = (relPath) => readFileSync(resolve(root, relPath), "utf8");

function dependencyKindForSection(sectionName) {
  if (sectionName === "dependencies" || /^target\..+\.dependencies$/.test(sectionName)) {
    return null;
  }
  if (sectionName === "dev-dependencies" || /^target\..+\.dev-dependencies$/.test(sectionName)) {
    return "dev";
  }
  if (sectionName === "build-dependencies" || /^target\..+\.build-dependencies$/.test(sectionName)) {
    return "build";
  }
  return undefined;
}

function dependencySubtableForSection(sectionName) {
  const match = sectionName.match(/^(?:target\..+\.)?(dependencies|dev-dependencies|build-dependencies)\.([A-Za-z0-9_-]+)$/);
  if (!match) return null;
  const kind = match[1] === "dependencies" ? null : match[1] === "dev-dependencies" ? "dev" : "build";
  return { kind, key: match[2] };
}

function parseManifestDependencies(text) {
  const dependencies = [];
  let section = "";
  let subtableDep = null;

  const flushSubtable = () => {
    if (!subtableDep) return;
    dependencies.push({
      name: subtableDep.packageName ?? subtableDep.key,
      kind: subtableDep.kind,
      req: subtableDep.version ?? "*",
      path: subtableDep.path ?? null,
    });
    subtableDep = null;
  };

  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#")) continue;

    const headerMatch = line.match(/^\[([^\]]+)\]$/);
    if (headerMatch) {
      flushSubtable();
      section = headerMatch[1].trim();
      const subtable = dependencySubtableForSection(section);
      if (subtable) {
        subtableDep = { ...subtable, packageName: null, version: null, path: null };
      }
      continue;
    }

    if (subtableDep) {
      const versionMatch = line.match(/^version\s*=\s*"([^"]+)"/);
      if (versionMatch) subtableDep.version = versionMatch[1];
      const pathMatch = line.match(/^path\s*=\s*"([^"]+)"/);
      if (pathMatch) subtableDep.path = pathMatch[1];
      const pkgMatch = line.match(/^package\s*=\s*"([^"]+)"/);
      if (pkgMatch) subtableDep.packageName = pkgMatch[1];
      continue;
    }

    const kind = dependencyKindForSection(section);
    if (kind === undefined) continue;

    const inlineMatch = line.match(/^([A-Za-z0-9_-]+)\s*=\s*\{(.+)\}/);
    if (inlineMatch) {
      const [, key, body] = inlineMatch;
      const packageName = body.match(/\bpackage\s*=\s*"([^"]+)"/)?.[1] ?? key;
      const version = body.match(/\bversion\s*=\s*"([^"]+)"/)?.[1] ?? "*";
      const path = body.match(/\bpath\s*=\s*"([^"]+)"/)?.[1] ?? null;
      dependencies.push({ name: packageName, kind, req: version, path });
      continue;
    }

    const simpleMatch = line.match(/^([A-Za-z0-9_-]+)\s*=\s*"([^"]+)"/);
    if (simpleMatch) {
      dependencies.push({ name: simpleMatch[1], kind, req: simpleMatch[2], path: null });
    }
  }
  flushSubtable();
  return dependencies;
}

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
    const dependencies = parseManifestDependencies(text);
    return { name, version, publish, dependencies };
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
  const excludePaths = config.packages["."]["exclude-paths"];
  assert.equal(config["release-type"], "rust");
  assert.equal(config["include-component-in-tag"], true);
  assert.equal(config["bump-minor-pre-major"], true);
  assert.ok(Array.isArray(excludePaths), "release-please-config.json must configure exclude-paths");
  for (const excluded of ["homepage", "docs", ".github", "scripts/bench", "scripts/ci", "experiments"]) {
    assert.ok(
      excludePaths.includes(excluded),
      `release-please-config.json exclude-paths must include ${excluded}`,
    );
  }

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

  // `.github/workflows/publish.yml` and `scripts/publish-initial-crates.py`
  // must package and publish the exact same ordered crate list as `PUBLISHED_CRATES`.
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

  const initialScript = readRoot("scripts/publish-initial-crates.py");
  const initialCratesBlock = initialScript.match(/^CRATES = \(([\s\S]*?)^\)$/m)?.[1];
  assert.ok(initialCratesBlock, "publish-initial-crates.py must declare CRATES tuple");
  const initialCrates = [...initialCratesBlock.matchAll(/"([a-z0-9-]+)"/g)].map((m) => m[1]);
  assert.deepEqual(initialCrates, PUBLISHED_CRATES);

  // Regression guard against the 0.4.0 bug: reversing ferrisma-libjpeg-turbo and
  // ferrisma-jpeg-enc must fail against the real workspace manifests.
  const swapped = [...PUBLISHED_CRATES];
  const turboIdx = swapped.indexOf("ferrisma-libjpeg-turbo");
  const jpegEncIdx = swapped.indexOf("ferrisma-jpeg-enc");
  assert.ok(turboIdx !== -1 && jpegEncIdx !== -1 && turboIdx < jpegEncIdx);
  [swapped[turboIdx], swapped[jpegEncIdx]] = [swapped[jpegEncIdx], swapped[turboIdx]];
  assert.throws(
    () => verifyPublishOrder(metadata.packages, swapped),
    /publish order violation: ferrisma-jpeg-enc has dev dependency on ferrisma-libjpeg-turbo/,
  );
});

test("verifyPublishOrder enforces topological order for normal, build, and versioned dev-dependencies", () => {
  const packages = [
    { name: "leaf", dependencies: [] },
    {
      name: "codec",
      dependencies: [
        { name: "leaf", kind: null, req: "^0.4.0", path: "../leaf" },
        // Path-only dev-dependency on an unpublished crate is stripped by Cargo on publish.
        { name: "testkit", kind: "dev", req: "*", path: "../testkit" },
      ],
    },
    {
      name: "encoder",
      dependencies: [
        { name: "leaf", kind: null, req: "^0.4.0", path: "../leaf" },
        // Versioned dev-dependency is retained in published Cargo.toml and must be published earlier.
        { name: "codec", kind: "dev", req: "^0.4.0", path: "../codec" },
      ],
    },
    {
      name: "build-user",
      dependencies: [{ name: "leaf", kind: "build", req: "^0.4.0", path: "../leaf" }],
    },
    { name: "testkit", dependencies: [] },
  ];

  // Valid topological order passes.
  verifyPublishOrder(packages, ["leaf", "codec", "encoder", "build-user"]);

  // Versioned dev-dependency listed AFTER dependent must fail (the 0.4.0 ferrisma-jpeg-enc regression).
  assert.throws(
    () => verifyPublishOrder(packages, ["leaf", "encoder", "codec", "build-user"]),
    /publish order violation: encoder has dev dependency on codec \(\^0\.4\.0\)/,
  );

  // Normal dependency listed AFTER dependent must fail.
  assert.throws(
    () => verifyPublishOrder(packages, ["codec", "leaf", "encoder", "build-user"]),
    /publish order violation: codec has normal dependency on leaf \(\^0\.4\.0\)/,
  );

  // Build dependency listed AFTER dependent must fail.
  assert.throws(
    () => verifyPublishOrder(packages, ["build-user", "leaf", "codec", "encoder"]),
    /publish order violation: build-user has build dependency on leaf \(\^0\.4\.0\)/,
  );

  // Normal dependency on an unpublished workspace crate must fail.
  const badNormal = [
    { name: "leaf", dependencies: [{ name: "testkit", kind: null, req: "*", path: "../testkit" }] },
    { name: "testkit", dependencies: [] },
  ];
  assert.throws(
    () => verifyPublishOrder(badNormal, ["leaf"]),
    /publish order violation: leaf has normal dependency on testkit/,
  );

  // Missing dependencies metadata must fail closed.
  assert.throws(
    () => verifyPublishOrder([{ name: "leaf" }], ["leaf"]),
    /missing dependencies list/,
  );
});

function fullNightlyJobs() {
  return [
    { name: "families (jpeg) / gate", status: "completed", conclusion: "success" },
    { name: "families (webp) / gate", status: "completed", conclusion: "success" },
    { name: "families (jxl) / gate", status: "completed", conclusion: "success" },
    { name: "families (avif) / gate", status: "completed", conclusion: "success" },
    { name: "macos-workspace / workspace", status: "completed", conclusion: "success" },
    { name: "performance-smoke / smoke", status: "completed", conclusion: "success" },
    { name: "fuzz-smoke / fuzz", status: "completed", conclusion: "success" },
    { name: "fuzz-smoke / campaign", status: "completed", conclusion: "skipped" },
    { name: "kernel-bench (ubuntu-24.04)", status: "completed", conclusion: "success" },
    { name: "kernel-bench (ubuntu-24.04-arm)", status: "completed", conclusion: "success" },
    { name: "advisory-audit", status: "completed", conclusion: "success" },
    { name: "icc-exhaustive", status: "completed", conclusion: "success" },
    { name: "gate", status: "completed", conclusion: "success" },
  ];
}

function fullDeepJobs() {
  return [
    { name: "deep / families (jpeg) / gate", status: "completed", conclusion: "success" },
    { name: "deep / families (webp) / gate", status: "completed", conclusion: "success" },
    { name: "deep / families (jxl) / gate", status: "completed", conclusion: "success" },
    { name: "deep / families (avif) / gate", status: "completed", conclusion: "success" },
    { name: "deep / fuzz-campaign / transcode (ubuntu-latest, ASan)", status: "completed", conclusion: "success" },
    { name: "deep / gate", status: "completed", conclusion: "success" },
    { name: "gate", status: "completed", conclusion: "success" },
  ];
}

function makeRun({
  id = 100,
  run_number = 1,
  run_attempt = 1,
  event = "schedule",
  status = "completed",
  conclusion = "success",
  head_sha = "aaaa1111",
  created_at = "2026-12-10T02:00:00Z",
} = {}) {
  return { id, run_number, run_attempt, event, status, conclusion, head_sha, created_at };
}

test("buildReleaseMetadataAllowlist covers all workspace manifests and secondary lockfiles", () => {
  const allowlist = buildReleaseMetadataAllowlist(readRoot("Cargo.toml"));
  assert.ok(allowlist.has(".release-please-manifest.json"));
  assert.ok(allowlist.has("CHANGELOG.md"));
  assert.ok(allowlist.has("Cargo.toml"));
  assert.ok(allowlist.has("Cargo.lock"));
  assert.ok(allowlist.has("crates/ferrisma-kernels/Cargo.toml"));
  assert.ok(allowlist.has("codecs/libavif-rs/crates/aom/Cargo.toml"));
  assert.ok(allowlist.has("tools/xtask/Cargo.toml"));
  for (const lockfile of SECONDARY_LOCKFILES) {
    assert.ok(allowlist.has(lockfile), `allowlist missing secondary lockfile ${lockfile}`);
  }
  assert.equal(allowlist.has("src/lib.rs"), false);
  assert.equal(allowlist.has(".github/workflows/publish.yml"), false);
});

test("isFullWorkflowRun rejects partial single-component or wrong-tier dispatches", () => {
  const nightly = REQUIRED_WORKFLOWS.find((w) => w.id === "nightly");
  const deep = REQUIRED_WORKFLOWS.find((w) => w.id === "deep");

  assert.equal(isFullWorkflowRun(nightly, fullNightlyJobs()).ok, true);
  assert.equal(isFullWorkflowRun(deep, fullDeepJobs()).ok, true);

  // Missing, skipped, or failed advisory-audit / icc-exhaustive must fail closed.
  for (const requiredJob of ["advisory-audit", "icc-exhaustive"]) {
    const missingJob = fullNightlyJobs().filter((job) => job.name !== requiredJob);
    assert.equal(isFullWorkflowRun(nightly, missingJob).ok, false, `missing ${requiredJob} must fail`);

    const skippedJob = fullNightlyJobs().map((job) =>
      job.name === requiredJob ? { ...job, conclusion: "skipped" } : job,
    );
    assert.equal(isFullWorkflowRun(nightly, skippedJob).ok, false, `skipped ${requiredJob} must fail`);

    const failedJob = fullNightlyJobs().map((job) =>
      job.name === requiredJob ? { ...job, conclusion: "failure" } : job,
    );
    assert.equal(isFullWorkflowRun(nightly, failedJob).ok, false, `failed ${requiredJob} must fail`);
  }

  // Partial nightly dispatch (component=jpeg): misses other families and workspace/smoke jobs.
  const partialNightly = [
    { name: "families (jpeg) / gate", status: "completed", conclusion: "success" },
    { name: "macos-workspace", status: "completed", conclusion: "skipped" },
    { name: "fuzz-smoke", status: "completed", conclusion: "skipped" },
    { name: "performance-smoke", status: "completed", conclusion: "skipped" },
    { name: "gate", status: "completed", conclusion: "success" },
  ];
  assert.equal(isFullWorkflowRun(nightly, partialNightly).ok, false);

  // Partial deep dispatch (component=jxl): misses other families and skips fuzz-campaign.
  const partialDeep = [
    { name: "deep / families (jxl) / gate", status: "completed", conclusion: "success" },
    { name: "deep / fuzz-campaign", status: "completed", conclusion: "skipped" },
    { name: "deep / gate", status: "completed", conclusion: "success" },
    { name: "gate", status: "completed", conclusion: "success" },
  ];
  assert.equal(isFullWorkflowRun(deep, partialDeep).ok, false);
});

test("evaluateWorkflowRunsForSha handles pass, missing, failure, in_progress, ordering, and partial runs", () => {
  const nightly = REQUIRED_WORKFLOWS.find((w) => w.id === "nightly");
  const sha = "53c2ba75";
  const jobsById = new Map([
    [1, fullNightlyJobs()],
    [2, fullNightlyJobs()],
    [3, [{ name: "families (jpeg) / gate", status: "completed", conclusion: "success" }]],
  ]);
  const getJobs = (run) => jobsById.get(run.id) ?? [];

  // Missing runs -> fail.
  assert.equal(evaluateWorkflowRunsForSha(nightly, sha, [], getJobs).ok, false);

  // Single green full run -> pass.
  const pass = evaluateWorkflowRunsForSha(nightly, sha, [makeRun({ id: 1, head_sha: sha })], getJobs);
  assert.equal(pass.ok, true);
  assert.equal(pass.state, "success");

  // Newer failed run after earlier green run -> fail (even if input array is oldest-first).
  const newerFailed = evaluateWorkflowRunsForSha(
    nightly,
    sha,
    [
      makeRun({ id: 1, run_number: 10, head_sha: sha, conclusion: "success", created_at: "2026-12-10T02:00:00Z" }),
      makeRun({ id: 2, run_number: 11, head_sha: sha, conclusion: "failure", created_at: "2026-12-10T08:00:00Z" }),
    ],
    getJobs,
  );
  assert.equal(newerFailed.ok, false);
  assert.equal(newerFailed.state, "failed");

  // Newer in_progress run after earlier green run -> fail.
  const newerRunning = evaluateWorkflowRunsForSha(
    nightly,
    sha,
    [
      makeRun({ id: 1, run_number: 10, head_sha: sha, status: "completed", conclusion: "success", created_at: "2026-12-10T02:00:00Z" }),
      makeRun({ id: 2, run_number: 11, head_sha: sha, status: "in_progress", conclusion: null, created_at: "2026-12-10T08:00:00Z" }),
    ],
    getJobs,
  );
  assert.equal(newerRunning.ok, false);
  assert.equal(newerRunning.state, "in_progress");

  // Newer green full run after earlier failed run -> pass.
  const recovered = evaluateWorkflowRunsForSha(
    nightly,
    sha,
    [
      makeRun({ id: 1, run_number: 10, head_sha: sha, conclusion: "failure", created_at: "2026-12-10T02:00:00Z" }),
      makeRun({ id: 2, run_number: 11, head_sha: sha, conclusion: "success", created_at: "2026-12-10T08:00:00Z" }),
    ],
    getJobs,
  );
  assert.equal(recovered.ok, true);

  // Only a partial green dispatch -> fail.
  const partialOnly = evaluateWorkflowRunsForSha(
    nightly,
    sha,
    [makeRun({ id: 3, event: "workflow_dispatch", head_sha: sha, conclusion: "success" })],
    getJobs,
  );
  assert.equal(partialOnly.ok, false);
  assert.equal(partialOnly.state, "partial");

  // Earlier failed run + newer partial green dispatch -> fail (partial cannot clear a failure).
  const failedThenPartial = evaluateWorkflowRunsForSha(
    nightly,
    sha,
    [
      makeRun({ id: 1, run_number: 10, head_sha: sha, conclusion: "failure", created_at: "2026-12-10T02:00:00Z" }),
      makeRun({ id: 3, run_number: 11, event: "workflow_dispatch", head_sha: sha, conclusion: "success", created_at: "2026-12-10T08:00:00Z" }),
    ],
    getJobs,
  );
  assert.equal(failedThenPartial.ok, false);

  // Earlier full green run + newer partial green dispatch -> pass.
  const fullThenPartial = evaluateWorkflowRunsForSha(
    nightly,
    sha,
    [
      makeRun({ id: 1, run_number: 10, head_sha: sha, conclusion: "success", created_at: "2026-12-10T02:00:00Z" }),
      makeRun({ id: 3, run_number: 11, event: "workflow_dispatch", head_sha: sha, conclusion: "success", created_at: "2026-12-10T08:00:00Z" }),
    ],
    getJobs,
  );
  assert.equal(fullThenPartial.ok, true);
});

test("evaluateReleaseValidation enforces both Nightly and Deep on the same SHA and refuses fallback on release-commit failures", () => {
  const releaseSha = "0e9d7b40";
  const baseSha = "53c2ba75";
  const jobsByWorkflow = {
    "nightly.yml": fullNightlyJobs(),
    "deep.yml": fullDeepJobs(),
  };

  function runCase(runsByKey, fallbackSha = baseSha) {
    return evaluateReleaseValidation(
      { commitSha: releaseSha, fallbackSha, reason: fallbackSha ? "release-metadata-only" : "source changed" },
      (wf, sha) => runsByKey[`${wf.file}@${sha}`] ?? [],
      (wf) => jobsByWorkflow[wf.file],
    );
  }

  // Both green directly on releaseSha -> pass.
  const directPass = runCase(
    {
      "nightly.yml@0e9d7b40": [makeRun({ id: 1, head_sha: releaseSha })],
      "deep.yml@0e9d7b40": [makeRun({ id: 2, head_sha: releaseSha })],
    },
    null,
  );
  assert.equal(directPass.ok, true);
  assert.equal(directPass.validatedSha, releaseSha);

  // Release commit has no runs; pre-release baseSha has both green -> pass via fallbackSha.
  const fallbackPass = runCase({
    "nightly.yml@53c2ba75": [makeRun({ id: 1, head_sha: baseSha })],
    "deep.yml@53c2ba75": [makeRun({ id: 2, head_sha: baseSha })],
  });
  assert.equal(fallbackPass.ok, true);
  assert.equal(fallbackPass.validatedSha, baseSha);

  // Nightly green on baseSha, Deep missing -> fail.
  const deepMissing = runCase({
    "nightly.yml@53c2ba75": [makeRun({ id: 1, head_sha: baseSha })],
  });
  assert.equal(deepMissing.ok, false);
  assert.match(deepMissing.reason, /deep\.yml/);

  // Deep green on baseSha, Nightly failed -> fail.
  const nightlyFailed = runCase({
    "nightly.yml@53c2ba75": [makeRun({ id: 1, head_sha: baseSha, conclusion: "failure" })],
    "deep.yml@53c2ba75": [makeRun({ id: 2, head_sha: baseSha })],
  });
  assert.equal(nightlyFailed.ok, false);
  assert.match(nightlyFailed.reason, /nightly\.yml/);

  // Split SHAs (nightly on releaseSha, deep only on baseSha) -> fail (must match one SHA).
  const splitSha = runCase({
    "nightly.yml@0e9d7b40": [makeRun({ id: 1, head_sha: releaseSha })],
    "deep.yml@53c2ba75": [makeRun({ id: 2, head_sha: baseSha })],
  });
  assert.equal(splitSha.ok, false);

  // ReleaseSha itself failed Nightly while baseSha was green -> fail (never ignore failure on releaseSha).
  const releaseFailed = runCase({
    "nightly.yml@0e9d7b40": [makeRun({ id: 3, head_sha: releaseSha, conclusion: "failure" })],
    "nightly.yml@53c2ba75": [makeRun({ id: 1, head_sha: baseSha })],
    "deep.yml@53c2ba75": [makeRun({ id: 2, head_sha: baseSha })],
  });
  assert.equal(releaseFailed.ok, false);
  assert.match(releaseFailed.reason, /0e9d7b40/);

  // Non-release commit (fallbackSha is null) even if baseSha is green -> fail.
  const noFallback = runCase(
    {
      "nightly.yml@53c2ba75": [makeRun({ id: 1, head_sha: baseSha })],
      "deep.yml@53c2ba75": [makeRun({ id: 2, head_sha: baseSha })],
    },
    null,
  );
  assert.equal(noFallback.ok, false);
  assert.match(noFallback.reason, /source changed/);
});

test("resolveValidationCandidatesForCommit resolves metadata-only release bumps and fails closed otherwise", () => {
  const allowlist = buildReleaseMetadataAllowlist(readRoot("Cargo.toml"));

  // 1. Two-commit rebase-merged Release Please PR (pin-restore on top of release commit).
  const rebaseGraph = new Map([
    [
      "pin-sha",
      {
        sha: "pin-sha",
        subject: "chore: preserve exact internal dependency pins",
        parents: ["rp-sha"],
        changedFiles: ["Cargo.toml"],
      },
    ],
    [
      "rp-sha",
      {
        sha: "rp-sha",
        subject: "chore(main): release ferrisma 0.3.0",
        parents: ["main-sha"],
        changedFiles: [".release-please-manifest.json", "CHANGELOG.md", "Cargo.toml", "Cargo.lock", "fuzz/Cargo.lock"],
      },
    ],
  ]);
  const rebaseResolved = resolveValidationCandidatesForCommit("pin-sha", (s) => rebaseGraph.get(s), allowlist);
  assert.equal(rebaseResolved.commitSha, "pin-sha");
  assert.equal(rebaseResolved.fallbackSha, "main-sha");

  // 2. Single-commit squash-merged Release Please PR.
  const squashGraph = new Map([
    [
      "squash-sha",
      {
        sha: "squash-sha",
        subject: "chore(main): release ferrisma 0.3.0 (#373)",
        parents: ["main-sha"],
        changedFiles: [".release-please-manifest.json", "CHANGELOG.md", "Cargo.toml"],
      },
    ],
  ]);
  const squashResolved = resolveValidationCandidatesForCommit("squash-sha", (s) => squashGraph.get(s), allowlist);
  assert.equal(squashResolved.fallbackSha, "main-sha");

  // 3. Merge commit of a Release Please PR.
  const mergeGraph = new Map([
    [
      "merge-sha",
      {
        sha: "merge-sha",
        subject: "Merge pull request #373 from sebastian-software/release-please--branches--main--components--ferrisma",
        parents: ["main-sha", "pr-tip-sha"],
        changedFiles: [".release-please-manifest.json", "CHANGELOG.md", "Cargo.toml"],
      },
    ],
  ]);
  const mergeResolved = resolveValidationCandidatesForCommit("merge-sha", (s) => mergeGraph.get(s), allowlist);
  assert.equal(mergeResolved.fallbackSha, "main-sha");

  // 4. Release commit touching a source file -> fail closed (no fallback).
  const dirtyReleaseGraph = new Map([
    [
      "dirty-sha",
      {
        sha: "dirty-sha",
        subject: "chore(main): release ferrisma 0.3.0",
        parents: ["main-sha"],
        changedFiles: [".release-please-manifest.json", "CHANGELOG.md", "Cargo.toml", "src/lib.rs"],
      },
    ],
  ]);
  const dirtyResolved = resolveValidationCandidatesForCommit("dirty-sha", (s) => dirtyReleaseGraph.get(s), allowlist);
  assert.equal(dirtyResolved.fallbackSha, null);
  assert.match(dirtyResolved.reason, /src\/lib\.rs/);

  // 5. Ordinary non-release commit touching Cargo.toml -> fail closed (never skips non-release commits).
  const depBumpGraph = new Map([
    [
      "dep-sha",
      {
        sha: "dep-sha",
        subject: "chore(deps): update libc",
        parents: ["main-sha"],
        changedFiles: ["Cargo.toml", "Cargo.lock"],
      },
    ],
  ]);
  const depResolved = resolveValidationCandidatesForCommit("dep-sha", (s) => depBumpGraph.get(s), allowlist);
  assert.equal(depResolved.fallbackSha, null);

  // 6. Pin-restore commit not directly above a Release Please commit -> fail closed.
  const strayPinGraph = new Map([
    [
      "stray-pin",
      {
        sha: "stray-pin",
        subject: "chore: preserve exact internal dependency pins",
        parents: ["feat-sha"],
        changedFiles: ["Cargo.toml"],
      },
    ],
    [
      "feat-sha",
      {
        sha: "feat-sha",
        subject: "feat(jxl): add encoder hook",
        parents: ["main-sha"],
        changedFiles: ["src/lib.rs"],
      },
    ],
  ]);
  const strayPinResolved = resolveValidationCandidatesForCommit("stray-pin", (s) => strayPinGraph.get(s), allowlist);
  assert.equal(strayPinResolved.fallbackSha, null);
});

test("resolveValidationCandidatesForPr resolves clean release PRs and fails closed on source edits or stale bases", () => {
  const allowlist = buildReleaseMetadataAllowlist(readRoot("Cargo.toml"));

  const clean = resolveValidationCandidatesForPr(
    "base-sha",
    "head-sha",
    {
      isBaseAncestor: true,
      changedFiles: [".release-please-manifest.json", "CHANGELOG.md", "Cargo.toml", "Cargo.lock"],
      commits: [
        { sha: "c1", subject: "chore(main): release ferrisma 0.3.0" },
        { sha: "c2", subject: "chore: preserve exact internal dependency pins" },
      ],
    },
    allowlist,
  );
  assert.equal(clean.fallbackSha, "base-sha");

  const touchesSource = resolveValidationCandidatesForPr(
    "base-sha",
    "head-sha",
    {
      isBaseAncestor: true,
      changedFiles: [".release-please-manifest.json", "src/pipeline.rs"],
      commits: [{ sha: "c1", subject: "chore(main): release ferrisma 0.3.0" }],
    },
    allowlist,
  );
  assert.equal(touchesSource.fallbackSha, null);
  assert.match(touchesSource.reason, /src\/pipeline\.rs/);

  const staleBase = resolveValidationCandidatesForPr(
    "base-sha",
    "head-sha",
    {
      isBaseAncestor: false,
      changedFiles: [".release-please-manifest.json"],
      commits: [{ sha: "c1", subject: "chore(main): release ferrisma 0.3.0" }],
    },
    allowlist,
  );
  assert.equal(staleBase.fallbackSha, null);
  assert.match(staleBase.reason, /not based on/);

  const unexpectedCommit = resolveValidationCandidatesForPr(
    "base-sha",
    "head-sha",
    {
      isBaseAncestor: true,
      changedFiles: [".release-please-manifest.json", "Cargo.toml"],
      commits: [
        { sha: "c1", subject: "chore(main): release ferrisma 0.3.0" },
        { sha: "c2", subject: "fix: tweak Cargo.toml feature" },
      ],
    },
    allowlist,
  );
  assert.equal(unexpectedCommit.fallbackSha, null);
  assert.match(unexpectedCommit.reason, /unexpected commit/);
});

test("selectPushReleaseTargets leaves ordinary pushes unblocked and gates release pushes", () => {
  const normalPush = selectPushReleaseTargets({
    pushAfter: "aaaa",
    pushChangedFiles: ["src/lib.rs"],
    pendingMergedPrs: [],
  });
  assert.deepEqual(normalPush, { shouldGate: false, targets: [] });

  const mergedReleasePush = selectPushReleaseTargets({
    pushAfter: "0e9d7b40",
    pushChangedFiles: [".release-please-manifest.json", "CHANGELOG.md", "Cargo.toml"],
    pendingMergedPrs: [{ number: 373, mergeCommitSha: "0e9d7b40", title: "chore(main): release ferrisma 0.3.0" }],
  });
  assert.deepEqual(mergedReleasePush, { shouldGate: true, targets: ["0e9d7b40"] });

  const laterPushWhilePending = selectPushReleaseTargets({
    pushAfter: "bbbb",
    pushChangedFiles: ["src/lib.rs"],
    pendingMergedPrs: [{ number: 373, mergeCommitSha: "0e9d7b40", title: "chore(main): release ferrisma 0.3.0" }],
  });
  assert.deepEqual(laterPushWhilePending, { shouldGate: true, targets: ["0e9d7b40"] });

  const directManifestBump = selectPushReleaseTargets({
    pushAfter: "cccc",
    pushChangedFiles: [".release-please-manifest.json"],
    pendingMergedPrs: [],
  });
  assert.deepEqual(directManifestBump, { shouldGate: true, targets: ["cccc"] });

  assert.throws(
    () =>
      selectPushReleaseTargets({
        pushAfter: "dddd",
        pushChangedFiles: [],
        pendingMergedPrs: [{ number: 373, mergeCommitSha: null, title: "chore(main): release ferrisma 0.3.0" }],
      }),
    /merge_commit_sha/,
  );
});

test("publish.yml and ci.yml enforce the Nightly and Deep release validation gate", () => {
  const publishWorkflow = readRoot(".github/workflows/publish.yml");
  assert.match(publishWorkflow, /^permissions:\n  contents: read\n/m);
  assert.match(publishWorkflow, /node scripts\/release\/verify-release-validation\.mjs --mode push/);
  assert.match(publishWorkflow, /release-please:\n\s+name: release please\n\s+needs: release-gate/);
  assert.match(publishWorkflow, /node scripts\/release\/verify-release-validation\.mjs --mode commit/);

  const ciWorkflow = readRoot(".github/workflows/ci.yml");
  assert.match(ciWorkflow, /startsWith\(github\.head_ref, 'release-please--'\)/);
  assert.match(ciWorkflow, /node scripts\/release\/verify-release-validation\.mjs --mode pr/);
  assert.match(ciWorkflow, /RELEASE_GATE: \$\{\{ needs\.release-gate\.result \}\}/);
  assert.match(ciWorkflow, /check "\$RELEASE_PR" "\$RELEASE_GATE"/);
});

test("deep tier wires the five weekly codec workflows through nightly-family.yml and watches AVIF port sources", () => {
  const familyWorkflow = readRoot(".github/workflows/nightly-family.yml");
  const expectedCalls = [
    { job: "jxl-sanitizers", family: "jxl", file: "jxl-sanitizers.yml", env: "JXL_SANITIZERS" },
    { job: "avif-sanitizers", family: "avif", file: "avif-sanitizers.yml", env: "AVIF_SANITIZERS" },
    { job: "avif-fuzztest", family: "avif", file: "avif-fuzztest.yml", env: "AVIF_FUZZTEST" },
    { job: "avif-mp4box-golden", family: "avif", file: "avif-mp4box-golden.yml", env: "AVIF_MP4BOX_GOLDEN" },
    { job: "avif-compliance-warden", family: "avif", file: "avif-compliance-warden.yml", env: "AVIF_COMPLIANCE_WARDEN" },
  ];

  for (const { job, family, file, env } of expectedCalls) {
    assert.match(
      familyWorkflow,
      new RegExp(`uses: \\./\\.github/workflows/${file.replace(".", "\\.")}`),
      `nightly-family.yml must invoke ${file}`,
    );
    assert.match(
      familyWorkflow,
      new RegExp(`${env}: \\$\\{\\{ needs\\.${job}\\.result \\}\\}`),
      `nightly-family.yml gate must inspect ${job}`,
    );
    assert.match(
      familyWorkflow,
      new RegExp(`check ${family} deep "\\$${env}"`),
      `nightly-family.yml gate must enforce ${job} at deep tier`,
    );

    const wf = readRoot(`.github/workflows/${file}`);
    assert.match(wf, /^\s+workflow_call:/m, `${file} must support workflow_call`);
    assert.doesNotMatch(
      wf,
      /^\s+schedule:/m,
      `${file} must not keep an unmonitored standalone schedule outside deep.yml`,
    );
  }

  const requiredAvifSourcePaths = [
    "codecs/libavif-rs/Cargo.toml",
    "codecs/libavif-rs/build.rs",
    "codecs/libavif-rs/src/**",
    "codecs/libavif-rs/crates/aom/**",
    "codecs/libavif-rs/crates/dav1d/**",
    "codecs/libavif-rs/crates/dav1d-kernels/**",
    "codecs/libavif-rs/crates/sharpyuv/**",
    "crates/libsharpyuv-core/**",
  ];
  for (const file of [
    "avif-sanitizers.yml",
    "avif-fuzztest.yml",
    "avif-mp4box-golden.yml",
    "avif-compliance-warden.yml",
  ]) {
    const wf = readRoot(`.github/workflows/${file}`);
    for (const sourcePath of requiredAvifSourcePaths) {
      assert.ok(
        wf.includes(`- ${sourcePath}`),
        `${file} pull_request.paths must include ${sourcePath}`,
      );
    }
  }
});

test("check-conventional-commits validates PR subjects and skips merge commits", () => {
  for (const type of ALLOWED_TYPES) {
    assert.equal(isValidConventionalSubject(`${type}: concise summary`), true);
    assert.equal(isValidConventionalSubject(`${type}(scope): scoped summary`), true);
    assert.equal(isValidConventionalSubject(`${type}(scope)!: breaking summary`), true);
  }
  assert.equal(isValidConventionalSubject("chore(main): release ferrisma 0.3.0"), true);
  assert.equal(isValidConventionalSubject("ci(deps): update github actions"), true);
  assert.equal(isValidConventionalSubject("fix(webp): handle multiline\n\nbody line"), true);

  for (const bad of [
    "",
    "Update README",
    "Fix: uppercase type",
    "feat:missing space",
    "feat(): empty scope",
    "feat( scope ): padded scope",
    "feat: ",
    "fixup! fix(webp): squash me",
    "wip: not a conventional type",
  ]) {
    assert.equal(isValidConventionalSubject(bad), false, `expected invalid: ${JSON.stringify(bad)}`);
  }

  const outcome = validatePullRequestCommits([
    { sha: "111111111111", parents: [{ sha: "0000" }], subject: "fix(ci): harden permissions" },
    {
      sha: "222222222222",
      parents: [{ sha: "1111" }, { sha: "aaaa" }],
      subject: "Merge branch 'main' into feature",
    },
    { sha: "333333333333", parents: [{ sha: "2222" }], subject: "docs: update validation guide" },
  ]);
  assert.equal(outcome.ok, true);
  assert.equal(outcome.checkedCount, 2);
  assert.deepEqual(outcome.invalid, []);

  const rejected = validatePullRequestCommits([
    { sha: "111111111111", parents: [{ sha: "0000" }], subject: "feat(ci): valid subject" },
    { sha: "444444444444", parents: [{ sha: "1111" }], subject: "WIP tweak" },
  ]);
  assert.equal(rejected.ok, false);
  assert.equal(rejected.truncated, false);
  assert.equal(rejected.checkedCount, 2);
  assert.deepEqual(rejected.invalid, [{ sha: "444444444444", subject: "WIP tweak" }]);

  // Truncated GitHub PR commits API response (>250 commits) must fail closed.
  const truncated = validatePullRequestCommits(
    [{ sha: "111111111111", parents: [{ sha: "0000" }], subject: "feat(ci): valid subject" }],
    { expectedCount: 251 },
  );
  assert.equal(truncated.ok, false);
  assert.equal(truncated.truncated, true);
  assert.equal(truncated.fetchedCount, 1);
  assert.equal(truncated.expectedCount, 251);

  const exactCount = validatePullRequestCommits(
    [{ sha: "111111111111", parents: [{ sha: "0000" }], subject: "feat(ci): valid subject" }],
    { expectedCount: 1 },
  );
  assert.equal(exactCount.ok, true);
  assert.equal(exactCount.truncated, false);
});

test("CI hygiene contracts: commit checks, Renovate overrides, smoke permissions, and nightly gates", () => {
  const ccWorkflow = readRoot(".github/workflows/conventional-commits.yml");
  assert.match(ccWorkflow, /validateSingleCommit:\s*true/);
  assert.match(ccWorkflow, /node scripts\/release\/check-conventional-commits\.mjs/);

  const renovate = JSON.parse(readRoot("renovate.json"));
  assert.equal(renovate.lockFileMaintenance?.enabled, true);
  const ciTypeRule = renovate.packageRules.find(
    (rule) =>
      rule.semanticCommitType === "ci" &&
      Array.isArray(rule.matchManagers) &&
      rule.matchManagers.includes("github-actions"),
  );
  assert.ok(ciTypeRule, "renovate.json must set semanticCommitType 'ci' for github-actions");
  const homepageTypeRule = renovate.packageRules.find(
    (rule) =>
      rule.semanticCommitType === "chore" &&
      Array.isArray(rule.matchManagers) &&
      rule.matchManagers.includes("npm") &&
      Array.isArray(rule.matchFileNames) &&
      rule.matchFileNames.includes("homepage/**"),
  );
  assert.ok(homepageTypeRule, "renovate.json must set semanticCommitType 'chore' for homepage npm");

  for (const smoke of ["m1-fuzz-smoke.yml", "m1-performance-smoke.yml"]) {
    const wf = readRoot(`.github/workflows/${smoke}`);
    assert.match(wf, /^permissions:\n  contents: read\n/m, `${smoke} must declare minimal permissions`);
    const checkouts = wf.match(/uses: actions\/checkout@[0-9a-f]{40}/g) ?? [];
    const noPersist = wf.match(/persist-credentials:\s*false/g) ?? [];
    assert.ok(checkouts.length > 0, `${smoke} should check out the repository`);
    assert.equal(
      noPersist.length,
      checkouts.length,
      `${smoke} must set persist-credentials: false on every checkout`,
    );
  }

  const nightlyWorkflow = readRoot(".github/workflows/nightly.yml");
  assert.match(nightlyWorkflow, /cargo audit --deny warnings/);
  assert.match(
    nightlyWorkflow,
    /cargo test --release --locked -p ferrisma --lib --features icc -- --ignored --exact cms::tests::channel_table_exhaustive_deviation/,
  );
  assert.match(nightlyWorkflow, /AUDIT: \$\{\{ needs\.advisory-audit\.result \}\}/);
  assert.match(nightlyWorkflow, /ICC: \$\{\{ needs\.icc-exhaustive\.result \}\}/);
});
