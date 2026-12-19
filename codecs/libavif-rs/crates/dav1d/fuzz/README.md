# ferrisma-dav1d fuzz targets

This is the dav1d 1.5.4 port in the Ferrisma monorepo. See the
[project overview](../../../../../README.md) and the
[fuzzing policy](../../../../../docs/fuzzing.md) ("dav1d port target").

Two cargo-fuzz targets over the port's C API, set up like the JPEG and JPEG XL
ports' fuzz crates: a separate crate with its own workspace and lockfile, never
a dependency of the library, and using only `libfuzzer-sys` and `libc` besides
`ferrisma-dav1d`.

| Target | What it calls |
| --- | --- |
| `dav1d` | Upstream's `tests/libfuzzer/dav1d_fuzzer.c` (`n_threads = 1`, `max_frame_delay = 1`, `frame_size_limit = 4096 * 4096`) over `ferrisma-dav1d` (`src/lib.rs`) |
| `dav1d-mt` | Upstream's `dav1d_fuzzer_mt` (`n_threads = 4`, `max_frame_delay = 4`, `frame_size_limit = 4096 * 4096`) over `ferrisma-dav1d` (`src/lib.rs`) |

Both targets accept plain IVF bytes (32-byte header, then 12-byte little-endian
frame headers and AV1 OBU payloads), skip frames until
`dav1d_parse_sequence_header` succeeds, copy each frame into a fresh
`dav1d_data_create` buffer so AddressSanitizer catches over-reads, and release a
drained picture with `dav1d_picture_unref` after `dav1d_close`. Logging is
silenced (`settings.logger.callback = None`) to avoid flooding stderr during
mutation runs.

Run from `codecs/libavif-rs/crates/dav1d` with the workspace's pinned nightly
and cargo-fuzz 0.13.2. `RUSTFLAGS=--cfg\ libavif_rs_asan` is required for ASan
builds (especially on macOS ARM64) so ASan does not instrument the translated
static initializer arrays:

```sh
# Optional: fetch VideoLAN's pinned dav1d-test-data (774 IVF streams + 150 OSS-Fuzz regressions)
python3 ../../tools/import_dav1d.py --fetch

# Seed the corpus (omit --test-data for checked-in offline AVIF-derived IVF seeds only)
python3 fuzz/seed_corpus.py fuzz/corpus/dav1d --test-data ../../build/deps/dav1d-test-data
cp -R fuzz/corpus/dav1d fuzz/corpus/dav1d-mt

# Verify every seed decodes cleanly in both modes
DAV1D_FUZZ_SEEDS="$PWD/fuzz/corpus/dav1d" cargo test --locked --manifest-path fuzz/Cargo.toml --lib -- --nocapture

# Run ASan fuzzing
RUSTFLAGS="--cfg libavif_rs_asan" cargo fuzz run --sanitizer address dav1d -- \
  -seed=1 -max_len=524288 -timeout=120 -rss_limit_mb=2048
RUSTFLAGS="--cfg libavif_rs_asan" cargo fuzz run --sanitizer address dav1d-mt -- \
  -seed=1 -max_len=524288 -timeout=120 -rss_limit_mb=2048
```

A crash lands in `fuzz/artifacts/<target>/`; reproduce it with
`RUSTFLAGS="--cfg libavif_rs_asan" cargo fuzz run --sanitizer address <target> fuzz/artifacts/<target>/<file>`.
Because the input format is unchanged IVF, any crash artifact can also be fed
directly into the upstream C `dav1d_fuzzer` or `dav1d_fuzzer_mt` binary to
distinguish a port defect from upstream behavior.
