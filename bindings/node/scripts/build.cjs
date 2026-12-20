#!/usr/bin/env node
"use strict";

// Build the ferrisma-node N-API cdylib and stage it as `ferrisma.<target>.node`.

const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const BINDING_DIR = path.resolve(__dirname, "..");

const TARGETS = {
  "darwin-arm64": {
    rustTriple: "aarch64-apple-darwin",
    cdylib: "libferrisma_node.dylib",
    defaultFeatures: "full",
  },
  "linux-x64-gnu": {
    rustTriple: "x86_64-unknown-linux-gnu",
    cdylib: "libferrisma_node.so",
    defaultFeatures: "full",
  },
  "linux-x64-musl": {
    rustTriple: "x86_64-unknown-linux-musl",
    cdylib: "libferrisma_node.so",
    defaultFeatures: "full",
    muslCdylib: true,
  },
  "linux-arm64-gnu": {
    rustTriple: "aarch64-unknown-linux-gnu",
    cdylib: "libferrisma_node.so",
    defaultFeatures: "full",
  },
  "linux-arm64-musl": {
    rustTriple: "aarch64-unknown-linux-musl",
    cdylib: "libferrisma_node.so",
    defaultFeatures: "full",
    muslCdylib: true,
  },
  "win32-x64-msvc": {
    rustTriple: "x86_64-pc-windows-msvc",
    cdylib: "ferrisma_node.dll",
    defaultFeatures: "full",
  },
};

function isMuslHost() {
  if (process.platform !== "linux") return false;
  try {
    const report = process.report && typeof process.report.getReport === "function"
      ? process.report.getReport()
      : null;
    if (report && report.header && report.header.glibcVersionRuntime) {
      return false;
    }
  } catch {
    // Fall back to filesystem probe.
  }
  return fs.existsSync("/etc/alpine-release");
}

function detectHostTarget() {
  const { platform, arch } = process;
  if (platform === "darwin" && arch === "arm64") return "darwin-arm64";
  if (platform === "linux" && arch === "x64") {
    return isMuslHost() ? "linux-x64-musl" : "linux-x64-gnu";
  }
  if (platform === "linux" && arch === "arm64") {
    return isMuslHost() ? "linux-arm64-musl" : "linux-arm64-gnu";
  }
  if (platform === "win32" && arch === "x64") return "win32-x64-msvc";
  throw new Error(`Unsupported host platform for ferrisma-node build: ${platform}-${arch}`);
}

function parseArgs(argv) {
  const args = {
    target: null,
    features: null,
    profile: "release",
    stageNpm: false,
    offline: false,
    cross: false,
  };
  for (let i = 2; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === "--target") args.target = argv[++i];
    else if (a === "--features") args.features = argv[++i];
    else if (a === "--profile") args.profile = argv[++i];
    else if (a === "--stage-npm") args.stageNpm = true;
    else if (a === "--offline") args.offline = true;
    else if (a === "--cross") args.cross = true;
    else throw new Error(`Unknown argument: ${a}`);
  }
  return args;
}

function main() {
  const opts = parseArgs(process.argv);
  const hostTarget = detectHostTarget();
  const tag = opts.target || hostTarget;
  const spec = TARGETS[tag];
  if (!spec) {
    throw new Error(`Unknown target '${tag}'. Supported: ${Object.keys(TARGETS).join(", ")}`);
  }
  const features = opts.features || spec.defaultFeatures;
  const isCross = opts.cross || tag !== hostTarget;

  const cargoArgs = [
    "build",
    "--manifest-path",
    path.join(BINDING_DIR, "Cargo.toml"),
    "--no-default-features",
    "--features",
    features,
  ];
  if (opts.profile === "release") {
    cargoArgs.push("--release");
  } else if (opts.profile !== "debug") {
    throw new Error(`Unsupported --profile '${opts.profile}' (expected release or debug)`);
  }
  if (opts.offline) {
    cargoArgs.push("--offline");
  }
  if (isCross) {
    cargoArgs.push("--target", spec.rustTriple);
  }

  const env = { ...process.env };
  if (spec.muslCdylib) {
    // musl targets default to crt-static; Node.js N-API cdylibs require dynamic CRT linking
    // and the musl linker so host glibc `ld-linux-*.so` is never pulled into NEEDED.
    const existing = env.RUSTFLAGS ? `${env.RUSTFLAGS} ` : "";
    if (!existing.includes("crt-static")) {
      env.RUSTFLAGS = `${existing}-C target-feature=-crt-static`;
    }
    const linkerVar = `CARGO_TARGET_${spec.rustTriple.toUpperCase().replace(/-/g, "_")}_LINKER`;
    if (!env[linkerVar]) {
      env[linkerVar] = "musl-gcc";
    }
  }

  const cargo = process.env.CARGO || "cargo";
  console.error(`[ferrisma-node] ${cargo} ${cargoArgs.join(" ")}`);
  execFileSync(cargo, cargoArgs, { stdio: "inherit", cwd: BINDING_DIR, env });

  const builtPath = isCross
    ? path.join(BINDING_DIR, "target", spec.rustTriple, opts.profile, spec.cdylib)
    : path.join(BINDING_DIR, "target", opts.profile, spec.cdylib);

  if (!fs.existsSync(builtPath)) {
    throw new Error(`Expected cdylib not found at ${builtPath}`);
  }

  const outFile = `ferrisma.${tag}.node`;
  const localDest = path.join(BINDING_DIR, outFile);
  fs.copyFileSync(builtPath, localDest);
  console.error(`[ferrisma-node] staged ${localDest} (${(fs.statSync(localDest).size / (1024 * 1024)).toFixed(2)} MiB)`);

  if (opts.stageNpm) {
    const npmDir = path.join(BINDING_DIR, "npm", tag);
    fs.mkdirSync(npmDir, { recursive: true });
    const npmDest = path.join(npmDir, outFile);
    fs.copyFileSync(builtPath, npmDest);
    console.error(`[ferrisma-node] staged ${npmDest}`);
  }
}

main();
