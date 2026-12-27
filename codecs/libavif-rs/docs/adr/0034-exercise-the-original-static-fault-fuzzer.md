# Exercise the original static fault fuzzer

Status: Accepted (finalized 2026-11-26 as a living record, owner decision)

> **2026-12-27: replaced.** The original fuzzer calls dav1d through C, and
> `ferrisma-dav1d` has no C interface any more ([ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)).
> `oracle/tests/dav1d_faults.rs` replaces `tools/check_dav1d_faults.py`:
> memory, threads and locks fail at random in the port, under AddressSanitizer, on the
> three targets of the nightly job `oracle`. The original is not compared there;
> the test requires that every failure ends in an error or a correct picture.
> Each call that opens a decoder fails once, also with several frames at the same
> time. Decoding is only tested with one frame at a time: with more, a frame that
> fails can block the decoder forever, as in the original. The original fuzzer ran
> this with fixed seeds.

Retain the original `dav1d_fuzzer.c`, `main.c`, and `alloc_fail.c` bodies and
their five allocation/thread failure hooks. Apply upstream's symbol rewriting
to the 51 C decoder objects and all Rust decoder codegen objects; link the
original Rust archive only for runtime dependencies and reject any unwrapped
decoder member in the link map. The observer counts calls and failures without
changing the original fuzzer's exit/crash oracle. Header variants of four
unchanged frame payloads provide bounded failure coverage; this is not a
continuous fuzz campaign or exhaustive failure-position enumeration.

LLVM can fold the selected source's `malloc` plus zeroing into `calloc` in
Release. Restore that operation through a test-only zeroing adapter so the
original malloc hook still reaches it; production objects remain unchanged.
Reject explicit source `calloc` calls until their hook contract is reviewed.
Require observed calls and failures in all five classes in each implementation;
concurrent random-hook event ordering is recorded without an equality claim.

## Amendment 2026-12-04

GNU Linux x86-64 uses the same `--asan` mode and original Release
preprocessing as macOS ARM64. Each Linux consumer links the selected Rust
nightly's static AddressSanitizer runtime once. Each macOS consumer links
the corresponding dylib. The check verifies the presence of instrumentation
in the decoder objects before running the existing paired scenarios. The
full Linux dav1d tier runs this check in a dedicated job, which can also be
dispatched on its own with `tier: linux-fault-asan` (#148).
