# ADR-0052: Opt-in selective metadata preservation (EXIF / XMP / IPTC)

- **Status:** Accepted
- **Date:** 2026-12-21
- **Last reviewed:** 2027-01-01
- **Supersedes:** None
- **Related:** [ADR-0015](0015-typed-output-color-signals.md), [ADR-0016](0016-working-color-space-and-transform-boundaries.md), [ADR-0017](0017-minimal-public-facade-and-cli.md), [ADR-0019](0019-source-side-orientation.md), [ADR-0024](0024-pluggable-encoders-and-libavif-rs-backend.md), [ADR-0040](0040-stable-public-contract-and-compatibility-policy.md), [ADR-0042](0042-no-silent-loss-refuse-or-report.md), [ADR-0043](0043-formats-behave-alike.md), [ADR-0045](0045-recipe-api.md), [ADR-0046](0046-chroma-aware-native-avif-yuv-pipeline.md), [ADR-0050](0050-png-codec-and-input-output.md), [Issue #666](https://github.com/sebastian-software/ferrisma/issues/666)

## Context

Ferrisma currently drops all non-color metadata (EXIF, XMP, IPTC, comments, and ancillary text chunks) from every transcoded output and reports what was omitted through `ProcessingReport::discarded` (ADR-0042 D2). Dropping metadata by default is the right posture for privacy, compactness, and avoiding stale container metadata after cropping, resizing, reorienting, and color-converting an image.

However, real publishing, DAM, editorial, and photography workflows frequently need opt-in preservation of **copyright, attribution, licensing, and safe camera/descriptive metadata** without reintroducing the classic failure modes of naive raw-blob metadata pass-through:

1. **Double rotation (ADR-0019 violation):** Ferrisma bakes EXIF and AVIF `irot`/`imir` orientation into upright pixels before cropping. Copying an original EXIF block verbatim with `Orientation` (`0x0112`) = 6 or 8, or XMP `tiff:Orientation`, causes downstream viewers to rotate already-upright pixels a second time.
2. **Stale geometry and color claims (ADR-0015 violation):** Copying original `ImageWidth`, `ImageLength`, `PixelXDimension`, `PixelYDimension`, `ColorSpace`, `InterColorProfile`, `photoshop:ICCProfile`, `crs:*` crop boxes, `mwg-rs:*` regions, or `dc:format` produces metadata that contradicts the transcoded dimensions, color encoding, and output format.
3. **Privacy leaks and payload bloat:** Unfiltered EXIF blocks often carry GPS coordinates (`GPSInfo` IFD `0x8825`, XMP `exif:GPS*`), 15–100 KiB embedded IFD1 JPEG thumbnails, proprietary `MakerNote` blobs (`0x927C`), and multi-kilobyte `<?xpacket?>` padding.
4. **Unbounded resource exposure:** Compressed metadata containers (PNG compressed `iTXt`, JPEG XL `brob`/`Exif` and `brob`/`xml `) and crafted TIFF IFDs with cycles, overlapping pointers, or huge entry counts must never trigger unbounded allocations, stack overflow, or silent corruption.

## Decision

### 1. Public API and default behavior (`MetadataPolicy`)

Introduce a `#[non_exhaustive]` public enum `MetadataPolicy` in `ferrisma::pipeline` (experimental tier under ADR-0040):

- **`MetadataPolicy::DropAll` (default):** Drops all EXIF, XMP, and IPTC metadata. Performs zero metadata extraction/sanitization work and keeps all existing output bytes and `ProcessingReport::discarded` behavior 100% unchanged.
- **`MetadataPolicy::RightsOnly`:** Preserves only attribution, copyright, and licensing metadata (EXIF `Artist` and `Copyright`, XMP rights/attribution/licensing properties, and IPTC-IIM attribution/copyright fields mapped into XMP). Strips camera/device settings, descriptive text, thumbnails, `MakerNote`, GPS, and all conflicting geometry/orientation/color tags.
- **`MetadataPolicy::KeepSafe`:** Preserves safe camera, exposure, lens, date, descriptive, and attribution metadata while stripping embedded thumbnails (IFD1), `MakerNote`, GPS/location data, device serial numbers, gain-map/region/crop metadata, and all conflicting geometry/orientation/color/format tags.

Expose `MetadataPolicy` consistently across all entry points:

- `TransformOptions::metadata_policy()` / `TransformOptions::with_metadata_policy(MetadataPolicy)`.
- `Recipe::metadata_policy()` / `Recipe::with_metadata_policy(MetadataPolicy)`. To preserve existing `Recipe` v2 cache keys for `MetadataPolicy::DropAll` (ADR-0045), `"metadata_policy"` is omitted from `Recipe::canonical_json()` when `MetadataPolicy::DropAll` and serialized as `"metadata_policy":"rights"` or `"metadata_policy":"safe"` when opted in.
- CLI flag `--metadata=drop|rights|safe` (default `drop`), validated as single-use (repeated `--metadata=` flags are refused before decoding per ADR-0042).
- `ProcessingReport::metadata_policy: MetadataPolicy` and `ProcessingReport::preserved_metadata: PreservedMetadata` (`{ exif: bool, xmp: bool }`), plus CLI report keys `metadata_policy=` and `metadata_preserved=` (`none`, `exif`, `xmp`, `exif,xmp`).
- `EncoderBackend::supports_metadata(&self) -> bool` (default `false`; `true` for the built-in `LibavifBackend`) plus read-only sanitized metadata accessors `EncodeRequest::metadata_exif(&self) -> Option<&[u8]>` and `EncodeRequest::metadata_xmp(&self) -> Option<&[u8]>`. External backends that do not opt in continue to compile unchanged and receive no metadata, leaving `Discarded::Exif` / `Discarded::Xmp` reported rather than silently cleared.

### 2. Bounded input extraction and output size caps

All metadata extraction and sanitization live in a pure-Rust, `#![forbid(unsafe_code)]`, zero-dependency module (`src/metadata.rs`) and enforce explicit bounds before copying or decompressing:

- **Input EXIF cap:** `1 MiB` (`1,048,576` bytes). Applies across JPEG APP1 (`Exif\0\0`), WebP `EXIF`, PNG `eXIf`, AVIF `Exif`, and JPEG XL `Exif` / `brob`/`Exif` (streaming Brotli decompression directly into a single `MemoryBudget`-tracked `ManagedBuffer<u8>`).
- **Input XMP cap:** `1 MiB` (`1,048,576` bytes). Applies across JPEG APP1 (`http://ns.adobe.com/xap/1.0/\0`), WebP `XMP `, PNG `iTXt` (`XML:com.adobe.xmp`, streaming zlib inflate directly into a single `MemoryBudget`-tracked `ManagedBuffer<u8>`), AVIF `mime` (`application/rdf+xml`), and JPEG XL `xml ` / `brob`/`xml ` (streaming Brotli decompression directly into a single `MemoryBudget`-tracked `ManagedBuffer<u8>`).
- **Input IPTC cap:** `256 KiB` (`262,144` bytes) for JPEG APP13 (`Photoshop 3.0\0` / `8BIM` resource `0x0404`). Under `DropAll`, JPEG scanning allocates no IPTC segment list.
- **Output sanitized EXIF cap:** `64 KiB` (`65,536` bytes).
- **Output sanitized XMP cap:** `256 KiB` (`262,144` bytes).
- **XML parser resource bounds:** max nesting depth `64`, max XML element/node count `8,192`, `<!DOCTYPE` and `<!ENTITY` declarations refused (preventing entity expansion / XXE).
- **Total file size cap (`max_output_bytes`):** Every output writer (WebP, AVIF, JPEG XL, PNG) enforces `TransformOptions::max_output_bytes` / `RecipeLimits::max_output_bytes` on the complete output including muxed metadata boxes/chunks.

### 3. EXIF (TIFF IFD) allowlist, rewriting, and error contract

Sanitized EXIF is always rewritten from scratch into a clean, compact TIFF payload (starting with `II\x2a\x00` or `MM\x00\x2a`, preserving the input TIFF byte order, with sorted unique IFD entries, contiguous value storage, and `next_ifd_offset = 0` so IFD1 thumbnails are always stripped). Optional leading `Exif\0\0` headers are stripped on input; container-specific prefixes (such as the 4-byte ISOBMFF TIFF header offset in AVIF and JPEG XL) are added only at the output container layer.

**Never retained under any policy (stripped and never emitted):**

- `Orientation` (`0x0112`): omitted cleanly after orientation is baked into upright pixels (never emitted as `2..=8`; omitting `0x0112` leaves pixels upright in every viewer and keeps AVIF `irot`/`imir` cleared).
- Geometry, pixel dimensions, subsampling, resolution, strips, tiles, and compression: `0x0100` (`ImageWidth`), `0x0101` (`ImageLength`), `0x0102` (`BitsPerSample`), `0x0103` (`Compression`), `0x0106` (`PhotometricInterpretation`), `0x0111` (`StripOffsets`), `0x0115` (`SamplesPerPixel`), `0x0116` (`RowsPerStrip`), `0x0117` (`StripByteCounts`), `0x011A` (`XResolution`), `0x011B` (`YResolution`), `0x011C` (`PlanarConfiguration`), `0x0128` (`ResolutionUnit`), `0x0201`/`0x0202` (JPEG thumbnail offsets/lengths), `0x0212` (`YCbCrSubSampling`), `0x0213` (`YCbCrPositioning`), `0x9101` (`ComponentsConfiguration`), `0x9102` (`CompressedBitsPerPixel`), `0xA002` (`PixelXDimension`), `0xA003` (`PixelYDimension`), `0xA20E`/`0xA20F`/`0xA210` (focal-plane pixel resolution).
- Color, transfer, primaries, and embedded ICC: `0x012D` (`TransferFunction`), `0x013E` (`WhitePoint`), `0x013F` (`PrimaryChromaticities`), `0x0211` (`YCbCrCoefficients`), `0x0214` (`ReferenceBlackWhite`), `0x8773` (`InterColorProfile`), `0xA001` (`ColorSpace`), `0xA500` (`Gamma`).
- Location, proprietary bloat, serial numbers, and embedded non-EXIF blobs: `0x8825` (`GPSInfo` IFD), `0xA005` (`InteropIFD`), `0x927C` (`MakerNote`), `0xA431` (`BodySerialNumber`), `0xA435` (`LensSerialNumber`), `0x02BC` (TIFF-embedded XMP), `0x83BB` (TIFF-embedded IPTC), `0x8649` (Photoshop IRB), `0xC634` (`DNGPrivateData`), and all IFD1+ chained IFDs.

**Strict allowlist:**

- **`MetadataPolicy::RightsOnly`:**
  - IFD0: `0x013B` (`Artist`), `0x8298` (`Copyright`).
  - ExifIFD (`0x8769`): none (omitted).
- **`MetadataPolicy::KeepSafe`:**
  - IFD0: `0x010E` (`ImageDescription`), `0x010F` (`Make`), `0x0110` (`Model`), `0x0131` (`Software`), `0x0132` (`DateTime`), `0x013B` (`Artist`), `0x013C` (`HostComputer`), `0x8298` (`Copyright`), plus `0x8769` (`ExifIFD`) pointer only when at least one allowed ExifIFD tag survives.
  - ExifIFD (`0x8769`): `0x829A` (`ExposureTime`), `0x829D` (`FNumber`), `0x8822` (`ExposureProgram`), `0x8824` (`SpectralSensitivity`), `0x8827` (`ISOSpeedRatings`), `0x8830` (`SensitivityType`), `0x8831` (`StandardOutputSensitivity`), `0x8832` (`RecommendedExposureIndex`), `0x8833` (`ISOSpeed`), `0x9000` (`ExifVersion`), `0x9003` (`DateTimeOriginal`), `0x9004` (`DateTimeDigitized`), `0x9010` (`OffsetTime`), `0x9011` (`OffsetTimeOriginal`), `0x9012` (`OffsetTimeDigitized`), `0x9201` (`ShutterSpeedValue`), `0x9202` (`ApertureValue`), `0x9203` (`BrightnessValue`), `0x9204` (`ExposureBiasValue`), `0x9205` (`MaxApertureValue`), `0x9206` (`SubjectDistance`), `0x9207` (`MeteringMode`), `0x9208` (`LightSource`), `0x9209` (`Flash`), `0x920A` (`FocalLength`), `0x9286` (`UserComment`), `0x9290` (`SubSecTime`), `0x9291` (`SubSecTimeOriginal`), `0x9292` (`SubSecTimeDigitized`), `0xA000` (`FlashpixVersion`), `0xA215` (`ExposureIndex`), `0xA217` (`SensingMethod`), `0xA300` (`FileSource`), `0xA301` (`SceneType`), `0xA401` (`CustomRendered`), `0xA402` (`ExposureMode`), `0xA403` (`WhiteBalance`), `0xA404` (`DigitalZoomRatio`), `0xA405` (`FocalLengthIn35mmFilm`), `0xA406` (`SceneCaptureType`), `0xA407` (`GainControl`), `0xA408` (`Contrast`), `0xA409` (`Saturation`), `0xA40A` (`Sharpness`), `0xA40C` (`SubjectDistanceRange`), `0xA420` (`ImageUniqueID`), `0xA430` (`CameraOwnerName`), `0xA432` (`LensSpecification`), `0xA433` (`LensMake`), `0xA434` (`LensModel`), `0xA460` (`CompositeImage`).

If zero tags survive sanitization (for example, an EXIF block containing only `Orientation = 6`), no EXIF block is emitted.

**Malformed and oversized metadata handling:**

- Under `MetadataPolicy::DropAll`: unchanged (JPEG/WebP/PNG validate IFD0 orientation as before; AVIF/JXL do not parse EXIF).
- Under `MetadataPolicy::RightsOnly` or `MetadataPolicy::KeepSafe`:
  - Input EXIF or XMP exceeding the `1 MiB` reader cap (including compressed PNG `iTXt` or JPEG XL `brob` payloads whose decompressed length exceeds the cap) fails closed with `ProcessingErrorKind::InputLimitExceeded`. Tight `MemoryBudget` exhaustion fails with `ProcessingErrorKind::ResourceExhausted`.
  - Structurally malformed EXIF (invalid TIFF magic/byte order, truncated IFD0/ExifIFD table, cycle between IFD0 and ExifIFD, out-of-bounds value, invalid TIFF type/count or missing NUL terminator on ASCII values for any retained tag, or truncated JXL `Exif` offset prefix) fails closed with `ProcessingErrorKind::MalformedInput` so corrupted metadata is never silently copied or silently ignored.
  - Structurally malformed XMP (non-UTF-8, `<!DOCTYPE`/`<!ENTITY`, mismatched/unclosed tags, unbound namespace prefixes or invalid/reserved `xmlns` bindings, depth > 64, nodes > 8,192, or corrupt compressed PNG `iTXt` / JXL `brob`/`xml `) fails closed with `ProcessingErrorKind::MalformedInput`.
  - Sanitized output exceeding the `64 KiB` EXIF or `256 KiB` XMP cap (or `max_output_bytes`) fails closed with `ProcessingErrorKind::OutputLimitExceeded`.

### 4. XMP (XML/RDF) sanitization and IPTC-IIM attribution mapping

XMP packets are parsed with full scoped namespace URI resolution (`xmlns` / `xmlns:*`) and carried internally as expanded `(namespace_uri, local_name)` pairs. Re-serialization emits explicit collision-free prefixes declared on `<rdf:RDF>` (never flattening conflicting per-element prefix rebindings or emitting a default `xmlns`), so alternate or rebound namespace prefixes can neither smuggle forbidden properties nor alter namespace identities after serialization. Processing instructions (`<?xpacket?>` padding) and XML comments are stripped, unused namespace declarations are pruned, and surviving `<rdf:Description>` nodes are re-serialized cleanly inside `<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" ...>...</rdf:RDF></x:xmpmeta>`.

**Always stripped (both `RightsOnly` and `KeepSafe`):**

- Orientation, dimensions, resolution, panorama/crop geometry, and pixel-grid regions: `tiff:Orientation`, `tiff:ImageWidth`, `tiff:ImageLength`, `tiff:BitsPerSample`, `tiff:Compression`, `tiff:PhotometricInterpretation`, `tiff:SamplesPerPixel`, `tiff:PlanarConfiguration`, `tiff:YCbCrSubSampling`, `tiff:YCbCrPositioning`, `tiff:XResolution`, `tiff:YResolution`, `tiff:ResolutionUnit`, `exif:PixelXDimension`, `exif:PixelYDimension`, `exif:ComponentsConfiguration`, `exif:CompressedBitsPerPixel`, `exif:FocalPlaneXResolution`, `exif:FocalPlaneYResolution`, `exif:FocalPlaneResolutionUnit`, `exifEX:RelatedImageWidth`, `exifEX:RelatedImageLength`, `exifEX:InteroperabilityIndex`, all `GPano:*` (`http://ns.google.com/photos/1.0/panorama/`), all `crs:*` (Camera Raw Settings), all `mwg-rs:*` (MWG pixel regions), `Iptc4xmpExt:RegionBoundary`, `Iptc4xmpExt:ImageRegion`.
- Color profiles, transfer/primaries, and gain maps: `exif:ColorSpace`, `exif:Gamma`, `exifEX:Gamma`, `tiff:TransferFunction`, `tiff:WhitePoint`, `tiff:PrimaryChromaticities`, `tiff:YCbCrCoefficients`, `tiff:ReferenceBlackWhite`, `photoshop:ICCProfile`, `photoshop:ColorMode`, all `hdrgm:*`, all `Container:*` (`http://ns.google.com/photos/1.0/container/`), all `GImage:*` (`http://ns.google.com/photos/1.0/image/`).
- Embedded thumbnails, stale MIME format, extended-XMP pointers, serial numbers, and GPS/location PII: `xmp:Thumbnails`, all `xmpGImg:*`, `dc:format` / `dc:Format`, `xmpNote:HasExtendedXMP` (`http://ns.adobe.com/xmp/note/`), `aux:SerialNumber`, `aux:LensSerialNumber`, `exif:BodySerialNumber`, `exif:LensSerialNumber`, `exifEX:BodySerialNumber`, `exifEX:LensSerialNumber`, all `exif:GPS*`, `photoshop:City`, `photoshop:State`, `photoshop:Country`, `Iptc4xmpCore:Location`, `Iptc4xmpCore:CountryCode`, and `Iptc4xmpExt` location/GPS properties (`LocationCreated`, `LocationShown`, `Sublocation`, `City`, `ProvinceState`, `CountryName`, `CountryCode`, `WorldRegion`, `LocationId`, `LocationName`, `GPSAltitude`, `GPSLatitude`, `GPSLongitude`).

**Policy filtering:**

- **`MetadataPolicy::RightsOnly`:** Recursively retains only properties in the rights/attribution/licensing allowlist (plus RDF structural containers/attributes, `xml:lang`, and `Iptc4xmpCore:Ci*` contact subfields inside `CreatorContactInfo`), stripping non-allowlisted nested properties and dropping emptied structural shells: `dc:rights`, `dc:creator`, `dc:contributor`, `dc:publisher`, `xmpRights:*`, `photoshop:Credit`, `photoshop:Source`, `photoshop:AuthorsPosition`, `Iptc4xmpCore:CreatorContactInfo`, `Iptc4xmpCore:IntellectualGenre`, `Iptc4xmpCore:RightsUsageTerms`, `Iptc4xmpExt:DigitalSourceType`, `Iptc4xmpExt:CreditLine`, `plus:*`, and `cc:*`.
- **`MetadataPolicy::KeepSafe`:** Denylist-filtered preservation — removes the always-stripped set above across both top-level properties and nested subtrees and retains remaining safe properties, including unknown/custom application namespaces (for example editorial or DAM schemas) that do not appear in the denylist. Callers requiring strict attribution-only isolation from custom namespaces should use `MetadataPolicy::RightsOnly`.

**IPTC-IIM (JPEG APP13 `Photoshop 3.0` / `8BIM` `0x0404`):**

None of WebP, AVIF, JPEG XL, or PNG define a native binary IPTC-IIM container block; standard photo workflows carry IPTC metadata in XMP (IPTC Core). Under `RightsOnly` and `KeepSafe`, bounded JPEG APP13 IPTC-IIM records (`<= 256 KiB`) are parsed for UTF-8/ASCII attribution fields and merged into the emitted XMP packet when the corresponding XMP property is not already present:

- `RightsOnly` and `KeepSafe`: `2:80` By-line → `dc:creator`, `2:110` Credit → `photoshop:Credit`, `2:115` Source → `photoshop:Source`, `2:116` Copyright Notice → `dc:rights`.
- `KeepSafe` only: `2:05` Object Name → `dc:title`, `2:120` Caption/Abstract → `dc:description`.

Because the raw APP13 binary container (and any non-mapped 8BIM/IIM records) is not copied verbatim, `Discarded::OtherMetadata` remains reported when APP13 is present.

### 5. Per-format output container mapping

| Format | EXIF container encoding | XMP container encoding | `DropAll` / empty metadata |
| --- | --- | --- | --- |
| **WebP** (`src/webp_sink.rs`) | `EXIF` RIFF chunk (raw TIFF bytes + even pad) after image chunks; sets `VP8X` flag `0x08` | `XMP ` RIFF chunk (UTF-8 XML + even pad) after image chunks; sets `VP8X` flag `0x04` | Existing `VP8X` + `ICCP` + bitstream bytes unchanged |
| **AVIF** (`ferrisma-avif-write` / `src/own_avif.rs` / `src/native_yuv.rs`) | `avifImageSetMetadataExif` (`Exif` item with 4-byte `exif_tiff_header_offset = 0` + raw TIFF; `irot`/`imir` remain cleared) | `avifImageSetMetadataXMP` (`mime` item, `content_type = application/rdf+xml`) | Existing AVIF bytes unchanged (no `Exif`/`mime` items) |
| **JPEG XL** (`src/jxl_sink.rs`) | ISOBMFF container: wraps bare codestreams in `JXL ` + `ftyp` + `Exif` (4-byte big-endian offset `0` + raw TIFF) + `jxlc`; when the encoder already emits a level-10 container (lossless or alpha > 12 bits), inserts `Exif` directly after `JXL ` + `ftyp` + `jxll` without double-wrapping | `xml ` box inside the same ISOBMFF container | Raw JPEG XL codestream (or level-10 container when required by depth) unchanged |
| **PNG** (`ferrisma-png` / `src/png_sink.rs`) | `eXIf` chunk before `IDAT` (raw TIFF bytes, no `Exif\0\0` prefix per ISO/IEC 15948:2025) | Uncompressed `iTXt` chunk (`XML:com.adobe.xmp\0\0\0\0\0` + UTF-8 XML) before `IDAT` | Existing PNG bytes unchanged (no `eXIf`/`iTXt` chunks) |

### 6. `ProcessingReport::discarded` semantics (ADR-0042)

To uphold ADR-0042 ("the pipeline either carries a part of the input into the output, or refuses the input, or says in the result that it left the part out"):

- **`Discarded::Exif`:** Reported whenever the input carried EXIF **unless** a sanitized EXIF block was written to the output **and** zero non-orientation EXIF tags/IFDs or duplicate EXIF blocks were stripped (for example, re-transcoding an already-sanitized single-EXIF file or an input containing only allowed tags plus applied `Orientation`). When sanitization retains some tags and strips others (e.g., stripping GPS, thumbnails, dimensions, non-rights tags, or additional EXIF chunks/boxes/segments), `report.preserved_metadata.exif` is `true` **and** `report.discarded` still includes `Discarded::Exif` so callers know both that sanitized EXIF was written and that parts of the source EXIF were dropped.
- **`Discarded::Xmp`:** Reported whenever the input carried XMP (or JPEG extended XMP) **unless** a sanitized XMP block was written to the output **and** zero XMP properties, duplicate XMP blocks, extended XMP chunks, or character data outside the properties (text or CDATA directly inside `rdf:RDF` or `rdf:Description`) were stripped. When sanitization strips any of these, `report.preserved_metadata.xmp` is `true` **and** `report.discarded` still includes `Discarded::Xmp`.
- **`Discarded::OtherMetadata`:** Continues to report dropped non-EXIF/non-XMP metadata (raw APP13/IPTC, JPEG COM, JFIF non-1:1 density, JUMBF/C2PA, PNG `tEXt`/`zTXt`/non-XMP `iTXt`/`pHYs`/`tIME`, non-XMP AVIF `mime`/`uri ` items).

## Consequences

- **Positive:**
  - Zero changes to `DropAll` default output bytes, performance, or memory usage.
  - Complete ADR-0015 / ADR-0019 / ADR-0042 / ADR-0043 parity across all five input formats (JPEG, WebP, PNG, AVIF, JPEG XL) and all four output formats (WebP, AVIF, JPEG XL, PNG), including `Recipe` and `NativeYuvPolicy`.
  - Pure Rust (`#![forbid(unsafe_code)]`), zero external dependencies added, bounded memory and CPU complexity on hostile inputs.
- **Negative / trade-offs:**
  - JPEG XL outputs with preserved metadata switch from bare codestreams to ISOBMFF containers (+32 bytes signature/`ftyp` + box headers), which slightly increases file size when metadata is present.
  - Non-allowlisted proprietary EXIF tags and extended XMP chunks are stripped rather than copied blindly, prioritizing safety and spec correctness over verbatim passthrough.

## Alternatives considered

1. **Raw metadata blob pass-through:** Copying EXIF/XMP bytes verbatim causes double-rotation bugs (ADR-0019), stale width/height/ICC contradictions (ADR-0015), GPS privacy leaks, and 15–100 KiB thumbnail bloat. Rejected.
2. **External EXIF/XML crates (`kamadak-exif`, `little_exif`, `roxmltree`):** Adds supply-chain and license-audit dependencies for parsing a small, fixed subset of TIFF IFD0/ExifIFD and RDF/XML, and most crates either parse read-only or do not enforce strict allowlist rewriting with Ferrisma's exact resource bounds. Rejected.
3. **Always clearing `Discarded::Exif`/`Xmp` whenever any metadata block is written:** Violates ADR-0042 when `RightsOnly` strips 40 camera/GPS tags or `KeepSafe` strips GPS/thumbnail/MakerNote, because dropped input information would vanish without being reported. Rejected in favor of reporting `preserved_metadata.{exif,xmp}` alongside exact partial-strip tracking in `discarded`.

## Validation

- Unit tests in `src/metadata.rs` covering little-endian & big-endian TIFF IFD0 + ExifIFD rewriting, duplicate/unsorted tags, IFD1/MakerNote/GPS/Orientation/dimension/color stripping, malformed/cyclic/overflowing TIFF refusal, XML namespace aliasing, `<!DOCTYPE`/`<!ENTITY` refusal, depth/node caps, `RightsOnly` vs `KeepSafe` XMP filtering, and IPTC-IIM attribution mapping.
- Cross-format integration suite in `tests/metadata_preservation.rs` exercising real repository fixtures (`paris_exif_xmp_icc.jpg`, `paris_icc_exif_xmp.avif`, `paris_icc_exif_xmp.png`, `seine_sdr_gainmap_srgb.jpg`, `1x1_exif_xmp.jxl`, and oriented JPEG/WebP/PNG/AVIF/JXL files) into WebP, AVIF (both RGB and native YUV), JPEG XL (lossy & lossless), and PNG outputs with full read-back verification, `ProcessingReport::discarded` and `preserved_metadata` checks, `max_output_bytes` enforcement, `Recipe` parity & hashing, and CLI `--metadata=` parity.
- Fuzz target `sanitize_metadata` ([fuzzing](../fuzzing.md#metadata-sanitizer-lane)): raw EXIF, XMP, and IPTC under both preserving policies; the output must be a fixed point of the same policy, and XMP text that is missing from it must have been reported.
- `tests/silent_drops_inventory.rs` kept green with updated inventory citations.

## Review when

- Users request an opt-in GPS retention mode or custom tag allowlists beyond `RightsOnly` and `KeepSafe`.
- C2PA / JUMBF content-credentials preservation (`APP11`, `jumb`, `c2pa` boxes) is scoped as a dedicated ADR.

## Amendment log

- 2026-12-21 — Accepted initial decision for opt-in selective metadata preservation (`MetadataPolicy`, EXIF/XMP/IPTC sanitization, per-format muxing, and ADR-0042 reporting; Issue #666).
- 2026-12-21 — Hardened after review: level-10 JXL container metadata insertion without double-wrapping, expanded-name XMP serialization with collision-free prefixes, recursive `RightsOnly` subtree filtering, expanded `KeepSafe` denylist (serials, IPTC/Photoshop locations, `GPano:*`, `xmpNote:HasExtendedXMP`), explicit unknown-namespace documentation, per-tag EXIF type/count/NUL validation, multi-packet discard tracking across JPEG/PNG/WebP/JXL, preserved `DropAll` canonical recipe hashes, streaming `MemoryBudget`-tracked PNG/JXL decompression, and public `EncodeRequest::metadata_exif`/`metadata_xmp` accessors.
- 2027-01-01 — The sanitizers are fuzzed (Issue #857). XMP names borrow from the parsed packet, namespace scopes link to their parent instead of copying it, prefix allocation remembers the next free index, and IPTC creators are deduplicated through a set. Before, packets within the input limits took more than 100 seconds or more than a gigabyte of memory in an ASan build. The sanitized bytes do not change.
- 2027-01-01 — Text and CDATA directly inside `rdf:RDF` or `rdf:Description` are reported as `Discarded::Xmp`; before, they were dropped silently (ADR-0042). White space now means XML white space, so other Unicode spaces are no longer dropped as indentation. Whether attributes outside the properties, comments, processing instructions, and descriptions without properties have to be reported is open ([inventory](../silent-drops-audit-2026-11-15.md), row P19).
