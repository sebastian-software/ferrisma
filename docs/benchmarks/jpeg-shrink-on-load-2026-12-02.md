# JPEG shrink-on-load thumbnail experiment

[Issue #56](https://github.com/sebastian-software/ferrisma/issues/56) asks
whether decoding JPEG at a smaller IDCT scale pays off before the engine's
linear-light resize. This experiment runs that change inside the current
JPEG adapter and compares the lossless thumbnail with the existing
full-resolution path.

Half-scale is the most consistent candidate in this experiment. It saves
10–42% of the pipeline time and scores at least 92.6 against the current
output in the six measured cases. The quarter- and eighth-scale results
show the larger quality cost. The 24 MP landscape at 240 × 160 goes from
165.0 to 81.8 ms at one eighth and scores 80.9. Its process RSS stays at
about 17 MiB even as the managed peak falls.

## Measurements

| Source | Thumbnail | Decode scale | Median CLI pipeline | Managed peak | Median process RSS | SSIMULACRA2 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| dog | 144 × 192 | 1/1 | 107.1 ms | 48.0 MiB | 46.3 MiB | 100.0 |
| dog | 144 × 192 | 1/2 | 62.1 ms | 15.8 MiB | 20.1 MiB | 96.2 |
| dog | 144 × 192 | 1/4 | 50.9 ms | 6.3 MiB | 13.7 MiB | 92.7 |
| dog | 144 × 192 | 1/8 | 45.3 ms | 2.9 MiB | 11.5 MiB | 88.6 |
| dog | 288 × 384 | 1/1 | 139.6 ms | 49.3 MiB | 52.0 MiB | 100.0 |
| dog | 288 × 384 | 1/2 | 95.5 ms | 17.1 MiB | 25.9 MiB | 95.1 |
| dog | 288 × 384 | 1/4 | 84.2 ms | 7.0 MiB | 19.4 MiB | 90.2 |
| dog | 576 × 768 | 1/1 | 302.7 ms | 52.5 MiB | 78.0 MiB | 100.0 |
| dog | 576 × 768 | 1/2 | 258.2 ms | 19.2 MiB | 51.8 MiB | 93.0 |
| mountain | 240 × 160 | 1/1 | 165.0 ms | 18.5 MiB | 16.9 MiB | 100.0 |
| mountain | 240 × 160 | 1/2 | 106.3 ms | 9.9 MiB | 16.9 MiB | 95.2 |
| mountain | 240 × 160 | 1/4 | 90.7 ms | 5.6 MiB | 16.9 MiB | 88.5 |
| mountain | 240 × 160 | 1/8 | 81.8 ms | 3.5 MiB | 17.0 MiB | 80.9 |
| mountain | 480 × 320 | 1/1 | 218.7 ms | 20.1 MiB | 30.2 MiB | 100.0 |
| mountain | 480 × 320 | 1/2 | 164.1 ms | 11.5 MiB | 30.2 MiB | 94.4 |
| mountain | 480 × 320 | 1/4 | 142.1 ms | 7.2 MiB | 27.2 MiB | 87.0 |
| mountain | 960 × 640 | 1/1 | 467.4 ms | 24.2 MiB | 78.9 MiB | 100.0 |
| mountain | 960 × 640 | 1/2 | 418.3 ms | 15.6 MiB | 79.0 MiB | 92.6 |

Source `8e88105c5d9d8bde22ae779688687ac01117c0be`, release profile,
`--locked --features cli`, Rust `1.100.0-nightly (5a2be9f5f 2026-09-06)`,
Apple M1 Mac mini with 8 cores and 8 GiB RAM, macOS 27.2.1 (26B131).
The benchmark used one warm-up and seven measured fresh processes per
lane in alternating order. CLI pipeline time excludes reading and writing
files. `/usr/bin/time -l` measures peak RSS for the whole process. The
[raw run][run] and [quality scores][scores] contain individual samples,
commands, hashes, decoded dimensions, and host load.

The repository's 12 MP camera JPEG has EXIF orientation 6 and an embedded
profile. The CLI applies both. The 24 MP landscape is the verified
`mountain` input from [corpus-photos.json](../../scripts/bench/corpus-photos.json)
and uses the CLI's explicit sRGB assumption. Each lane uses one transform
thread, one encoder thread, the default resize filter, and lossless WebP.
The output keeps the source's upright aspect ratio. Each scaled lane leaves
at least a 2× residual linear-light resize on both axes. The scale-one
output matches the unpatched CLI byte for byte for every case.

The scorer compares PNG decodes of the lossless WebP outputs against the
scale-one result at the same final size. The resulting score describes
agreement with the current renderer on these pictures. The corpus covers
two photographs and whole-image thumbnails. Crop coordinates, odd input
dimensions, and the behavior of progressive JPEG receive separate
validation before an opt-in is exposed.

## Reproduce

The engine now exposes the half-scale lane through `--jpeg-shrink-on-load`.
With the checked-in camera JPEG, the CLI reproduced the recorded WebP hashes
at all three sizes, both with the default and with the flag. The historical
procedure below also reproduces quarter- and eighth-scale experimental lanes.

1. Build the unmodified CLI with
   `cargo build --locked --release --features cli --bin ferrisma` and save
   the binary. In a disposable checkout, add the following at the start of
   `output_options` in `src/codecs/jpeg.rs`. This changes the size declared by
   the adapter and the matching scanline decode through their existing
   shared configuration.

   ```rust
   let denominator = match std::env::var("FERRISMA_BENCH_JPEG_DENOM").as_deref() {
       Ok("2") => 2,
       Ok("4") => 4,
       Ok("8") => 8,
       Ok("1") | Err(_) => 1,
       Ok(other) => panic!("unknown benchmark JPEG denominator {other}"),
   };
   ```

   Add `scale: jpeg::decode::Scale { num: 1, denom: denominator },` to the
   returned `OutputOptions`. Rebuild and save this binary as
   `jpeg-scaling/ferrisma-scaled`.
2. From a working directory containing the checkout at `repo/` and the
   original 24 MP JPEG at `ferrisma-mountain.jpg`, extract `plan` from the
   raw run. Use the existing runner with
   `python3 -I repo/scripts/bench/ci-perf/run_interleaved.py plan.json results.json`.
   Inspect the `decoder_work:` line for the scale actually used.
3. Build the [quality scorer](../../scripts/bench/quality-match/Cargo.toml)
   with `cargo build --locked --release --manifest-path repo/scripts/bench/quality-match/Cargo.toml`.
   Convert the WebP files with `sips -s format png INPUT.webp --out OUTPUT.png`
   on macOS and repeat the commands in the retained quality record.

[run]: evidence-2026-12-02-jpeg-shrink-on-load/results.json
[scores]: evidence-2026-12-02-jpeg-shrink-on-load/quality.json
