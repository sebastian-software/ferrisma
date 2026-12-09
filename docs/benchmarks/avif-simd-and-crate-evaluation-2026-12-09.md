# AVIF SIMD and Rust crate evaluation record, 2026-12-09

Supporting measurement and evaluation record for
[libavif-rs ADR 0064](../../codecs/libavif-rs/docs/adr/0064-evaluate-simd-and-existing-rust-crates-per-library.md)
and GitHub issue [#140](https://github.com/sebastian-software/ferrisma/issues/140)
("Evaluate SIMD and existing Rust crates per library (`rav1d`, `dav1d`,
`SharpYUV`, `AOM`)").

This record consolidates:

1. **Fresh local measurements and verification runs on `main` at `79c1095f`**
   (2026-12-09, Apple M1 Ultra): AOM's 162 per-function DSP SHA-256 goldens,
   `ferrisma-dav1d`'s 24 SIMD unit tests, `ferrisma-libavif-sharpyuv`'s
   cross-port suite, SharpYUV C-vs-NEON kernel micro-benchmarks (`dsp_bench`),
   SharpYUV AVIF-C-ABI vs WebP-NEON end-to-end conversion timings, and
   interleaved `dav1d` vs `libaom` decode timings with pixel SHA-256 checks.
2. **Authoritative cross-revision workspace evidence** from committed records on
   `4b6d7bde` ([v1.0-three-column-2026-12-08.md](v1.0-three-column-2026-12-08.md)),
   `15c75edf` ([aom-translation-overheads-2026-12-08.md](aom-translation-overheads-2026-12-08.md)),
   `d886949e` ([v1.0-argon-dav1d-2026-11-23.md](v1.0-argon-dav1d-2026-11-23.md)),
   `842de93a` ([v1.0-decoders-2026-11-22.md](v1.0-decoders-2026-11-22.md)), and
   `54da920e` ([M2-avif-encoder-default-evidence-2026-11-12.md](M2-avif-encoder-default-evidence-2026-11-12.md)).
3. **Structured per-library crate comparisons** across license, assembly policy
   ([ADR-0044](../adr/0044-no-assembly-acceleration-through-rust-intrinsics.md)),
   bit-identity ([ADR-0041](../adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md)),
   C ABI / linkage ownership, feature coverage, and safety boundaries.

There is no v1.0 performance gate (ADR-0041 D3). Every timing number below is
bound to its commit SHA, host, load average, and reproduction command.

## 1. Host and toolchain metadata (2026-12-09 local run)

- **Commit:** `79c1095fa7242bce76a29a42f86e4530253a073c` (`79c1095f`, `main`)
- **Host:** Apple M1 Ultra, 20 logical cores, 64 GiB RAM (`68,719,476,736` bytes),
  macOS 27.2.1 (`BuildVersion 26B131`, Darwin 27.2.0 `arm64`)
- **Toolchain:** `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` (pinned
  development toolchain; all AVIF crates build on stable Rust 1.99+ per
  libavif-rs ADR 0060)
- **Host load during local timings:** concurrent background load was active on
  the shared workstation (1-minute load average `35.9–44.2`, 5-minute
  `28.0–28.7`, 15-minute `18.0`). All local 2026-12-09 timing numbers are
  therefore **indicative loaded-host observations**, paired/interleaved to reduce
  drift; correctness and checksum checks are deterministic and unaffected by
  host load.

## 2. Verification checks executed at `79c1095f`

| Check | Exact command | Result |
| --- | --- | --- |
| AOM per-function DSP goldens (162 SHA-256 cases, `_c` + NEON) | `cargo test -p ferrisma-libaom --release --locked --test dsp_golden` | **Pass** (`2 passed, 0 failed`, `0.08 s`; verifies all 162 cases in `crates/aom/golden/dsp.json`) |
| dav1d SIMD + `fearless_simd` kernel unit tests | `cargo test -p ferrisma-dav1d --release --locked --lib simd` | **Pass** (`24 passed, 0 failed`, `0.11 s`; layout, dispatch selection, edge-bounds, CDEF/ITX/MSAC parity) |
| SharpYUV cross-port parity (AVIF C ABI vs WebP NEON vs pinned C) | `cargo test -p ferrisma-libavif-sharpyuv --release --locked --test cross_port` | **Pass** (`3 passed, 0 failed`, `0.30 s`; 2,880 conversions + 16 signed layouts + 10 rejections) |
| Zero-assembly policy check (ADR-0044 D1) | `cargo xtask assembly` | **Pass** (`0` assembly sites in workspace outside `codecs/*/upstream/`) |
| AVIF static validation stage | `cargo xtask codecs --codec avif --stage static` | **Pass** (upstream hashes, translation manifests, `stable_rust.py --check`, `optimize_aom_overheads.py --check`, `enable_aom_dispatch.py --check` / `--linux --check`, `enable_dav1d_dispatch.py --check`, `aom-unsafe`) |
| Formatting | `cargo fmt --all --check` | **Pass** |

## 3. Fresh local measurements at `79c1095f` (Apple M1 Ultra, loaded host)

### 3.1 SharpYUV DSP kernels: C (auto-vectorized) vs `core::arch` NEON

Measured with `ferrisma-libwebp`'s reproducible micro-benchmark harness on rows
of 256 samples (`2,000` calls per measurement, median of 9 measurements per
run, repeated across 3 consecutive runs; load average `44.21 → 42.83`):

```sh
cargo build --release --locked -p ferrisma-libwebp --example dsp_bench
for i in 1 2 3; do target/release/examples/dsp_bench sharpyuv_neon; done
```

| Kernel (`sharpyuv` module) | Variant | Run 1 (ns/call) | Run 2 (ns/call) | Run 3 (ns/call) | Median (ns/call) | NEON ÷ C |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `SharpYuvUpdateY` (10-bit) | C | 50.8 | 50.8 | 49.2 | **50.8** | — |
| `SharpYuvUpdateY` (10-bit) | NEON | 44.9 | 45.0 | 45.1 | **45.0** | **0.89×** (1.13× faster) |
| `SharpYuvUpdateRGB` (10-bit) | C | 14.4 | 14.5 | 13.9 | **14.4** | — |
| `SharpYuvUpdateRGB` (10-bit) | NEON | 38.7 | 38.4 | 38.3 | **38.4** | **2.67×** (slower) |
| `SharpYuvFilterRow` (10-bit) | C | 141.0 | 141.2 | 140.7 | **141.0** | — |
| `SharpYuvFilterRow` (10-bit) | NEON | 95.5 | 89.7 | 95.1 | **95.1** | **0.67×** (1.48× faster) |
| `SharpYuvFilterRow` (12-bit) | C | 136.9 | 140.8 | 140.6 | **140.6** | — |
| `SharpYuvFilterRow` (12-bit) | NEON | 168.9 | 166.0 | 167.7 | **167.7** | **1.19×** (slower) |

**Observation:** On AArch64 with LLVM 23.1.1, the hand-written NEON intrinsics
in `codecs/libwebp-rs/src/sharpyuv/sharpyuv_neon.rs` accelerate
`SharpYuvUpdateY` (**1.13×**) and 10-bit `SharpYuvFilterRow` (**1.48×**), while
LLVM's auto-vectorization of the safe slice loops in
`crates/libsharpyuv-core/src/sharpyuv_dsp.rs` outperforms the current NEON
wrapper on `SharpYuvUpdateRGB` (**2.67× faster** in safe C-translation) and
12-bit `SharpYuvFilterRow` (**1.19× faster**).

### 3.2 SharpYUV end-to-end conversion: AVIF C ABI (`Dsp::SCALAR`) vs WebP safe API (NEON)

Both boundaries call the exact same `#![forbid(unsafe_code)]` conversion core in
`ferrisma-sharpyuv` (`crates/libsharpyuv-core`, ADR-0033). `port=avif`
(`ferrisma-libavif-sharpyuv`) passes `Dsp::SCALAR` and pointer-offset
`RawAccess`; `port=webp` (`ferrisma-libwebp`) passes NEON SIMD DSP hooks and
bounds-checked `SliceAccess`. Three interleaved pairs per workload, fresh
process per run, 3 warmups + 30 timed conversions per process (load average
`44.21 → 42.83`):

```sh
cargo build --release --locked -p ferrisma-libavif-sharpyuv \
  --example conversion_baseline --example conversion_depth_layout
for i in 1 2 3; do
  target/release/examples/conversion_baseline avif
  target/release/examples/conversion_baseline webp
done
for i in 1 2 3; do
  target/release/examples/conversion_depth_layout avif
  target/release/examples/conversion_depth_layout webp
done
```

| Workload | Boundary & DSP path | Run 1–3 mean ms/call | Median ms/call | Peak RSS (MiB) | Output checksum |
| --- | --- | --- | ---: | ---: | ---: |
| 512×512 RGB8 → YUV420P8 | `avif` (`Dsp::SCALAR`, `RawAccess`) | 13.072, 12.972, 13.036 | **13.036** | 10.30–10.33 | `51556684` |
| 512×512 RGB8 → YUV420P8 | `webp` (NEON DSP, `SliceAccess`) | 14.056, 14.095, 14.146 | **14.095** | 10.30–10.33 | `51556684` |
| 256×256 signed RGB16 → YUV420P10 | `avif` (`Dsp::SCALAR`, `RawAccess`) | 5.363, 5.375, 5.380 | **5.375** | 4.55–4.58 | `166660870` |
| 256×256 signed RGB16 → YUV420P10 | `webp` (NEON DSP, `SliceAccess`) | 5.773, 5.767, 5.836 | **5.773** | 4.56–4.59 | `166660870` |

**Observation:** Both boundaries produce bit-identical checksums matching the
pinned SharpYUV 0.4.2 C reference (`51556684` and `166660870`, matching
[2026-11-11 extraction evidence](../research/2026-11-11-sharpyuv-shared-core-evidence.md)).
End-to-end, `ferrisma-libavif-sharpyuv` with `Dsp::SCALAR` is **7.5% faster** on
512² RGB8 (`13.036` vs `14.095 ms`) and **6.9% faster** on 256² signed RGB16
(`5.375` vs `5.773 ms`) than `ferrisma-libwebp`'s NEON + `SliceAccess` path.
This confirms empirically that wiring WebP's current NEON DSP kernels into
`ferrisma-libavif-sharpyuv` would not yield an immediate end-to-end speedup on
AArch64 unless `SharpYuvUpdateRGB` / 12-bit `FilterRow` NEON overhead and outer
loop costs are addressed first, and confirms that Ferrisma's default AVIF encode
path (which does not invoke SharpYUV) incurs zero penalty from keeping
`ferrisma-libavif-sharpyuv` on `Dsp::SCALAR`.

### 3.3 AVIF decode spot-check at `79c1095f`: `ferrisma-dav1d` vs `ferrisma-libaom`

Five interleaved repetitions per fixture at 1 and 4 threads on committed
upstream AVIF fixtures via `examples/decode_codec` (load average `37.02 →
35.90`):

```sh
cargo build --release --locked -p ferrisma-libavif --example decode_codec
for fixture in \
  codecs/libavif-rs/upstream/libavif/tests/data/seine_hdr_srgb.avif \
  codecs/libavif-rs/upstream/libavif/tests/data/io/cosmos1650_yuv444_10bpc_p3pq.avif; do
  for rep in 1 2 3 4 5; do
    target/release/examples/decode_codec dav1d 1 "$fixture" /tmp/d1.ppm
    target/release/examples/decode_codec aom   1 "$fixture" /tmp/a1.ppm
    target/release/examples/decode_codec dav1d 4 "$fixture" /tmp/d4.ppm
    target/release/examples/decode_codec aom   4 "$fixture" /tmp/a4.ppm
  done
done
```

| Fixture | Threads | `dav1d` median (min–max) ms | `libaom` median (min–max) ms | `dav1d ÷ libaom` | Decoded PPM SHA-256 (all 4 runs identical) |
| --- | ---: | ---: | ---: | ---: | --- |
| `seine_hdr_srgb.avif` (400×300) | 1 | **5.393** (5.166–5.911) | 7.608 (7.122–8.792) | **0.71×** | `088ae2f3b2bd8adf…` |
| `seine_hdr_srgb.avif` (400×300) | 4 | **2.549** (2.446–2.642) | 4.395 (4.217–4.604) | **0.58×** | `088ae2f3b2bd8adf…` |
| `cosmos1650_yuv444_10bpc_p3pq.avif` (1024×428) | 1 | **9.154** (8.484–9.365) | 13.100 (12.635–13.972) | **0.70×** | `a91057cfad846e7f…` |
| `cosmos1650_yuv444_10bpc_p3pq.avif` (1024×428) | 4 | **7.989** (7.919–22.489*) | 11.902 (11.653–12.676) | **0.67×** | `a91057cfad846e7f…` |

\* One loaded-host outlier (`22.489 ms`) on repetition 2; the other four samples
were `7.919–8.166 ms`. All four decoded PPM outputs per fixture had identical
SHA-256 across both decoders and both thread counts.

## 4. Consolidated multi-platform workspace evidence

Full-resolution (12 MP and 24 MP) three-column, decoder, conformance, and
quality numbers from the repository's committed records:

| Metric | Commit SHA | Platform(s) | Measured result | Source record |
| --- | --- | --- | --- | --- |
| `ferrisma-dav1d` vs NEON stock `dav1d 1.5.4` (1T) | `4b6d7bde` | M1 Ultra (macOS ARM64) | **1.20×** (12 MP: `164` vs `137 ms`), **1.28×** (24 MP: `324` vs `253 ms`) | [v1.0-three-column-2026-12-08.md](v1.0-three-column-2026-12-08.md) |
| `ferrisma-dav1d` vs `ferrisma-libaom` decode (1T / all threads) | `842de93a` | M1 Pro, GH Xeon 6975P-C, BS AMD EPYC | **0.50–0.69×** (1T), **0.27–0.66×** (all threads); 12 MP peak RSS **104–105 MB** vs **251 MB** (`libaom`); 24 MP 10-bit 4:4:4 **307–308 MB** vs **598–600 MB** | [v1.0-decoders-2026-11-22.md](v1.0-decoders-2026-11-22.md) |
| `ferrisma-dav1d` vs stock `dav1d` (v1.0 AVX2 scope, 1T / all threads) | `842de93a` | GH Xeon 6975P-C, BS AMD EPYC | **1.13–1.28×** (1T), **1.08–1.26×** (all threads) | [v1.0-decoders-2026-11-22.md](v1.0-decoders-2026-11-22.md) |
| `ferrisma-dav1d` multi-thread scaling (10 cores) | `d886949e` | macOS ARM64 (10 cores) | **2.15–2.47×** (12 MP), **3.03–3.45×** (24 MP), RSS +1–7% | [v1.0-avif-dav1d-threads-2026-11-23.md](v1.0-avif-dav1d-threads-2026-11-23.md) |
| `ferrisma-dav1d` Argon AV1 conformance | `d886949e` | ARM64 scalar/NEON; x86-64 scalar/AVX2 (Rosetta & `qemu-x86_64`) | **2,763 / 2,763** streams identical to Argon reference MD5 and stock `dav1d` | [v1.0-argon-dav1d-2026-11-23.md](v1.0-argon-dav1d-2026-11-23.md) |
| `ferrisma-libaom` encode 10-bit 4:4:4 q75 s6 (12 MP, 1T) | `4b6d7bde` | M1 Ultra (macOS ARM64) | **1.05×** of NEON stock C (`3,690` vs `3,513 ms`); **0.35×** of scalar C (`10,620 ms`) | [v1.0-three-column-2026-12-08.md](v1.0-three-column-2026-12-08.md) |
| `ferrisma-libaom` decode (12 MP / 24 MP, 1T) | `4b6d7bde` | M1 Ultra (macOS ARM64) | **1.01× / 1.10×** of NEON stock C (`210 / 431 ms` vs `207 / 394 ms`); **0.54× / 0.52×** of scalar C | [v1.0-three-column-2026-12-08.md](v1.0-three-column-2026-12-08.md) |
| `ferrisma-libaom` translation overhead cleanup (bitfields + stack zero-init) | `15c75edf` | M1 Ultra (macOS ARM64) | **−8.6% to −12.3%** paired encode time, 100% bit-identical (`68/68` golden, `152/152` identity), safe share `0.06% → 0.38%` | [aom-translation-overheads-2026-12-08.md](aom-translation-overheads-2026-12-08.md) |
| `ferrisma-libaom` vs `rav1e` rate-distortion (SSIMULACRA2 matched) | `54da920e` | M1 Ultra (macOS ARM64) | AOM s6 smaller estimated bytes in **23/24** cells (**−4.0% to −14.4%** on dog/flower/kodim03); AOM s7 smaller in **20/24** cells | [M2-avif-encoder-default-evidence-2026-11-12.md](M2-avif-encoder-default-evidence-2026-11-12.md) |
| `ferrisma-avif-write` streaming strip RGB→YUV + 3-ch opaque packing | `503007eb` → HEAD (2026-11-27) | M1 Ultra (macOS ARM64) | **−50.0% to −72.7%** `required_frame_bytes`; **−21.3 to −107.0 MiB** max RSS on 24 MP; bit-identical output | [ADR-0037](../adr/0037-selectable-workspace-avif-encoder.md) |

## 5. Per-library crate evaluation matrix

| Library / role | Workspace implementation | Existing Rust crates evaluated | Assembly policy (ADR-0044) | License compatibility | Bit-identity vs pinned original (ADR-0041) | Decision |
| --- | --- | --- | --- | --- | --- | --- |
| **AV1 decoder (default)** | `ferrisma-dav1d` + `ferrisma-dav1d-kernels` (`dav1d 1.5.4`) | `rav1d`, `rav1d-safe` | Workspace: **0 asm** (`core::arch` + `fearless_simd`). `rav1d`: links upstream NASM/GAS asm (`asm` feature; violates D4). `rav1d-safe`: no asm. | Workspace: BSD-2-Clause (+ Apache-2.0 OR MIT for `fearless_simd`). `rav1d`: BSD-2-Clause. `rav1d-safe`: AGPL-3.0-or-later / commercial (**blocked** by CI license gate). | Workspace: **994/994** whole decodes, **17×3,155×11** checkasm, **2,763/2,763** Argon vs `dav1d 1.5.4`. External crates: not pinned to `dav1d 1.5.4` C ABI / v1.0 ISA cap; `rav1d` symbol-collided with `libavif`. | **Keep workspace `ferrisma-dav1d` + `ferrisma-dav1d-kernels`** as default AVIF decoder. |
| **SharpYUV RGB→YUV** | `ferrisma-sharpyuv` (shared `#![forbid(unsafe_code)]` core) + `ferrisma-libavif-sharpyuv` (C ABI) | `yuvutils-rs` / `yuv`, `libwebp-sys` / `libsharpyuv-sys` | Workspace: **0 asm** (NEON/SSE2 in `ferrisma-libwebp` via `core::arch`; scalar auto-vec in AVIF). `yuv`: pure Rust SIMD. `*-sys`: links C. | Workspace: BSD-3-Clause (+ WebP PATENTS). `yuv`: BSD-3-Clause OR Apache-2.0. `*-sys`: BSD-3-Clause (C dep violates libavif-rs ADR 0010). | Workspace: **2,880** cross-port + **1,271** C oracle groups bit-identical to `libwebp 1.6.0` SharpYUV 0.4.2. `yuv`: different algorithm/rounding, no `SharpYuv*` C ABI. | **Keep shared `ferrisma-sharpyuv` core**; keep `ferrisma-libavif-sharpyuv` on `Dsp::SCALAR` until AVIF exposes SharpYUV and profiling justifies sharing SIMD DSP. |
| **AV1 encoder & reference decoder** | `ferrisma-libaom` (`libaom 3.15.2`, 631 NEON / 420 x86-64 RTCD functions) | `rav1e`, `rav1d`, `aom-sys` / `libaom-sys` | Workspace: **0 asm** (`core::arch` intrinsics; NASM-only x86 kernels stay `_c`). `rav1e` & `aom-sys`: link NASM/GAS asm (violates D1/D4; `rav1e` includes AVX-512). | Workspace: BSD-2-Clause AND BSD-3-Clause AND MIT (+ AOM PATENTS). `rav1e`: BSD-2-Clause (+ AOM PATENTS). `aom-sys`: MIT bindings over C/C++ `libaom` (violates libavif-rs ADR 0010). | Workspace: **162/162** DSP goldens, **68/68** C-confirmed AVIF goldens, **17,228/17,228** `test_libaom` Release cases. `rav1e`: no original parity, narrower feature set (no 12-bit/lossless/all-intra tuning/decoder), larger files in 23/24 cells. | **Keep `ferrisma-libaom`** as primary AVIF encoder and selectable reference decoder (`--avif-decoder=libaom`). |
| **AVIF container & reformat glue** | `ferrisma-libavif` (`libavif 1.4.2`, `avif::safe`) + `ferrisma-avif-read` / `ferrisma-avif-write` | `CrabbyAvif`, `avif-parse`, `avif-serialize`, `yuv`, `libavif-sys` | Workspace: **0 asm** (scalar `reformat.rs`, row/strip threading, opt-in ADR-0046 native YUV). `CrabbyAvif` & `libavif-sys`: link native C/asm codecs. | Workspace: BSD-2-Clause AND BSD-3-Clause (bridges: MIT OR Apache-2.0). `CrabbyAvif`: Apache-2.0. `avif-parse`: MPL-2.0 (weak copyleft review). `avif-serialize`: BSD-3-Clause. | Workspace: **64/64** CTest (**9,473** GTest; **70/9,555** all features), FuzzTest (`#421`), macOS & Linux ASan parity. External crates: incomplete feature/box parity (`avif-serialize` omitted `colr nclx`; `avif-parse` demux-only) or FFI to C codecs. | **Keep `ferrisma-libavif`** with `avif::safe` and isolated engine bridges; defer `reformat.rs` SIMD until native profiling shows a bottleneck. |

## 6. Limits of this evidence

- **Local timings at `79c1095f` ran on a loaded Apple M1 Ultra** (1-minute load
  average `35.9–44.2`). Ratios from paired/interleaved runs are indicative;
  quiet-host native Linux x86-64 measurements for SharpYUV (`dsp_bench
  sharpyuv_x86`) and AOM speed-7 SSE4.1-vs-AVX2 remain tracked in
  [v1.0-three-column-2026-12-08.md](v1.0-three-column-2026-12-08.md#open-native-x86-64-measurements).
- **External crate metrics (`rav1e`, `rav1d`, `avif-parse`)** are drawn from
  earlier committed workspace measurements when those crates were in the live
  dependency graph (`M2-avif-input.md`, `M2-avif-encoder-default-evidence-2026-11-12.md`,
  `v1.0-baseline-2026-11-12.md`) and from repository/license inspection, not from
  re-importing rejected assembly or copyleft crates into `Cargo.lock`.
