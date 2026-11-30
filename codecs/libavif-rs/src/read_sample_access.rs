// Handwritten consumer seam included after the generated read translation.
// The generated read.rs bytes and their provenance hashes remain unchanged.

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
    let Some(meta) = (unsafe { (*decoder).data.as_ref().map(|data| data.meta) })
        .filter(|meta| !meta.is_null())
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
unsafe fn item_orientation(
    properties: &avifPropertyArray,
) -> impl Iterator<Item = ItemOrientation> + '_ {
    let properties = if properties.count == 0 {
        &[]
    } else {
        // SAFETY: The selected item owns the initialized property array.
        // The nonempty allocation stays live and immutable during iteration.
        unsafe { std::slice::from_raw_parts(properties.prop, properties.count as usize) }
    };
    properties.iter().filter_map(|prop| {
        // SAFETY: The parser initializes the union variant for each known
        // box. Unknown opaque boxes do not carry either of these variants.
        match (&prop.type_0, prop.isOpaque) {
            (b"irot", 0) => Some(ItemOrientation::Rotation(unsafe { prop.u.irot.angle })),
            (b"imir", 0) => Some(ItemOrientation::Mirror(unsafe { prop.u.imir.axis })),
            _ => None,
        }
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
    if decoder.is_null() {
        return Err(AVIF_RESULT_INVALID_ARGUMENT);
    }
    // SAFETY: Successful Parse allocates decoder data and its tile array.
    // Keep raw pointers here because PrepareSample mutates decoder-owned data.
    let data = unsafe { (*decoder).data };
    if data.is_null() {
        return Err(AVIF_RESULT_NO_CONTENT);
    }
    let tile_count = unsafe { (*data).tiles.count };
    let tiles = unsafe { (*data).tiles.tile };
    if tile_count == 0 || tiles.is_null() {
        return Err(AVIF_RESULT_NO_CONTENT);
    }
    let mut headers = Vec::new();
    headers
        .try_reserve(tile_count as usize)
        .map_err(|_| AVIF_RESULT_OUT_OF_MEMORY)?;
    for index in 0..tile_count as usize {
        // SAFETY: index is within the parser-owned tile allocation.
        let tile = unsafe { tiles.add(index) };
        // SAFETY: Parse initializes each tile's input.
        let input = unsafe { (*tile).input };
        if input.is_null() {
            return Err(AVIF_RESULT_NO_CONTENT);
        }
        if unsafe { (*input).itemCategory } != AVIF_ITEM_COLOR {
            continue;
        }
        if unsafe { (*tile).codecType } != AVIF_CODEC_TYPE_AV1
            || unsafe { (*input).samples.count } == 0
            || unsafe { (*input).samples.sample.is_null() }
        {
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        // SAFETY: The color tile has at least one parser-owned sample.
        let sample = unsafe { (*input).samples.sample };
        // SAFETY: Parsed decoder and sample are live and exclusively borrowed.
        let result = unsafe { avifDecoderPrepareSample(decoder, sample, 0) };
        if result != AVIF_RESULT_OK {
            return Err(result);
        }
        let mut header: avifSequenceHeader = unsafe { std::mem::zeroed() };
        // SAFETY: PrepareSample made sample.data readable for its size.
        if unsafe { avifSequenceHeaderParse(&raw mut header, &raw const (*sample).data, (*tile).codecType) } == 0 {
            return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
        }
        headers.push(header);
    }
    if headers.is_empty() {
        return Err(AVIF_RESULT_NO_CONTENT);
    }
    Ok(headers)
}
