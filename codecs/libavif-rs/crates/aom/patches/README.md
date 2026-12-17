# Patched C reference series for libaom (`crates/aom/patches`)

Under [ADR 0059](../../../docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md),
the bit-exact reference for `crates/aom` is a declared C reference: the pinned
upstream `libaom 3.15.2` snapshot (`upstream/aom`, verified by
`cargo xtask provenance --codec avif` against `provenance/aom-source.json`) plus any
upstream commits that Ferrisma has chosen to port, applied in C.

**Current state:** empty (0 patches). The active C reference is unmodified
`libaom 3.15.2`, recorded in golden provenance as `"applied_patches": []`.

## Invariants

1. **Never mutate `upstream/aom` in place.** The pinned snapshot is verified
   against `provenance/aom-source.json` on every CI run. Patches are always
   applied onto an isolated temporary copy of the verified snapshot by
   `tools/aom_c_patches.py`.
2. **Ordered naming convention.** Patch files directly inside this directory
   must match `NNNN-short-description.patch`:
   - `NNNN`: four zero-padded ASCII digits (`0001`, `0002`, ...) giving the
     exact application order. Duplicate sequence numbers are rejected.
   - `short-description`: lowercase ASCII alphanumeric words separated by `-`,
     `_`, or `.` (regex `^[0-9]{4}-[a-z0-9][a-z0-9._-]*\.patch$`).
   - Any `*.patch` file that does not match this pattern is rejected so no
     patch can be silently skipped.
3. **Strict clean application.** Patches are applied in order with zero fuzz
   (`git apply --check -p1` then `git apply -p1`, or `patch -p1 -F 0` when
   `git` is unavailable). Any fuzz, reject, missing context, empty diff, or
   path escaping the staged source directory fails the build immediately.
4. **Provenance in golden records.** Every C reference build and golden check
   records the ordered list of applied patches and their raw-byte SHA-256
   digests under `c_reference.<profile>.applied_patches`:

   ```json
   "applied_patches": [
     {
       "file": "0001-upstream-feature-name.patch",
       "sha256": "<64-lowercase-hex-sha256>"
     }
   ]
   ```

   When no patches are present, the recorded value is the deterministic empty
   list `[]`. Older golden records that predate this field are read as `[]`.

## Workflow for porting an upstream libaom feature

1. **Add the upstream C patch(es)** to `codecs/libavif-rs/crates/aom/patches/`
   using `NNNN-short-description.patch` (preserving upstream commit metadata
   in the patch header). Verify `cargo xtask provenance --codec avif` still
   passes unchanged.
2. **Inspect the patch series and SHA-256 digests:**

   ```sh
   cd codecs/libavif-rs
   python3 tools/aom_c_patches.py list
   ```

3. **Rebuild the patched C reference in an isolated temporary directory and
   inspect the golden diff for review:**

   ```sh
   cd codecs/libavif-rs
   python3 tools/check_aom_golden.py --implementation c \
     --patches-dir crates/aom/patches \
     --diff-golden \
     --output build/aom-golden-c-patched.json
   ```

   This stages a clean temporary copy of `upstream/aom`, applies the patch
   series strictly, compiles portable non-contracting Release `libaom.a`
   (`AOM_TARGET_CPU=generic`, `-ffp-contract=off`), links `tools/encode_still.c`
   against `upstream/libavif`, runs all golden corpus cases, prints a
   reviewable diff (patch provenance changes plus unchanged, changed, added,
   and removed case hashes with byte deltas), and writes the observed report.
4. **Port the feature in Rust** (`crates/aom/src/` via committed, re-runnable
   tools per ADR 0059's owned-code rules).
5. **Re-record golden outputs in the same pull request** once the Rust port
   matches the patched C reference bit for bit:

   ```sh
   cd codecs/libavif-rs
   python3 tools/check_aom_golden.py --record --replace --diff-golden
   python3 tools/check_aom_golden.py --implementation c \
     --patches-dir crates/aom/patches \
     --record --replace --diff-golden
   ```

   Golden outputs are never refreshed to turn a failure green; the C patch
   series, the Rust port, and the reviewed golden diff land together in one
   pull request.
