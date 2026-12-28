# Responsive renditions

Use this unpublished adapter to prepare several widths of the same photograph
at build time. It keeps a required subject in view, caps widths to the source
crop and reports any metadata the engine drops. The embedding tool owns
filenames, HTML, and publication. See [ADR-0058](../../docs/adr/0058-responsive-renditions.md).

## Try it locally

Run from the Ferrisma workspace root with stable Rust 1.99+ and Node.js.
This example reads a JPEG stored as 24 × 16 with EXIF orientation 6. The
result contains 8 × 12 and 16 × 24 AVIF images. The 640 request collapses
to the largest available width.

```sh
cargo +stable build --release -p ferrisma-responsive --locked
node --input-type=module -e '
  import { readFileSync } from "node:fs"
  console.log(JSON.stringify({
    version: 1,
    image: readFileSync("tests/fixtures/orientation/jpeg-6.jpg").toString("base64"),
    widths: [8, 16, 640]
  }))
' | target/release/ferrisma-responsive
```

AVIF is the default output and requires a [supported native target](../../README.md)
with panic unwinding. For a smaller WebP/JPEG-only worker, build with
`--no-default-features` and explicitly request those formats. The worker
rejects an unavailable AVIF encoder instead of substituting another format.

## Protocol version 1

Send one UTF-8 JSON object on stdin and close the stream. Use named fields
for the request, crop, core and frame. Positional arrays are rejected. Read one JSON
object on stdout on success. A rejected request exits unsuccessfully with
a diagnostic on stderr and no variant data on stdout. Rust clients can call
`ferrisma_responsive::render(request)` directly. Use
`request.resolve_crop(width, height)` with upright dimensions to inspect
the crop without decoding.

```json
{
  "version": 1,
  "image": "<standard base64 bytes>",
  "widths": [320, 640, 1280],
  "formats": ["avif", "webp"],
  "ratio": [3, 2],
  "core": { "x": 0.6, "y": 0.5, "size": 0.3 },
  "frame": { "x": 0.1, "y": 0, "width": 0.9, "height": 1 },
  "margin": 0.15
}
```

- Supply a still JPEG, PNG or WebP as padded standard base64. The adapter
  reads no source path or URL.
- `widths` contains 1–12 positive integers. Omit `formats` for `["avif"]`.
  An explicit list must contain 1–3 distinct names from `avif`, `webp` and `jpeg`.
- With `webp` in that list, the optional `"webp":{"method":2,"quality":76}`
  object selects lossy WebP settings for every WebP width. Method is an
  integer from 0 to 6 and quality is an integer from 1 to 100. Omit either
  member to use its default (4 and 75 respectively). Explicit nulls, unknown
  members and WebP settings without a WebP output are errors. Rebuild an
  older v1 worker before using this field. Rust struct literals should
  supply `webp: None` to retain the defaults.
- All geometry is in the upright image. The optional `ratio` uses positive
  integers reduced to lowest terms. Its default is the source aspect ratio.
  Without further hints the adapter centers the largest fitting rectangle.
- `core` specifies a required square with normalized center and a side length
  relative to the shorter source dimension. Pixel boundaries round outward.
  Coordinates within four machine epsilons of an integer pixel (scaled by
  the axis length) snap to that pixel before rounding. An out-of-bounds
  or impossible core fails the entire request.
- `frame` is a preferred normalized rectangle with a top-left origin. Its
  size and position yield to source bounds and the core. Without a frame,
  `margin` reserves space around the core where possible. Its default is
  0.15 on each side and the permitted range is `[0, 0.5)`.
- For an existing art direction, replace **all** four framing options with
  `"crop":{"left":0,"top":0,"width":800,"height":600}` in whole pixels.
  Crops must lie entirely inside the upright source.
- The response contains `version`, resolved pixel `crop` and `variants` in
  requested format order, then ascending deduplicated width. Height rounds
  to the nearest pixel with a minimum of one. Each variant contains
  `width`, `height`, `format`, padded base64 `data`, `cached` (false for a
  fresh encode), and the engine's `discarded` names. The `report` records
  input and output depth, decoder and engine frame counts, orientation and
  encoder buffer sizes, and peak managed bytes of the original transcode.

## Processing and limits

Ferrisma applies the upright crop and resizes with its default linear-light
F32 Lanczos3 path. Encoder defaults apply unless WebP controls are supplied.
For an interactive preview, try method 2 and quality 76. For publication,
omit `webp` or specify method 4 and quality 75. The two settings can change
both file size and image detail. The caller chooses when to use them.
See the [Vite example](../../bindings/node/README.md#webp-previews-and-publication).

The adapter assumes untagged SDR images are sRGB, uses the CMS for a sole
rendered ICC profile, and applies strict policy when CICP is present. Conflicting signals,
HDR, animation and non-opaque alpha requested as JPEG are refused. Metadata
is dropped and reported. Inspect `discarded` before publishing.

| Budget | Limit |
| --- | --- |
| JSON request | 44 MiB |
| Decoded base64 input | 32 MiB, 24 million source pixels |
| Output pixels summed over all widths and formats | 64 million |
| Encoded bytes before base64 | 16 MiB per variant, 32 MiB total |
| Engine-managed allocations | 512 MiB per transform |

The adapter stages the response and runs a separate transcode per variant.
The managed budget excludes wire buffers and opaque codec allocations.
Hosts must bound their own concurrency, process lifetime and memory use.
Keep the local build executable separate from public request handling.

## Reuse variants across builds

Set `FERRISMA_CACHE_DIR` to an absolute, private directory outside the site
and build output. Leave it unset to disable caching. Rust callers select
`ferrisma_responsive::render_cached(request, directory)` explicitly.
Run the example twice with the same directory. The second response should
show `cached: true` on both variants. A new width can reuse the others.
The report on a hit describes the original encode.

The key covers the source bytes, upright crop, actual dimensions, format,
policy revision, worker version, AVIF feature, root manifest and lockfile.
WebP entries also distinguish the effective method and quality. Repeating
the defaults reuses existing files. Switching settings for a preview leaves
JPEG, AVIF and previously published WebP entries available for reuse.
Page location, alt text and filenames stay outside this contract. For a public
URL, hash the final encoded bytes independently. Keep the cache private even
for unpublished drafts. Never serve or commit it. The checksum assumes trusted
writers. The worker repairs damaged records and rejects inaccessible paths.

The operator owns size limits and retention. Remove the `responsive-v1`
subdirectory between jobs to reclaim space. See [ADR-0059](../../docs/adr/0059-responsive-cache.md)
for trade-offs. To measure across fresh processes on Linux or macOS run

```sh
cargo +stable build --release --locked -p ferrisma-responsive
python3 crates/ferrisma-responsive/measure_cache.py target/release/ferrisma-responsive
```

## Verification

```sh
cargo +stable test --locked -p ferrisma-responsive
cargo +stable clippy --locked -p ferrisma-responsive --all-targets --no-deps -- -D warnings
# Verify the reduced build and explicit refusal of AVIF
cargo +stable test --locked -p ferrisma-responsive --no-default-features
```
