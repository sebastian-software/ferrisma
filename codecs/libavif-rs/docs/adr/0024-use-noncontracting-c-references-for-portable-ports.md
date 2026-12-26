# Use noncontracting C references for portable ports

Status: Accepted (finalized 2026-11-26 as a living record, owner decision; last reviewed 2026-12-18)

> **2026-12-26: the tools for libavif are gone.** `tools/build.py`, `tools/validate_root_profile.py`, `tools/check_abi.py`, and `tools/root_production.py` are removed together with the C interface of libavif, see [ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md). The rule stays: `oracle/build.rs` builds the original libavif with `-ffp-contract=off`.

Set `-ffp-contract=off` explicitly in the primary original C reference and
original C test consumers, using pinned Clang (Apple Clang on macOS, Clang on
Linux, and `clang-cl` with `-ffp-contract=off` on Windows MSVC when `#159`
lands). Ferrisma does not maintain a parallel GCC or MSVC C-oracle build
matrix (`#157` closed as `wontfix` on 2026-12-18): a single non-contracting
Clang reference per supported target is the deliberate cross-platform C-oracle
standard. Keep normal Rust floating-point code generation, unoptimized
development builds, and the original translated expressions. Apply this numeric
contract consistently to SharpYUV and the existing libavif reference builds;
future portable dependency ports inherit it.

This supersedes ADR 0021's Rust backend-contraction flag and development
optimization override. The selected contract avoids requiring a special Rust
compiler setting in consuming projects and preserves separate rounding in the
mechanically translated arithmetic. Source versions, algorithms, assertions,
and test tolerances remain unchanged.

Keep compiler-default Clang builds as explicitly labeled diagnostic references
and record their output differences separately. They do not replace the new
primary reference or weaken its exact comparison gate. The earlier contracting
comparison remains historical evidence. Re-run the native Debug/Release corpus,
original WebP consumers, and affected libavif integration profiles before
recording acceptance under this contract.

## Amendment log

- 2026-12-09 (issue #145) — Enforce matching noncontracting C Debug references
  for root Rust Debug builds: `tools/build.py --debug` now defaults to
  `CMAKE_BUILD_TYPE=Debug` with `-ffp-contract=off`, no `-DNDEBUG`, and debug
  symbols (`-g`), writing `reference-profile.json` for every C baseline.
  `tools/validate_root_profile.py`, `tools/check_abi.py`, and
  `tools/root_production.py` reject mismatched Release-vs-Debug reference
  pairing or missing `-ffp-contract=off` and record the verified C reference
  provenance (`c_reference`) in each validation `summary.json`.
- 2026-12-18 — Clarified that pinned Clang with `-ffp-contract=off` (including
  `clang-cl` for future Windows MSVC work in `#159`) is the deliberate primary
  C-oracle toolchain standard; parallel GCC/MSVC C-oracle matrices are out of
  scope (`#157` closed `wontfix`).
