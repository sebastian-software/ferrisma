#!/usr/bin/env node
"use strict";

// Generate or verify per-platform npm package manifests under bindings/node/npm/<target>/.

const fs = require("node:fs");
const path = require("node:path");

const BINDING_DIR = path.resolve(__dirname, "..");
const ROOT_PKG_PATH = path.join(BINDING_DIR, "package.json");

const PLATFORMS = [
  {
    tag: "darwin-arm64",
    os: ["darwin"],
    cpu: ["arm64"],
    description: "Prebuilt macOS ARM64 native binding for ferrisma",
  },
  {
    tag: "linux-arm64-gnu",
    os: ["linux"],
    cpu: ["arm64"],
    libc: ["glibc"],
    description: "Prebuilt Linux ARM64 (glibc) native binding for ferrisma",
  },
  {
    tag: "linux-arm64-musl",
    os: ["linux"],
    cpu: ["arm64"],
    libc: ["musl"],
    description: "Prebuilt Linux ARM64 (musl) native binding for ferrisma",
  },
  {
    tag: "linux-x64-gnu",
    os: ["linux"],
    cpu: ["x64"],
    libc: ["glibc"],
    description: "Prebuilt Linux x86-64 (glibc) native binding for ferrisma",
  },
  {
    tag: "linux-x64-musl",
    os: ["linux"],
    cpu: ["x64"],
    libc: ["musl"],
    description: "Prebuilt Linux x86-64 (musl) native binding for ferrisma",
  },
  {
    tag: "win32-x64-msvc",
    os: ["win32"],
    cpu: ["x64"],
    description: "Prebuilt Windows x86-64 (MSVC) native binding for ferrisma",
  },
];

function buildManifest(rootPkg, spec) {
  const binary = `ferrisma.${spec.tag}.node`;
  const manifest = {
    name: `@ferrisma/${spec.tag}`,
    version: rootPkg.version,
    description: spec.description,
    os: spec.os,
    cpu: spec.cpu,
  };
  if (spec.libc) {
    manifest.libc = spec.libc;
  }
  manifest.main = binary;
  manifest.files = [binary];
  manifest.license = rootPkg.license;
  manifest.repository = rootPkg.repository;
  manifest.engines = rootPkg.engines;
  return `${JSON.stringify(manifest, null, 2)}\n`;
}

function main() {
  const check = process.argv.includes("--check");
  const rootPkg = JSON.parse(fs.readFileSync(ROOT_PKG_PATH, "utf8"));

  const expectedOptional = {};
  for (const spec of PLATFORMS) {
    expectedOptional[`@ferrisma/${spec.tag}`] = rootPkg.version;
  }
  const actualOptional = rootPkg.optionalDependencies || {};
  if (JSON.stringify(expectedOptional) !== JSON.stringify(actualOptional)) {
    if (check) {
      throw new Error(
        `bindings/node/package.json optionalDependencies out of sync.\nExpected: ${JSON.stringify(expectedOptional)}\nActual:   ${JSON.stringify(actualOptional)}`,
      );
    }
    rootPkg.optionalDependencies = expectedOptional;
    fs.writeFileSync(ROOT_PKG_PATH, `${JSON.stringify(rootPkg, null, 2)}\n`);
  }

  for (const spec of PLATFORMS) {
    const dir = path.join(BINDING_DIR, "npm", spec.tag);
    const pkgPath = path.join(dir, "package.json");
    const expected = buildManifest(rootPkg, spec);
    if (check) {
      if (!fs.existsSync(pkgPath)) {
        throw new Error(`Missing platform package manifest: ${pkgPath}`);
      }
      const actual = fs.readFileSync(pkgPath, "utf8");
      if (actual !== expected) {
        throw new Error(`Platform package manifest out of sync: ${pkgPath} (run npm run sync-packages)`);
      }
    } else {
      fs.mkdirSync(dir, { recursive: true });
      fs.writeFileSync(pkgPath, expected);
    }
  }

  console.log(
    check
      ? `Verified ${PLATFORMS.length} platform package manifests (${rootPkg.version})`
      : `Synced ${PLATFORMS.length} platform package manifests (${rootPkg.version})`,
  );
}

main();
