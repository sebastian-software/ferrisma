# ADR-0055: Explicit flip, flop, and orthogonal rotation fused in D4

- **Status:** Accepted
- **Date:** 2026-12-22
- **Last reviewed:** 2026-12-22
- **Supersedes:** None
- **Related:** [0004](0004-buffer-ownership-and-budget.md), [0019](0019-source-side-orientation.md), [0023](0023-decode-side-work-and-scaling-policy.md), [0040](0040-stable-public-contract-and-compatibility-policy.md), [0042](0042-no-silent-loss-refuse-or-report.md), [0043](0043-formats-behave-alike.md), [0045](0045-recipe-api.md), [0046](0046-chroma-aware-native-avif-yuv-pipeline.md), [0052](0052-selective-metadata-preservation.md)

## Context

Ferrisma already applies source container orientation (EXIF `Orientation` 1–8 for JPEG, WebP, and PNG; `irot`/`imir` for AVIF; codestream orientation for JPEG XL) at the source boundary so crops and downstream stages always see upright display coordinates ([ADR-0019](0019-source-side-orientation.md)).

Real image-processing workflows—CMS asset editors, web pipelines, thumbnail servers, and CLI batch scripts—also require explicit user-requested orthogonal transforms: **90°/180°/270° clockwise rotation**, **vertical mirror (`flip`, top-to-bottom)**, and **horizontal mirror (`flop`, left-to-right)**.

Implementing explicit transforms as a separate post-decode or post-crop stage would introduce unnecessary full-frame materializations (up to two buffers for an EXIF-rotated photo that is also explicitly rotated), complicate `Crop` and `Focus::Metadata` coordinates, and risk silent bypass bugs across fast paths (native AVIF YUV, JPEG shrink-on-load, 1:1 sRGB identity pass-through, and multi-target `Recipe` caching).

Because source auto-orientation and explicit orthogonal transforms both belong to the 8-element dihedral group $D_4$, composing them algebraically before constructing `OrientedSource` yields exact, single-pass semantics with zero redundant materializations.

## Decision

### 1. Public API (ADR-0040 construction style)

Add a `#[non_exhaustive]` public enum `Rotation` in `ferrisma::pipeline` (default `Rotation::None`):

- `Rotation::None` (0°, default)
- `Rotation::Deg90` (90° clockwise; swaps width and height)
- `Rotation::Deg180` (180°)
- `Rotation::Deg270` (270° clockwise / 90° counter-clockwise; swaps width and height)

Expose matching getter and `with_*` methods on both `pipeline::TransformOptions` and `recipe::Recipe`:

- `rotation(&self) -> Rotation` / `with_rotation(self, rotation: Rotation) -> Self` (default `Rotation::None`)
- `flip(&self) -> bool` / `with_flip(self, flip: bool) -> Self` (default `false`; vertical mirror, top-to-bottom)
- `flop(&self) -> bool` / `with_flop(self, flop: bool) -> Self` (default `false`; horizontal mirror, left-to-right)

Expose matching CLI flags in `src/cli.rs`:

- `--rotate=0|90|180|270` (any other angle or malformed value is refused with exit status 2 — no silent rounding or approximation, ADR-0042)
- `--flip`
- `--flop`

Each CLI flag may be given at most once; `--rotate=`, `--flip`, and `--flop` may be freely combined.

### 2. Unambiguous Canonical Composition Order

When multiple transforms are present, Ferrisma applies them in the exact, fixed order:

1. **Source auto-orientation** (EXIF `Orientation` 1–8 or AVIF `irot`/`imir` to upright display coordinates)
2. **Explicit `rotation`** (clockwise `0°` / `90°` / `180°` / `270°`)
3. **Explicit `flip`** (vertical mirror, top-to-bottom)
4. **Explicit `flop`** (horizontal mirror, left-to-right)

Note that `flip` and `flop` commute (`flip ∘ flop == flop ∘ flip == Deg180`), so applying `rotation` followed by `flip` and/or `flop` is completely unambiguous and spans all 8 elements of $D_4$.

### 3. Dihedral Group $D_4$ Algebraic Fusion (`Orientation::compose`)

`Orientation` in `src/orientation.rs` implements closed, `const fn` group composition `Orientation::compose(self, next: Orientation) -> Orientation` (applying `self` first, then `next`).

In `prepare_source_stack`:

```text
effective_orientation = source.orientation().compose(user_orientation)
```

- **At most one materialization pass:** `OrientedSource::new_with_orientation` applies `effective_orientation` once, charged accurately to `MemoryBudget` and reported via `ProcessingReport::orientation_buffer_bytes` and `DecoderWork::wrapper_copied_bytes`.
- **Zero-materialization cancellation:** whenever `effective_orientation.is_identity()` (for example, EXIF 6 + `Rotation::Deg270`, EXIF 8 + `Rotation::Deg90`, or `Deg180 + flip + flop`), `OrientedSource` is skipped completely (`orientation_buffer_bytes == 0`, `wrapper_copied_bytes == 0`).
- **O(1 row) streaming horizontal mirror:** whenever `effective_orientation` resolves to pure horizontal mirror (EXIF 2, e.g., upright JPEG or non-interlaced PNG + `flop`, or EXIF 3 + `flip`), `OrientedSource` uses its existing single-row streaming path (`orientation_buffer_bytes == 0`) for regions above one scanline.

### 4. Coordinate, Crop, `Focus::Metadata`, and `Recipe` Semantics

- **Post-transform display coordinates:** Because `OrientedSource` sits at the source boundary (consistent with ADR-0019), `TransformOptions::crop`, `OutputGeometry`, `Recipe` variant crops (`Crop::rect`, `Crop::aspect`, `Crop::full`), and `RecipeReport::union_crop` all operate in the **post-transform display coordinate system**.
- **`Focus::Metadata` (XMP regions):**
  - IPTC `RegionBoundary` (defined in stored pre-EXIF coordinates) transforms through `metadata_orientation.compose(user_orientation)` using `metadata_stored_size` (preserving original codestream orientation and stored pixel dimensions even for decoders that emit upright pixels such as JPEG XL).
  - MWG `RegionList` (defined in EXIF-upright display coordinates) transforms through `user_orientation`.
  - Focus centers are transformed directly via `Orientation::display_normalized_point` (rather than reconstructing `x + width * 0.5` from mirrored bounds) so symmetric centered regions preserve exact `0.5` coordinates under mirrors and rotations.
- **Cancellation mid-gather:** `prepare_source_stack` wraps `OrientedSource` in `ControlledSource` and `CachedRegion::decode_once` checks `ProcessingControl` on every delivered row so cancellation or deadline expiration aborts orientation gathering cleanly in both `Engine::run` and `Engine::run_batch`.
- **`HiddenColorProbe` crop probes:** Multi-target `Recipe` crop probes map each post-transform display crop back to stored coordinates through `effective_orientation.stored_rect(crop, stored_size)`.
- **`Recipe::canonical_json()` and `Recipe::hash()`:** Normalize the user transform to its canonical $D_4$ element (`"geometry_transform"` key in alphabetical order, omitted when identity). Existing v2 recipe hashes are preserved unchanged when no transform is set (or when options cancel to identity), and algebraically identical requests (e.g., `flip + flop` vs. `Deg180`) share the exact same cache key.

### 5. Cross-Cutting Fast-Path and Metadata Invariants

- **Native AVIF YUV (ADR-0046):** `preopened_avif` computes `effective_orientation = avif_source.orientation().compose(user_orientation)`, derives `display_size` from `effective_orientation`, and passes `effective_orientation.is_identity()` to `plan_native_yuv`. Non-identity explicit transforms are never silently bypassed: `GammaDomainStrict` refuses with `ProcessingErrorKind::UnsupportedInput` / `RefusalReason::NativeYuvPrecondition`, while `GammaDomainOrFallback` falls back explicitly to `ExecutionPath::LinearRgb` reusing the already-opened container. Conversely, when `irot`/`imir` and explicit transform cancel to identity, native YUV passthrough/resize is admitted with zero orientation buffer.
- **JPEG shrink-on-load (ADR-0023):** `jpeg_half_geometry` resolves `HalfScaleGeometry` against `effective_orientation.display_size(stored)` so transposed outputs (`Deg90`/`Deg270`) compute the exact post-transform half-scale eligibility and target size.
- **Selective metadata preservation (ADR-0052):** Because all transforms are baked physically into the emitted pixels, `src/metadata.rs` continues to omit EXIF `Orientation` (`0x0112`) and XMP `tiff:Orientation` under `MetadataPolicy::RightsOnly` and `MetadataPolicy::KeepSafe` (including when EXIF orientation and an explicit transform cancel to identity), guaranteeing downstream viewers treat emitted pixels as normal (`1`) and never double-rotate.
- **Format, bit-depth, alpha, and HDR parity (ADR-0043):** All five input formats (JPEG, WebP, PNG, JPEG XL, AVIF), all five output formats (AVIF, WebP, PNG, JPEG, JPEG XL), 8-bit and 10/12/16-bit paths, Gray/GrayA/RGB/RGBA, and both `HdrPolicy::Preserve` and `HdrPolicy::ToneMapToSdr` execute through the exact same source-side `OrientedSource` boundary with `#![forbid(unsafe_code)]`.

## Consequences

+ Single-pass, mathematically exact orthogonal transforms across all formats, bit depths, alpha modes, SDR/HDR policies, `transcode`, `Recipe`, and CLI.
+ Cancelling transforms (e.g., EXIF 6 + `Deg270`) incur zero orientation memory and zero extra copies; pure horizontal mirrors stream in O(1 row) on streaming decoders.
+ Zero risk of double rotation in metadata-preserving outputs or silent transform drops on native AVIF YUV or JPEG shrink-on-load fast paths.
- Per-variant distinct rotations inside a single `Recipe` are not supported today; transforms apply at the `Recipe` level so all variants share one decoded `CachedRegion`.
- Arbitrary (non-90°) angles are intentionally excluded; rotating by an arbitrary angle requires resampling, canvas/background fill semantics, and anti-aliasing policy, which belong in a separate design if ever needed.

## Alternatives considered

- **Separate post-crop graph node:** Would allow rotating after cropping, but doubles worst-case orientation materialization on EXIF-rotated inputs, prevents algebraic $D_4$ cancellation with EXIF/`irot`/`imir`, and complicates planner region footprints. Rejected.
- **Per-variant transforms in `Recipe`:** Would prevent sharing one oriented `CachedRegion` across variants with differing transforms and complicate `union_crop` semantics. Deferred unless a concrete multi-orientation responsive-image workload requires it.
- **Accepting arbitrary angles and rounding to the nearest 90°:** Violates ADR-0042 (no silent loss or approximation). Rejected; non-orthogonal angles fail closed on the CLI and are unrepresentable in `Rotation`.

## Validation

- Exhaustive 64-pair $D_4$ group unit tests in `src/orientation_tests.rs` (`d4_composition_matches_sequential_application_for_all_64_pairs`, `user_transform_composition_order_and_cancellations`) verifying pixel-by-pixel equivalence, `display_normalized_region` homomorphism, associativity, identity, and inverse cancellation.
- XMP focus transformation unit tests in `src/recipe/xmp_focus.rs` (`iptc_and_mwg_regions_transform_through_user_geometry_transform`).
- CLI flag parsing, rejection of non-orthogonal angles, and repetition refusal in `src/cli.rs` (`geometry_transform_flags_parse_and_reject_invalid_angles_or_repeats`).
- End-to-end integration suite `tests/geometry_transforms.rs` covering all 16 `(Rotation, flip, flop)` combinations, EXIF 1–8 fusion and zero-materialization cancellation, O(1 row) streaming `flop`, JPEG shrink-on-load, `Crop` + `Resize` + `Focus::Metadata` (IPTC & MWG), 16-bit PNG & HDR (`Preserve` and `ToneMapToSdr`), AVIF native YUV refusal/fallback/cancellation, JPEG EXIF preservation (`0x0112` omitted), all five output formats, `Recipe` parity + canonical hashing, tight `MemoryBudget` enforcement, parallel vs. single-threaded parity, and CLI end-to-end execution.

## Review when

- Real workloads demand per-variant orthogonal transforms within one `Recipe`.
- Arbitrary-angle rotation (with explicit resampling and background-fill contracts) is proposed as a separate ADR.

## Amendment log

- 2026-12-22 — Initial accepted record for explicit orthogonal geometry transforms (`Rotation`, `flip`, `flop`) fused algebraically with EXIF/AVIF orientation in $D_4$.
