# Scheduling responsive Vite imports

`responsiveImages()` handles one local master at a time by default. To let
independent imports overlap, first [install the worker](README.md#experimental-responsive-imports-from-a-checkout).
Then size the queue for the build host.

```js
import { responsiveImages } from "ferrisma/vite";

export default {
  plugins: [
    responsiveImages({
      concurrency: 2,
      memoryBudgetBytes: 2 * 1024 ** 3,
      widths: [480, 1200, 2400],
    }),
  ],
};
```

- `concurrency` is an integer from 1 to 16. The default is 1.
- `memoryBudgetBytes` must be a safe integer of at least 1 GiB. The default
  is 2 GiB. Each active import reserves 1 GiB. The effective limit is the
  smaller of `concurrency` and the number of whole reservations that fit.
- Both settings apply to the entire plugin instance, including cache hits.
  `forImage` cannot override them. Direct calls to `renderResponsive` bypass
  the queue. Scheduling leaves the worker protocol, cache keys and the
  order of variants within each import unchanged.
  Formats still default to AVIF.
- The queue admits imports in arrival order before opening the master. An
  import holds its slot through validation, reading, conversion and Vite asset
  emission or development module creation. A failure rejects that import and
  frees the slot. Separate imports can finish out of order.

One reservation allows for the worker's 512 MiB managed raster limit plus
512 MiB of headroom for source bytes, encoded variants, base64 and JSON
copies. A small compressed JPEG can still expand to a large raster. The
reservation charges the same amount regardless of file size and allocates
no memory itself. Codec scratch space, allocator overhead, retained Vite
assets and other plugin instances can increase total RSS beyond this
estimate. Leave room for the rest of the build. Workers can themselves
use multiple threads. Measure a representative cold build and a cache hit
before increasing the limits.

## Reproduce the high-resolution check

Use the [verified mountain and deer JPEGs](https://github.com/sebastian-software/ferrisma-assets/tree/v1/batch/high-mp)
from a local checkout of `sebastian-software/ferrisma-assets` at tag `v1`
and the EXIF-rotated dog fixture from this repository. From the repository
root with Node dependencies installed in `bindings/node`, run

```sh
cargo +stable build --release --locked -p ferrisma-responsive
export FERRISMA_BIN="$PWD/target/release/ferrisma-responsive"
photos="$HOME/.cache/ferrisma-assets/batch/high-mp"
node bindings/node/scripts/bench-vite.mjs \
  "$photos/ferrisma-mountain.jpg" "$photos/ferrisma-deer.jpg" \
  codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg
```

The check uses two 6000 × 4000 sources and one upright 3024 × 4032 source.
It requests WebP explicitly at widths 480, 1200 and 2400 with method 4 and
quality 75. It compares all nine assets to uncached serial worker output,
checks the development data URLs in round zero, and verifies cache hits
through the adapter after each pair. A pair comprises a production build
with a new private cache followed by a second build using that directory.
Only the calls to Vite's production `build` are timed. Round zero warms the
toolchain. The next three rounds rotate the order of the limits. The script
prints one JSON object per line.

## Local observations

On 2026-12-28 the Linux x86-64 run used an AMD EPYC 9V74 host with a
four-core CPU quota, Rust 1.101.0, Node 24.22.3 and Vite 8.3.8. The nine
outputs were byte-identical across all runs and totaled 1,903,888 bytes.
The highest reported managed memory for any single variant was 92,446,448 bytes.

| Imports | Cold | Warm | Sampled peak RSS, cold |
| ---: | ---: | ---: | ---: |
| 1 | 3,563 ms | 266 ms | 470.4 MiB |
| 2 | 2,417 ms | 239 ms | 461.4 MiB |
| 3 | 2,017 ms | 220 ms | 533.2 MiB |

Times are medians of three builds per cell. The RSS column shows the
highest sample in the three cold builds. On Linux the script samples
the Node process and its direct children every 20 ms. Sampling can miss
brief peaks, shared pages can count twice, and Vite and Node retain some
memory between builds. Results depend on the machine, workload and host
load. Measure AVIF separately.
