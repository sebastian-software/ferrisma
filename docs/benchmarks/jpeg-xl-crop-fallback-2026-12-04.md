# JPEG XL crop fallback on a 12 MP photograph

The workspace decoder reconstructs the full frame for every crop. This run
measures the cost after the decoder gained SIMD dispatch and parallel group
decoding. It compares a full frame and a center crop covering one quarter of
the source pixels. Both process the same JPEG XL file into a 756×1008 lossless
WebP with one encoder thread. The two outputs depict different parts of the
photograph, so the encode stage is excluded from the decode comparison.
[ADR-0032](../adr/0032-jpeg-xl-workspace-decoder-input.md).

## Measurements

| Input | Transform threads | Decode full → crop | Crop / full | Peak managed full → crop | Peak RSS full → crop |
| --- | ---: | ---: | ---: | ---: | ---: |
| VarDCT, d1 | 1 | 352.3 → 296.0 ms | 84% | 157.0 → 46.1 MiB | 188.1 → 82.9 MiB |
| VarDCT, d1 | 4 | 186.8 → 138.9 ms | 74% | 160.1 → 48.4 MiB | 192.9 → 87.7 MiB |
| Lossless Modular | 1 | 518.4 → 464.2 ms | 90% | 157.0 → 46.1 MiB | 162.4 → 57.3 MiB |
| Lossless Modular | 4 | 223.5 → 174.0 ms | 78% | 160.1 → 48.4 MiB | 167.8 → 62.6 MiB |

The CLI reported at least 12,192,768 reconstructed pixels and 4,032 entropy
rows for all lanes. The crop delivered 2,016 rows and the adapter retained
only those 2,016 cropped rows. Process RSS includes opaque codec memory.
Each input and crop configuration produced the same output hash at one and
four threads. The adapter tests compare decoded crop samples bit for bit with
the same rectangle from a full decode. These measurements cover one photograph
in two encodings on one host. The measured decode stage includes the adapter's
work to receive and retain pixels. [Adapter tests](../../crates/ferrisma-jxl-decoder/src/lib.rs).

## Reproduce

Ferrisma 0.2.0 at `85008841ac5dcdd2bd4dcb344f439bcbe01f723c`, built with Rust
`1.100.0-nightly (5a2be9f5f 2026-09-06)` on a GitHub-hosted Ubuntu 24.04 runner
with an Intel Xeon 6975P-C and four vCPUs. `vmstat` measured 99–100% idle CPU in
one-second samples before and after the benchmark, excluding its since-boot
row. The one-minute load average during the run, which includes the preceding
build, ranged from 2.03 to 2.71. The harness runs one warm-up and seven
measured fresh processes per lane, with alternating order. The table shows
medians. Decode time and managed peak come from the CLI report, and GNU time
measures process RSS. [Hosted run](https://github.com/sebastian-software/ferrisma/actions/runs/47350611495),
[host samples](evidence-2026-12-04-jpeg-xl-crop-fallback/host.txt),
[measurements](evidence-2026-12-04-jpeg-xl-crop-fallback/results.json).

The harness prepares the two JPEG XL encodings from the repository's camera JPEG
with SHA-256 `fc67748b1f04aba4ae38476adae70bd9c6157ee0d86db1e93c05aca5815b42e4`.
Ferrisma applies its EXIF orientation and rendered ICC profile, producing an
upright 3024×4032 source for the benchmark. The run record contains the input
hashes and the exact commands for each timed lane.
[Camera JPEG](../../codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg).

In GitHub Actions, dispatch `bench-v1-perf.yml` with `only=jxl-crop`. To run
it locally, build the release CLI and give the harness a scratch directory.

```sh
cargo +nightly-2026-09-07 build --locked --release -p ferrisma --features cli --bin ferrisma
python3 -I scripts/bench/ci-perf/jxl_crop.py target/release/ferrisma "$(mktemp -d)"
```
