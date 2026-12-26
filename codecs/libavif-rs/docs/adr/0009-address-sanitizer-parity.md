# Use one compatible sanitizer runtime for C and Rust parity tests

Status: Accepted (finalized 2026-11-26 as a living record, owner decision)

> **2026-12-26: superseded in part.** libavif has no C interface any more, so no C or C++ program is linked with it and compared under AddressSanitizer. The nightly `oracle` job of `nightly-avif.yml` runs the comparison of `avif::safe` with the original under AddressSanitizer instead, see [ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md). The rules for the runtime stay for the C programs that test libaom, dav1d, and sharpyuv.

The host AppleClang runtime uses an Apple-specific ABI guard, while Rust's
instrumentation uses the standard ASan v8 guard. Compile native parity consumers
with LLVM 16 and link both implementations to the selected Rust nightly's v8
runtime; retain version guards and memory instrumentation rather than mixing
incompatible runtimes or suppressing findings.

Exclude only C2Rust's immutable loader function-pointer arrays from global
redzone padding, because Mach-O requires an exact array of initializer pointers.
Initializer functions and library memory operations remain instrumented. Match
upstream sanitized CI's `allocator_may_return_null=1` setting for tests that
deliberately request impossible allocations. These settings affect the sanitizer
harness; ordinary builds retain the original execution configuration.
