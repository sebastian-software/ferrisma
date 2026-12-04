# Large JPEG input stage, 2026-12-04

[Issue #234](https://github.com/sebastian-software/ferrisma/issues/234)
identified two costs in the port. The progressive entropy helpers were
already inline. The extra heap allocation was in the multi-scan MCU block
list, which now uses a fixed array
([commit 0005f33e](https://github.com/sebastian-software/ferrisma/commit/0005f33ece62b67bb6d8dab2ceb29c1b5c9e9088)).
The NEON islow pass-2 helpers now expand inside their caller
([commit 4483f4ed](https://github.com/sebastian-software/ferrisma/commit/4483f4edbf6759d7e582519c02d9b32e57353157)),
as accepted in [#250 O6](https://github.com/sebastian-software/ferrisma/issues/250).
The port's [SIMD decision record](../../codecs/libjpeg-turbo-rs/docs/adr/0004-simd-after-the-portable-port.md)
records the original comparisons and bit-exact checks. This run measures the
remaining input-stage cost through the current Ferrisma pipeline for [#221](https://github.com/sebastian-software/ferrisma/issues/221).

## Workload

The 7952 × 5304 Elcito and 9504 × 6336 Beach JPEGs are the original files from
the [November baseline](v1.0-baseline-2026-11-12.md#2-avif-encode-rav1e-speed-6-versus-workspace-aom-speed-67-53).
Their bytes match the SHA-256 values in the
[photo](../../scripts/bench/corpus-photos.json) and
[large-input](../../scripts/bench/corpus-large.json) manifests. Both are
sequential JPEGs. Elcito uses an explicit sRGB assumption and Beach uses its
embedded ICC profile. Each image is decoded at full resolution, resized to
1600 × 1067, and written as 10-bit 4:4:4 AVIF with the workspace libavif/AOM
writer at quality 55 and speed 6. The transform and encoder each use one or
20 threads as indicated below. The JPEG scanline reader uses one thread.

The release CLI was built at `ca3c3b721b5889edfa06906e180bc39e853771ae` with
Rust `1.100.0-nightly (5a2be9f5f 2026-09-06)` on an Apple M1 Ultra with 20
cores and 64 GiB RAM, macOS 27.2.1 (26B131), native ARM64. Each pass used one
warm-up and seven measured fresh processes per lane, with the run order
alternating. `decode_us` includes time in the source region reader, excluding
the transform callback. CLI pipeline times exclude file I/O. `/usr/bin/time -l`
reports the whole process's maximum RSS, including opaque codec allocations.

## Results

Medians from the second pass. Decode share is the median of each sample's
`decode_us / total_us`.

| Source | Transform / encoder threads | Open (ms) | Decode (ms) | Transform (ms) | Encode (ms) | Pipeline (ms) | Decode share | Managed peak (MiB) | Process peak RSS (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Elcito | 1 / 1 | 0.11 | 290.9 | 116.0 | 1246.1 | 1655.6 | 17.6% | 36.8 | 122.9 |
| Elcito | 20 / 1 | 0.14 | 289.3 | 5.2 | 1249.2 | 1547.4 | 18.9% | 40.8 | 128.3 |
| Elcito | 20 / 20 | 0.12 | 291.7 | 5.4 | 181.9 | 481.5 | 60.3% | 40.8 | 141.9 |
| Beach | 1 / 1 | 0.29 | 253.7 | 190.2 | 959.3 | 1403.9 | 18.0% | 41.6 | 106.3 |
| Beach | 20 / 1 | 0.33 | 254.2 | 8.6 | 957.0 | 1224.9 | 20.7% | 46.4 | 113.8 |
| Beach | 20 / 20 | 0.32 | 253.1 | 9.0 | 127.5 | 392.3 | 64.5% | 46.4 | 128.6 |

JPEG input was the largest stage for both photos at 20 transform and 20
encoder threads. The source reader parsed all 5304 Elcito rows and 6336
Beach rows in every lane. The [first pass][first] measured decode shares of
60.4% and 65.9% respectively. One-minute load averages ranged from 7.7 to
13.9 in the first pass and 5.5 to 7.0 in the [repeat][repeat]. Both passes ran
on a development host with background activity. The two passes support the
stage ordering on this host. A controlled comparison with the historical
binary would be needed to attribute a speed change to specific commits.
Restart-interval and row-parallel decode remain separate work in #221.

Every output hash stayed the same within its lane across both passes,
including the warmups. With one encoder thread, the 1- and 20-thread
transform lanes produced identical AVIF bytes. The auto encoder changes
the AVIF bytes. `avifdec --info` (libavif 1.4.2) read every lane's output as
1600 × 1067, 10-bit YUV444.

## Reproduce

Download the exact files listed in the [photo](../../scripts/bench/corpus-photos.json)
and [large-input](../../scripts/bench/corpus-large.json) manifests into
`target/bench-jpeg-234` and verify their listed hashes. Save the
[repeat record][repeat] there as `repeat.json`. From the repository root at
the measured revision, build the CLI and extract the original plan.

```sh
cargo build --locked --release --features cli --bin ferrisma
jq '.plan' target/bench-jpeg-234/repeat.json > target/bench-jpeg-234/plan.json
python3 -I scripts/bench/ci-perf/run_interleaved.py \
  target/bench-jpeg-234/plan.json target/bench-jpeg-234/reproduced.json
```

[repeat]: evidence-2026-12-04-jpeg-large-input-stage/repeat.json
[first]: evidence-2026-12-04-jpeg-large-input-stage/first.json
