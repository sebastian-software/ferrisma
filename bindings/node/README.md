# Ferrisma Node.js Binding (`bindings/node`, experimental)

Native N-API (`napi-rs` v3) binding exposing Ferrisma's SDR pipeline, parallel `Engine::transcode_batch`, and single-decode multi-output `Recipe` API directly to Node.js (CommonJS and ESM).

## Features & Platform Targets (Ferrisma 0.3.0+)

All six native targets ship the `full` feature set (`ferrisma/cli`: JPEG, WebP, JPEG XL, AVIF, and ICC). A slimmer `no-avif` Cargo feature is also available for custom builds.

| npm package | Rust target | Default features |
| --- | --- | --- |
| `@ferrisma/darwin-arm64` | `aarch64-apple-darwin` | `full` |
| `@ferrisma/linux-x64-gnu` | `x86_64-unknown-linux-gnu` | `full` |
| `@ferrisma/linux-arm64-gnu` | `aarch64-unknown-linux-gnu` | `full` |
| `@ferrisma/linux-x64-musl` | `x86_64-unknown-linux-musl` | `full` |
| `@ferrisma/linux-arm64-musl` | `aarch64-unknown-linux-musl` | `full` |
| `@ferrisma/win32-x64-msvc` | `x86_64-pc-windows-msvc` | `full` |

## Build & Test Locally

```sh
# Build the release native addon and stage ferrisma.<target>.node beside index.js
node bindings/node/scripts/build.cjs

# Verify all 6 platform package manifests under bindings/node/npm/*/package.json
node bindings/node/scripts/sync-npm-packages.cjs --check

# Run Node.js smoke tests (CommonJS + ESM)
node --test bindings/node/test/smoke.test.cjs
```

## Benchmark Against Sharp (Node-to-Node)

```sh
export BENCH_SHARP_NODE_MODULES="$HOME/.cache/ferrisma-bench-sharp/node_modules"
python3 -I scripts/bench/bench-batch-vs-sharp.py run target/bench/batch-node-vs-sharp \
  --input-dir target/ferrisma-assets/batch/mixed \
  --scenarios thumb-webp,thumb-avif,resize-webp \
  --interleaved --include-node --reps 3 --warmup 1
```
