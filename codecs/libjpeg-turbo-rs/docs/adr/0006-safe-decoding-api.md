# Offer a safe row-streaming decoder over the translated API

- Status: accepted
- Created: 2026-11-08
- Updated: 2026-12-08

## Context

Work packages 1 to 6 translate the libjpeg API as it is: a decompression
object with public fields, functions that return `Result<_, ErrorExit>`, an
error manager whose default prints to standard error, and row lists for the
output ([ADR 0005](0005-rust-representation.md)). A Rust program can drive it,
as the WP7 `djpeg` driver does, but it has to know the call order, set fields
at the right time and read the error code out of `cinfo.err`. ADR 0005 leaves
two questions to work package 8: what the safe API re-exports, and the error
manager it installs.

Ferrisma's `jpeg-read` adapter (`src/codecs/jpeg.rs`) is the first user. It
reads the header, the ICC profile and the EXIF orientation when it opens a
file, and later emits RGB rows of a region to a sink, with a memory budget.
With `zune-jpeg` it decodes the full frame for every region. Shrink-on-load
needs libjpeg's scaled IDCT
([Ferrisma ADR-0023](https://github.com/sebastian-software/ferrisma/blob/main/docs/adr/0023-decode-side-work-and-scaling-policy.md)).

## Decision

1. **An own module, re-exported at the crate root.** `src/decode.rs` holds the
   safe API, and `src/lib.rs` re-exports its types. It translates no upstream
   file, so [tools/units.json](../../tools/units.json) lists it under
   `own_modules`. The translated modules stay public, for the tests and for
   callers that need what the safe API omits.
2. **Two types, in the order of the libjpeg API.**
   - `Decoder::new` (or `with_options`) creates the object, attaches the data
     with `jpeg_mem_src`, saves APP1 and APP2 markers and reads the header.
     It offers the header, the EXIF data, the ICC profile and
     `output_info`, which runs `jpeg_calc_output_dimensions`.
   - `Decoder::start` sets the output parameters and calls
     `jpeg_start_decompress`. It returns `Scanlines`, which crops columns
     (`jpeg_crop_scanline`), skips rows (`jpeg_skip_scanlines`), reads rows
     into a caller buffer (`jpeg_read_scanlines`) and finishes
     (`jpeg_finish_decompress`).
   - Dropping either type calls `jpeg_destroy_decompress`. A region decode
     drops `Scanlines` after its last row.
3. **Options are libjpeg's parameters.** `DecoderOptions` sets
   `max_memory_to_use`, which overrides `JPEGMEM` as ADR 0005 decision 2
   expects, and `fail_on_warning`. `OutputOptions` sets `out_color_space`,
   `scale_num` and `scale_denom`, `dct_method`, `do_fancy_upsampling` and
   `do_block_smoothing`, with libjpeg's defaults. Only in-scope values can be
   expressed. Each `output_info` or `start` applies a complete set of options;
   `format: None` restores the output color space chosen by `jpeg_read_header`,
   even after a probe with an explicit format. The wrapper saves that default
   instead of inheriting mutable state from earlier probes. The output formats
   are the 8-bit color spaces except RGB565.
   Raw data, buffered-image mode, color quantization and suspending sources
   are not offered.
4. **An error manager that records.** It replaces every default that prints:
   `error_exit` keeps the message, and `emit_message` counts and keeps
   warnings, the first 64 of them. Trace messages are dropped. A libjpeg error
   becomes `Error::Library` with upstream's code and formatted text. With
   `fail_on_warning`, `emit_message` stops the decode at the first warning
   with `Error::Warning`, as an application can stop it with `longjmp`.
   Arguments of the safe API that libjpeg would misread fail with
   `Error::InvalidArgument` before any call. Out-of-scope files fail with
   upstream's codes where libjpeg reaches them, for example
   `JERR_BAD_PRECISION` at the start of a 12-bit file. The safe API does not
   check them earlier.
5. **Metadata as libjpeg delivers it.** `icc_profile` is
   `jpeg_read_icc_profile`. `exif` returns the TIFF data of the first APP1
   segment that starts with `Exif\0\0`. Parsing EXIF, the orientation for
   example, is the caller's job: it is not part of libjpeg.
6. **Optional scan budget (#202).** `Decoder::start_with_scan_limit` takes a
   positive scan count including the first scan. For multiscan images it
   installs libjpeg's progress callback, using the same checkpoint as
   TurboJPEG's `TJPARAM_SCANLIMIT`. The callback stops after the first
   over-budget scan header and before decoding that scan's entropy data.
   `StartError::ScanLimitExceeded` names the limit. Other startup failures
   retain their `Error` in `StartError::Decode`. `Decoder::start` and the
   header APIs keep their existing signatures and behavior. `JpegSource`
   uses a budget of 100 during pixel decoding and maps a refusal to
   `InputLimitExceeded`. `inspect` reads JPEG headers without decoding scans.
7. **Parallel strip and restart-interval decoding (#221).** `src/parallel.rs`
   (listed under `own_modules` in [tools/units.json](../../tools/units.json),
   safe Rust with no `unsafe` and no dependencies beyond `std::thread::scope`)
   accelerates [`Scanlines::read_rows`] and [`Scanlines::for_each_row`] when
   [`Scanlines::set_threads`] is greater than 1:
   - Single-scan sequential Huffman JPEGs with restart intervals (`DRI` /
     `RST0..RST7`) scan restart marker offsets once and decode restart
     intervals (Huffman + IDCT + upsampling + color conversion) in parallel
     across worker threads in memory-bounded horizontal bands.
   - Single-scan sequential Huffman JPEGs without restart intervals pipeline
     entropy decoding on the calling thread with parallel IDCT, upsampling
     and color conversion on worker threads over reusable bounded strip slots.
   - Progressive and multi-scan JPEGs execute block smoothing (when active),
     IDCT, upsampling and color conversion in parallel directly from the
     preloaded virtual coefficient arrays (`virt_barray_list`).
   - All three paths invoke the exact same scalar and SIMD IDCT, upsampling
     and color-conversion kernels as single-threaded decoding and preserve
     vertical fancy-upsampling context rows across strip boundaries,
     guaranteeing bit-identical pixels across thread counts.
   - Small images, unsupported modes (such as arithmetic coding), tight
     memory ceilings (`Scanlines::set_parallel_memory_limit`) and any
     malformed restart stream fall back cleanly to single-threaded decoding.

## Consequences

- Ferrisma's adapter can emit rows as they are decoded, skip the rows above
  a region, crop to its iMCU-aligned columns and request a scaled decode,
  without `unsafe` and without the translated API.
- Every call of the safe API is an upstream call in upstream's order, so the
  WP6 and WP2 probes can check it against the C oracle with the same options
  and plan.
- `max_memory_to_use` limits only the whole-image buffers of progressive and
  buffered decoding, as upstream's memory manager does. The other
  allocations are not capped, and the adapter has to account for them.
- `Decoder` and `Scanlines` are not `Send`: the decompression object holds
  boxed method objects, and the error manager shares its log through an
  `Rc`. A decode runs on the thread that started it.
- Warnings of a failed `start` or `finish` are lost with the decoder; the
  error itself is kept.
- A `read_rows` call that fails partway returns the error, not the number of
  rows it wrote before it. A caller that needs every good row of a damaged
  file reads one row per call.

## Alternatives considered

- **A separate crate for the safe API.** Not needed: the safe API adds no
  `unsafe` and no dependency, and one crate keeps Ferrisma's dependency
  simple. A separate crate stays the place for a test C interface
  ([ADR 0003](0003-toolchain-and-unsafe-policy.md)).
- **A one-call full-frame decode.** It would materialize the whole image,
  which is what Ferrisma wants to avoid. A caller can build it from
  `Scanlines`.
- **A row iterator.** An iterator would allocate a row per item or lend rows
  with lifetimes tied to the decoder. A caller buffer of whole rows maps
  directly onto `jpeg_read_scanlines`.
- **Parsing the EXIF orientation here.** It is not upstream code, and
  Ferrisma already has a parser for it.

## Validation

`tests/wp8_decode.rs` runs each decode through the safe API and through the
oracle's WP6 probe, with the same options and plan, and compares output
dimensions, crops, a hash of every row, warnings and errors. It compares
metadata with the WP2 probe, and the memory limit with the oracle's
`JPEGMEM`. The bounded start checks exact and lower budgets on ordinary JPEG
fixtures and compares in-budget samples against the C oracle. The record is falsified if the safe API decodes any in-scope input
differently from the oracle under the same parameters, or if Ferrisma's
adapter needs a libjpeg call that the safe API does not offer.

## Review when

- Ferrisma's adapter adopts the decoder
  ([ferrisma#14](https://github.com/sebastian-software/ferrisma/issues/14))
  and needs a call the API lacks.
- A caller needs `Send` decoders or a suspending source.
- The SIMD packages add options, for example a choice of kernels.
