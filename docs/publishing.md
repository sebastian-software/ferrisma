# Publishing the crates.io dependency chain

[Ferrisma](https://crates.io/crates/ferrisma) ships all 18 workspace crates
under one shared version. The current preview is
[0.4.0](https://crates.io/crates/ferrisma/0.4.0)
([`ferrisma-v0.4.0`](https://github.com/sebastian-software/ferrisma/releases/tag/ferrisma-v0.4.0),
released December 22, 2026 at
[commit `bd91d728`](https://github.com/sebastian-software/ferrisma/commit/bd91d728ecf1b57bb7e7c76faa84b2680d497ecb)
through Release Please and
[`.github/workflows/publish.yml`](../.github/workflows/publish.yml)).
Earlier previews:
[0.3.0](https://crates.io/crates/ferrisma/0.3.0)
([`ferrisma-v0.3.0`](https://github.com/sebastian-software/ferrisma/releases/tag/ferrisma-v0.3.0),
December 20, 2026, 16 crates adding `ferrisma-simd`),
[0.2.0](https://crates.io/crates/ferrisma/0.2.0)
([`ferrisma-v0.2.0`](https://github.com/sebastian-software/ferrisma/releases/tag/ferrisma-v0.2.0),
December 8, 2026, 15 crates, first automated Trusted Publishing release), and
[0.1.0](https://crates.io/crates/ferrisma/0.1.0) (initial manual Rust preview,
published November 27, 2026 from
[commit `2d88b09b`](https://github.com/sebastian-software/ferrisma/commit/2d88b09b776fd3bb2e9e7bfb20babbb05db362ae)).
For installation, see [Getting started](getting-started.md#install-the-cli).
The [0.0.0 publication archive](../publishing/ferrisma/README.md) records the
original Rust and npm name reservations.

## Active release automation (0.2.0–0.4.0)

Release Please ([`release-please-config.json`](../release-please-config.json),
[`.release-please-manifest.json`](../.release-please-manifest.json)) and
[`.github/workflows/publish.yml`](../.github/workflows/publish.yml) have been
active since December 8, 2026 under configuration A (one shared version across
all published crates — 18 in `0.4.0`, 17 since `ferrisma-libavif-sharpyuv` was removed on 2026-12-27 — published to crates.io via Trusted
Publishing). `ferrisma-v0.2.0` was tagged at
[commit `743922a7`](https://github.com/sebastian-software/ferrisma/commit/743922a7c9bbbb38876cb689f2cabff3cb07b2ad)
(December 8, 2026, 15 crates), `ferrisma-v0.3.0` at
[commit `aeb6aedc`](https://github.com/sebastian-software/ferrisma/commit/aeb6aedcd8d6e166b33138f807b750e3dd4e901e)
(December 20, 2026, 16 crates with `ferrisma-simd`), and `ferrisma-v0.4.0` at
[commit `bd91d728`](https://github.com/sebastian-software/ferrisma/commit/bd91d728ecf1b57bb7e7c76faa84b2680d497ecb)
(December 22, 2026, 18 crates adding `ferrisma-png` and `ferrisma-jpeg-enc`).
The initial `0.4.0` OIDC workflow run
([`51165856118`](https://github.com/sebastian-software/ferrisma/actions/runs/51165856118))
stopped at `ferrisma-png` with HTTP 403 because crates.io Trusted Publishing
cannot create newly added crates (both `ferrisma-png` and `ferrisma-jpeg-enc`
required first-time manual uploads and Trusted Publishing registration). While
preparing those manual uploads, `cargo publish --dry-run` separately revealed
that `ferrisma-jpeg-enc` was ordered ahead of its versioned dev-dependency
`ferrisma-libjpeg-turbo`. After manual `0.4.0` uploads of `ferrisma-png`,
`ferrisma-libjpeg-turbo`, and `ferrisma-jpeg-enc`, the OIDC retry run
([`51197165169`](https://github.com/sebastian-software/ferrisma/actions/runs/51197165169))
published the remaining crates cleanly. The upload order is now fixed across
`.github/workflows/publish.yml`,
`scripts/release/verify-release-source.mjs`, and
`scripts/publish-initial-crates.py`, and enforced topologically in CI
(including versioned dev-dependencies). Both
[`.github/workflows/ci.yml`](../.github/workflows/ci.yml) (on `release-please--*`
pull requests) and `.github/workflows/publish.yml` enforce full passing
[Nightly](../.github/workflows/nightly.yml) and
[Deep](../.github/workflows/deep.yml) runs through
[`scripts/release/verify-release-validation.mjs`](../scripts/release/verify-release-validation.mjs)
([#487](https://github.com/sebastian-software/ferrisma/issues/487); see
[release automation](release-automation.md)).

## 0.1.0 release record

Publication and validation were checked on November 30, 2026 for
[#137](https://github.com/sebastian-software/ferrisma/issues/137).

| Check | Result |
| --- | --- |
| Registry packages | All 15 crates are available and unyanked. Every archive matches the crates.io index SHA-256, records the same clean source commit in `.cargo_vcs_info.json`, and fits within the 10 MiB upload limit. |
| Hosted validation at the published commit | [CI](https://github.com/sebastian-software/ferrisma/actions/runs/46078871887) and [Deep](https://github.com/sebastian-software/ferrisma/actions/runs/46283165798) passed. [Nightly](https://github.com/sebastian-software/ferrisma/actions/runs/46409860481) failed in the JXL and AVIF jobs tracked by [#301](https://github.com/sebastian-software/ferrisma/issues/301), [#303](https://github.com/sebastian-software/ferrisma/issues/303), [#304](https://github.com/sebastian-software/ferrisma/issues/304), and [#305](https://github.com/sebastian-software/ferrisma/issues/305). |
| Registry CLI | The documented locked install of 0.1.0 succeeded outside the repository on macOS ARM64 with Rust 1.99.1. `--version` reported all eight CLI codec and ICC features. The installed binary converted JPEG to AVIF and that AVIF to WebP. It also read a 10-bit AVIF through each decoder and wrote byte-identical 10-bit AVIF outputs with libavif/AOM. |
| Registry consumer | The documented `examples/consumer.rs --self-check` passed all cases in a separate project depending on exact crates.io `ferrisma` 0.1.0 with `jpeg-read,webp-read,webp-write`, on macOS ARM64 with Rust 1.99.1. A separate registry 0.1.0 consumer with `avif-read,avif-write` ran in Cargo's default `dev` profile and again with the README profile block copied verbatim. Each run decoded with dav1d and libaom and encoded through libavif/AOM. All four 32×24, 10-bit AVIF outputs were byte-identical. An external build with `panic = "abort"` reached the documented libaom compile-time error. |
| License bundles | Generated and verified the `cli` bundle from the exact published commit for `aarch64-apple-darwin` and `x86_64-unknown-linux-gnu`. Each records 27 packages. The JPEG port still reports `REVIEW`. Its release source digest is `76529c1e300ab938b54ba1994cc2c078e1e887fcf133f1c7d356614ce16a97be`, and the generator reports `source_review: null`. The [diff from the reviewed checkout](https://github.com/sebastian-software/ferrisma/compare/6896c2ef...2d88b09b) changes only the crates.io allowlist in the JPEG `Cargo.toml` and wording in its ADR index within the port. Review and attachment remain pending. |
| Tag, GitHub release, and automation | No `ferrisma-v0.1.0` tag or GitHub release was created for the initial manual upload. Release Please and `.github/workflows/publish.yml` were activated on December 8, 2026 for `ferrisma-v0.2.0`, with the Nightly/Deep validation gate enforced in #487 (see [release automation](release-automation.md)). |
| Registry ownership and credentials | The public owner lists show the individual publisher on all 15 crates. Team co-ownership is pending. The owner needs to confirm per-crate Trusted Publishing and revocation of the initial upload token in crates.io settings. |

The preview's publication establishes that the entire dependency chain can be
retrieved from crates.io. The Nightly results remain open against the applicable
release validation policy, and the [1.0 quality gates](quality-gate.md) remain
separate from preview availability.

## Why the codec ports must be published

Cargo strips `path` from dependencies when it packages a crate, so every
dependency of a published crate must itself exist on the registry under the
declared name and a matching version. This includes **optional**
dependencies: crates.io resolves the whole manifest, not only the default
features. A `ferrisma` release with its current features therefore needs every
package reachable through `jpeg-read`, `webp-read`, `webp-write`,
`jpeg-xl-read`, `jpeg-xl-write`, `avif-read`, and `avif-write`. (Until
2026-11-15 the workspace JPEG XL reader was `jpeg-xl-own-read` and the
workspace AVIF writer `avif-own-write`; the dated packaging run below used
those names.)

**Fewer registry packages since 2026-11-15.** With jxl-oxide and rav1e out
of the runtime (ADR-0032, ADR-0037), a published `ferrisma` no longer pulls
in `jxl-oxide`, `jxl-grid` (direct), `rav1e` or `avif-serialize` through any
feature. Measured on the fuzz workspace's lockfile, which resolves `cli` as a
consumer does: 83 package entries left it, the jxl-oxide family
(`jxl-oxide`, `jxl-bitstream`, `jxl-coding`, `jxl-color`, `jxl-frame`,
`jxl-grid`, `jxl-image`, `jxl-jbr`, `jxl-modular`, `jxl-oxide-common`,
`jxl-render`, `jxl-threadpool`, `jxl-vardct`), rav1e and its graph
(`rav1e`, `avif-serialize`, `av-scenechange`, `av1-grain`, `nasm-rs`,
`v_frame`, `rayon`, `rayon-core`, `crossbeam-*`, `bitstream-io`, `y4m`,
`rand`, `thiserror`, `nom`, `itertools`, the `wasm-bindgen` and `syn`
build-time chain, among others). The workspace's own chain of
packages to publish (the table below) is unchanged except that no row
needs NASM. The test-only dev-dependency `jxl-oxide` stays in the root lockfile
(`ravif`, and with it rav1e, left it as well: the one fixture it wrote is
committed); dev-dependencies are not resolved for consumers.

## Packages

The table follows the 17-crate upload order in
[`.github/workflows/publish.yml`](../.github/workflows/publish.yml),
[`scripts/release/verify-release-source.mjs`](../scripts/release/verify-release-source.mjs),
and [`scripts/publish-initial-crates.py`](../scripts/publish-initial-crates.py)
(`ferrisma-simd` joined in `0.3.0`; `ferrisma-png` and `ferrisma-jpeg-enc`
joined in `0.4.0`, with `ferrisma-libjpeg-turbo` published ahead of
`ferrisma-jpeg-enc` because `ferrisma-jpeg-enc` declares a versioned
dev-dependency on it). All of them are configured for crates.io Trusted
Publishing (`publish.yml`, environment `crates-release`; see
[release automation](release-automation.md)). The archive sizes below for the
original 15 crates were recorded from the 0.1.0 crates.io release records.

| Order | Package | Minimum Rust | License expression | Archive bytes | Role |
| --- | --- | --- | --- | ---: | --- |
| 1 | `ferrisma-simd` | 1.93 | MIT OR Apache-2.0 | *(new in 0.3.0)* | Shared checked SIMD load/store helpers and raw CPU feature snapshot |
| 2 | `ferrisma-sharpyuv` | 1.88 | BSD-3-Clause | 21,733 | Shared SharpYUV core |
| 3 | `ferrisma-kernels` | 1.99 | MIT OR Apache-2.0 | 50,230 | Engine SIMD kernels |
| 4 | `ferrisma-png` | 1.99 | MIT OR Apache-2.0 | *(new in 0.4.0)* | Still PNG decoder and encoder (ADR-0050) |
| 5 | `ferrisma-libjpeg-turbo` | 1.93 | IJG AND Zlib | 327,050 | JPEG port |
| 6 | `ferrisma-jpeg-enc` | 1.99 | MIT OR Apache-2.0 | *(new in 0.4.0)* | Pure-Rust JPEG encoder (ADR-0053) |
| 7 | `ferrisma-libjxl` | 1.94 | BSD-3-Clause AND MIT AND (Apache-2.0 WITH LLVM-exception) | 970,642 | JPEG XL port |
| 8 | `ferrisma-libaom` | 1.99 | BSD-2-Clause AND BSD-3-Clause AND MIT | 5,000,931 | AVIF encoder and selectable reference decoder |
| 9 | `ferrisma-dav1d-kernels` | 1.99 | BSD-2-Clause | 37,916 | SIMD kernels for dav1d |
| 10 | `ferrisma-dav1d` | 1.99 | BSD-2-Clause | 3,157,348 | Default AVIF decoder |
| 11 | `ferrisma-libwebp` | 1.95 | BSD-3-Clause | 819,123 | WebP port |
| 12 | `ferrisma-libavif` | 1.99 | BSD-2-Clause AND BSD-3-Clause | 4,852,257 | libavif port |
| 13 | `ferrisma-avif-read` | 1.99 | MIT OR Apache-2.0 | 18,504 | `avif-read` bridge |
| 14 | `ferrisma-avif-write` | 1.99 | MIT OR Apache-2.0 | 24,136 | `avif-write` bridge |
| 15 | `ferrisma-jxl-decoder` | 1.99 | MIT OR Apache-2.0 | 24,272 | `jpeg-xl-read` bridge |
| 16 | `ferrisma-jxl-encoder` | 1.99 | MIT OR Apache-2.0 | 23,023 | `jpeg-xl-write` bridge |
| 17 | `ferrisma` | 1.99 | MIT OR Apache-2.0 | 372,947 | Engine, facade, and CLI |

All published packages build with stable Rust. Their licenses and vendored
notices are recorded in the [license audit](license-audit.md). All three
published AVIF crates (`ferrisma-libavif`, `ferrisma-libaom`, `ferrisma-dav1d`) declare `crate-type = ["rlib"]` only. `ferrisma-libavif` and `ferrisma-dav1d`
export no C symbols, and `ferrisma-libaom` prefixes its own with `ferrisma_` by default, avoiding duplicate-symbol
collisions and extra `staticlib`/`cdylib` link artifacts in downstream consumer
builds; unprefixed C ABI exports of libaom remain available
behind the non-default `c-abi` feature for C oracle and fuzzer harnesses (#497). The compatibility
adapter `ferrisma-avif-adapter`, the test helper `ferrisma-testkit`, the tooling `ferrisma-xtask` and
`ferrisma-unsafe-ratchet`, and the WebP upstream test harness crate
`ferrisma-libwebp-abi` are internal workspace members with `publish = false`
(JPEG XL's former `ferrisma-libjxl-abi` test crate was retired in issue #743).
The isolated fuzz and benchmark workspaces also stay internal.

## Blockers before the first functional publication

This table summarizes the packaging work ahead of 0.1.0. The release record
above tracks the current registry and GitHub state.

| # | Blocker | Outcome |
| --- | --- | --- |
| 1 | JPEG port's package name was already used on crates.io (#207) | Renamed the four ports and AVIF sub-crates on 2026-11-20. |
| 2 | `ferrisma-libaom` exceeded the 10 MiB upload limit (#208) | Consolidated the translation on 2026-11-21. The published archive is about 4.8 MiB. |
| 3 | AVIF consumer profile requirements (#209) | Documented the required unwind setting and the recommended overflow overrides. Fixed the dav1d kernel stack usage in the code. |
| 4 | Exact external `libc` and `c2rust-bitfields` pins | Changed them to caret requirements on 2026-11-14. The documented ABI observations used `libc` 0.2.191. |
| 5 | Shared-version policy | All 15 crates published at 0.1.0. |
| 6 | License review gates (#136) | Owner accepted the documented self-review for 1.0. Release-commit bundles and their review are tracked in the maintainer checklist. |
| 7 | crates.io setup | The first upload succeeded. Team ownership and Trusted Publishing follow in the maintainer checklist. |
| 8 | Release Please dependency-key mismatch (#248) | Fixed in `86f9e0df`. Release Please and `.github/workflows/publish.yml` were activated on 2026-12-08. See [release automation](release-automation.md). |

### 1. The JPEG port's package name (#207)

crates.io's `libjpeg-turbo-rs` is an unrelated crate (versions 0.1.0 through
0.9.0, created 2026-03-29, another repository; read again on 2026-11-14). A
published `ferrisma` declaring `libjpeg-turbo-rs = "0.1.0"` would resolve to
that crate. The published port uses `ferrisma-libjpeg-turbo`.

Free on 2026-11-14 (crates.io API `GET /api/v1/crates/<name>`, 404):
`ferrisma-libjpeg-turbo`, `ferrisma-jpeg`, `ferrisma-jpeg-turbo`,
`ferrisma-libjpeg`, `libjpeg-turbo-port`, `libjpegturbo-rs`,
`jpeg-turbo-rs`, `libjpeg-turbo-rust`, `libjpeg-turbo`, `libjpeg-rs`,
`turbojpeg-rs`. Every other name of the chain is still free (`libwebp-rs`,
`libjxl-rs`, `libavif-rs`, `libavif-aom`, `libavif-dav1d`,
`libavif-sharpyuv`, `libsharpyuv-core`, `ferrisma-kernels`, the four
bridges, `ferrisma-libavif`); `ferrisma` is the project's 0.0.0 placeholder.

**Decision (owner, 2026-11-15; B1): all four ports take the `ferrisma-`
prefix with the originals' exact names.** The owner's reason: Ferrisma as a
brand. The names are:

| Port today | Package name decided |
| --- | --- |
| `libjpeg-turbo-rs` | `ferrisma-libjpeg-turbo` |
| `libwebp-rs` | `ferrisma-libwebp` |
| `libjxl-rs` | `ferrisma-libjxl` |
| `libavif-rs` | `ferrisma-libavif` |

All four were free on crates.io on 2026-11-15. **Renamed on 2026-11-20**
(branch `v1/rename-ports`) by `python3 tools/rename_ports.py --sub-crates`;
the owner approved the sub-crate names and the adapter's new name that day:

| Package before | Package now |
| --- | --- |
| `libavif-aom` | `ferrisma-libaom` |
| `libavif-dav1d` | `ferrisma-dav1d` |
| `libavif-dav1d-kernels` | `ferrisma-dav1d-kernels` |
| `libavif-sharpyuv` | `ferrisma-libavif-sharpyuv` |
| `libsharpyuv-core` | `ferrisma-sharpyuv` |
| `ferrisma-libavif` (internal ADR-0024 adapter, `crates/ferrisma-libavif`) | `ferrisma-avif-adapter` |

Directories and library target names stay (`jpeg`, `webp`, `jxl`, `avif`,
`aom`, `dav1d`, `dav1d_kernels`, `sharpyuv`; `libsharpyuv_core` and
`ferrisma_libavif` are now pinned in their manifests), so no Rust `use`
changes. The engine's decoder identifiers (`--jxl-decoder=libjxl-rs`,
`pipeline` names) are API values, not package names, and stay. The dated evidence below uses the package names in effect when each run was
recorded.

The recommendation of 2026-11-14 (rename only the JPEG port to
`ferrisma-libjpeg-turbo`, the other ports keep `lib*-rs`) is replaced by the
decision; its JPEG name is the one decided.

What a rename touches (the library target name `jpeg` stays, so no Rust
`use` changes; the directory `codecs/libjpeg-turbo-rs` can stay):

- Manifests: `codecs/libjpeg-turbo-rs/Cargo.toml` (`name`), the root
  `Cargo.toml` (dependency key and `jpeg-read = ["dep:…"]`), the fuzz
  crate `codecs/libjpeg-turbo-rs/fuzz/Cargo.toml`, and the three lockfiles
  (`Cargo.lock`, `fuzz/Cargo.lock`, `codecs/libjpeg-turbo-rs/fuzz/Cargo.lock`).
- Tooling: `tools/xtask/src/main.rs` (two package maps),
  `codecs/libjpeg-turbo-rs/tools/check.py` (`cargo fmt -p`),
  `scripts/bench/ci-perf/codec_jpeg.sh` (`-p`),
  `scripts/production-license-bundle.py` and its test (package name keys),
  `examples/jpeg_decode_bench.rs` (a printed label).
- Release drafts: both `publishing/release-please/config-*.json` (component
  and lockfile jsonpaths), `publish.workflow.yml.draft` (two lists),
  `rehearse.mjs` (expected versions).
- Prose: 75 mentions in 29 Markdown files; most name the port, not the
  package, and can stay.
- Not affected: no workflow under `.github/workflows` passes the package
  name; the crate's `jpeg` target and the engine sources.

### 2. `ferrisma-libaom` and the upload limit (#208)

**Resolved on 2026-11-21 by one owned translation** (libavif-rs
[ADR 0063](../codecs/libavif-rs/docs/adr/0063-translate-libaom-once-into-one-owned-source.md),
owner route B of 2026-11-20). `crates/aom/src` held libaom four times
(`{macos,linux}/{debug,release}`); it now holds one tree, `src/libaom`, whose
target differences are `cfg(target_arch)` items and whose Debug-only code is
`cfg(debug_assertions)`.

| `cargo package --no-verify -p libavif-aom` | Files | Unpacked | Compressed |
| --- | ---: | ---: | ---: |
| before (origin/main b591ccf4 era, four trees) | 823 | 211.2 MiB | 16.9 MiB |
| after (one tree) | 319 | 59.6 MiB | **4.8 MiB** |

The crate is below the 10 MiB crates.io limit; no limit request is needed.
The earlier options (a limit increase, per-platform crates, shipping one
profile) and the consolidation steps (b) and (c) of the 2026-11-15 decision
are superseded by this result.
The measurement of 2026-11-20 on `main` at `61e20ecf` (808 files,
210.4 MiB unpacked, 16.8 MiB compressed) and the options weighed then are in
the Git history of this file.
`libavif-rs` (4.6 MiB) and `libavif-dav1d` (2.6 MiB) are below the limit.

### 3. Consumer profile requirements of the AVIF packages (#209)

The generated packages were assumed to need the workspace's
`overflow-checks = false` overrides and `panic = "unwind"` (root
`Cargo.toml`, ADR-0026; [unsafe review](unsafe-review.md), finding 1).
Cargo applies profiles only from the root manifest of a build: a
dependent's build ignores those of `ferrisma` (the packaged `ferrisma`
manifest does carry them, so they apply to `cargo install ferrisma`, where
`ferrisma` is the root). Reproduced on 2026-11-14 with consumers outside
the workspace (macOS ARM64, pinned nightly):

- **Overflow checks: no failure found.** A consumer depending on `ferrisma`
  by path (`jpeg-read,avif-read,avif-own-write,webp-write`), with no profile
  settings of its own, builds every crate in Cargo's default `dev` profile:
  overflow checks and debug assertions on, so `libavif-aom` uses its
  `macos/debug` translation, and its objects call the overflow panics
  (`panic_const_add_overflow` is referenced by 169 of its 256 object files,
  `panic_const_sub_overflow` by 162, `panic_const_mul_overflow` by 156,
  `panic_const_shl_overflow` by 110). It ran 23 libavif encode and decode scenarios through the
  public facade (8 and 10 bit, 4:4:4 and 4:2:0, 33x17 to 640x480, speed 0
  to 10, quality 0 to 100, one, two and four encoder threads, AVIF to AVIF
  and AVIF to WebP, truncated inputs) and decoded all 59 AVIF files of the
  libavif test data (21 decoded, 38 rejected with a typed error, 0 panics).
  No overflow panic and no abort. The port's golden tier with overflow
  checks on for every package (`CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true
  python3 tools/check_aom_golden.py` in `codecs/libavif-rs`, release
  optimization, Neon RTCD): 62 of 62 golden AVIF outputs identical (8, 10
  and 12 bit, lossless, alpha, one and four threads), 62 of 62 C-confirmed.
- **Kernel tier with overflow checks: no failure found.** Measured on
  2026-11-16 (Apple M1 Pro, macOS 27.2.1, the pinned nightly; branch
  `v1/aom-x86-7`, `a45cbcf0`) with `CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true`
  for every package, in `codecs/libavif-rs`. The `libavif-aom` archive then
  references `panic_const_add_overflow` and `panic_const_mul_overflow` (in
  16 objects each; none without the variable):
  - release translation, release optimization: `cargo test --release
    --locked -p libavif-aom --test simd` 152 of 152 pass; `python3
    tools/check_aom_simd_original.py` (the SIMD-against-original gate) 82 of
    82 cases identical to the original at `neon` and at `scalar`;
  - debug translation (`macos/debug`, selected by adding
    `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true`): the same two commands,
    152 of 152 and 82 of 82 at `neon` and `scalar`;
  - x86-64, release translation, under QEMU (`qemu-x86_64 -cpu max` in the
    `tools/qemu_x86_64` container, the port cross-built with the same
    variable): `check_aom_simd_original.py --qemu --level avx2` 82 of 82
    cases identical to the original. The x86-64 kernel tests and the debug
    translation on x86-64 were not run with overflow checks.

  No overflow panic in any run. Note that the `checked` profile keeps
  `overflow-checks = false` for the AVIF packages (root `Cargo.toml`), so its
  kernel runs are not overflow evidence.
- **`panic = "abort"` is a build error, not a run-time abort.**
  `libavif-aom` has `#[cfg(panic = "abort")] compile_error!`; a dependent
  whose profile aborts gets "libaom's mapped nonlocal error handling
  requires panic=unwind" at compile time, with or without the overflow
  overrides. Cargo rejects `panic` in a per-package profile ("`panic` may
  not be specified in a `package` profile"), so such a dependent can only
  switch its whole profile to `unwind` (Cargo's default) or leave the AVIF
  features off.
- **The documented block works.** A second consumer built from the packaged
  crates (see [the evidence](#evidence-2026-11-14), item 2) with the block
  below copied into its own manifest: `libavif-aom`'s objects then reference
  only the division and remainder overflow panics, which Rust keeps in every
  profile, and none of the add, subtract, multiply, shift or negate ones;
  the consumer's own crate keeps its overflow checks. The same 23 scenarios
  and 59 files gave the same result.

Options and their cost:

- **(a) Document the profile.** Works as measured above. `panic = "unwind"`
  is required and already enforced at compile time; the overflow overrides
  are a precaution that keeps a dependent's debug build on the configuration
  the codec evidence was recorded with. Cost: one README paragraph.
- **(b) Make the generated code independent of the profile.** The
  translations already use explicit `wrapping_*` calls where C2Rust knows C
  wraps (unsigned arithmetic: about 2,400 calls per `libavif-aom`
  translation); the plain `+ - * <<` operators left are signed or
  floating-point C arithmetic, about 57,000 sites per translation (4
  translations), about 97,000 in `libavif-dav1d` and about 20,000 in
  `libavif-rs` (upper bounds from a token count, including floating
  point). Signed overflow is undefined in C, so a conforming original never
  relies on it. The committed Rust is the source (port ADR 0059) and the
  translator is gone, so a rewrite would be an owned-code change of some
  230,000 sites gated on the golden outputs, not a regeneration.
- **(c) What Cargo offers a library.** Nothing that forces a profile:
  `[profile]` in a dependency is ignored, `panic` cannot be set per package,
  and a build script cannot pass `-C overflow-checks`. On the pinned
  nightly a library can detect the setting at compile time
  (`#![feature(cfg_overflow_checks)]`, `#[cfg(overflow_checks)]`; measured),
  so the AVIF crates could reject or warn about it the way they reject
  `panic = "abort"`; that is a source change in the codec crates. Since the
  AVIF packages build on stable Rust (2026-11-15), this option would bring a
  nightly requirement back and is no longer open without that cost.

**Decision (owner, 2026-11-15): option (a).** `panic = "unwind"` is
required (it is enforced at compile time), and the overflow overrides
are recommended. Removing the unwind requirement is a candidate for after 1.0.
Copy the current [`ferrisma` README profile block](../README.md#build-profile-for-the-avif-features)
into the consuming workspace root. The package keys are `ferrisma-libavif`,
`ferrisma-libaom`, and `ferrisma-dav1d` (until 2026-12-27 also
`ferrisma-libavif-sharpyuv`). The optional
optimization settings name `ferrisma-dav1d-kernels` and `fearless_simd`.

**The kernels' optimization level (2026-11-20, resolved the same day).**
The dav1d kernel rollout moved dav1d's CDEF and inverse transforms into a
package of their own (`libavif-dav1d-kernels`, now `ferrisma-dav1d-kernels`)
on fearless_simd, with `opt-level = 1` for it and for `fearless_simd` in
the root `dev` profile. A dependent does not inherit that. Reproduced with a
consumer outside the workspace that depended on `libavif-rs` from
`v1/dav1d-kernel-rollout` (`d522dd15`), with no profile of its own, over the
59 AVIF files of the libavif test data through the port's dav1d: on x86-64
(AVX2, Linux under Rosetta) with 1 and 8 threads, **7 runs crashed with
SIGSEGV, all with 8 threads**; with the two `opt-level` lines, none. The
cause was stack frames of up to 1.75 MB at opt-level 0 on dav1d's 1 MB
worker stacks. macOS ARM64 did not crash.

**Fixed in the code, not in the profile** (`e80d0713`, `adcde4dc`, merged
to `main` in `8e86ae17`; libavif-rs ADR 0062): the transforms are selected
with `if const` and each computing statement runs in a frame of its own
when unoptimized, so the crate's largest frame at opt-level 0 is about
104 KiB on x86-64. The same consumer then decoded without a crash at
opt-level 0 (ADR 0062: x86-64 106 decoded, 12 typed failures, 0 crashes;
ARM64 159, 18, 0). The `build.rs` guard proposed earlier that day (a library's
build script does see the dependent's `OPT_LEVEL`, though not its overflow
setting) is therefore not needed and was not added. The root profile's
`opt-level = 1` for the kernels is a compile-time setting only; the README
block lists it as optional.

### 4. Exact pins

`libavif-rs`, `libavif-aom`, `libavif-dav1d` and `libavif-sharpyuv` required
`libc = "=0.2.191"`; `libavif-aom` and `libavif-dav1d` also
`c2rust-bitfields = "=0.3.0"` (dependency removed on 2026-12-24). Cargo allows one semver-compatible `libc`
0.2 per graph, so any dependent needing a newer `libc` could not resolve.
No document recorded a reason for the pins. The translations used `libc`
only for opaque storage types passed back to `libc` functions
(`pthread_mutex_t`, `pthread_cond_t`, `pthread_t`, `FILE`, …); since
2026-12-24 the libavif modules also take the declarations of C library
functions such as `memcpy`, `snprintf`, `strtol`, and `fread` from it. Since
2026-11-14 they are caret requirements with the same minimum (`0.2.191`,
`0.3.0`); `Cargo.lock` is unchanged, so every recorded result still used
0.2.191. The codec ABI checks have not been run against a newer `libc`.

### 5. Versions

The workspace uses one shared version (currently `0.4.0`; originally `0.1.0`)
under the shared-version policy (owner decision O3, 2026-11-15). `ferrisma`
requires `ferrisma-kernels`, `ferrisma-png`, `ferrisma-jpeg-enc`, and all four
internal bridges (`ferrisma-avif-read`, `ferrisma-avif-write`,
`ferrisma-jxl-decoder`, `ferrisma-jxl-encoder`) at the exact shared version
(`=0.4.0`, preserved across Release Please bumps by
[`scripts/release/preserve-exact-pins.mjs`](../scripts/release/preserve-exact-pins.mjs));
the standalone codec ports stay caret requirements. See configuration A of
[release automation](release-automation.md).

### 6. License review gates

**Decided (owner, 2026-11-15):** the licensing policy for project-owned
code and additions inside a port (#136) is confirmed; the documented
self-review is accepted for 1.0, and there is no independent legal review
before 1.0; the scope of the patent grants for the translated ports stays
named as not assessed ([license audit](license-audit.md)). The
`simd_helpers` item is moot: the package left the root `Cargo.lock` with
rav1e. The inventory and the license bundles were regenerated after the
rename (2026-11-21), and the JPEG source-bound evidence was re-reviewed and
re-bound on 2026-11-22 ([license audit](license-audit.md#re-review-of-2026-11-22)).

## Evidence (2026-11-14)

Run on `aarch64-apple-darwin` with the pinned nightly, from a clean checkout
of the release-plumbing work, on `main` since `aba85c54`. Nothing was uploaded; no `publish = false`
and no version was changed, not even temporarily.

1. **Packaging of every crate, one at a time:**

   ```sh
   for p in libsharpyuv-core ferrisma-kernels libjpeg-turbo-rs libjxl-rs \
            libavif-aom libavif-dav1d libwebp-rs libavif-sharpyuv libavif-rs \
            ferrisma-avif-read ferrisma-avif-write ferrisma-jxl-decoder \
            ferrisma-jxl-encoder ferrisma; do
     cargo package --no-verify --exclude-lockfile --offline -p "$p" --target-dir target/pkg-all
   done
   ```

   `--exclude-lockfile` skips the lockfile generation that would look up the
   unpublished first-party dependencies on crates.io; the multi-package run
   of 2026-11-12 needed `publish = false` removed for Cargo's local overlay
   registry, which this run avoids. The current package table gives the
   published sizes.
2. **Build from the packaged crates:** the 14 `.crate` files were unpacked
   outside the repository and a separate consumer crate (its own
   `[workspace]`, the workspace's `Cargo.lock` copied in) depended on
   `ferrisma = "0.1.0"` with `cli`, every chain package replaced through
   `[patch.crates-io]` by its unpacked directory. `cargo tree` confirms that
   `libjpeg-turbo-rs` resolves to the unpacked port, not to the crates.io
   crate of the same name and version. `cargo build` of that consumer (`dev`
   profile, the #209 block in its manifest) compiled every package of the
   chain from its packaged sources, including `ferrisma` with `cli`, and its
   AVIF run passed (23 scenarios, 59 test files, 0 panics).
3. **JPEG port alone:** `cargo package -p libjpeg-turbo-rs` (Cargo's own
   build of the extracted crate) passes; from the unpacked `.crate`,
   `cargo +1.95 build --locked` passes with default features, with
   `--no-default-features`, and for `--target x86_64-apple-darwin`. With the
   upstream submodule initialized, no file under `upstream/` is packaged.
4. **Release Please rehearsal** for both drafts: clean, see
   [release automation](release-automation.md#rehearsal-procedure-local-offline).

## Dry-run evidence (2026-11-12)

With temporary, uncommitted edits that removed `publish = false` from the
13 packages above other than `ferrisma-jxl-encoder` (which was not part of
this run, see above) and renamed the JPEG package to `ferrisma-libjpeg-turbo`,
one multi-package invocation packaged and verified the whole chain through
Cargo's local overlay registry:

```sh
cargo package --allow-dirty \
  -p ferrisma -p ferrisma-kernels -p libsharpyuv-core -p ferrisma-libjpeg-turbo \
  -p libwebp-rs -p libjxl-rs -p libavif-rs -p libavif-aom -p libavif-dav1d \
  -p libavif-sharpyuv -p ferrisma-avif-read -p ferrisma-avif-write \
  -p ferrisma-jxl-decoder --features ferrisma/cli,ferrisma/jpeg-xl-own-read
```

Result: exit status 0. Cargo chose a dependency-first order; every
package built from its extracted `.crate` (debug profile), and `ferrisma` built
with `cli,jpeg-xl-own-read` against the packaged dependencies. The edits were
then reverted. This proves that the packages contain what their library
builds need; it does not run their tests, does not check the crates.io size
limit, and does not exercise a consumer outside the workspace profiles.

The same run exposed one packaging defect, fixed on `main` since `aba85c54`: the WebP
writer embedded the sRGB profile from the nested `libavif-rs` upstream
snapshot, which the `ferrisma` package cannot contain. The profile now has a
package-local copy in `assets/icc` (same SHA-256).

Package contents are restricted with `include` lists, so the upstream
submodules (`upstream/`), oracle tooling, test data, and the libavif upstream
snapshot stay out of the packages even when a maintainer checkout has them
initialized. Each package keeps its README, its license, notice, and patent
files, and its sources. `libavif-rs` also ships the bundled libyuv `AUTHORS`
file.

## Release procedure for the maintainer

### Validate a release candidate

Run from a clean checkout of the candidate commit with the pinned development
toolchain.

1. Review the shared version, crates.io allowlist, and dependency-first publish
   order. Run `cargo fmt --all --check`, the engine checks in
   [codec development](codecs.md), and `cargo xtask codecs --stage pr` for each
   codec. Exercise the consumer facade.

   ```sh
   cargo run --example consumer --features jpeg-read,webp-read,webp-write -- --self-check
   ```

2. Require passing full [Nightly](../.github/workflows/nightly.yml) and
   [Deep](../.github/workflows/deep.yml) runs on the candidate commit (ADR-0027,
   2026-11-17). Both [CI](../.github/workflows/ci.yml) (on `release-please--*`
   pull requests) and [`.github/workflows/publish.yml`](../.github/workflows/publish.yml)
   (before Release Please tags a merged release PR and again in
   `validate-release` before `publish-crates`) enforce this gate automatically
   via [`scripts/release/verify-release-validation.mjs`](../scripts/release/verify-release-validation.mjs).
   Because merging a Release Please PR creates a new release-bump commit, the
   gate accepts passing full Nightly and Deep runs on either the release commit
   itself or its pre-release `main` parent commit when the release diff modifies
   only allowlisted release metadata (workspace manifests, `CHANGELOG.md`,
   `.release-please-manifest.json`, and lockfiles) and the release commit has
   no failed or in-progress runs of its own; any non-release file change fails
   closed. Dispatch missing full runs on `main` before merging the release PR
   with `gh workflow run nightly.yml --ref main` and
   `gh workflow run deep.yml --ref main`.
3. Generate and review the [target-specific license bundles](license-audit.md#target-specific-distribution-evidence).
   Keep their source identities with the release artifacts.
4. Rehearse packaging the dependency chain and building the CLI from those
   archives. `scripts/publish-initial-crates.py` defaults to the workspace's
   current `ferrisma` version (or an explicit `--version <version>`) and
   verifies the full 18-crate publish chain. Rehearse Release Please separately
   before changing its configuration or action pin.

   ```sh
   python3 scripts/publish-initial-crates.py --dry-run
   ```

5. After publication, verify the CLI install outside the checkout for the
   released version (for example `0.4.0`). Also run
   `examples/consumer.rs --self-check` in an external project with
   `ferrisma = "=<version>"`, features `jpeg-read,webp-read,webp-write`, and
   the two fixtures it includes. Exercise AVIF from an external project with
   and without the
   [recommended profile overrides](#3-consumer-profile-requirements-of-the-avif-packages-209).

   ```sh
   cargo install --locked --version '=<version>' --features cli ferrisma
   ferrisma --version
   ```

### Finish the 0.1.0 release record and enable future automation

**Status update (2026-12-08):** Step 3 is complete — Release Please and
`.github/workflows/publish.yml` are active and published `ferrisma-v0.2.0`
through crates.io Trusted Publishing (see
[release automation](release-automation.md)). The historical 0.1.0 upload
remains untagged (`ferrisma-v0.1.0` was not created).

1. Review the validation evidence above and the outstanding Nightly failures.
   Create `ferrisma-v0.1.0` and the GitHub prerelease at the exact published
   commit once the maintainer has resolved how to record that validation gap.
   Review the matching license bundles and attach them and their source
   identities to the release.
2. Add the project's crates.io owner team to the 15 crates and configure
   [Trusted Publishing](https://crates.io/docs/trusted-publishing) for each
   crate. Set the GitHub organization to `sebastian-software`, the repository to
   `ferrisma`, the workflow filename to `publish.yml`, and Environment to
   `crates-release`. Confirm the temporary token was revoked and remove
   the local credential with `cargo logout --registry crates-io` if needed.
3. Follow the [Release Please activation procedure](release-automation.md#activation-after-the-manual-010-release)
   for the next version. The first generated release PR should start from
   0.1.0 and pass CI before it is merged.

The initial-release script checks existing registry archives against the clean
release commit before skipping a version. The archive verification above used
that same check for every published crate.

## Review when

Review when the published set, package names, shared version policy, AVIF profile
requirements, registry limits, or release automation changes, or when a new
artifact (CLI archives or an npm binding) is added to the release.
