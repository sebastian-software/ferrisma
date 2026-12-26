# Admit root targets through native profile parity

Status: Accepted (finalized 2026-11-26 as a living record, owner decision)

> **2026-12-26: superseded.** The C interface of libavif is removed, and with it the test suites of the original that ran against the port, `tools/root_pipeline.py`, and `avif-root.yml`. The package `oracle` compares each target with the original instead, see [ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md).

Extend the verified macOS ARM64 root pipeline to GNU Linux x86-64 first, then
Windows x86-64. Generate isolated profiles from each native original C build,
with matching Debug/Release preprocessing, pinned dependencies, and unchanged
upstream algorithms and tests. Keep the existing macOS source profiles and
acceptance evidence intact while new profiles are prepared. Source generation
and typechecking are preparation gates; admit a target only after its actual
original C/Rust test inventories, ABI, exact AVIF/PNG comparisons, and complete
implementation/linkage audits pass.

Use a short PR gate and a nightly/manual deep gate. The deep root gate runs
the complete original root integration suites in Debug and Release, including
the supported feature configuration and applicable sanitizer checks. Preserve
per-target cases, dynamic skips, XML, logs, binary identities, and configurations.
Keep nightly concurrency separate from PR cancellation. The separate long
original AOM video suite retains ADR 0048's complete Release and focused Debug
policy; ordinary root CI does not restart exhaustive unoptimized AOM matrices.

## Amendment log

- 2026-12-09 (issue #145) — Close the remaining root Debug-vs-Release fallback
  gap: `tools/build.py --debug` always uses matching original C Debug
  preprocessing (`CMAKE_BUILD_TYPE=Debug`, no `-DNDEBUG`, `-g`,
  `-ffp-contract=off`) rather than defaulting to C Release preprocessing
  (`--upstream-debug` remains accepted as an explicit confirmation).
  `tools/validate_root_profile.py` and `tools/check_abi.py` verify matching
  C/Rust CMake build types, `NDEBUG` status, debug symbols, and ADR 0024
  noncontracting flags, recording `c_reference` provenance in validation
  summaries. `.github/workflows/avif-root.yml` adds a `tier: debug` dispatch
  option covering matching Debug-reference parity across all 6 Linux production
  variants and all 4 macOS isolated container variants alongside `profile: both`
  in `nightly`/`deep`/`all`.
