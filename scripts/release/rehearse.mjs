// Offline Release Please rehearsal for Ferrisma's active root configuration.
//
// Runs the real Release Please Manifest, strategies, plugins, and updaters
// against this checkout's active `release-please-config.json`,
// `.release-please-manifest.json`, workspace manifests, and secondary
// lockfiles with synthetic commit histories. Builds no GitHub client, opens no
// pull request, creates no tag, and publishes nothing.
//
// Usage (from the repository root, with release-please 17.6.0 installed in a
// directory outside the repository, see docs/release-automation.md):
//
//   node scripts/release/rehearse.mjs <node_modules>
//   node scripts/release/rehearse.mjs <node_modules> --without-post-step
//
// Exit status 0: every scenario produced the expected versions, preserved every
// publish flag, kept every workspace and secondary lockfile in sync, and
// preserved the five exact (`=`) engine pins after `preserve-exact-pins.mjs`.
// `--without-post-step` is the negative control and must exit 1.

import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { EXACT_PINS, preserveExactPins } from "./preserve-exact-pins.mjs";

const [nodeModules, option] = process.argv.slice(2);
if (!nodeModules || ![undefined, "--without-post-step"].includes(option)) {
  console.error("usage: rehearse.mjs <node_modules dir> [--without-post-step]");
  process.exit(2);
}

const postStep = option !== "--without-post-step";
const require = createRequire(join(resolve(nodeModules), "rehearsal.js"));
const { Manifest, setLogger } = require("release-please");
const TOML = require("@iarna/toml");
const rpVersion = require("release-please/package.json").version;

const root = process.cwd();
const quiet = Object.fromEntries(
  ["info", "debug", "trace", "warn", "error"].map((n) => [n, () => {}]),
);
const warnings = [];
const capture = { ...quiet, warn: (...a) => warnings.push(a.join(" ")) };

function readRepoFiles() {
  const read = (f) => readFileSync(resolve(root, f), "utf8");
  const cargo = TOML.parse(read("Cargo.toml"));
  const config = JSON.parse(read("release-please-config.json"));
  const paths = new Set(["Cargo.toml", "Cargo.lock", "CHANGELOG.md"]);
  for (const member of cargo.workspace.members) {
    if (member !== ".") paths.add(`${member}/Cargo.toml`);
  }
  for (const [pkgPath, pkg] of Object.entries(config.packages)) {
    for (const entry of pkg["extra-files"] ?? []) {
      const p = entry.path.startsWith("/")
        ? entry.path.slice(1)
        : pkgPath === "."
          ? entry.path
          : `${pkgPath}/${entry.path}`;
      paths.add(p);
    }
  }
  const files = new Map(
    [...paths].filter((p) => existsSync(resolve(root, p))).map((p) => [p, read(p)]),
  );
  files.set("release-please-config.json", read("release-please-config.json"));
  files.set(".release-please-manifest.json", read(".release-please-manifest.json"));
  return files;
}

function workspacePackages(files) {
  const cargo = TOML.parse(files.get("Cargo.toml"));
  const out = new Map(cargo.package ? [[cargo.package.name, "."]] : []);
  for (const member of cargo.workspace.members) {
    if (member === ".") continue;
    out.set(TOML.parse(files.get(`${member}/Cargo.toml`)).package.name, member);
  }
  return out;
}

function publishMap(files, packages) {
  const out = new Map();
  for (const [name, path] of packages) {
    const file = path === "." ? "Cargo.toml" : `${path}/Cargo.toml`;
    out.set(name, JSON.stringify(TOML.parse(files.get(file)).package.publish));
  }
  return out;
}

function tagFor(config, pkgPath, version) {
  const pkg = config.packages[pkgPath];
  const component = pkg.component;
  const withComponent = pkg["include-component-in-tag"] ?? config["include-component-in-tag"] ?? true;
  return withComponent ? `${component}-v${version}` : `v${version}`;
}

async function proposeAll(files, history) {
  setLogger(capture);
  const config = JSON.parse(files.get("release-please-config.json"));
  const manifest = JSON.parse(files.get(".release-please-manifest.json"));
  const github = {
    repository: { owner: "sebastian-software", repo: "ferrisma", defaultBranch: "main" },
    async getFileJson(file) {
      return JSON.parse(files.get(file));
    },
    async getFileContentsOnBranch(file) {
      if (!files.has(file)) {
        const err = new Error(`not found: ${file}`);
        err.name = "FileNotFoundError";
        throw err;
      }
      return {
        parsedContent: files.get(file),
        content: Buffer.from(files.get(file)).toString("base64"),
        sha: "a".repeat(40),
      };
    },
    async findFilesByGlobAndRef(glob, _ref, prefix) {
      const base = prefix === undefined || prefix === "." ? "" : `${prefix}/`;
      const keys = [...files.keys()].filter((f) => f.startsWith(base)).map((f) => f.slice(base.length));
      if (!glob.includes("*")) {
        return keys.some((f) => f === glob || f.startsWith(`${glob}/`)) ? [glob] : [];
      }
      const re = new RegExp(
        `^${glob.split("*").map((s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("[^/]*")}$`,
      );
      return keys.filter((f) => re.test(f));
    },
    async *releaseIterator() {
      for (const [pkgPath, version] of Object.entries(manifest)) {
        yield { tagName: tagFor(config, pkgPath, version), sha: "a".repeat(40), notes: "baseline" };
      }
    },
    async *tagIterator() {},
    async *mergeCommitIterator() {
      for (const [i, c] of history.entries()) {
        yield { sha: `${i + 1}`.padStart(40, "b"), message: c.message, files: c.files };
      }
      yield {
        sha: "a".repeat(40),
        message: "chore: preceding release commit",
        files: [],
      };
    },
  };
  const m = await Manifest.fromManifest(
    github,
    "main",
    "release-please-config.json",
    ".release-please-manifest.json",
    { logger: capture },
  );
  return m.buildPullRequests();
}

async function propose(files, history) {
  const candidates = await proposeAll(files, history);
  if (candidates.length !== 1) {
    throw new Error(`expected exactly one release pull request, got ${candidates.length}`);
  }
  const pr = candidates[0];
  const updated = new Map(files);
  for (const u of pr.updates) {
    if (!updated.has(u.path) && !u.createIfMissing) {
      warnings.push(`update for missing file skipped: ${u.path}`);
      continue;
    }
    updated.set(u.path, u.updater.updateContent(updated.get(u.path), quiet));
  }
  const raw = new Map(updated);
  if (postStep) {
    const { content } = preserveExactPins(updated.get("Cargo.toml"), (p) => updated.get(p));
    updated.set("Cargo.toml", content);
  }
  return { files: updated, raw, title: pr.title.toString(), paths: pr.updates.map((u) => u.path) };
}

function exactPinRequirements(files) {
  const parsed = TOML.parse(files.get("Cargo.toml"));
  return Object.keys(EXACT_PINS).map((name) => [name, parsed.dependencies?.[name]?.version]);
}

function audit(files, packages, expectedPublish, expected) {
  const findings = [];
  const versions = new Map();
  for (const [name, path] of packages) {
    const file = path === "." ? "Cargo.toml" : `${path}/Cargo.toml`;
    versions.set(name, TOML.parse(files.get(file)).package.version);
  }
  for (const [name, want] of Object.entries(expected)) {
    if (versions.get(name) !== want) {
      findings.push(`${name}: package version ${versions.get(name)}, expected ${want}`);
    }
  }
  for (const [name, path] of packages) {
    const file = path === "." ? "Cargo.toml" : `${path}/Cargo.toml`;
    const parsed = TOML.parse(files.get(file));
    if (JSON.stringify(parsed.package.publish) !== expectedPublish.get(name)) {
      findings.push(`${name}: publish flag changed`);
    }
    for (const kind of ["dependencies", "dev-dependencies", "build-dependencies"]) {
      for (const [key, dep] of Object.entries(parsed[kind] ?? {})) {
        if (typeof dep !== "object" || dep.path === undefined) continue;
        const target = dep.package ?? key;
        if (!versions.has(target) || dep.version === undefined) continue;
        const req = dep.version.replace(/^[=^]/, "");
        if (req !== versions.get(target)) {
          findings.push(
            `${name}: ${kind}.${key}${dep.package ? ` (package ${dep.package})` : ""} requires ${dep.version}, but ${target} is ${versions.get(target)}`,
          );
        }
      }
    }
  }
  for (const [name, req] of exactPinRequirements(files)) {
    if (!req?.startsWith("=")) {
      findings.push(`ferrisma: dependencies.${name} requires ${req}, not an exact (=) pin`);
    }
  }
  for (const lock of [...files.keys()].filter((f) => f.endsWith("Cargo.lock"))) {
    for (const p of TOML.parse(files.get(lock)).package ?? []) {
      if (p.source || !versions.has(p.name)) continue;
      if (p.version !== versions.get(p.name)) {
        findings.push(`${lock}: ${p.name} ${p.version}, manifest says ${versions.get(p.name)}`);
      }
    }
  }
  return { findings, versions };
}

function bumpVersion(version, kind) {
  const [major, minor, patch] = version.split(".").map(Number);
  if (kind === "patch") return `${major}.${minor}.${patch + 1}`;
  if (kind === "minor") return `${major}.${minor + 1}.0`;
  if (kind === "major") return `${major + 1}.0.0`;
  throw new Error(`unknown bump kind: ${kind}`);
}

const base = readRepoFiles();
const packages = workspacePackages(base);
const expectedPublish = publishMap(base, packages);
const manifest = JSON.parse(base.get(".release-please-manifest.json"));
const currentVersion = manifest["."];
const all = [...packages.keys()];
const sharedAll = (v) => Object.fromEntries(all.map((n) => [n, v]));
let failed = false;

function report(label, result, expected) {
  const { findings, versions } = audit(result.files, packages, expectedPublish, expected);
  console.log(`\n## ${label}\n${result.title}`);
  console.log([...versions].map(([n, v]) => `  ${n} ${v}`).join("\n"));
  for (const f of findings) console.log(`  FINDING: ${f}`);
  if (findings.length) failed = true;
}

console.log(`release-please ${rpVersion}, active release-please-config.json (base ${currentVersion})`);

const before = exactPinRequirements(base).filter(([, req]) => !req?.startsWith("="));
if (before.length) {
  console.log(
    `\nFINDING: the checkout's engine manifest is not exactly pinned: ${before.map(([n, r]) => `${n} ${r}`).join(", ")}`,
  );
  failed = true;
}

function reportRawPins(label, result) {
  const dropped = exactPinRequirements(result.raw).filter(([, req]) => !req?.startsWith("="));
  console.log(
    `  ${label}: Release Please ${dropped.length ? `dropped the = of ${dropped.length} pin(s); the post-step restored them` : "kept every = pin"}`,
  );
}

const nextPatch = bumpVersion(currentVersion, "patch");
const nextMinor = bumpVersion(currentVersion, "minor");
const nextMajor = bumpVersion(currentVersion, "major");

for (const [label, message, file, want] of [
  ["fix in a port", "fix(webp): reject a truncated VP8L header", "codecs/libwebp-rs/src/lib.rs", nextPatch],
  ["feature", "feat(jxl): admit a new encoder profile", "codecs/libjxl-rs/src/lib.rs", nextMinor],
  ["breaking change below 1.0", "feat(pipeline)!: tighten the recipe contract", "src/pipeline.rs", nextMinor],
]) {
  const proposed = await propose(base, [{ message, files: [file] }]);
  report(label, proposed, sharedAll(want));
  reportRawPins("exact pins", proposed);
}

// Excluded-path commits (homepage, docs, CI, benchmarks, experiments) must not
// propose a crate release or appear in CHANGELOG.md when paired with a crate fix.
const excludedOnly = await proposeAll(base, [
  { message: "feat(homepage): expand quality calibration explorer", files: ["homepage/app/ferrisma.ts"] },
  { message: "fix(bench): raise rustc version probe timeout", files: ["scripts/bench/compare.py"] },
  { message: "fix(ci): update workflow permissions", files: [".github/workflows/ci.yml", "scripts/ci/report_failed_jobs.py"] },
  { message: "feat(docs): add architecture diagram", files: ["docs/architecture.md"] },
  { message: "feat(exp): prototype tiled shader", files: ["experiments/gpu-resample/src/main.rs"] },
]);
const excludedIgnored = excludedOnly.length === 0;
console.log(
  `\n## excluded-only commits propose no release PR: ${excludedIgnored ? "confirmed" : `NOT confirmed (got ${excludedOnly.length})`}`,
);
if (!excludedIgnored) failed = true;

const mixed = await propose(base, [
  { message: "feat(homepage): expand quality calibration explorer", files: ["homepage/app/ferrisma.ts"] },
  { message: "fix(webp): reject a truncated VP8L header", files: ["codecs/libwebp-rs/src/lib.rs"] },
]);
report("mixed excluded + crate fix (patch only)", mixed, sharedAll(nextPatch));
const changelog = mixed.files.get("CHANGELOG.md") ?? "";
if (changelog.includes("quality calibration explorer")) {
  console.log("  FINDING: excluded homepage commit leaked into CHANGELOG.md");
  failed = true;
}

// Negative control: disabling bump-minor-pre-major must propose a major bump on breaking changes.
const noPreMajor = new Map(base);
const cfg = JSON.parse(base.get("release-please-config.json"));
cfg["bump-minor-pre-major"] = false;
noPreMajor.set("release-please-config.json", JSON.stringify(cfg));
const drift = await propose(
  noPreMajor,
  [{ message: "feat(pipeline)!: tighten the recipe contract", files: ["src/pipeline.rs"] }],
);
const drifted = drift.title.includes(nextMajor);
console.log(
  `\n## negative control: without bump-minor-pre-major a breaking change proposes ${nextMajor}: ${drifted ? "confirmed" : "NOT confirmed"}`,
);
if (!drifted) failed = true;

if (warnings.length) {
  console.log("\n## library warnings");
  for (const w of [...new Set(warnings)]) console.log(`  ${w}`);
}
console.log(failed ? "\nRESULT: findings above" : "\nRESULT: clean");
process.exit(failed ? 1 : 0);
