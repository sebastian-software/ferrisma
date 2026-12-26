# Compare separately instrumented native root consumers

Status: Accepted (finalized 2026-11-26 as a living record, owner decision)

> **2026-12-26: superseded.** Without the C interface of libavif, no C program can be linked with it. The nightly `oracle` job of `nightly-avif.yml` runs the comparison with the original under AddressSanitizer instead, on Linux x86-64 and ARM64 and on macOS ARM64, see [ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md).

Extend ADR 0009's AddressSanitizer parity to native root profiles. Generate
each source profile only from the ordinary original C reference. Build a
separate sanitized C baseline whose 28 libavif units match that reference's
compilation commands exactly, apart from the appended `-fsanitize=address`
and `-fno-omit-frame-pointer` flags. Link it to the complete instrumented
168-unit original AOM closure compiled from the matching Release commands.
Build the Rust profile with ASan in separate work and Cargo target
directories, so no ordinary proof, archive, or shared library is replaced.

Link both sets of unchanged original consumers to the selected Rust
nightly's runtime. On GNU Linux x86-64, that runtime is a static archive;
link it once into each original executable, as rustc does for instrumented
Rust executables, and do not mix in Clang's runtime. Keep LeakSanitizer's
platform default and upstream's `allocator_may_return_null=1` setting.
Native VMAF, the precompiled Rust standard library, and the pinned original
dav1d/SharpYUV archives used by the C baseline remain uninstrumented.

Require every compared C and Rust workspace codegen unit to reference the
runtime and every consumer to contain it. Run the root ownership audit and
the complete original suites, with exact ordered case and dynamic-skip
comparison. Exact bytes, ABI probes, and the shared-library smoke use the
ordinary profile and are not repeated here. Sanitizer parity uses original
Release preprocessing; a passing run does not claim Debug, optional-engine,
or other sanitizer coverage.

## Amendment log

- 2026-12-08 (issue #160) — Extend the consumer runtime check in
  `tools/validate_root_profile.py` to macOS ARM64 Mach-O consumers. On macOS,
  both consumer sets link the selected nightly's shared ASan runtime
  (`librustc-nightly_rt.asan.dylib`, ADR 0009) rather than an ELF static
  archive, so `___asan_init` stays an undefined import in each executable.
  `runtime_linked()` therefore verifies on Mach-O that every consumer
  references `___asan_init` (`U`), declares at least one ASan `LC_LOAD_DYLIB`
  entry, and resolves every ASan dylib load command via `LC_RPATH` (or direct
  path) to the exact selected nightly runtime file, rejecting mixed or
  unmatched runtimes. ELF verification is unchanged. `.github/workflows/avif-root.yml`
  automates macOS ARM64 ASan parity across all four container configurations
  (`default`, `mini`, `extended-pixi`, `mini-extended-pixi`) in the weekly
  `deep` tier (`macos-asan-deep`, plus manual `all` dispatch), and
  `avif-root-translate-linux.yml` exports `LIBAVIF_RS_LLVM_PREFIX` for
  Homebrew LLVM 16 on `macos-26`.
- 2026-12-08 (issue #162) — Lift the `--sanitizer address` restriction on
  optional-engine configurations in `tools/root_pipeline.py` so optional-engine
  variants (such as `libgav1-rav1e-svt-libyuv` and
  `mini-extended-pixi-libgav1-rav1e-svt-libyuv`) participate in Release `full`
  AddressSanitizer parity alongside container variants. The pinned external
  engines (`libgav1`, `rav1e`, `SVT-AV1`, `libyuv`, ADR 0053) remain
  uninstrumented and shared by both consumer sets, while the translated libavif
  adapters, workspace `aom`/`dav1d`/`sharpyuv` crates, original C libavif/AOM
  closures, and original consumer executables are instrumented with the
  selected Rust nightly's ASan runtime. Extend `tools/validate_root_profile.py`
  with exact ELF static and dynamic ASan runtime verification in
  `runtime_linked()` (requiring no conflicting dynamic ASan library anywhere in
  `elf_dynamic_graph()`, matching GNU ld `--cref` link-map ownership of
  `__asan_init` and loaded ASan archives when `<exe>.map` exists on static `.a`
  builds, and exact resolved `.so` runtime linkage when given a shared ELF
  runtime) plus `check_configuration()` (until 2026-12-24 `check_engine_cache()`)
  verifying that the caches of both sanitized consumers resolve pinned task-local optional engines inside `build/deps`. Wire
  `linux-asan-deep` in `.github/workflows/avif-root.yml` covering
  `libgav1-rav1e-svt-libyuv` and
  `mini-extended-pixi-libgav1-rav1e-svt-libyuv` in the weekly `deep` tier (and
  manual `all` dispatches). Debug, production-package, AVM/AV2, and other
  sanitizer coverage remain separate.
- 2026-12-24 — The container variants and optional engines are removed
  ([ADR 0007](0007-optional-codec-boundaries.md)). Sanitizer parity covers the
  one remaining configuration: daily on GNU Linux x86-64
  (`linux-asan-nightly`) and weekly on macOS ARM64 (`macos-asan-deep`).
  `linux-asan-deep` is gone; `check_configuration()` requires the exact options
  of that configuration.
