# Ferrisma Node.js Binding (`bindings/node`, experimental)

Native N-API (`napi-rs` v3) binding exposing Ferrisma's SDR pipeline, parallel `Engine::transcode_batch`, and single-decode multi-output `Recipe` API directly to Node.js (CommonJS and ESM).

## Features & Platform Targets (Ferrisma 0.3.0+)

All six native targets ship the `full` feature set (`ferrisma/full`). The binding reads JPEG, WebP, JPEG XL, and AVIF and writes WebP, AVIF, and JPEG XL; it does not expose the engine's PNG input or its PNG and JPEG output. A slimmer `no-avif` Cargo feature is also available for custom builds.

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

## Batches and failed inputs

`transcodeBatch` and `runRecipeBatch` return one entry per input, in input
order. One bad file does not stop the others, and the promise still resolves.
An entry is either the output or `{ error }`, and `failed` counts the errors.
Check one of the two before you use the outputs.

```js
import { readFile, writeFile } from "node:fs/promises";
import { transcodeBatch } from "ferrisma";

const files = ["a.jpg", "b.jpg", "c.jpg"];
const inputs = await Promise.all(files.map((file) => readFile(file)));
const { items, failed } = await transcodeBatch(inputs, { width: 800, format: "webp" });

for (const [index, item] of items.entries()) {
  if (item.error) {
    console.error(`${files[index]}: ${item.error.kind}: ${item.error.message}`);
  } else {
    await writeFile(`${files[index]}.webp`, item.data);
  }
}
if (failed > 0) process.exitCode = 1;
```

- `error.code` and `error.message` are those of the error that `transcode` or
  `runRecipe` rejects with for the same input.
- `error.kind` is the engine's error kind, for example `malformed-input`,
  `unsupported-input` or `unsupported-color`. `index.d.ts` lists them all. The
  names are those on the `failure:` line of the `ferrisma` command.

The promise rejects if the call itself is wrong: an unknown `format`, `fit`,
`inputFormat` or `profilePolicy`, a `sharpen` value or thread count out of
range, or a recipe without variants. Values that only the engine checks, such
as a width of 0, come back as `invalid-options` in every item.

## Benchmark Against Sharp (Node-to-Node)

```sh
export BENCH_SHARP_NODE_MODULES="$HOME/.cache/ferrisma-bench-sharp/node_modules"
python3 -I scripts/bench/bench-batch-vs-sharp.py run target/bench/batch-node-vs-sharp \
  --input-dir target/ferrisma-assets/batch/mixed \
  --scenarios thumb-webp,thumb-avif,resize-webp \
  --interleaved --include-node --reps 3 --warmup 1
```

## Experimental responsive imports from a checkout

The ESM subpaths `ferrisma/responsive` and `ferrisma/vite` use the separate
[responsive worker](../../crates/ferrisma-responsive/README.md). Build the
worker from the matching checkout and make its absolute path available to the
Vite process. These steps require no N-API addon and assume a Vite 8 project
with a supported Node version. The worker is not bundled with npm.

```sh
# In the Ferrisma checkout
cargo +stable build --release --locked -p ferrisma-responsive
export FERRISMA_BIN="$PWD/target/release/ferrisma-responsive"
export FERRISMA_CACHE_DIR="$HOME/.cache/ferrisma/responsive"
# In the consuming Vite project, install the local package
npm install --install-links /absolute/path/to/ferrisma/bindings/node
```

Use `--install-links` to install a package copy. With a symlink, TypeScript
can look for Vite next to the checkout instead of in the consuming project.
Reinstall the copy after editing the checkout. For a strict type check,
install Vite and `@types/node` in the consumer.

Use a private cache directory outside the site and build output. Leave
`FERRISMA_CACHE_DIR` unset to disable reuse across processes. The adapter also
accepts `binary` and `cacheDir` overrides, both absolute paths. With no
binary setting, it runs `ferrisma-responsive` from the process PATH.

```js
// vite.config.mjs
import { defineConfig } from "vite";
import { responsiveImages } from "ferrisma/vite";

export default defineConfig({
  plugins: [
    responsiveImages({
      widths: [384, 768, 1280, 1920],
      formats: ["avif", "webp"],
      sizes: "(min-width: 64rem) 60rem, 100vw",
      forImage: (file) =>
        file === "src/shop.jpg" ? { ratio: [3, 2], core: { x: 0.4, y: 0.5, size: 0.3 } } : {},
    }),
  ],
});
```

```tsx
// Add /// <reference types="ferrisma/client" /> to your env.d.ts.
import shop from "./shop.jpg?responsive";

export function Storefront() {
  return (
    <picture>
      {shop.sources.slice(0, -1).map(({ type, srcset, sizes }) => (
        <source key={type} type={type} srcSet={srcset} sizes={sizes} />
      ))}
      <img src={shop.src} srcSet={shop.srcset} sizes={shop.sizes}
        width={shop.width} height={shop.height} alt="The bakery entrance on Market Street" />
    </picture>
  );
}
```

Omit `formats` for AVIF only. The example requests WebP as a fallback too.
The last format supplies the fallback. A worker built with `--no-default-features`
requires an explicit WebP or JPEG list. It rejects AVIF requests. Set one to
twelve positive widths. The
worker caps and deduplicates them at the upright crop width. Use JPEG, PNG or
still WebP masters under the project root, outside `public/` (32 MiB and 24
megapixels maximum, further worker limits apply). The plugin watches the
master, uses inline data URLs in development and emits transformed assets in
production. The module's `discarded` array lists metadata removed during
conversion. A failed conversion stops the build.

Each rendition returned by `renderResponsive` can include a typed `report`
with conversion depth and memory counters. On a hit, `report.peak_managed_bytes`
describes the original transcode. Measure warm process memory separately.

Applications with their own image planner can call the same adapter directly.
Use an exact upright crop in place of ratio, core, frame and margin.

```js
import { readFile } from "node:fs/promises";
import { renderResponsive } from "ferrisma/responsive";

const { variants } = await renderResponsive(await readFile("src/shop.jpg"), {
  crop: { left: 0, top: 0, width: 960, height: 640 },
  widths: [320, 640],
});
// Each variant contains width, height, format, data (Buffer), cached and discarded.
```

### WebP previews and publication

If your project already requests WebP, you can choose how much encoding
work to do during development. For example, try method 2 and quality 76
for previews, and use the worker defaults (method 4 and quality 75) in a
production build. The host chooses the settings explicitly.

```js
// vite.config.mjs
import { defineConfig } from "vite";
import { responsiveImages } from "ferrisma/vite";

export default defineConfig(({ command }) => ({
  plugins: [
    responsiveImages({
      formats: ["webp"],
      webp: command === "serve" ? { method: 2, quality: 76 } : undefined,
    }),
  ],
}));
```

The same `webp` option works in `renderResponsive` and `forImage`. A per-image
object replaces the entire plugin-level `webp` object. Method (0–6) and
quality (1–100) are optional integers. Omitted values take their respective
defaults. The option requires an explicit `webp` entry in `formats`. It
affects only that format, even in a mixed request. Omitting `formats`
still selects AVIF alone. Rebuild the worker before sending the new field.

A preview may produce larger files and lose different details. Check the
final output before publishing. Both builds can share the same private
cache. Changes to the effective method or quality invalidate only WebP
variants, and an explicit default reuses the ordinary WebP entry.

From `bindings/node`, run `npm install`, `npm run test:responsive-types` and
`npm run test:responsive`. Export `FERRISMA_BIN` to include real orientation,
encoding and cache tests. Without it, POSIX runs the protocol and Vite checks
using a test executable. Use `npm install`, not `npm ci`: the lockfile pins the
development tools, but `npm ci` refuses it while the `@ferrisma/*` platform
packages are not on npm.

The binding's Rust unit tests need no Node.js:

```sh
cargo test --manifest-path bindings/node/Cargo.toml --locked --no-default-features --features no-avif
```
