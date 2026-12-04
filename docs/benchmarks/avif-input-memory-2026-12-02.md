# Managed memory and process RSS when reading AVIF

This experiment compares the default dav1d decoder with the libaom reference
through the Ferrisma CLI. Both decode the same source AVIF and write a 512 × 384
lossless WebP. The [8-bit 4:2:0][eight] and [10-bit 4:4:4][ten] records retain
each command, input and output hashes, CLI report, and process RSS observation.

- Revision `8e88105c5d9d8bde22ae779688687ac01117c0be`, clean source, release
  profile, `--locked --features cli`, Rust `1.100.0-nightly (5a2be9f5f 2026-09-06)`.
- Apple M1 Mac mini (`Macmini9,1`), 8 cores and 8 GiB RAM, macOS 27.2.1
  (`26B131`), native ARM64. This is a shared development host. Raw records
  retain load averages for each sample.
- One warm-up and seven measured fresh processes per lane, in alternating
  order. The CLI reports the engine-managed peak. macOS `/usr/bin/time -l`
  reports the process maximum resident set size.
- The thread setting is the CLI transform option. It also reaches the dav1d
  decoder. The libaom reference decodes on one thread and can use multiple
  threads for its row conversion. The output encoder uses one thread.

## Results

Managed peak and process RSS are separate high-water marks. All output hashes
agree across both decoders and thread settings for each individual input.

| Input | AV1 decoder | Requested threads | Managed peak | Process RSS median (maximum) |
| --- | --- | ---: | ---: | ---: |
| 12 MP 8-bit 4:2:0 | dav1d | 1 | 49.8 MiB | 80.5 MiB (80.5) |
| 12 MP 8-bit 4:2:0 | libaom | 1 | 49.8 MiB | 219.8 MiB (219.8) |
| 12 MP 8-bit 4:2:0 | dav1d | 4 | 51.2 MiB | 85.6 MiB (85.7) |
| 12 MP 8-bit 4:2:0 | libaom | 4 | 51.1 MiB | 221.9 MiB (222.0) |
| 24 MP 8-bit 4:2:0 | dav1d | 1 | 88.9 MiB | 141.8 MiB (141.8) |
| 24 MP 8-bit 4:2:0 | libaom | 1 | 88.9 MiB | 414.7 MiB (415.0) |
| 24 MP 8-bit 4:2:0 | dav1d | 4 | 90.8 MiB | 150.5 MiB (150.8) |
| 24 MP 8-bit 4:2:0 | libaom | 4 | 90.8 MiB | 417.3 MiB (417.4) |
| 12 MP 10-bit 4:4:4 | dav1d | 1 | 84.7 MiB | 169.0 MiB (169.3) |
| 12 MP 10-bit 4:4:4 | libaom | 1 | 84.7 MiB | 311.4 MiB (311.4) |
| 12 MP 10-bit 4:4:4 | dav1d | 4 | 87.4 MiB | 181.0 MiB (181.1) |
| 12 MP 10-bit 4:4:4 | libaom | 4 | 87.4 MiB | 313.1 MiB (313.2) |
| 24 MP 10-bit 4:4:4 | dav1d | 1 | 157.6 MiB | 314.9 MiB (314.9) |
| 24 MP 10-bit 4:4:4 | libaom | 1 | 157.6 MiB | 592.6 MiB (592.7) |
| 24 MP 10-bit 4:4:4 | dav1d | 4 | 162.0 MiB | 334.2 MiB (336.1) |
| 24 MP 10-bit 4:4:4 | libaom | 4 | 161.9 MiB | 594.1 MiB (594.2) |

Choose a process or container memory limit based on representative workloads.
The two high-water marks can occur at different points. Process RSS also
includes the loaded process, compressed input, runtime, and encoder. These
observations document the cost around the managed budget and leave the
codec-internal allocation model in [#48](https://github.com/sebastian-software/ferrisma/issues/48)
open.

## Repeat the measurement

Build the CLI from the revision above. The plans assume a working directory
with the checkout at `repo/`, the binary at `target/release/ferrisma`, and the
verified 24 MP photograph at `ferrisma-mountain.jpg`. The latter is the
`mountain` input in [corpus-photos.json](../../scripts/bench/corpus-photos.json).
The 12 MP camera JPEG comes from the repository. Each input record contains
the exact AVIF generation command and hashes. Run generation once before
starting the timing harness. Use the same input bytes for every decoder lane.

Extract the `plan` object from each retained JSON file. Create its output
directory (`avif-memory/` or `avif-memory-10-444/`) and run the existing
[interleaved runner](../../scripts/bench/ci-perf/run_interleaved.py) from the
working directory.

```sh
python3 -I repo/scripts/bench/ci-perf/run_interleaved.py plan.json results.json
```

[eight]: evidence-2026-12-02-avif-input-memory/8bit-420.json
[ten]: evidence-2026-12-02-avif-input-memory/10bit-444.json
