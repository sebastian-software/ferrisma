# JPEG XL transform scaling after row-pipeline batching

The November baseline reported slow all-core transforms behind the workspace
JPEG XL reader on a 24 MP photograph. This run checks the same standard SDR
workload after row-pipeline batching. [Original finding](https://github.com/sebastian-software/ferrisma/issues/233),
[row-pipeline work](https://github.com/sebastian-software/ferrisma/issues/59).

The original run used the rendered-ICC transform for standard SDR JPEG XL.
Today the reader presents structurally signaled SDR as typed CICP when the
source carries that signal. A source with a real embedded ICC profile still
uses the ICC path. [ADR-0015](../adr/0015-typed-output-color-signals.md)

The row pipeline now pools buffers, batches strips and prioritizes worker
wakeups. The workspace JPEG XL source reconstructs the frame and
joins its decode workers before it delivers the first row. The f32 executor
then starts its resize workers on that row. The CLI's `decode_us` includes
the source stage and `transform_us` captures downstream resize work after
subtracting time spent feeding the writer. [ADR-0022](../adr/0022-parallel-row-pipeline-and-engine.md),
[row-pipeline batching](https://github.com/sebastian-software/ferrisma/pull/295),
[decoder worker lifetimes](https://github.com/sebastian-software/ferrisma/pull/296).

## Measurements

| Transform threads | Decode median | Transform median | Transform range | Encode median | CLI total median | Peak RSS median |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 563.4 ms | 231.28 ms | 230.12–232.00 ms | 232.9 ms | 1,029.8 ms | 357.5 MiB |
| 4 | 177.2 ms | 60.56 ms | 60.12–61.37 ms | 232.5 ms | 473.8 ms | 364.1 MiB |
| 8 | 115.2 ms | 30.98 ms | 30.95–31.29 ms | 233.5 ms | 382.8 ms | 370.1 MiB |
| 20 (automatic) | 109.7 ms | 17.85 ms | 17.66–18.45 ms | 233.1 ms | 363.8 ms | 391.8 MiB |

The standard SDR transform scales past eight threads on this workload. At
20 threads it was 1.74× as fast as at eight, and all 28 measured outputs
were byte-identical. The writer accounts for about two thirds of the all-core
transcode at the stage medians. Three separate 1 ms call-stack captures
started late in the short process and mostly caught the WebP writer. They
show where the process spent the sampled interval. The stage timers quantify
resize scaling. The experiment covers the current CICP path for one VarDCT
photograph. [Stage measurements](evidence-2026-12-04-jpeg-xl-transform-scaling/results.json),
[profile excerpts](evidence-2026-12-04-jpeg-xl-transform-scaling/profile.txt).

## Reproduce

The source is the 24 MP Mountain photograph from the original baseline. Its
JPEG SHA-256 is
`e1c73ee88188b350464d0b63599301c84585fc2ca0345416d84293f0fa5ba13b`.
Build the release CLI at `ca3c3b721b5889edfa06906e180bc39e853771ae` and
generate the VarDCT input with the current encoder.
[Corpus record](../../scripts/bench/corpus-photos.json).

```sh
cargo +nightly-2026-09-07 build --locked --release -p ferrisma --features cli --bin ferrisma
./target/release/ferrisma ferrisma-mountain.jpg mountain-vardct.jxl 6000 4000 \
  --assume-srgb --jxl-distance=1 --encoder-threads=1 --transform-threads=1
```

The generated JXL SHA-256 on Apple Silicon was
`dbfedb49932fd0088174fb58466a73b9d52b905d0763b8af37bae3ab3a3152ef`.
Every timed lane emits a 2048×1365 WebP with quality 75, method 4 and
one encoder thread. Only `--transform-threads` varies, so the encoder's
own worker count cannot contribute to the measured scaling. The pinned
Rust toolchain was `1.100.0-nightly (5a2be9f5f 2026-09-06)` on macOS 27.2.1
(26B131), Apple M1 Ultra, 20 logical CPUs and 64 GiB RAM. Host CPU idle
samples were about 96–98% around the benchmark after the first `top` sample.
The one-minute load average ranged from 4.34 to 4.95 during the timed lane.
There was one warm-up and seven measured fresh processes per lane, with
alternating order. [Host samples](evidence-2026-12-04-jpeg-xl-transform-scaling/host.txt).

In a scratch directory with `mountain-vardct.jxl` and a `ferrisma` symlink
to the release binary, extract `plan` from the saved measurements to
`plan.json`. Run `scripts/bench/ci-perf/run_interleaved.py` with that plan.
For the profile, launch the automatic-thread lane and attach `sample` at a
1 ms interval with `-mayDie`, as in the repository's profile script.
[Sampling script](../../scripts/bench/profile.sh).
