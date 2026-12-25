//! Rust-side access to parsed containers and coded samples, without a C original.

use crate::boxes::{ColourInformation, Properties, Property};
use crate::obu::parse_sequence_header;
use crate::read::*;
use crate::types::*;

/// ISO/IEC 23091-2 `nclx` color signaling from the primary item's `colr` box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AvifNclx {
    pub primaries: u16,
    pub transfer: u16,
    pub matrix: u16,
    pub full_range: bool,
}

/// Container content that a successful read does not carry into the output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct AvifContainerFindings {
    pub gain_map: bool,
    pub exif: bool,
    pub xmp: bool,
    pub extra_exif: bool,
    pub extra_xmp: bool,
    pub other_metadata: bool,
    pub unknown_properties: bool,
    /// `mdcv` (mastering display color volume) on a consumed item.
    pub mastering_display: bool,
    /// Any of `unknown_properties` except the HDR metadata `clli` and `mdcv`.
    pub unknown_non_hdr_properties: bool,
}

/// Container metadata extracted from a retained parsed `avifDecoder` without
/// re-parsing the ISOBMFF container.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AvifContainerMetadata {
    /// Explicit container `colr` `nclx` property on the primary item, if any.
    pub nclx: Option<AvifNclx>,
    /// Byte range `(offset, size)` of the primary item's `colr` ICC payload
    /// in the input buffer, before any copy.
    pub icc_range: Option<(u64, usize)>,
    /// Duplicate `colr` (`nclx` or ICC) or duplicate `ispe` on the primary item.
    pub duplicate_property: bool,
    /// Rendered spatial extent (`ispe`) of the primary item, if present.
    pub extent: Option<(u32, u32)>,
    /// Maximum spatial extent pixel count (`width * height`) among non-skipped
    /// consumed items (primary, grid cells, alpha auxiliary items, and alpha
    /// grid cells) that carry an `ispe` property.
    pub max_consumed_extent_pixels: Option<u64>,
    /// Anticlockwise rotation in quarter turns (`irot`).
    pub rotation: u8,
    /// Mirror axis (`imir`): 0 exchanges top and bottom, 1 exchanges left and right.
    pub mirror: Option<u8>,
    /// Clean-aperture crop (`clap`) associated with the primary item.
    pub clean_aperture: bool,
    /// `imir` associated before `irot` on the primary item.
    pub mirror_before_rotation: bool,
    /// First unsupported essential property on any consumed item (primary,
    /// grid cells, alpha auxiliary items, and alpha grid cells).
    pub unsupported_essential_property: Option<[u8; 4]>,
    /// Metadata items, gain maps, and uninterpreted properties on consumed items.
    pub findings: AvifContainerFindings,
}

unsafe fn item_dimg_inputs(item: &avifDecoderItem) -> &[u32] {
    if item.dimgInputs.count == 0 || item.dimgInputs.id.is_null() {
        &[]
    } else {
        // SAFETY: The parser owns the initialized dimg input ID array while
        // the decoder is live and immutably borrowed.
        unsafe { std::slice::from_raw_parts(item.dimgInputs.id, item.dimgInputs.count as usize) }
    }
}

fn c_str_eq(buf: &[core::ffi::c_char], expected: &[u8]) -> bool {
    let mut iter = buf.iter().take_while(|&&ch| ch != 0).map(|&ch| ch as u8);
    expected.iter().all(|&b| iter.next() == Some(b)) && iter.next().is_none()
}

fn non_essential_clap_item_id(diag: &avifDiagnostics) -> Option<u32> {
    let mut bytes = [0_u8; 256];
    let mut len = 0;
    for &ch in &diag.error {
        if ch == 0 {
            break;
        }
        bytes[len] = ch as u8;
        len += 1;
    }
    let rest = bytes[..len].strip_prefix(b"Item ID [")?;
    let end = rest.iter().position(|&b| b == b']')?;
    let id = core::str::from_utf8(&rest[..end])
        .ok()?
        .parse::<u32>()
        .ok()?;
    if rest[end..].starts_with(
        b"] has a clap property association which must be marked essential, but is not",
    ) {
        Some(id)
    } else {
        None
    }
}

/// Inspect container metadata already parsed by `avifDecoderParse` without
/// re-parsing the input bytes.
///
/// # Safety
/// `decoder` must be a live, exclusively accessed decoder after
/// `avifDecoderParse` has returned (with `OK` or an error).
pub unsafe fn avif_decoder_container_metadata(
    decoder: *const avifDecoder,
) -> Option<AvifContainerMetadata> {
    if decoder.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `decoder` is live and exclusively accessed.
    let data = unsafe { (*decoder).data };
    if data.is_null() {
        return None;
    }
    // SAFETY: Non-null `data` is owned by the live decoder.
    let meta = unsafe { (*data).meta };
    if meta.is_null() {
        return None;
    }
    // SAFETY: Non-null `meta` is owned by `data` until cleanup/destroy.
    let meta = unsafe { &*meta };
    let items: &[*mut avifDecoderItem] = if meta.items.count == 0 || meta.items.item.is_null() {
        &[]
    } else {
        // SAFETY: `meta.items` owns `count` initialized item pointers.
        unsafe { std::slice::from_raw_parts(meta.items.item, meta.items.count as usize) }
    };

    let find_item = |id: u32| -> Option<&avifDecoderItem> {
        items.iter().find_map(|&ptr| {
            if ptr.is_null() {
                None
            } else {
                // SAFETY: Non-null entries in `meta.items` point to live items.
                let item = unsafe { &*ptr };
                (item.id == id).then_some(item)
            }
        })
    };

    let mut result = AvifContainerMetadata::default();
    let primary_id = meta.primaryItemID;

    // libavif's `ipma` parser rejects a non-essential `clap` before associating
    // it with the item; preserve the engine's geometric-transform refusal.
    // SAFETY: `diag` is an inline field of the live `decoder`.
    if let Some(clap_item) = non_essential_clap_item_id(unsafe { &(*decoder).diag }) {
        if primary_id == 0 || clap_item == primary_id {
            result.clean_aperture = true;
        }
    }

    if primary_id != 0 {
        if let Some(primary) = find_item(primary_id) {
            for prop in &primary.properties.0 {
                match prop {
                    Property::ColourInformation(ColourInformation::Nclx(nclx)) => {
                        if result.nclx.is_some() {
                            result.duplicate_property = true;
                        } else {
                            result.nclx = Some(AvifNclx {
                                primaries: nclx.primaries,
                                transfer: nclx.transfer,
                                matrix: nclx.matrix,
                                full_range: nclx.range == AVIF_RANGE_FULL,
                            });
                        }
                    }
                    Property::ColourInformation(ColourInformation::Profile { offset, size }) => {
                        if result.icc_range.is_some() {
                            result.duplicate_property = true;
                        } else {
                            result.icc_range = Some((*offset, *size));
                        }
                    }
                    Property::SpatialExtents(ispe) => {
                        if result.extent.is_some() {
                            result.duplicate_property = true;
                        } else {
                            result.extent = Some((ispe.width, ispe.height));
                        }
                    }
                    Property::Rotation(irot) => {
                        result.mirror_before_rotation |= result.mirror.is_some();
                        result.rotation = irot.angle & 0b11;
                    }
                    Property::Mirror(imir) => {
                        result.mirror = Some(imir.axis & 1);
                    }
                    Property::CleanAperture(_) => {
                        result.clean_aperture = true;
                    }
                    _ => {}
                }
            }
        }

        // Collect every item the reader consumes: primary, its `dimg` grid
        // cells, alpha auxiliary items referencing a consumed color item
        // (including those libavif would skip for an unsupported essential
        // property), and their `dimg` cells.
        let mut consumed = vec![primary_id];
        let expand_dimg = |consumed: &mut Vec<u32>, start: usize| {
            let mut at = start;
            while at < consumed.len() {
                let id = consumed[at];
                if let Some(item) = find_item(id) {
                    // SAFETY: `item` is a live parser-owned item.
                    for &target in unsafe { item_dimg_inputs(item) } {
                        if !consumed.contains(&target) {
                            consumed.push(target);
                        }
                    }
                }
                at += 1;
            }
        };
        expand_dimg(&mut consumed, 0);
        let color_count = consumed.len();
        for &ptr in items {
            if ptr.is_null() {
                continue;
            }
            // SAFETY: Non-null entry points to a live parser-owned item.
            let item = unsafe { &*ptr };
            let references_color = item
                .references
                .to(b"auxl")
                .any(|id| consumed[..color_count].contains(&id));
            if !references_color {
                continue;
            }
            let is_alpha =
                item.properties.0.iter().any(
                    |prop| matches!(prop, Property::AuxiliaryType(aux_type) if aux_type.is_alpha),
                );
            if is_alpha && !consumed.contains(&item.id) {
                consumed.push(item.id);
            }
        }
        expand_dimg(&mut consumed, color_count);

        for &id in &consumed {
            let Some(item) = find_item(id) else {
                continue;
            };
            if item.hasUnsupportedEssentialProperty != 0
                && result.unsupported_essential_property.is_none()
            {
                let mut opaque = item.properties.opaque();
                let kind = opaque.next().map_or(*b"????", |prop| prop.box_type);
                result.unsupported_essential_property = Some(kind);
            }
            // SAFETY: `item` is a live parser-owned item.
            let item_active = unsafe { avifDecoderItemShouldBeSkipped(item) == 0 };
            for prop in &item.properties.0 {
                match prop {
                    Property::SpatialExtents(ispe) if item_active => {
                        let pixels = u64::from(ispe.width) * u64::from(ispe.height);
                        result.max_consumed_extent_pixels = Some(
                            result
                                .max_consumed_extent_pixels
                                .map_or(pixels, |prev| prev.max(pixels)),
                        );
                    }
                    Property::ContentLightLevel(_) => result.findings.unknown_properties = true,
                    Property::Opaque(prop) if &prop.box_type == b"mdcv" => {
                        result.findings.unknown_properties = true;
                        result.findings.mastering_display = true;
                    }
                    Property::ColourInformation(ColourInformation::Unknown)
                    | Property::PixelAspectRatio(_)
                    | Property::Opaque(_) => {
                        result.findings.unknown_properties = true;
                        result.findings.unknown_non_hdr_properties = true;
                    }
                    // The reader or the decoder uses these.
                    Property::SpatialExtents(_)
                    | Property::ColourInformation(_)
                    | Property::CodecConfiguration(_)
                    | Property::PixelInformation(_)
                    | Property::Rotation(_)
                    | Property::Mirror(_)
                    | Property::CleanAperture(_)
                    | Property::AuxiliaryType(_)
                    | Property::OperatingPoint(_)
                    | Property::LayerSelector(_)
                    | Property::LayerSizes(_) => {}
                }
            }
        }
    }

    for &ptr in items {
        if ptr.is_null() {
            continue;
        }
        // SAFETY: Non-null entry points to a live parser-owned item.
        let item = unsafe { &*ptr };
        match &item.type_0 {
            b"tmap" => result.findings.gain_map = true,
            b"Exif" => {
                if result.findings.exif {
                    result.findings.extra_exif = true;
                }
                result.findings.exif = true;
            }
            b"mime" => {
                if c_str_eq(&item.contentType.contentType, b"application/rdf+xml") {
                    if result.findings.xmp {
                        result.findings.extra_xmp = true;
                    }
                    result.findings.xmp = true;
                } else {
                    result.findings.other_metadata = true;
                }
            }
            b"uri " => result.findings.other_metadata = true,
            _ => {}
        }
    }

    Some(result)
}

/// Whether the parsed file has any track.
///
/// # Safety
/// `decoder` must be a live, exclusively accessed decoder after
/// `avifDecoderParse` has returned (with `OK` or an error).
pub unsafe fn avif_decoder_has_tracks(decoder: *const avifDecoder) -> bool {
    // SAFETY: The caller owns the live decoder, which owns its data. Parse can
    // return before allocating data.
    unsafe { (*decoder).data.as_ref() }.is_some_and(|data| !data.tracks.is_empty())
}

/// Give the first tile of `category` a codec, for tests of
/// [`avif_decoder_classify_decode_failure`]. Returns whether there is such a
/// tile without a codec; only then does the decoder own `codec` afterwards.
///
/// # Safety
/// `decoder` must be a live, exclusively accessed decoder after a successful
/// `avifDecoderParse`, and `codec` a live codec of the decoder's codec choice.
#[doc(hidden)]
pub unsafe fn avif_decoder_attach_codec(
    decoder: *mut avifDecoder,
    category: avifItemCategory,
    codec: *mut avifCodec,
) -> bool {
    // SAFETY: Parse allocated the data and its tiles, and the index is checked.
    unsafe {
        let data = (*decoder).data;
        let index = (*data).tileInfos[category as usize].firstTileIndex;
        if index >= (*data).tiles.count {
            return false;
        }
        let tile = (*data).tiles.tile.add(index as usize);
        if !(*tile).codec.is_null() {
            return false;
        }
        (*tile).codec = codec;
    }
    true
}

/// Check the primary item against its selected alpha auxiliary image item.
///
/// # Safety
/// `decoder` must be a live, exclusively accessed decoder after
/// `avifDecoderParse` returned OK or NOT_IMPLEMENTED for a primary-item
/// color and alpha request. The parser owns the initialized metadata and
/// item properties for the duration of this call.
pub unsafe fn avif_decoder_has_mismatched_alpha_orientation(decoder: *mut avifDecoder) -> bool {
    // SAFETY: The caller owns the live decoder. Parse can return before
    // allocating data or metadata, so check both before following pointers.
    let Some(meta) =
        (unsafe { (*decoder).data.as_ref().map(|data| data.meta) }).filter(|meta| !meta.is_null())
    else {
        return false;
    };
    // SAFETY: The parsed metadata owns the initialized item array. The
    // generated selector borrows it for the duration of this call.
    let color = unsafe { avifMetaFindColorItem(meta) };
    if color.is_null() {
        return false;
    }

    // Follow the same order and selection as avifMetaFindAlphaItem for alpha
    // associated with the primary item. Synthetic grid alpha has no separate
    // item orientation to compare.
    // SAFETY: The nonnull color item implies a populated parser-owned array
    // of live items. The decoder is exclusively held and no call mutates
    // or reallocates that array.
    unsafe {
        let items = &(*meta).items;
        let items = std::slice::from_raw_parts(items.item, items.count as usize);
        for &item in items {
            if avifDecoderItemShouldBeSkipped(item) == 0
                && avifDecoderItemIsAlphaAux(item, (*color).id) != 0
            {
                return !item_orientation(&(*color).properties)
                    .eq(item_orientation(&(*item).properties));
            }
        }
    }
    false
}

#[derive(PartialEq, Eq)]
enum ItemOrientation {
    Rotation(u8),
    Mirror(u8),
}

/// Compare orientation properties in the order they are associated.
fn item_orientation(properties: &Properties) -> impl Iterator<Item = ItemOrientation> + '_ {
    properties.0.iter().filter_map(|prop| match prop {
        Property::Rotation(irot) => Some(ItemOrientation::Rotation(irot.angle)),
        Property::Mirror(imir) => Some(ItemOrientation::Mirror(imir.axis)),
        _ => None,
    })
}

/// Pre-decode geometry and AV1 sequence header of one tile selected by
/// `avifDecoderParse`.
#[derive(Copy, Clone)]
pub struct AvifTileHeader {
    /// Tile item category (`AVIF_ITEM_COLOR`, `AVIF_ITEM_ALPHA`, ...).
    pub item_category: avifItemCategory,
    /// Target tile width from container `ispe` (used by `avifImageScaleWithLimit`).
    pub tile_width: u32,
    /// Target tile height from container `ispe` (used by `avifImageScaleWithLimit`).
    pub tile_height: u32,
    /// Parsed AV1 sequence header of the tile's first sample.
    pub sequence: avifSequenceHeader,
}

/// Pre-decode tile headers and active grid output extents extracted from a
/// parsed `avifDecoder` without decoding any pixels.
pub struct AvifParsedTileHeaders {
    pub tiles: Vec<AvifTileHeader>,
    /// Output `(width, height)` of any active grid in `data.tileInfos`.
    pub grid_extents: Vec<(u32, u32)>,
}

/// Return every parsed tile's container dimensions and coded AV1 sequence
/// header (including color, alpha, and grid cells) plus any active grid
/// output extents. This only prepares compressed samples; it does not decode
/// image pixels.
///
/// # Safety
/// `decoder` must be a live decoder after a successful `avifDecoderParse`.
/// Its input reader must remain valid for the whole call. This helper mutates
/// retained sample storage and must not race another decoder operation.
pub unsafe fn avif_decoder_tile_headers(
    decoder: *mut avifDecoder,
) -> Result<AvifParsedTileHeaders, avifResult> {
    if decoder.is_null() {
        return Err(AVIF_RESULT_INVALID_ARGUMENT);
    }
    // SAFETY: Successful Parse allocates decoder data and its tile array.
    // Keep raw pointers here because PrepareSample mutates decoder-owned data.
    let data = unsafe { (*decoder).data };
    if data.is_null() {
        return Err(AVIF_RESULT_NO_CONTENT);
    }
    let mut grid_extents = Vec::new();
    for category in 0..AVIF_ITEM_CATEGORY_COUNT as usize {
        // SAFETY: `tileInfos` is an inline array of `AVIF_ITEM_CATEGORY_COUNT` entries.
        let grid = unsafe { &(*data).tileInfos[category].grid };
        if grid.rows > 0 && grid.columns > 0 {
            grid_extents.push((grid.outputWidth, grid.outputHeight));
        }
    }
    let tile_count = unsafe { (*data).tiles.count };
    let tiles = unsafe { (*data).tiles.tile };
    if tile_count == 0 || tiles.is_null() {
        return Err(AVIF_RESULT_NO_CONTENT);
    }
    let mut parsed_tiles = Vec::new();
    parsed_tiles
        .try_reserve(tile_count as usize)
        .map_err(|_| AVIF_RESULT_OUT_OF_MEMORY)?;
    let mut has_color = false;
    for index in 0..tile_count as usize {
        // SAFETY: index is within the parser-owned tile allocation.
        let tile = unsafe { tiles.add(index) };
        // SAFETY: Parse initializes each tile's input.
        let input = unsafe { (*tile).input };
        if input.is_null() {
            return Err(AVIF_RESULT_NO_CONTENT);
        }
        let item_category = unsafe { (*input).itemCategory };
        if item_category == AVIF_ITEM_COLOR {
            has_color = true;
        }
        if unsafe { (*tile).codecType } != AVIF_CODEC_TYPE_AV1
            || unsafe { (*input).samples.count } == 0
            || unsafe { (*input).samples.sample.is_null() }
        {
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        // SAFETY: The tile has at least one parser-owned sample.
        let sample = unsafe { (*input).samples.sample };
        // SAFETY: Parsed decoder and sample are live and exclusively borrowed.
        let result = unsafe { avifDecoderPrepareSample(decoder, sample, 0) };
        if result != AVIF_RESULT_OK {
            return Err(result);
        }
        // SAFETY: PrepareSample made sample.data readable for its size.
        let data = unsafe { (*sample).data.as_slice() };
        let codec_type = unsafe { (*tile).codecType };
        let Some(header) = parse_sequence_header(data, codec_type) else {
            return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
        };
        parsed_tiles.push(AvifTileHeader {
            item_category,
            tile_width: unsafe { (*tile).width },
            tile_height: unsafe { (*tile).height },
            sequence: header,
        });
    }
    if !has_color {
        return Err(AVIF_RESULT_NO_CONTENT);
    }
    Ok(AvifParsedTileHeaders {
        tiles: parsed_tiles,
        grid_extents,
    })
}

/// Return each parsed primary color tile's coded AV1 sequence header.
/// This only prepares compressed samples; it does not decode image pixels.
///
/// # Safety
/// `decoder` must be a live decoder after a successful `avifDecoderParse`.
/// Its input reader must remain valid for the whole call. This helper mutates
/// retained sample storage and must not race another decoder operation.
pub unsafe fn avif_decoder_color_sequence_headers(
    decoder: *mut avifDecoder,
) -> Result<Vec<avifSequenceHeader>, avifResult> {
    // SAFETY: Caller upholds the same preconditions as `avif_decoder_tile_headers`.
    let parsed = unsafe { avif_decoder_tile_headers(decoder)? };
    let headers: Vec<avifSequenceHeader> = parsed
        .tiles
        .into_iter()
        .filter(|tile| tile.item_category == AVIF_ITEM_COLOR)
        .map(|tile| tile.sequence)
        .collect();
    if headers.is_empty() {
        return Err(AVIF_RESULT_NO_CONTENT);
    }
    Ok(headers)
}

/// Classification of a failed `avifDecoderNthImage` / `avifDecoderNextImage`
/// call so callers can distinguish resource failures (codec memory allocation
/// or worker thread startup) from corrupt or unsupported bitstreams.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvifDecodeFailureKind {
    /// Corrupt/malformed bitstream or non-resource decode failure.
    Decode,
    /// Codec memory allocation failure (`ENOMEM`, `AOM_CODEC_MEM_ERROR`, or
    /// plane/scaler allocation failure).
    Allocation,
    /// Codec worker thread creation or thread synchronization init failure.
    ThreadSpawn,
}

fn diag_bytes(diag: &avifDiagnostics) -> &[u8] {
    let len = diag
        .error
        .iter()
        .position(|&ch| ch == 0)
        .unwrap_or(diag.error.len());
    // SAFETY: `c_char` and `u8` have identical size and alignment, and
    // `diag.error` is initialized for all elements.
    unsafe { std::slice::from_raw_parts(diag.error.as_ptr().cast::<u8>(), len) }
}

fn bytes_contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

/// Classify why `avifDecoderNthImage` / `avifDecoderNextImage` failed without
/// modifying any frozen translated libavif/dav1d/libaom source.
///
/// # Safety
/// `decoder` must be null or point to a live, exclusively accessed
/// `avifDecoder` immediately after a non-OK decode call.
pub unsafe fn avif_decoder_classify_decode_failure(
    decoder: *const avifDecoder,
    result: avifResult,
) -> AvifDecodeFailureKind {
    if result == AVIF_RESULT_OUT_OF_MEMORY {
        return AvifDecodeFailureKind::Allocation;
    }
    if decoder.is_null() {
        return AvifDecodeFailureKind::Decode;
    }
    let category = if result == AVIF_RESULT_DECODE_COLOR_FAILED {
        AVIF_ITEM_COLOR
    } else if result == AVIF_RESULT_DECODE_ALPHA_FAILED {
        AVIF_ITEM_ALPHA
    } else {
        return AvifDecodeFailureKind::Decode;
    };
    // SAFETY: Caller guarantees `decoder` is live and exclusively accessed.
    let diag = diag_bytes(unsafe { &(*decoder).diag });
    if diag.starts_with(b"Allocation of YUV planes failed:")
        || diag.starts_with(b"Allocation of alpha plane failed:")
        || diag == b"ScalePlane() failed (1)"
        || diag == b"ScalePlane_12() failed (1)"
        || bytes_contains(diag, b"Memory allocation error")
    {
        return AvifDecodeFailureKind::Allocation;
    }
    // SAFETY: `decoder.data` is owned by the live decoder.
    let data = unsafe { (*decoder).data };
    if data.is_null() {
        return AvifDecodeFailureKind::Decode;
    }
    // SAFETY: `tileInfos` is an inline array indexed by `avifItemCategory`.
    let info = unsafe { &(*data).tileInfos[category as usize] };
    let Some(tile_idx) = info.firstTileIndex.checked_add(info.decodedTileCount) else {
        return AvifDecodeFailureKind::Decode;
    };
    // SAFETY: `data.tiles` owns `count` initialized tiles.
    let tile_count = unsafe { (*data).tiles.count };
    let tiles = unsafe { (*data).tiles.tile };
    if tile_idx >= tile_count || tiles.is_null() {
        return AvifDecodeFailureKind::Decode;
    }
    // SAFETY: `tile_idx < tile_count` stays within `data.tiles`.
    let codec = unsafe { (*tiles.add(tile_idx as usize)).codec };
    if codec.is_null() {
        return AvifDecodeFailureKind::Decode;
    }
    // SAFETY: Non-null `codec` belongs to the live tile.
    let internal = unsafe { (*codec).internal };
    if internal.is_null() {
        return AvifDecodeFailureKind::Decode;
    }
    // SAFETY: `codecChoice` names the codec implementation that allocated `internal`.
    let choice = unsafe { (*decoder).codecChoice };
    if choice == AVIF_CODEC_CHOICE_DAV1D {
        // SAFETY: `avifCodecCreateDav1d` allocates `crate::codec_dav1d::avifCodecInternal`.
        let dav1d_internal = internal.cast::<crate::codec_dav1d::avifCodecInternal>();
        let dav1d_ctx = unsafe { (*dav1d_internal).dav1dContext };
        if dav1d_ctx.is_null() && diag == b"tile->codec->getNextImage() failed" {
            // `dav1d_open` failed before reading any AV1 bitstream bytes.
            // Under libavif's validated `Dav1dSettings`, every `dav1d_open`
            // failure is either `ENOMEM` (1 thread) or `ENOMEM` / `pthread_*`
            // worker startup failure (>1 threads).
            return if unsafe { (*codec).maxThreads } > 1 {
                AvifDecodeFailureKind::ThreadSpawn
            } else {
                AvifDecodeFailureKind::Allocation
            };
        }
    } else if choice == AVIF_CODEC_CHOICE_AOM {
        #[cfg(feature = "codec-aom-decode")]
        {
            // SAFETY: `avifCodecCreateAOM` allocates `crate::codec_aom::avifCodecInternal`.
            let aom_internal = internal.cast::<crate::codec_aom::avifCodecInternal>();
            if unsafe { (*aom_internal).decoder.err } == aom::raw::AOM_CODEC_MEM_ERROR {
                return AvifDecodeFailureKind::Allocation;
            }
        }
    }
    AvifDecodeFailureKind::Decode
}
