# Export the C ABI from a separate crate that only the test harnesses link

- Status: deprecated (retired 2026-12-29, issue #743)
- Created: 2026-11-05
- Updated: 2026-12-29

## Context

The unmodified upstream tools (`dwebp`, `cwebp`, `webpinfo`, `webpmux` and the
animation tools) and the upstream fuzzers are the strongest end-to-end
conformance evidence when they link the Rust library through the original
public headers, as in both sister ports. Exporting a C ABI needs raw pointers
and therefore `unsafe` code, which the library denies.

The Rust ports target Rust programs only (owner decision of 2026-11-08 across
the codec ports): a C ABI exists for the upstream test harnesses alone and
belongs in a crate of its own that the engine never links. Until 2026-12-03
the ABI was the module `src/abi` of the library, which therefore built a
`staticlib` and a `cdylib` and allowed `unsafe` on that module.

## Decision

The crate `abi/` (package `ferrisma-libwebp-abi`, library `webp_abi`) exports
the public headers, one module per header: `abi/src/types.rs` (`WebPMalloc`,
`WebPFree`), `decode.rs`, `encode.rs`, `demux.rs` and `mux.rs`, written by
WP12, WP12, WP13, WP14 and WP15. SharpYUV's header and the internal headers
(`thread_utils.h`, `dsp/cpu.h` apart from the `VP8GetCPUInfo` data symbol) are
not exported.

- **The crate.** It depends on the library and builds the `staticlib` and the
  `cdylib` (and an `rlib` for its own tests); the library builds as a Rust
  library only. It is a member of the root workspace, outside the default
  members, with `publish = false`: test tooling of this port, never a
  dependency of the engine or of a published package. Its features `simd`
  (default, forwarded to the library) and `oracle` mean what the library's
  mean. `tools/units.json` lists its modules as the `abi` entries, and
  `tools/units.py` checks them and their provenance headers.
- **Structs.** Public structs without pointers are shared with `src/webp`
  ([ADR 0003](0003-rust-representation.md)). Structs with pointers or callbacks
  get a `#[repr(C)]` mirror with the C field order, types and padding, and are
  converted to and from the safe representation at the boundary. Each package
  verifies size, alignment and field offsets of its mirrors against the C
  compiler with a probe.
- **Functions.** Exported functions keep snake-case Rust names and take their C
  name from `#[unsafe(export_name = "WebPDecodeRGBA")]`. The header's
  `static inline` wrappers (`WebPGetFeatures`, `WebPInitDecoderConfig`,
  `WebPConfigInit` and similar) are not exported; their `...Internal` targets are,
  with the same ABI version checks (`WEBP_DECODER_ABI_VERSION` 0x0210,
  `WEBP_ENCODER_ABI_VERSION` 0x0210, `WEBP_DEMUX_ABI_VERSION` 0x0107,
  `WEBP_MUX_ABI_VERSION` 0x0109).
- **Arguments.** `NULL` and invalid arguments produce the status the C function
  returns for them, checked before any conversion. A pointer and size become a
  slice only after those checks, under the header's documented caller contract.
- **Memory.** Buffers that C callers release with `WebPFree` (decoded images,
  encoded output, mux assemblies) are allocated with the platform `malloc`,
  declared in this crate, because upstream's `WebPFree` is `free` and callers
  have long used either. `WebPMalloc` and `WebPFree` export the same pair.
- **The library's crate-private items.** The boundary needs a few items that
  the library keeps private: the incremental decoder's output buffers, to lend
  caller memory to them and read their planes back; the demuxer's input and
  the private fields of its two iterators; the animation decoder's canvas; and
  the animation encoder's error string. The library offers them as the
  doc-hidden module `webp::abi_internals`, compiled only with the Cargo feature
  `abi-internals`, which only this crate enables. Each of its functions
  forwards to one crate-private item. The feature is not part of the library's
  API and carries no compatibility promise; without it the library's public
  API is what it was without the ABI. The checks test the library by itself,
  without the feature, and this crate by itself.
- **Data symbols.** `VP8GetCPUInfo` is a nullable function pointer that the
  upstream tools assign; it is exported from this crate as a pointer-sized
  static with interior mutability, never as a `static mut`, and its Rust name
  is private, so only C writes it. The library does not read it and never
  calls a foreign function: it keeps a selection of its own
  (`webp::dsp::cpu`, [ADR 0008](0008-simd-modules.md)) that is disabled (C:
  `NULL`, `-noasm`), the built-in query, or a caller's query, set with the safe
  functions `disable_cpu_query`, `use_builtin_cpu_query` and
  `restrict_cpu_query`. Every exported function first brings that selection in
  line with the pointer (`sync_cpu_query`; a unit test of this crate checks
  that no export omits the call). Two rules follow:
  - *A caller's query only restricts.* The library reports a feature when the
    caller's function and its own query both report it. A function that C
    stored can therefore turn SIMD variants off, which is what the tools and
    the oracle's level cap (`tools/oracle/probe_support/simd_level.c`) do, but
    it cannot select instructions that the running CPU lacks. That makes the
    library's setter safe. A function that claims such a feature makes C
    libwebp execute an unsupported instruction; here it is ignored.
  - *A change of the pointer takes effect at the next call of an exported
    function*, where C's `WEBP_DSP_INIT` re-runs an `Init` function for a
    changed pointer. A write from another thread during a call is not seen by
    that call.
- **Panics.** A panic must not cross the boundary; since Rust 1.81 a panic
  that reaches an `extern "C"` function aborts the process. ABI functions must
  not panic on any input that the C function defines.

Every unsafe operation sits in its own `unsafe` block with a `// SAFETY:`
comment that argues locally why it is sound; `abi/src/lib.rs` denies
`unsafe_op_in_unsafe_fn`, `clippy::undocumented_unsafe_blocks` and
`clippy::multiple_unsafe_ops_per_block` to enforce that shape. The library
itself contains no `unsafe` outside the SIMD modules of ADR 0008
([ADR 0005](0005-toolchain-and-unsafe-policy.md)).

The consumer builds (upstream tools and fuzzers linked against this crate's
static library) are added by the integration packages through
`tools/oracle/probes/<wp>/oracle.cmake` ([ADR 0002](0002-differential-oracle.md));
`tools/build_oracle.py --rust-lib` builds the static library and passes its
path. The crate's tests (`abi/tests`) compare those builds with the oracle and
the mirrors with the C compiler.

## 2026-11-10 amendment

The original data-symbol decision kept C compatibility but exposed its atomic
pointer to safe Rust. Once dispatch began calling custom queries, that access
could turn an arbitrary safe Rust store into undefined behavior. The symbol
remained exported for existing C consumers, while the Rust name became private
and Rust callers got bounded setters: two safe ones for `NULL` and the built-in
query, and an `unsafe` typed setter for a custom callback, whose contract was
to report only features that the host supports. The 2026-12-03 amendment
replaces those setters.

## 2026-12-03 amendment

The ABI moved from the module `src/abi` into the crate `abi/` (issue #85,
owner decision of 2026-11-08). Three choices came with the move:

1. **Placement and name.** `codecs/libwebp-rs/abi`, package
   `ferrisma-libwebp-abi`, library `webp_abi`. It stays with the port's tools
   and tests, which are its only users; a library also named `webp` would
   collide with the library's artifact names in the shared `target/`. The
   static library is `libwebp_abi.a`.
2. **Access to crate-private items** through the `abi-internals` feature and
   the doc-hidden `webp::abi_internals` module, as described above. The
   alternatives were to make the items public (a wider API for every user, for
   the sake of test tooling) or to keep the module doc-hidden but always
   compiled (no gate, so nothing keeps other code from relying on it).
3. **The CPU query.** The library used to read the exported pointer from its
   ABI module and to call the function it held, which needs `unsafe`. A
   library without the ABI cannot see the pointer, and Rust has no safe way to
   run code before `main` to register it, so the ABI crate carries the
   pointer's value into a selection that the library owns, at the start of
   every exported function. The library's `unsafe` typed setter of 2026-11-10
   became the safe `restrict_cpu_query`, because the library now combines a
   caller's answers with its own query. Both rules under "Data symbols" are
   changes of behavior: a pointer change is seen at the next ABI call rather
   than at the next dispatch call, and a query that claims a feature the host
   lacks is ignored instead of obeyed. Neither changes a result that C defines
   for the upstream tools and probes, which assign the pointer before their
   calls and only ever restrict the built-in query. The setters moved from
   `webp::abi::decode` to `webp::dsp::cpu`.

Reevaluate the data-symbol boundary if dispatch becomes scoped to a decoder
instance instead of process-wide.

## Consequences

All boundary `unsafe` code sits in one crate of five files with a reviewable
argument per operation, and no Rust program that depends on the library
compiles or links it. The ABI layer costs a conversion per call and one
comparison of the query pointer per exported function, which the safe API
(WP16, WP17) avoids. Linking the platform `malloc` adds no dependency beyond
the C library that Rust's standard library already links. The library is
built twice by the checks, with and without `abi-internals`.

## 2026-12-29 retirement amendment

The C ABI crate `codecs/libwebp-rs/abi` (`ferrisma-libwebp-abi`, library
`webp_abi`), the library's `abi-internals` feature and doc-hidden
`webp::abi_internals` module, and the `--rust-lib` / `LIBWEBP_RS_STATICLIB`
consumer builds in `tools/build_oracle.py` and `tools/oracle/probes/wp12..wp15`
were retired (issue #743).

End-to-end conformance and SIMD-gate evidence against upstream C `libwebp` now
runs directly through `ferrisma-libwebp`'s Rust API without any C ABI layer:

- `tests/wp12_conformance.rs` replaces `abi/tests/wp12_tools.rs`: verifies all
  480 MD5 checksums of `libwebp_tests.md5` (with and without `-noasm`, 960
  verifications), all 33 lossless vectors in all five formats (330 comparisons),
  the `dwebp` option matrix, slow external memory (`is_external_memory = 2`),
  and truncated-vector feature/demux inspection against the C oracle.
- `tests/wp13_conformance.rs` replaces `abi/tests/wp13_tools.rs`: runs the three
  `test_cwebp.sh` option sets (default, lossless, `-mt -noalpha -q 30 -m 6
  -sharp_yuv -af`) with and without `-noasm`, the 38-entry `cwebp` option
  matrix, and the SIMD-variant guard bit-identically against C `cwebp`.
- `tests/wp14_conformance.rs` replaces `abi/tests/wp14_tools.rs` and the
  large-vector still-image coverage of `abi/tests/wp14_abi.rs`: compares
  `AnimationDecoder` against C `probes/wp14/anim_dump`, large still vectors
  (> 200,000 pixels) against `probes/wp14/anim`, and the `cwebp -metadata`
  pipeline (`webp_demux` + `webp_encode` + `webp_mux`) bit-identically against
  C `cwebp`.
- `tests/wp15_conformance.rs`, `tests/wp15_mux.rs`
  (`mux_types_and_constants_match_c`), and `tests/wp15_anim_encode.rs`
  (`verbose_option_sanitization_matches_the_c_encoder`) replace
  `abi/tests/wp15_tools.rs`, `abi/tests/wp15_abi_layout.rs`, and
  `abi/tests/wp15_abi.rs`: compare `webpmux`, `img2webp`, and `anim_diff`
  workflows bit-identically against the C oracle tools.
- `tests/dispatch_features.rs` and `tests/wp4_cpu.rs` already cover the
  process-wide CPU-query selection without an exported `VP8GetCPUInfo` symbol.

The port now builds as a single Rust-only crate (`ferrisma-libwebp`) with zero
exported C symbols and zero boundary `unsafe` code.

## Review triggers

Revisit when a header changes with an upstream migration, when a consumer
needs an internal symbol, when a conversion shows up in measurements, when the
ABI needs a further crate-private item, or when the process-wide CPU query can
be replaced with a scoped dispatch contract.
