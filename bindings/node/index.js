"use strict";

// Native N-API loader following the platform optionalDependencies pattern:
// 1. Explicit FERRISMA_NODE_BINARY override (for benchmarks & local testing)
// 2. Local prebuilt `ferrisma.<target>.node` beside index.js
// 3. Installed `@ferrisma/<target>` optionalDependency package

const fs = require("node:fs");
const path = require("node:path");

function isMuslLinux() {
  if (process.platform !== "linux") return false;
  try {
    const report = process.report && typeof process.report.getReport === "function"
      ? process.report.getReport()
      : null;
    if (report && report.header) {
      if (report.header.glibcVersionRuntime) {
        return false;
      }
      if (Array.isArray(report.sharedObjects)) {
        return report.sharedObjects.some((so) => so.includes("musl"));
      }
    }
  } catch {
    // Fall back to filesystem probe below.
  }
  try {
    return fs.existsSync("/etc/alpine-release");
  } catch {
    return false;
  }
}

function targetTripleTag() {
  const { platform, arch } = process;
  if (platform === "darwin" && arch === "arm64") return "darwin-arm64";
  if (platform === "linux" && arch === "x64") {
    return isMuslLinux() ? "linux-x64-musl" : "linux-x64-gnu";
  }
  if (platform === "linux" && arch === "arm64") {
    return isMuslLinux() ? "linux-arm64-musl" : "linux-arm64-gnu";
  }
  if (platform === "win32" && arch === "x64") return "win32-x64-msvc";
  throw new Error(`Unsupported platform for ferrisma native binding: ${platform}-${arch}`);
}

function loadBinding() {
  if (process.env.FERRISMA_NODE_BINARY) {
    return require(path.resolve(process.env.FERRISMA_NODE_BINARY));
  }
  const tag = targetTripleTag();
  const localFile = path.join(__dirname, `ferrisma.${tag}.node`);
  if (fs.existsSync(localFile)) {
    return require(localFile);
  }
  const pkgName = `@ferrisma/${tag}`;
  try {
    return require(pkgName);
  } catch (err) {
    throw new Error(
      `Failed to load ferrisma native binding for ${tag}. Checked ${localFile} and optionalDependency ${pkgName}: ${err.message}`,
    );
  }
}

const native = loadBinding();

module.exports = {
  capabilities: native.capabilities,
  inspect: native.inspect,
  transcode: native.transcode,
  transcodeBatch: native.transcodeBatch,
  runRecipe: native.runRecipe,
  runRecipeBatch: native.runRecipeBatch,
};
