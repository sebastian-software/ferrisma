# Use noncontracting C references for portable ports

Status: Accepted (finalized 2026-11-26 as a living record, owner decision)

Set `-ffp-contract=off` explicitly in the primary original C reference and
original C test consumers. Keep normal Rust floating-point code generation,
unoptimized development builds, and the original translated expressions.
Apply this numeric contract consistently to SharpYUV and the existing libavif
reference builds; future portable dependency ports inherit it.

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
