# libjxl-rs fuzz target

This is the JPEG XL port in the Ferrisma monorepo. See the [project overview](../../../README.md)
and the [fuzzing policy](../../../docs/fuzzing.md) ("JPEG XL port target").

A cargo-fuzz target over the port's decoder API (`jxl::jxl::decode`), set up
the way the JPEG port's is ([its ADR 0009](../../libjpeg-turbo-rs/docs/adr/0009-coverage-guided-fuzzing.md)):
a separate crate, not a member of the library's or the monorepo's workspace,
never a dependency of the library, and with `libfuzzer-sys` as its only other
dependency.

| Target | What it calls |
| --- | --- |
| `djxl` | Upstream's `tools/djxl_fuzzer.cc` (with its tracking memory manager) translated to the port's decoder API: every decoder event, preview, extra-channel, JPEG-reconstruction and box buffers, the image-out callback, streaming input with a flush, both dispatch targets, and both eager and lazy parallel runners (`src/lib.rs`) |

The input is a JPEG XL file followed by four flag bytes that select the
decoder setup, as upstream's. Frames above 2^21 pixels are skipped, and the
memory manager caps the decoder's allocations at 1 GiB in use and 5 GiB in
total, as upstream's; every input must free all it allocated.

Run from `codecs/libjxl-rs` with the workspace's pinned nightly and
cargo-fuzz 0.13.2; the upstream submodule is not needed:

```sh
python3 fuzz/seed_corpus.py fuzz/corpus/djxl
LIBJXL_FUZZ_SEEDS="$PWD/fuzz/corpus/djxl" cargo test --manifest-path fuzz/Cargo.toml --lib -- --nocapture
cargo fuzz run --sanitizer address djxl -- \
  -seed=1 -max_len=524288 -timeout=10 -rss_limit_mb=2048
```

A crash lands in `fuzz/artifacts/djxl/`; reproduce it with
`cargo fuzz run djxl fuzz/artifacts/djxl/<file>`. Before fixing it, check the
input against the C++ original (`djxl_fuzzer` built from
`upstream/libjxl`): the port keeps upstream's behavior (port ADR 0001).
