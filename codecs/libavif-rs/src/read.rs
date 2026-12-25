// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::avif::{
    avifAreGridDimensionsValid, avifCodecCreate, avifCodecDestroy, avifCodecName,
    avifCodecTypeFromChoice, avifCropRectFromCleanApertureBox, avifGainMapCreate,
    avifGainMapSetDefaults, avifImageAllocatePlanes, avifImageCopy, avifImageCopyNoAlloc,
    avifImageCopySamples, avifImageCreate, avifImageCreateEmpty, avifImageDestroy,
    avifImageFreePlanes, avifImagePushProperty, avifImageSetDefaults, avifImageSetMetadataXMP,
    avifImageSetViewRect, avifImageStealPlanes, avifIsAlpha,
};
use crate::boxes::{self, ColourInformation, Properties};
use crate::c_api::{avifDiagnosticsClearError, avifDiagnosticsPrintf, check, diagnostics, status};
use crate::c_api::{avifROStreamOffset, avifROStreamReadBoxHeaderPartial, avifROStreamStart};
use crate::exif::tiff_header_offset;
use crate::gainmap::avifGainMapValidateMetadata;
use crate::io::{avifIOCreateFileReader, avifIOCreateMemoryReader, avifIODestroy};
use crate::items::{self, AlphaItem, Item, ItemData, Meta};
use crate::mem::{avifAlloc, avifFree};
use crate::obu::parse_sequence_header;
use crate::rawdata::{avifRWDataFree, avifRWDataSet};
use crate::reformat::avifLimitedToFullY;
use crate::sampletransform;
use crate::scale::avifImageScaleWithLimit;
use crate::tracks::{self, SampleTable, Track};
use crate::types::*;
use crate::utils::{
    avifArrayCreate, avifArrayDestroy, avifArrayPop, avifArrayPush, vec_with_capacity,
};
use core::mem;
use core::ptr;
use libc::{memcmp, memset};

extern "C" {
    fn floorf(_: f32) -> f32;
    fn lround(_: f64) -> core::ffi::c_long;
}
pub(crate) struct avifDecoderData {
    pub meta: Meta,
    pub tracks: Vec<Track>,
    pub tiles: avifTileArray,
    pub tileInfos: [avifTileInfo; 8],
    pub source: avifDecoderSource,
    pub codec: *mut avifCodec,
    pub codecAlpha: *mut avifCodec,
    pub majorBrand: avifBrand,
    /// Whether `tmap` is one of the compatible brands
    pub hasCompatibleTmap: bool,
    pub diag: *mut avifDiagnostics,
    /// The index of the track that has the timing of the images
    pub sourceTrack: Option<usize>,
    pub cicpSet: avifBool,
    pub sampleTransformNumInputImageItems: u8,
    pub sampleTransformInputImageItems: [avifItemCategory; 3],
    /// Empty, unless the image is a sample transform
    pub sampleTransformExpression: Vec<avifSampleTransformToken>,
    pub sampleTransformDepth: u32,
}
impl avifDecoderData {
    fn hasSampleTransform(&self) -> bool {
        !self.sampleTransformExpression.is_empty()
    }
    /// The sample table that has the timing of the images.
    fn source_sample_table(&self) -> Option<&SampleTable> {
        self.tracks.get(self.sourceTrack?)?.sample_table.as_ref()
    }
}
pub type avifBrand = [u8; 4];
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifTileInfo {
    pub tileCount: u32,
    pub decodedTileCount: u32,
    pub firstTileIndex: u32,
    pub grid: avifImageGrid,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifImageGrid {
    pub rows: u32,
    pub columns: u32,
    pub outputWidth: u32,
    pub outputHeight: u32,
}
impl avifImageGrid {
    /// `None` if there is no grid.
    pub(crate) fn cell_count(&self) -> Option<u32> {
        match self.rows.wrapping_mul(self.columns) {
            0 => None,
            count => Some(count),
        }
    }
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifTileArray {
    pub tile: *mut avifTile,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifTile {
    pub input: *mut avifCodecDecodeInput,
    pub codecType: avifCodecType,
    pub codec: *mut avifCodec,
    pub image: *mut avifImage,
    pub width: u32,
    pub height: u32,
    pub operatingPoint: u8,
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecDecodeInputCreate"
)]
pub unsafe extern "C" fn avifCodecDecodeInputCreate() -> *mut avifCodecDecodeInput {
    let decodeInput: *mut avifCodecDecodeInput =
        avifAlloc(size_of::<avifCodecDecodeInput>()) as *mut avifCodecDecodeInput;
    if decodeInput.is_null() {
        return core::ptr::null_mut();
    }
    memset(
        decodeInput as *mut core::ffi::c_void,
        0,
        size_of::<avifCodecDecodeInput>(),
    );
    if avifArrayCreate(
        &mut (*decodeInput).samples as *mut avifDecodeSampleArray as *mut core::ffi::c_void,
        size_of::<avifDecodeSample>() as u32,
        1,
    ) == 0
    {
        avifFree(decodeInput as *mut core::ffi::c_void);
        return core::ptr::null_mut();
    }
    decodeInput
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecDecodeInputDestroy"
)]
pub unsafe extern "C" fn avifCodecDecodeInputDestroy(decodeInput: *mut avifCodecDecodeInput) {
    let mut sampleIndex: u32 = 0;
    while sampleIndex < (*decodeInput).samples.count {
        let sample: *mut avifDecodeSample =
            (*decodeInput).samples.sample.offset(sampleIndex as isize);
        if (*sample).ownsData != 0 {
            avifRWDataFree(&mut (*sample).data as *mut avifROData as *mut avifRWData);
        }
        sampleIndex = sampleIndex.wrapping_add(1);
    }
    avifArrayDestroy(
        &mut (*decodeInput).samples as *mut avifDecodeSampleArray as *mut core::ffi::c_void,
    );
    avifFree(decodeInput as *mut core::ffi::c_void);
}
unsafe fn avifCodecDecodeInputFillFromSampleTable(
    decodeInput: *mut avifCodecDecodeInput,
    sampleTable: &SampleTable,
    imageCountLimit: u32,
    sizeHint: u64,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut diag = diagnostics(diag);
    let samples = &mut (*decodeInput).samples;
    let result =
        sampleTable.for_each_sample(imageCountLimit, sizeHint, &mut diag, |offset, size| {
            let sample = avifArrayPush(ptr::from_mut(samples).cast()).cast::<avifDecodeSample>();
            if sample.is_null() {
                return Err(AVIF_RESULT_OUT_OF_MEMORY);
            }
            (*sample).offset = offset;
            (*sample).size = size as usize;
            (*sample).spatialID = AVIF_SPATIAL_ID_UNSET as u8;
            (*sample).sync = AVIF_FALSE;
            Ok(())
        });
    if result.is_ok() {
        for index in sampleTable.sync_samples() {
            if index < samples.count as usize {
                (*samples.sample.add(index)).sync = AVIF_TRUE;
            }
        }
    }
    status(result)
}
unsafe fn avifCodecDecodeInputFillFromDecoderItem(
    decodeInput: *mut avifCodecDecodeInput,
    item: &mut Item,
    allowProgressive: avifBool,
    imageCountLimit: u32,
    sizeHint: u64,
    diag: *mut avifDiagnostics,
) -> Result<(), avifResult> {
    let samples = item.samples(
        allowProgressive != 0,
        imageCountLimit,
        sizeHint,
        &mut diagnostics(diag),
    )?;
    if samples.all_layers {
        (*decodeInput).allLayers = AVIF_TRUE;
    }
    for itemSample in samples.samples {
        let sample =
            avifArrayPush((&raw mut (*decodeInput).samples).cast()).cast::<avifDecodeSample>();
        if sample.is_null() {
            return Err(AVIF_RESULT_OUT_OF_MEMORY);
        }
        (*sample).itemID = item.id;
        (*sample).offset = itemSample.offset as u64;
        (*sample).size = itemSample.size;
        (*sample).spatialID = itemSample.spatial_id;
        (*sample).sync = itemSample.is_sync.into();
    }
    Ok(())
}
unsafe fn avifDecoderDataCreate() -> *mut avifDecoderData {
    let data = avifAlloc(size_of::<avifDecoderData>()).cast::<avifDecoderData>();
    if data.is_null() {
        return ptr::null_mut();
    }
    data.write(avifDecoderData {
        meta: Meta::default(),
        tracks: Vec::new(),
        tiles: mem::zeroed(),
        tileInfos: mem::zeroed(),
        source: AVIF_DECODER_SOURCE_AUTO,
        codec: ptr::null_mut(),
        codecAlpha: ptr::null_mut(),
        majorBrand: [0; 4],
        hasCompatibleTmap: false,
        diag: ptr::null_mut(),
        sourceTrack: None,
        cicpSet: AVIF_FALSE,
        sampleTransformNumInputImageItems: 0,
        sampleTransformInputImageItems: [AVIF_ITEM_COLOR; 3],
        sampleTransformExpression: Vec::new(),
        sampleTransformDepth: 0,
    });
    if avifArrayCreate(
        ptr::from_mut(&mut (*data).tiles).cast(),
        size_of::<avifTile>() as u32,
        8,
    ) == 0
    {
        avifDecoderDataDestroy(data);
        return ptr::null_mut();
    }
    data
}
unsafe extern "C" fn avifDecoderDataResetCodec(data: *mut avifDecoderData) {
    let mut i: u32 = 0;
    while i < (*data).tiles.count {
        let tile: *mut avifTile = (*data).tiles.tile.offset(i as isize);
        if !(*tile).image.is_null() {
            avifImageFreePlanes((*tile).image, AVIF_PLANES_ALL);
        }
        if !(*tile).codec.is_null() {
            if (*tile).codec != (*data).codec && (*tile).codec != (*data).codecAlpha {
                avifCodecDestroy((*tile).codec as *mut avifCodec);
            }
            (*tile).codec = core::ptr::null_mut();
        }
        i = i.wrapping_add(1);
    }
    let mut c: i32 = 0;
    while c < AVIF_ITEM_CATEGORY_COUNT as i32 {
        (*data).tileInfos[c as usize].decodedTileCount = 0;
        c += 1;
    }
    if !(*data).codec.is_null() {
        avifCodecDestroy((*data).codec);
        (*data).codec = core::ptr::null_mut();
    }
    if !(*data).codecAlpha.is_null() {
        avifCodecDestroy((*data).codecAlpha);
        (*data).codecAlpha = core::ptr::null_mut();
    }
}
unsafe extern "C" fn avifDecoderDataCreateTile(
    data: *mut avifDecoderData,
    codecType: avifCodecType,
    width: u32,
    height: u32,
    operatingPoint: u8,
) -> *mut avifTile {
    let tile: *mut avifTile =
        avifArrayPush(&mut (*data).tiles as *mut avifTileArray as *mut core::ffi::c_void)
            as *mut avifTile;
    if tile.is_null() {
        return core::ptr::null_mut();
    }
    (*tile).codecType = codecType;
    (*tile).image = avifImageCreateEmpty();
    if !(*tile).image.is_null() {
        (*tile).input = avifCodecDecodeInputCreate();
        if !(*tile).input.is_null() {
            (*tile).width = width;
            (*tile).height = height;
            (*tile).operatingPoint = operatingPoint;
            return tile;
        }
    }
    if !(*tile).input.is_null() {
        avifCodecDecodeInputDestroy((*tile).input);
    }
    if !(*tile).image.is_null() {
        avifImageDestroy((*tile).image);
    }
    avifArrayPop(&mut (*data).tiles as *mut avifTileArray as *mut core::ffi::c_void);
    core::ptr::null_mut()
}
unsafe extern "C" fn avifDecoderDataClearTiles(data: *mut avifDecoderData) {
    let mut i: u32 = 0;
    while i < (*data).tiles.count {
        let tile: *mut avifTile = (*data).tiles.tile.offset(i as isize);
        if !(*tile).input.is_null() {
            avifCodecDecodeInputDestroy((*tile).input);
            (*tile).input = core::ptr::null_mut();
        }
        if !(*tile).codec.is_null() {
            if (*tile).codec != (*data).codec && (*tile).codec != (*data).codecAlpha {
                avifCodecDestroy((*tile).codec as *mut avifCodec);
            }
            (*tile).codec = core::ptr::null_mut();
        }
        if !(*tile).image.is_null() {
            avifImageDestroy((*tile).image);
            (*tile).image = core::ptr::null_mut();
        }
        i = i.wrapping_add(1);
    }
    (*data).tiles.count = 0;
    let mut c: i32 = 0;
    while c < AVIF_ITEM_CATEGORY_COUNT as i32 {
        (*data).tileInfos[c as usize].tileCount = 0;
        (*data).tileInfos[c as usize].decodedTileCount = 0;
        c += 1;
    }
    if !(*data).codec.is_null() {
        avifCodecDestroy((*data).codec);
        (*data).codec = core::ptr::null_mut();
    }
    if !(*data).codecAlpha.is_null() {
        avifCodecDestroy((*data).codecAlpha);
        (*data).codecAlpha = core::ptr::null_mut();
    }
}
unsafe fn avifDecoderDataDestroy(data: *mut avifDecoderData) {
    avifDecoderDataClearTiles(data);
    avifArrayDestroy(ptr::from_mut(&mut (*data).tiles).cast());
    data.drop_in_place();
    avifFree(data.cast());
}
unsafe fn avifDecoderItemValidateProperties(
    meta: &Meta,
    item: usize,
    diag: *mut avifDiagnostics,
    strictFlags: avifStrictFlags,
) -> Result<(), avifResult> {
    let isPixiRequired = strictFlags & AVIF_STRICT_PIXI_REQUIRED != 0;
    meta.check_configuration(item, isPixiRequired, &mut diagnostics(diag))?;
    let Item { id, properties, .. } = &meta.items[item];
    let Some(clap) = properties
        .clean_aperture()
        .filter(|_| strictFlags & AVIF_STRICT_CLAP_VALID != 0)
    else {
        return Ok(());
    };
    let Some(ispe) = properties.spatial_extents() else {
        diagnostics(diag).report(format_args!(
            "[Strict] Item ID {id} is missing an ispe property, so its clap property cannot be \
             validated"
        ));
        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
    };
    let mut cropRect: avifCropRect = mem::zeroed();
    if avifCropRectFromCleanApertureBox(&mut cropRect, clap, ispe.width, ispe.height, diag) == 0 {
        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
    }
    Ok(())
}
/// Reads `partialByteCount` bytes of an item from `offset`, or all if this is zero or too
/// much. If the whole item was read before, the result has all bytes from `offset`. It stays
/// valid as long as the item and the memory of a persistent `io`, but another call may write
/// the same values to it again.
unsafe fn avifDecoderItemRead(
    meta: &mut Meta,
    item: usize,
    io: *mut avifIO,
    offset: usize,
    partialByteCount: usize,
    diag: *mut avifDiagnostics,
) -> Result<avifROData, avifResult> {
    let Meta {
        items, item_data, ..
    } = meta;
    let item = &mut items[item];
    let id = item.id;
    // Does not keep a reference to the diagnostics while `io` reads.
    let fail = |result: avifResult, message: core::fmt::Arguments| {
        diagnostics(diag).report(message);
        Err(result)
    };
    let sizeHint = (*io).sizeHint;

    if let Some(data) = item.data.bytes().filter(|_| !item.is_data_partial) {
        if offset >= data.size {
            return fail(
                AVIF_RESULT_TRUNCATED_DATA,
                format_args!("Item ID {id} read has overflowing offset"),
            );
        }
        return Ok(avifROData {
            data: data.data.add(offset),
            size: data.size - offset,
        });
    }
    if item.extents.is_empty() {
        return fail(
            AVIF_RESULT_TRUNCATED_DATA,
            format_args!("Item ID {id} has zero extents"),
        );
    }
    if item.is_in_item_data && item_data.is_empty() {
        return fail(
            AVIF_RESULT_NO_CONTENT,
            format_args!("Item ID {id} is stored in an idat, but no associated idat box was found"),
        );
    }
    if sizeHint > 0 && item.size as u64 > sizeHint {
        return fail(
            AVIF_RESULT_TRUNCATED_DATA,
            format_args!(
                "Item ID {id} reported size failed size hint sanity check. Truncated data?"
            ),
        );
    }
    if offset >= item.size {
        return fail(
            AVIF_RESULT_TRUNCATED_DATA,
            format_args!("Item ID {id} read has overflowing offset"),
        );
    }
    let readSize = match partialByteCount {
        0 => item.size - offset,
        count => count.min(item.size - offset),
    };
    let totalSize = offset + readSize;

    // The AV1 decoder can still use bytes of an earlier sample, so an owned buffer stays, even
    // if the caller has changed to a reader with persistent memory.
    let isOwned = matches!(item.data, ItemData::Owned(_));
    let isBorrowed =
        !isOwned && item.extents.len() == 1 && (item.is_in_item_data || (*io).persistent != 0);
    if !isBorrowed && !isOwned {
        item.data = ItemData::Owned(vec_with_capacity(item.size)?);
    }
    item.is_data_partial = true;
    if let ItemData::Owned(bytes) = &mut item.data {
        // Samples can have pointers to the bytes, so they have to stay where they are. The
        // capacity is sufficient for the whole item.
        bytes.clear();
    }
    let mut remaining = totalSize;
    for extent in &item.extents {
        let size = extent.size.min(remaining);
        let mut data = avifROData {
            data: ptr::null(),
            size: 0,
        };
        if item.is_in_item_data {
            let Some(bytes) = usize::try_from(extent.offset)
                .ok()
                .and_then(|offset| item_data.get(offset..))
            else {
                return fail(
                    AVIF_RESULT_BMFF_PARSE_FAILED,
                    format_args!("Item ID {id} has impossible extent offset in idat buffer"),
                );
            };
            if extent.size > bytes.len() {
                return fail(
                    AVIF_RESULT_BMFF_PARSE_FAILED,
                    format_args!("Item ID {id} has impossible extent size in idat buffer"),
                );
            }
            data.data = bytes.as_ptr();
        } else {
            if sizeHint > 0 && extent.offset > sizeHint {
                return fail(
                    AVIF_RESULT_BMFF_PARSE_FAILED,
                    format_args!(
                        "Item ID {id} extent offset failed size hint sanity check. Truncated data?"
                    ),
                );
            }
            let read = (*io).read.expect("non-null function pointer");
            let result = read(io, 0, extent.offset, size, &mut data);
            if result != AVIF_RESULT_OK {
                return Err(result);
            }
            if size != data.size {
                return fail(
                    AVIF_RESULT_TRUNCATED_DATA,
                    format_args!(
                        "Item ID {id} tried to read {size} bytes, but only received {} bytes",
                        data.size
                    ),
                );
            }
        }
        data.size = size;
        match &mut item.data {
            ItemData::Owned(bytes) => bytes.extend_from_slice(data.as_slice()),
            borrowed => *borrowed = ItemData::Borrowed(data),
        }
        remaining -= size;
        if remaining == 0 {
            break;
        }
    }
    let Some(data) = item.data.bytes().filter(|_| remaining == 0) else {
        return fail(
            AVIF_RESULT_TRUNCATED_DATA,
            format_args!("Item ID {id} has {remaining} unexpected trailing bytes"),
        );
    };
    item.is_data_partial = item.size != totalSize;
    Ok(avifROData {
        data: data.data.add(offset),
        size: readSize,
    })
}
unsafe fn avifDecoderAdoptGridTileCodecTypeIfNeeded(
    meta: &mut Meta,
    item: usize,
    grid: &avifImageGrid,
    diag: *mut avifDiagnostics,
) -> Result<(), avifResult> {
    if let Some(cellCount) = grid.cell_count() {
        let cells = meta.grid_cells(item, cellCount)?;
        meta.adopt_cell_configuration(item, &cells, &mut diagnostics(diag))?;
    }
    Ok(())
}
/// Creates the tile of a coded image. The decoder must not use `item` in another way.
unsafe fn avifDecoderGenerateImageTile(
    decoder: *mut avifDecoder,
    item: &mut Item,
    itemCategory: avifItemCategory,
) -> Result<(), avifResult> {
    let tile = avifDecoderDataCreateTile(
        (*decoder).data,
        item.codec_type(),
        item.width,
        item.height,
        item.operating_point(),
    );
    if tile.is_null() {
        return Err(AVIF_RESULT_OUT_OF_MEMORY);
    }
    avifCodecDecodeInputFillFromDecoderItem(
        (*tile).input,
        item,
        (*decoder).allowProgressive,
        (*decoder).imageCountLimit,
        (*(*decoder).io).sizeHint,
        &raw mut (*decoder).diag,
    )?;
    (*(*tile).input).itemCategory = itemCategory;
    Ok(())
}
unsafe extern "C" fn avifDecoderDataAllocateImagePlanes(
    data: *const avifDecoderData,
    info: *const avifTileInfo,
    dstImage: *mut avifImage,
    cicpSet: *mut avifBool,
) -> avifResult {
    let tile: *const avifTile = (*data).tiles.tile.offset((*info).firstTileIndex as isize);
    let mut dstWidth: u32 = 0;
    let mut dstHeight: u32 = 0;
    if (*info).grid.rows > 0 && (*info).grid.columns > 0 {
        let grid: *const avifImageGrid = &(*info).grid;
        if ((*(*tile).image).width as u64).wrapping_mul((*grid).columns as u64)
            < (*grid).outputWidth as u64
            || ((*(*tile).image).height as u64).wrapping_mul((*grid).rows as u64)
                < (*grid).outputHeight as u64
        {
            avifDiagnosticsPrintf(
                (*data).diag,
                c"Grid image tiles do not completely cover the image (HEIF (ISO/IEC 23008-12:2017), Section 6.6.2.3.1)".as_ptr(),
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if ((*(*tile).image).width as u64).wrapping_mul((*grid).columns.wrapping_sub(1) as u64)
            >= (*grid).outputWidth as u64
            || ((*(*tile).image).height as u64).wrapping_mul((*grid).rows.wrapping_sub(1) as u64)
                >= (*grid).outputHeight as u64
        {
            avifDiagnosticsPrintf(
                (*data).diag,
                c"Grid image tiles in the rightmost column and bottommost row do not overlap the reconstructed image grid canvas. See MIAF (ISO/IEC 23000-22:2019), Section 7.3.11.4.2, Figure 2".as_ptr(),
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if avifAreGridDimensionsValid(
            (*(*tile).image).yuvFormat,
            (*grid).outputWidth,
            (*grid).outputHeight,
            (*(*tile).image).width,
            (*(*tile).image).height,
            (*data).diag,
        ) == 0
        {
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        dstWidth = (*grid).outputWidth;
        dstHeight = (*grid).outputHeight;
    } else {
        dstWidth = (*tile).width;
        dstHeight = (*tile).height;
    }
    let alpha: avifBool = avifIsAlpha((*(*tile).input).itemCategory);
    if alpha != 0 {
        if (*(*tile).image).yuvFormat != AVIF_PIXEL_FORMAT_NONE {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
    }
    let dstDepth: u32 = (*(*tile).image).depth;
    let dimsOrDepthIsDifferent: avifBool = ((*dstImage).width != dstWidth
        || (*dstImage).height != dstHeight
        || (*dstImage).depth != dstDepth) as i32;
    let yuvFormatIsDifferent: avifBool =
        (alpha == 0 && (*dstImage).yuvFormat != (*(*tile).image).yuvFormat) as i32;
    if dimsOrDepthIsDifferent != 0 || yuvFormatIsDifferent != 0 {
        if alpha != 0 {
            avifDiagnosticsPrintf(
                (*data).diag,
                c"Alpha plane dimensions do not match color plane dimensions".as_ptr(),
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if dimsOrDepthIsDifferent != 0 {
            avifImageFreePlanes(dstImage, AVIF_PLANES_ALL);
            (*dstImage).width = dstWidth;
            (*dstImage).height = dstHeight;
            (*dstImage).depth = dstDepth;
        }
        if yuvFormatIsDifferent != 0 {
            avifImageFreePlanes(dstImage, AVIF_PLANES_YUV);
            (*dstImage).yuvFormat = (*(*tile).image).yuvFormat;
        }
        if *cicpSet == 0 {
            *cicpSet = AVIF_TRUE;
            (*dstImage).colorPrimaries = (*(*tile).image).colorPrimaries;
            (*dstImage).transferCharacteristics = (*(*tile).image).transferCharacteristics;
            (*dstImage).matrixCoefficients = (*(*tile).image).matrixCoefficients;
        }
    }
    if avifImageAllocatePlanes(
        dstImage,
        (if alpha != 0 {
            AVIF_PLANES_A as i32
        } else {
            AVIF_PLANES_YUV as i32
        }) as avifPlanesFlags,
    ) as u32
        != AVIF_RESULT_OK
    {
        avifDiagnosticsPrintf((*data).diag, c"Image allocation failure".as_ptr());
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifDecoderDataCopyTileToImage(
    data: *mut avifDecoderData,
    info: *const avifTileInfo,
    dstImage: *mut avifImage,
    tile: *const avifTile,
    tileIndex: u32,
) -> avifResult {
    let firstTile: *const avifTile = (*data).tiles.tile.offset((*info).firstTileIndex as isize);
    if tile != firstTile {
        if (*(*tile).image).width != (*(*firstTile).image).width
            || (*(*tile).image).height != (*(*firstTile).image).height
            || (*(*tile).image).depth != (*(*firstTile).image).depth
            || (*(*tile).image).yuvFormat != (*(*firstTile).image).yuvFormat
            || (*(*tile).image).yuvRange != (*(*firstTile).image).yuvRange
            || (*(*tile).image).colorPrimaries != (*(*firstTile).image).colorPrimaries
            || (*(*tile).image).transferCharacteristics
                != (*(*firstTile).image).transferCharacteristics
            || (*(*tile).image).matrixCoefficients != (*(*firstTile).image).matrixCoefficients
        {
            avifDiagnosticsPrintf(
                (*data).diag,
                c"Grid image contains mismatched tiles".as_ptr(),
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
    }
    let mut dstView: avifImage = avifImage {
        width: 0,
        height: 0,
        depth: 0,
        yuvFormat: AVIF_PIXEL_FORMAT_NONE,
        yuvRange: AVIF_RANGE_LIMITED,
        yuvChromaSamplePosition: AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN,
        yuvPlanes: [core::ptr::null_mut(); 3],
        yuvRowBytes: [0; 3],
        imageOwnsYUVPlanes: 0,
        alphaPlane: core::ptr::null_mut(),
        alphaRowBytes: 0,
        imageOwnsAlphaPlane: 0,
        alphaPremultiplied: 0,
        icc: avifRWData {
            data: core::ptr::null_mut(),
            size: 0,
        },
        colorPrimaries: 0,
        transferCharacteristics: 0,
        matrixCoefficients: 0,
        clli: avifContentLightLevelInformationBox {
            maxCLL: 0,
            maxPALL: 0,
        },
        transformFlags: 0,
        pasp: avifPixelAspectRatioBox {
            hSpacing: 0,
            vSpacing: 0,
        },
        clap: avifCleanApertureBox {
            widthN: 0,
            widthD: 0,
            heightN: 0,
            heightD: 0,
            horizOffN: 0,
            horizOffD: 0,
            vertOffN: 0,
            vertOffD: 0,
        },
        irot: avifImageRotation { angle: 0 },
        imir: avifImageMirror { axis: 0 },
        exif: avifRWData {
            data: core::ptr::null_mut(),
            size: 0,
        },
        xmp: avifRWData {
            data: core::ptr::null_mut(),
            size: 0,
        },
        properties: core::ptr::null_mut(),
        numProperties: 0,
        gainMap: core::ptr::null_mut(),
    };
    avifImageSetDefaults(&mut dstView);
    let srcViewRect: avifCropRect = avifCropRect {
        x: 0,
        y: 0,
        width: (*dstImage).width,
        height: (*dstImage).height,
    };
    if avifImageSetViewRect(&mut dstView, dstImage, &srcViewRect) != AVIF_RESULT_OK {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if avifIsAlpha((*(*tile).input).itemCategory) != 0 {
        avifImageFreePlanes(&mut dstView, AVIF_PLANES_YUV);
        dstView.yuvFormat = AVIF_PIXEL_FORMAT_NONE;
    } else {
        avifImageFreePlanes(&mut dstView, AVIF_PLANES_A);
    }
    let mut srcTileView: avifImage = avifImage {
        width: 0,
        height: 0,
        depth: 0,
        yuvFormat: AVIF_PIXEL_FORMAT_NONE,
        yuvRange: AVIF_RANGE_LIMITED,
        yuvChromaSamplePosition: AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN,
        yuvPlanes: [core::ptr::null_mut(); 3],
        yuvRowBytes: [0; 3],
        imageOwnsYUVPlanes: 0,
        alphaPlane: core::ptr::null_mut(),
        alphaRowBytes: 0,
        imageOwnsAlphaPlane: 0,
        alphaPremultiplied: 0,
        icc: avifRWData {
            data: core::ptr::null_mut(),
            size: 0,
        },
        colorPrimaries: 0,
        transferCharacteristics: 0,
        matrixCoefficients: 0,
        clli: avifContentLightLevelInformationBox {
            maxCLL: 0,
            maxPALL: 0,
        },
        transformFlags: 0,
        pasp: avifPixelAspectRatioBox {
            hSpacing: 0,
            vSpacing: 0,
        },
        clap: avifCleanApertureBox {
            widthN: 0,
            widthD: 0,
            heightN: 0,
            heightD: 0,
            horizOffN: 0,
            horizOffD: 0,
            vertOffN: 0,
            vertOffD: 0,
        },
        irot: avifImageRotation { angle: 0 },
        imir: avifImageMirror { axis: 0 },
        exif: avifRWData {
            data: core::ptr::null_mut(),
            size: 0,
        },
        xmp: avifRWData {
            data: core::ptr::null_mut(),
            size: 0,
        },
        properties: core::ptr::null_mut(),
        numProperties: 0,
        gainMap: core::ptr::null_mut(),
    };
    avifImageSetDefaults(&mut srcTileView);
    let mut dstTileView: avifImage = avifImage {
        width: 0,
        height: 0,
        depth: 0,
        yuvFormat: AVIF_PIXEL_FORMAT_NONE,
        yuvRange: AVIF_RANGE_LIMITED,
        yuvChromaSamplePosition: AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN,
        yuvPlanes: [core::ptr::null_mut(); 3],
        yuvRowBytes: [0; 3],
        imageOwnsYUVPlanes: 0,
        alphaPlane: core::ptr::null_mut(),
        alphaRowBytes: 0,
        imageOwnsAlphaPlane: 0,
        alphaPremultiplied: 0,
        icc: avifRWData {
            data: core::ptr::null_mut(),
            size: 0,
        },
        colorPrimaries: 0,
        transferCharacteristics: 0,
        matrixCoefficients: 0,
        clli: avifContentLightLevelInformationBox {
            maxCLL: 0,
            maxPALL: 0,
        },
        transformFlags: 0,
        pasp: avifPixelAspectRatioBox {
            hSpacing: 0,
            vSpacing: 0,
        },
        clap: avifCleanApertureBox {
            widthN: 0,
            widthD: 0,
            heightN: 0,
            heightD: 0,
            horizOffN: 0,
            horizOffD: 0,
            vertOffN: 0,
            vertOffD: 0,
        },
        irot: avifImageRotation { angle: 0 },
        imir: avifImageMirror { axis: 0 },
        exif: avifRWData {
            data: core::ptr::null_mut(),
            size: 0,
        },
        xmp: avifRWData {
            data: core::ptr::null_mut(),
            size: 0,
        },
        properties: core::ptr::null_mut(),
        numProperties: 0,
        gainMap: core::ptr::null_mut(),
    };
    avifImageSetDefaults(&mut dstTileView);
    let mut dstTileViewRect: avifCropRect = avifCropRect {
        x: 0,
        y: 0,
        width: (*(*firstTile).image).width,
        height: (*(*firstTile).image).height,
    };
    if (*info).grid.rows > 0 && (*info).grid.columns > 0 {
        let rowIndex: u32 = tileIndex.wrapping_div((*info).grid.columns);
        let colIndex: u32 = tileIndex.wrapping_rem((*info).grid.columns);
        dstTileViewRect.x = (*(*firstTile).image).width.wrapping_mul(colIndex);
        dstTileViewRect.y = (*(*firstTile).image).height.wrapping_mul(rowIndex);
        if dstTileViewRect.x.wrapping_add(dstTileViewRect.width) > (*info).grid.outputWidth {
            dstTileViewRect.width = (*info).grid.outputWidth.wrapping_sub(dstTileViewRect.x);
        }
        if dstTileViewRect.y.wrapping_add(dstTileViewRect.height) > (*info).grid.outputHeight {
            dstTileViewRect.height = (*info).grid.outputHeight.wrapping_sub(dstTileViewRect.y);
        }
    }
    let srcTileViewRect: avifCropRect = avifCropRect {
        x: 0,
        y: 0,
        width: dstTileViewRect.width,
        height: dstTileViewRect.height,
    };
    if avifImageSetViewRect(&mut dstTileView, &dstView, &dstTileViewRect) != AVIF_RESULT_OK {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if avifImageSetViewRect(&mut srcTileView, (*tile).image, &srcTileViewRect) != AVIF_RESULT_OK {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    avifImageCopySamples(
        &mut dstTileView,
        &srcTileView,
        (if avifIsAlpha((*(*tile).input).itemCategory) != 0 {
            AVIF_PLANES_A as i32
        } else {
            AVIF_PLANES_YUV as i32
        }) as avifPlanesFlags,
    );
    AVIF_RESULT_OK
}
/// Reads the Exif and XMP metadata for an image, or for any image if `colorId` is zero.
unsafe fn avifDecoderFindMetadata(
    decoder: *mut avifDecoder,
    meta: &mut Meta,
    image: *mut avifImage,
    colorId: u32,
) -> Result<(), avifResult> {
    let ignoreExif = (*decoder).ignoreExif != 0;
    let ignoreXMP = (*decoder).ignoreXMP != 0;
    let diag = &raw mut (*decoder).diag;
    for index in 0..meta.items.len() {
        let item = &meta.items[index];
        let isExif = &item.item_type == b"Exif" && !ignoreExif;
        let isXMP = item.is_xmp && !ignoreXMP;
        if !(isExif || isXMP)
            || item.size == 0
            || item.has_unsupported_essential_property
            || colorId > 0 && !item.references.contains(b"cdsc", colorId)
        {
            continue;
        }
        let contents = avifDecoderItemRead(meta, index, (*decoder).io, 0, 0, diag)?;
        if isExif {
            let Some((offset, payload)) = contents.as_slice().split_first_chunk() else {
                diagnostics(diag).report("Exif header: Failed to read 4 bytes, truncated data?");
                return Err(AVIF_RESULT_INVALID_EXIF_PAYLOAD);
            };
            if tiff_header_offset(payload) != Ok(u32::from_be_bytes(*offset) as usize) {
                return Err(AVIF_RESULT_INVALID_EXIF_PAYLOAD);
            }
            check(avifRWDataSet(
                &mut (*image).exif,
                payload.as_ptr(),
                payload.len(),
            ))?;
        } else {
            check(avifImageSetMetadataXMP(image, contents.data, contents.size))?;
        }
    }
    Ok(())
}
unsafe fn avifParseToneMappedImageBox(
    gainMap: *mut avifGainMap,
    content: &[u8],
    diag: *mut avifDiagnostics,
) -> avifResult {
    let metadata = match boxes::tone_mapped_image(content, &mut diagnostics(diag)) {
        Ok(metadata) => metadata,
        Err(result) => return result,
    };
    let channels = metadata.channels;
    (*gainMap).useBaseColorSpace = metadata.use_base_color_space.into();
    (*gainMap).baseHdrHeadroom = metadata.base_hdr_headroom;
    (*gainMap).alternateHdrHeadroom = metadata.alternate_hdr_headroom;
    (*gainMap).gainMapMin = channels.map(|channel| channel.min);
    (*gainMap).gainMapMax = channels.map(|channel| channel.max);
    (*gainMap).gainMapGamma = channels.map(|channel| channel.gamma);
    (*gainMap).baseOffset = channels.map(|channel| channel.base_offset);
    (*gainMap).alternateOffset = channels.map(|channel| channel.alternate_offset);
    if avifGainMapValidateMetadata(gainMap, diag) != AVIF_RESULT_OK {
        return AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
    }
    AVIF_RESULT_OK
}
/// Reads which images a `sato` item transforms, and their alpha images. They get categories
/// of their own, unless they are the image itself.
unsafe fn avifDecoderFindSampleTransformInputs(
    decoder: *mut avifDecoder,
    meta: &mut Meta,
    sampleTransformItem: usize,
    mainItems: &mut [Option<usize>; AVIF_ITEM_CATEGORY_COUNT as usize],
    isAlphaItemInInput: bool,
) -> Result<(), avifResult> {
    const MAX_EXTRA_INPUTS: u32 =
        AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR;
    let data = (*decoder).data;
    let diag = (*data).diag;
    let &Item { id, ref inputs, .. } = &meta.items[sampleTransformItem];
    // Like in C, the count has 8 bits.
    let inputCount = inputs.len() as u8;
    (*data).sampleTransformNumInputImageItems = inputCount;
    if inputCount == 0 {
        diagnostics(diag).report(format_args!("Box[sato] item {id} has no input image items"));
        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
    }
    if inputCount > 32 {
        diagnostics(diag).report(format_args!(
            "Box[sato] too many input items, format allows up to 32, got {inputCount}"
        ));
        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
    }
    if u32::from(inputCount) > 1 + MAX_EXTRA_INPUTS {
        return Err(AVIF_RESULT_NOT_IMPLEMENTED);
    }
    let colorId = mainItems[AVIF_ITEM_COLOR as usize].map(|item| meta.items[item].id);
    let mut extraInputCount = 0;
    for input in 0..meta.items.len() {
        let inputId = meta.items[input].id;
        let inputs = &meta.items[sampleTransformItem].inputs;
        let Some(position) = inputs.iter().position(|id| *id == inputId) else {
            continue;
        };
        if !meta.items[input].is_usable_image() {
            diagnostics(diag).report(format_args!(
                "Box[sato] input item {inputId} is not a supported image type"
            ));
            return Err(AVIF_RESULT_DECODE_SAMPLE_TRANSFORM_FAILED);
        }
        let Some(inputCategory) = (*data).sampleTransformInputImageItems.get_mut(position) else {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        };
        if colorId == Some(inputId) {
            *inputCategory = AVIF_ITEM_COLOR;
            continue;
        }
        if mainItems.contains(&Some(input)) || extraInputCount >= MAX_EXTRA_INPUTS {
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        let category = AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR + extraInputCount;
        let alphaCategory = AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA + extraInputCount;
        extraInputCount += 1;
        *inputCategory = category;
        mainItems[category as usize] = Some(input);
        let grid = &mut (*data).tileInfos[category as usize].grid;
        avifDecoderItemReadAndParse(decoder, meta, input, true, grid)?;
        if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_ALPHA == 0 {
            continue;
        }
        let grid = *grid;
        let inputAlpha = meta.alpha_item(input, &grid)?;
        let (alpha, isInInput) = match (inputAlpha, mainItems[AVIF_ITEM_ALPHA as usize]) {
            (None, None) => continue,
            (Some(AlphaItem::InFile(alpha)), Some(_)) => (alpha, true),
            (Some(AlphaItem::Synthetic(alpha)), Some(_)) => (alpha, false),
            _ => return Err(AVIF_RESULT_NOT_IMPLEMENTED),
        };
        mainItems[alphaCategory as usize] = Some(alpha);
        if isInInput != isAlphaItemInInput
            || avifIsPremultiplied(meta, mainItems, category, alphaCategory)
                != avifIsPremultiplied(meta, mainItems, AVIF_ITEM_COLOR, AVIF_ITEM_ALPHA)
        {
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        let alphaGrid = &mut (*data).tileInfos[alphaCategory as usize].grid;
        if !isInInput {
            *alphaGrid = grid;
        }
        avifDecoderItemReadAndParse(decoder, meta, alpha, isInInput, alphaGrid)?;
    }
    Ok(())
}
/// Whether the color values of an image are multiplied with those of its alpha image.
fn avifIsPremultiplied(
    meta: &Meta,
    mainItems: &[Option<usize>; AVIF_ITEM_CATEGORY_COUNT as usize],
    color: avifItemCategory,
    alpha: avifItemCategory,
) -> bool {
    let [color, alpha] = [color, alpha].map(|category| mainItems[category as usize]);
    let (Some(color), Some(alpha)) = (color, alpha) else {
        return false;
    };
    let references = &meta.items[color].references;
    references.contains(b"prem", meta.items[alpha].id)
}
/// Where the properties of an image are. Another item can move them in memory.
#[derive(Clone, Copy)]
enum PropertiesOf {
    /// The sample table of a track
    Track(usize),
    Item(usize),
}
impl avifDecoderData {
    fn properties(&self, place: PropertiesOf) -> Result<&Properties, avifResult> {
        match place {
            PropertiesOf::Track(track) => self.tracks[track]
                .sample_table
                .as_ref()
                .and_then(SampleTable::codec)
                .map(|(_, properties)| properties)
                .ok_or(AVIF_RESULT_INTERNAL_ERROR),
            PropertiesOf::Item(item) => Ok(&self.meta.items[item].properties),
        }
    }
}
/// Reads the dimensions of a grid, and checks that the decoder knows the codec. `grid` has
/// the dimensions already if the grid is not in the file.
unsafe fn avifDecoderItemReadAndParse(
    decoder: *const avifDecoder,
    meta: &mut Meta,
    item: usize,
    isItemInInput: bool,
    grid: &mut avifImageGrid,
) -> Result<(), avifResult> {
    if !meta.items[item].is_grid() {
        return match meta.items[item].codec_type() {
            AVIF_CODEC_TYPE_UNKNOWN => Err(AVIF_RESULT_INTERNAL_ERROR),
            _ => Ok(()),
        };
    }
    if isItemInInput {
        let diag = (*(*decoder).data).diag;
        let contents = avifDecoderItemRead(meta, item, (*decoder).io, 0, 0, diag)?;
        *grid = boxes::image_grid(
            contents.as_slice(),
            (*decoder).imageSizeLimit,
            (*decoder).imageDimensionLimit,
            &mut diagnostics(diag),
        )?;
        if Some(meta.items[item].inputs.len()) != grid.cell_count().map(|count| count as usize) {
            return Err(AVIF_RESULT_INVALID_IMAGE_GRID);
        }
    } else if grid.cell_count().is_none() {
        return Err(AVIF_RESULT_INTERNAL_ERROR);
    }
    match meta.grid_codec_type(item) {
        AVIF_CODEC_TYPE_UNKNOWN => Err(AVIF_RESULT_INVALID_IMAGE_GRID),
        _ => Ok(()),
    }
}
unsafe extern "C" fn avifParse(decoder: *mut avifDecoder) -> avifResult {
    let mut readResult: avifResult = AVIF_RESULT_OK;
    let mut parseOffset: u64 = 0;
    let data: *mut avifDecoderData = (*decoder).data as *mut avifDecoderData;
    let mut ftypSeen: avifBool = AVIF_FALSE;
    let mut metaSeen: avifBool = AVIF_FALSE;
    let mut metaIsSizeZero: avifBool = AVIF_FALSE;
    let mut moovSeen: avifBool = AVIF_FALSE;
    let mut needsMeta: avifBool = AVIF_FALSE;
    let mut needsMoov: avifBool = AVIF_FALSE;
    let mut needsTmap: avifBool = AVIF_FALSE;
    let mut tmapSeen: avifBool = AVIF_FALSE;
    loop {
        let mut headerContents: avifROData = avifROData {
            data: core::ptr::null(),
            size: 0,
        };
        if (*(*decoder).io).sizeHint > 0 && parseOffset > (*(*decoder).io).sizeHint {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        readResult = (*(*decoder).io).read.expect("non-null function pointer")(
            (*decoder).io as *mut avifIO,
            0,
            parseOffset,
            32,
            &mut headerContents,
        );
        if readResult != AVIF_RESULT_OK {
            return readResult;
        }
        if headerContents.size == 0 {
            break;
        }
        let mut headerStream: avifROStream = avifROStream {
            raw: core::ptr::null_mut(),
            offset: 0,
            numUsedBitsInPartialByte: 0,
            diag: core::ptr::null_mut(),
            diagContext: core::ptr::null(),
        };
        let mut headerStream_roData: avifROData = avifROData {
            data: core::ptr::null(),
            size: 0,
        };
        headerStream_roData.data = headerContents.data;
        headerStream_roData.size = headerContents.size;
        avifROStreamStart(
            &mut headerStream,
            &mut headerStream_roData,
            &raw mut (*decoder).diag,
            c"File-level box header".as_ptr(),
        );
        let mut header: avifBoxHeader = avifBoxHeader {
            isSizeZeroBox: 0,
            size: 0,
            type_0: [0; 4],
            usertype: [0; 16],
        };
        if avifROStreamReadBoxHeaderPartial(&mut headerStream, &mut header, 1) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        parseOffset = parseOffset.wrapping_add(avifROStreamOffset(&headerStream) as u64);
        if !((*(*decoder).io).sizeHint == 0 || parseOffset <= (*(*decoder).io).sizeHint) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let mut boxOffset: u64 = 0;
        let mut boxContents: avifROData = avifROData {
            data: core::ptr::null(),
            size: 0,
        };
        let mut isFtyp: avifBool = AVIF_FALSE;
        let mut isMeta: avifBool = AVIF_FALSE;
        let mut isMoov: avifBool = AVIF_FALSE;
        let mut isNonSkippableVariableLengthBox: avifBool = AVIF_FALSE;
        if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"ftyp".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            isFtyp = AVIF_TRUE;
            isNonSkippableVariableLengthBox = AVIF_TRUE;
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"meta".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            isMeta = AVIF_TRUE;
            isNonSkippableVariableLengthBox = AVIF_TRUE;
            metaIsSizeZero = header.isSizeZeroBox;
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"moov".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            isMoov = AVIF_TRUE;
            isNonSkippableVariableLengthBox = AVIF_TRUE;
        }
        if isFtyp == 0
            && (isNonSkippableVariableLengthBox != 0
                || memcmp(
                    header.type_0.as_mut_ptr() as *const core::ffi::c_void,
                    c"free".as_ptr() as *const core::ffi::c_void,
                    4,
                ) == 0
                || memcmp(
                    header.type_0.as_mut_ptr() as *const core::ffi::c_void,
                    c"skip".as_ptr() as *const core::ffi::c_void,
                    4,
                ) == 0
                || memcmp(
                    header.type_0.as_mut_ptr() as *const core::ffi::c_void,
                    c"mdat".as_ptr() as *const core::ffi::c_void,
                    4,
                ) == 0)
        {
            if ftypSeen == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        }
        if isNonSkippableVariableLengthBox != 0 {
            boxOffset = parseOffset;
            let mut sizeToRead: usize = 0;
            if header.isSizeZeroBox != 0 {
                if (*(*decoder).io).sizeHint != 0
                    && (*(*decoder).io).sizeHint.wrapping_sub(parseOffset) < usize::MAX as u64
                {
                    sizeToRead = (*(*decoder).io).sizeHint.wrapping_sub(parseOffset) as usize;
                } else {
                    sizeToRead = usize::MAX;
                }
            } else {
                sizeToRead = header.size;
            }
            readResult = (*(*decoder).io).read.expect("non-null function pointer")(
                (*decoder).io as *mut avifIO,
                0,
                parseOffset,
                sizeToRead,
                &mut boxContents,
            );
            if readResult != AVIF_RESULT_OK {
                return readResult;
            }
            if header.isSizeZeroBox != 0 {
                header.size = boxContents.size;
            } else if boxContents.size != header.size {
                return AVIF_RESULT_TRUNCATED_DATA;
            }
        } else if header.isSizeZeroBox != 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        } else if header.size as u64 > u64::MAX.wrapping_sub(parseOffset) {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        parseOffset = parseOffset.wrapping_add(header.size as u64);
        if isFtyp != 0 {
            if ftypSeen != 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let file_type =
                match boxes::file_type(boxContents.as_slice(), &mut diagnostics((*data).diag)) {
                    Ok(file_type) => file_type,
                    Err(result) => return result,
                };
            if !file_type.is_compatible() {
                return AVIF_RESULT_INVALID_FTYP;
            }
            ftypSeen = AVIF_TRUE;
            (*data).majorBrand = file_type.major_brand;
            (*data).hasCompatibleTmap = file_type.compatible_brands.contains(b"tmap");
            needsMeta = file_type.has_brand(b"avif").into();
            needsMoov = file_type.has_brand(b"avis").into();
            needsTmap = file_type.has_brand(b"tmap").into();
            if needsTmap != 0 {
                needsMeta = AVIF_TRUE;
            }
        } else if isMeta != 0 {
            if metaSeen != 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let meta = &mut (*data).meta;
            let result__: avifResult = status(meta.parse(
                boxOffset,
                boxContents.as_slice(),
                &mut diagnostics((*data).diag),
            ));
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
            metaSeen = AVIF_TRUE;
            tmapSeen = meta.has_tone_mapped_image().into();
        } else if isMoov != 0 {
            if moovSeen != 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let result___0: avifResult = status(tracks::parse_movie(
                &mut (*data).tracks,
                boxOffset,
                boxContents.as_slice(),
                (*decoder).imageSizeLimit,
                (*decoder).imageDimensionLimit,
                &mut diagnostics((*data).diag),
            ));
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
            moovSeen = AVIF_TRUE;
            (*decoder).imageSequenceTrackPresent = AVIF_TRUE;
        }
        let sawEverythingNeeded: avifBool = (ftypSeen != 0
            && (needsMeta == 0 || metaSeen != 0)
            && (needsMoov == 0 || moovSeen != 0)
            && (needsTmap == 0 || tmapSeen != 0))
            as i32;
        if sawEverythingNeeded != 0 {
            return AVIF_RESULT_OK;
        }
    }
    if ftypSeen == 0 {
        return AVIF_RESULT_INVALID_FTYP;
    }
    if needsMeta != 0 && metaSeen == 0 || needsMoov != 0 && moovSeen == 0 {
        return AVIF_RESULT_TRUNCATED_DATA;
    }
    if needsTmap != 0 && tmapSeen == 0 {
        return (if metaIsSizeZero != 0 {
            AVIF_RESULT_TRUNCATED_DATA as i32
        } else {
            AVIF_RESULT_BMFF_PARSE_FAILED as i32
        }) as avifResult;
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifPeekCompatibleFileType"
)]
pub unsafe extern "C" fn avifPeekCompatibleFileType(input: *const avifROData) -> avifBool {
    boxes::is_compatible_file((*input).as_slice()).into()
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderCreate")]
pub unsafe extern "C" fn avifDecoderCreate() -> *mut avifDecoder {
    let decoder: *mut avifDecoder = avifAlloc(size_of::<avifDecoder>()) as *mut avifDecoder;
    if decoder.is_null() {
        return core::ptr::null_mut();
    }
    memset(
        decoder as *mut core::ffi::c_void,
        0,
        size_of::<avifDecoder>(),
    );
    (*decoder).maxThreads = 1;
    (*decoder).imageSizeLimit = AVIF_DEFAULT_IMAGE_SIZE_LIMIT as u32;
    (*decoder).imageDimensionLimit = AVIF_DEFAULT_IMAGE_DIMENSION_LIMIT as u32;
    (*decoder).imageCountLimit = AVIF_DEFAULT_IMAGE_COUNT_LIMIT as u32;
    (*decoder).strictFlags = AVIF_STRICT_ENABLED;
    (*decoder).imageContentToDecode = AVIF_IMAGE_CONTENT_DECODE_DEFAULT;
    decoder
}
unsafe extern "C" fn avifDecoderCleanup(decoder: *mut avifDecoder) {
    if !(*decoder).data.is_null() {
        avifDecoderDataDestroy((*decoder).data as *mut avifDecoderData);
        (*decoder).data = core::ptr::null_mut();
    }
    if !(*decoder).image.is_null() {
        avifImageDestroy((*decoder).image);
        (*decoder).image = core::ptr::null_mut();
    }
    avifDiagnosticsClearError(&raw mut (*decoder).diag);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderDestroy")]
pub unsafe extern "C" fn avifDecoderDestroy(decoder: *mut avifDecoder) {
    avifDecoderCleanup(decoder);
    avifIODestroy((*decoder).io);
    avifFree(decoder as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderSetSource")]
pub unsafe extern "C" fn avifDecoderSetSource(
    decoder: *mut avifDecoder,
    source: avifDecoderSource,
) -> avifResult {
    (*decoder).requestedSource = source;
    avifDecoderReset(decoder)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderSetIO")]
pub unsafe extern "C" fn avifDecoderSetIO(decoder: *mut avifDecoder, io: *mut avifIO) {
    avifIODestroy((*decoder).io);
    (*decoder).io = io;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDecoderSetIOMemory"
)]
pub unsafe extern "C" fn avifDecoderSetIOMemory(
    decoder: *mut avifDecoder,
    data: *const u8,
    size: usize,
) -> avifResult {
    let io: *mut avifIO = avifIOCreateMemoryReader(data, size);
    if io.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    avifDecoderSetIO(decoder, io);
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderSetIOFile")]
pub unsafe extern "C" fn avifDecoderSetIOFile(
    decoder: *mut avifDecoder,
    filename: *const core::ffi::c_char,
) -> avifResult {
    let io: *mut avifIO = avifIOCreateFileReader(filename);
    if io.is_null() {
        return AVIF_RESULT_IO_ERROR;
    }
    avifDecoderSetIO(decoder, io);
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifExtentMerge(dst: *mut avifExtent, src: *const avifExtent) -> avifResult {
    if (*dst).size == 0 {
        *dst = *src;
        return AVIF_RESULT_OK;
    }
    if (*src).size == 0 {
        return AVIF_RESULT_OK;
    }
    let minExtent1: u64 = (*dst).offset;
    let maxExtent1: u64 = (*dst).offset.wrapping_add((*dst).size as u64);
    let minExtent2: u64 = (*src).offset;
    let maxExtent2: u64 = (*src).offset.wrapping_add((*src).size as u64);
    (*dst).offset = if minExtent1 < minExtent2 {
        minExtent1
    } else {
        minExtent2
    };
    let extentLength: u64 = (if maxExtent1 > maxExtent2 {
        maxExtent1
    } else {
        maxExtent2
    })
    .wrapping_sub((*dst).offset);
    (*dst).size = extentLength as usize;
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDecoderNthImageMaxExtent"
)]
pub unsafe extern "C" fn avifDecoderNthImageMaxExtent(
    decoder: *const avifDecoder,
    frameIndex: u32,
    outExtent: *mut avifExtent,
) -> avifResult {
    if (*decoder).data.is_null() {
        return AVIF_RESULT_NO_CONTENT;
    }
    memset(
        outExtent as *mut core::ffi::c_void,
        0,
        size_of::<avifExtent>(),
    );
    let startFrameIndex: u32 = avifDecoderNearestKeyframe(decoder, frameIndex);
    let endFrameIndex: u32 = frameIndex;
    let mut currentFrameIndex: u32 = startFrameIndex;
    while currentFrameIndex <= endFrameIndex {
        let mut tileIndex: u32 = 0;
        while tileIndex < (*(*decoder).data).tiles.count {
            let tile: *mut avifTile = (*(*decoder).data).tiles.tile.offset(tileIndex as isize);
            if currentFrameIndex >= (*(*tile).input).samples.count {
                return AVIF_RESULT_NO_IMAGES_REMAINING;
            }
            let sample: *mut avifDecodeSample = (*(*tile).input)
                .samples
                .sample
                .offset(currentFrameIndex as isize);
            let mut sampleExtent: avifExtent = avifExtent { offset: 0, size: 0 };
            if (*sample).itemID != 0 {
                let meta = &mut (*(*decoder).data).meta;
                let item = match meta.find_or_create((*sample).itemID) {
                    Ok(item) => &meta.items[item],
                    Err(result) => return result,
                };
                match item.max_extent(&meta.item_data, (*sample).offset, (*sample).size) {
                    Ok(extent) => sampleExtent = extent,
                    Err(result) => return result,
                }
            } else {
                sampleExtent.offset = (*sample).offset;
                sampleExtent.size = (*sample).size;
            }
            if sampleExtent.size as u64 > u64::MAX.wrapping_sub(sampleExtent.offset) {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let extentMergeResult: avifResult = avifExtentMerge(outExtent, &sampleExtent);
            if extentMergeResult != AVIF_RESULT_OK {
                return extentMergeResult;
            }
            tileIndex = tileIndex.wrapping_add(1);
        }
        currentFrameIndex = currentFrameIndex.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
pub(crate) unsafe fn avifDecoderPrepareSample(
    decoder: *mut avifDecoder,
    sample: *mut avifDecodeSample,
    partialByteCount: usize,
) -> avifResult {
    status(prepareSample(decoder, sample, partialByteCount))
}
/// Reads the data of a sample, or at least `partialByteCount` bytes if this is not zero.
unsafe fn prepareSample(
    decoder: *mut avifDecoder,
    sample: *mut avifDecodeSample,
    partialByteCount: usize,
) -> Result<(), avifResult> {
    if (*sample).data.size != 0 && (*sample).partialData == 0 {
        return Ok(());
    }
    let mut bytesToRead: usize = (*sample).size;
    if partialByteCount != 0 && bytesToRead > partialByteCount {
        bytesToRead = partialByteCount;
    }
    let io = (*decoder).io;
    if (*sample).itemID != 0 {
        let meta = &mut (*(*decoder).data).meta;
        let item = meta.find_or_create((*sample).itemID)?;
        let offset =
            usize::try_from((*sample).offset).map_err(|_| AVIF_RESULT_BMFF_PARSE_FAILED)?;
        let diag = &raw mut (*decoder).diag;
        (*sample).data = avifDecoderItemRead(meta, item, io, offset, bytesToRead, diag)?;
        (*sample).ownsData = AVIF_FALSE;
        (*sample).partialData = meta.items[item].is_data_partial.into();
        return Ok(());
    }

    if (*io).sizeHint > 0 && (*sample).offset > (*io).sizeHint {
        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
    }
    let mut contents = avifROData {
        data: ptr::null(),
        size: 0,
    };
    let read = (*io).read.expect("non-null function pointer");
    check(read(io, 0, (*sample).offset, bytesToRead, &mut contents))?;
    if contents.size != bytesToRead {
        return Err(AVIF_RESULT_TRUNCATED_DATA);
    }
    let isPersistent = (*io).persistent != 0;
    (*sample).ownsData = (!isPersistent).into();
    (*sample).partialData = (bytesToRead != (*sample).size).into();
    if isPersistent {
        (*sample).data = contents;
    } else {
        let data = (&raw mut (*sample).data).cast::<avifRWData>();
        check(avifRWDataSet(data, contents.data, contents.size))?;
    }
    Ok(())
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderParse")]
pub unsafe extern "C" fn avifDecoderParse(decoder: *mut avifDecoder) -> avifResult {
    avifDiagnosticsClearError(&raw mut (*decoder).diag);
    if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_COLOR_AND_ALPHA
        == AVIF_IMAGE_CONTENT_ALPHA
    {
        avifDiagnosticsPrintf(
            &raw mut (*decoder).diag,
            c"imageContentToDecode set to only alpha is not supported".as_ptr(),
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if (*decoder).io.is_null() || (*(*decoder).io).read.is_none() {
        return AVIF_RESULT_IO_NOT_SET;
    }
    avifDecoderCleanup(decoder);
    (*decoder).data = avifDecoderDataCreate() as *mut avifDecoderData;
    if (*decoder).data.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*(*decoder).data).diag = &raw mut (*decoder).diag;
    let result__: avifResult = avifParse(decoder);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let data = (*decoder).data;
    let result___0: avifResult = status((&mut (*data).meta).set_dimensions(
        (*decoder).imageSizeLimit,
        (*decoder).imageDimensionLimit,
        (*decoder).strictFlags & AVIF_STRICT_ALPHA_ISPE_REQUIRED != 0,
        &mut diagnostics((*data).diag),
    ));
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    avifDecoderReset(decoder)
}
unsafe extern "C" fn avifCodecCreateInternal(
    choice: avifCodecChoice,
    tile: *const avifTile,
    diag: *mut avifDiagnostics,
    codec: *mut *mut avifCodec,
) -> avifResult {
    let codecTypeFromChoice: avifCodecType =
        avifCodecTypeFromChoice(choice, AVIF_CODEC_FLAG_CAN_DECODE);
    if codecTypeFromChoice == AVIF_CODEC_TYPE_UNKNOWN {
        avifDiagnosticsPrintf(
            diag,
            c"Tile type is %s but there is no compatible codec available to decode it".as_ptr(),
            c"av1C".as_ptr(),
        );
        return AVIF_RESULT_NO_CODEC_AVAILABLE;
    } else if choice != AVIF_CODEC_CHOICE_AUTO && codecTypeFromChoice != (*tile).codecType {
        avifDiagnosticsPrintf(
            diag,
            c"Tile type is %s but incompatible %s codec was explicitly set as decoding implementation".as_ptr(),
            c"av1C".as_ptr(),
            avifCodecName(
                choice,
                AVIF_CODEC_FLAG_CAN_DECODE,
            ),
        );
        return AVIF_RESULT_DECODE_COLOR_FAILED;
    }
    let result__: avifResult = avifCodecCreate(choice, AVIF_CODEC_FLAG_CAN_DECODE, codec);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    if (*codec).is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (**codec).diag = diag;
    (**codec).operatingPoint = (*tile).operatingPoint;
    (**codec).allLayers = (*(*tile).input).allLayers;
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifTilesCanBeDecodedWithSameCodecInstance(
    data: *const avifDecoderData,
) -> avifBool {
    let mut numImageBuffers: i32 = 0;
    let mut numStolenImageBuffers: i32 = 0;
    let mut c: i32 = 0;
    while c < AVIF_ITEM_CATEGORY_COUNT as i32 {
        if (*data).tileInfos[c as usize].tileCount > 0 {
            numImageBuffers += 1;
        }
        if !(c >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32
            && c < AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
            && (*data).tileInfos[c as usize].tileCount > 0)
        {
            if (*data).tileInfos[c as usize].tileCount == 1 {
                numStolenImageBuffers += 1;
            }
        }
        c += 1;
    }
    if numStolenImageBuffers > 0 && numImageBuffers > 1 {
        return AVIF_FALSE;
    }
    let firstTileOperatingPoint: u8 = (*((*data).tiles.tile)).operatingPoint;
    let firstTileAllLayers: avifBool = (*(*((*data).tiles.tile)).input).allLayers;
    let mut i: u32 = 1;
    while i < (*data).tiles.count {
        let tile: *const avifTile = (*data).tiles.tile.offset(i as isize);
        if (*tile).operatingPoint != firstTileOperatingPoint
            || (*(*tile).input).allLayers != firstTileAllLayers
        {
            return AVIF_FALSE;
        }
        i = i.wrapping_add(1);
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifDecoderCreateCodecs(decoder: *mut avifDecoder) -> avifResult {
    let data: *mut avifDecoderData = (*decoder).data as *mut avifDecoderData;
    avifDecoderDataResetCodec(data);
    if (*data).source == AVIF_DECODER_SOURCE_TRACKS {
        let result__: avifResult = avifCodecCreateInternal(
            (*decoder).codecChoice,
            &*((*(*decoder).data).tiles.tile),
            &raw mut (*decoder).diag,
            &mut (*data).codec,
        );
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        let fresh1 = &mut (*((*data).tiles.tile)).codec;
        *fresh1 = (*data).codec as *mut avifCodec;
        if (*data).tiles.count > 1 {
            let result___0: avifResult = avifCodecCreateInternal(
                (*decoder).codecChoice,
                (*(*decoder).data).tiles.tile.add(1),
                &raw mut (*decoder).diag,
                &mut (*data).codecAlpha,
            );
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
            let fresh2 = &mut (*(*data).tiles.tile.add(1)).codec;
            *fresh2 = (*data).codecAlpha as *mut avifCodec;
        }
    } else {
        let canUseSingleCodecInstance: avifBool = (((*data).tiles.count == 1
            || (*decoder).imageCount == 1 && avifTilesCanBeDecodedWithSameCodecInstance(data) != 0)
            && (*data).sampleTransformNumInputImageItems as i32 == 0)
            as i32;
        if canUseSingleCodecInstance != 0 {
            let result___1: avifResult = avifCodecCreateInternal(
                (*decoder).codecChoice,
                &*((*(*decoder).data).tiles.tile),
                &raw mut (*decoder).diag,
                &mut (*data).codec,
            );
            if result___1 != AVIF_RESULT_OK {
                return result___1;
            }
            let mut i: u32 = 0;
            while i < (*(*decoder).data).tiles.count {
                let fresh3 = &mut (*(*(*decoder).data).tiles.tile.offset(i as isize)).codec;
                *fresh3 = (*data).codec as *mut avifCodec;
                i = i.wrapping_add(1);
            }
        } else {
            let mut i_0: u32 = 0;
            while i_0 < (*(*decoder).data).tiles.count {
                let tile: *mut avifTile = (*(*decoder).data).tiles.tile.offset(i_0 as isize);
                let result___2: avifResult = avifCodecCreateInternal(
                    (*decoder).codecChoice,
                    tile,
                    &raw mut (*decoder).diag,
                    &mut (*tile).codec,
                );
                if result___2 != AVIF_RESULT_OK {
                    return result___2;
                }
                i_0 = i_0.wrapping_add(1);
            }
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifReadColorNclxProperty(
    properties: *const Properties,
    colorPrimaries: *mut avifColorPrimaries,
    transferCharacteristics: *mut avifTransferCharacteristics,
    matrixCoefficients: *mut avifMatrixCoefficients,
    yuvRange: *mut avifRange,
    cicpSet: *mut avifBool,
) -> avifResult {
    let mut nclxProperties = (*properties)
        .colour_information()
        .filter_map(|colr| match colr {
            ColourInformation::Nclx(nclx) => Some(nclx),
            _ => None,
        });
    if let Some(nclx) = nclxProperties.next() {
        if !cicpSet.is_null() {
            *cicpSet = AVIF_TRUE;
        }
        *colorPrimaries = nclx.primaries;
        *transferCharacteristics = nclx.transfer;
        *matrixCoefficients = nclx.matrix;
        *yuvRange = nclx.range;
    }
    if nclxProperties.next().is_some() {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifReadColorProperties(
    io: *mut avifIO,
    properties: *const Properties,
    icc: *mut avifRWData,
    colorPrimaries: *mut avifColorPrimaries,
    transferCharacteristics: *mut avifTransferCharacteristics,
    matrixCoefficients: *mut avifMatrixCoefficients,
    yuvRange: *mut avifRange,
    cicpSet: *mut avifBool,
) -> avifResult {
    let mut hasProfile = false;
    for colr in (*properties).colour_information() {
        let &ColourInformation::Profile { offset, size } = colr else {
            continue;
        };
        if hasProfile {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if !icc.is_null() {
            let mut iccRead: avifROData = avifROData {
                data: core::ptr::null(),
                size: 0,
            };
            let result__: avifResult = (*io).read.expect("non-null function pointer")(
                io as *mut avifIO,
                0,
                offset,
                size,
                &mut iccRead,
            );
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
            let result___0: avifResult = avifRWDataSet(icc, iccRead.data, iccRead.size);
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
        }
        hasProfile = true;
    }
    avifReadColorNclxProperty(
        properties,
        colorPrimaries,
        transferCharacteristics,
        matrixCoefficients,
        yuvRange,
        cicpSet,
    )
}
/// Finds the gain map of the image, and stores its metadata.
unsafe fn avifDecoderFindGainMapItem(
    decoder: *const avifDecoder,
    meta: &mut Meta,
    colorItem: usize,
) -> Result<Option<usize>, avifResult> {
    let data = (*decoder).data;
    let diag = (*data).diag;
    let Item {
        id: colorId,
        width,
        height,
        ..
    } = meta.items[colorItem];
    let Some((toneMappedItem, gainMapId)) =
        meta.tone_mapped_item(colorId, &mut diagnostics(diag))?
    else {
        return Ok(None);
    };
    if !meta.is_preferred_alternative(meta.items[toneMappedItem].id, colorId) {
        return Ok(None);
    }
    let contents = avifDecoderItemRead(meta, toneMappedItem, (*decoder).io, 0, 0, diag)?;
    let mut gainMap = GainMap(mem::zeroed());
    avifGainMapSetDefaults(&mut gainMap.0);
    match avifParseToneMappedImageBox(&mut gainMap.0, contents.as_slice(), diag) {
        AVIF_RESULT_NOT_IMPLEMENTED => return Ok(None),
        result => check(result)?,
    }

    let gainMapItem = meta.find_or_create(gainMapId)?;
    if !meta.items[gainMapItem].is_usable_image() {
        return Err(AVIF_RESULT_NOT_IMPLEMENTED);
    }
    let grid = &mut (*data).tileInfos[AVIF_ITEM_GAIN_MAP as usize].grid;
    match avifDecoderItemReadAndParse(decoder, meta, gainMapItem, true, grid) {
        Err(AVIF_RESULT_NOT_IMPLEMENTED) => return Ok(None),
        result => result?,
    }

    let properties = &meta.items[toneMappedItem].properties;
    let GainMap(metadata) = &mut gainMap;
    check(avifReadColorProperties(
        (*decoder).io,
        properties,
        if (*decoder).ignoreICC != 0 {
            ptr::null_mut()
        } else {
            &mut metadata.altICC
        },
        &mut metadata.altColorPrimaries,
        &mut metadata.altTransferCharacteristics,
        &mut metadata.altMatrixCoefficients,
        &mut metadata.altYUVRange,
        ptr::null_mut(),
    ))?;
    if let Some(clli) = properties.content_light_level() {
        metadata.altCLLI = *clli;
    }
    if let Some(pixi) = properties.pixel_information() {
        metadata.altPlaneCount = pixi.plane_count.into();
        metadata.altDepth = pixi.depth.into();
    }
    let Some(ispe) = properties.spatial_extents() else {
        diagnostics(diag).report("Box[tmap] missing mandatory ispe property");
        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
    };
    if (ispe.width, ispe.height) != (width, height) {
        diagnostics(diag).report("Box[tmap] ispe property width/height does not match base image");
        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
    }
    if properties.pixel_aspect_ratio().is_some()
        || properties.clean_aperture().is_some()
        || properties.rotation().is_some()
        || properties.mirror().is_some()
    {
        diagnostics(diag).report(
            "Box[tmap] 'pasp', 'clap', 'irot' and 'imir' properties must be associated with base \
             and gain map items instead of 'tmap'",
        );
        return Err(AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE);
    }

    let mut colorPrimaries = AVIF_COLOR_PRIMARIES_UNSPECIFIED;
    let mut transferCharacteristics = AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED;
    let mut matrixCoefficients = AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED;
    let mut yuvRange = AVIF_RANGE_FULL;
    let mut cicpSet = AVIF_FALSE;
    check(avifReadColorNclxProperty(
        &meta.items[gainMapItem].properties,
        &mut colorPrimaries,
        &mut transferCharacteristics,
        &mut matrixCoefficients,
        &mut yuvRange,
        &mut cicpSet,
    ))?;

    let image = (*decoder).image;
    (*image).gainMap = avifGainMapCreate();
    if (*image).gainMap.is_null() {
        return Err(AVIF_RESULT_OUT_OF_MEMORY);
    }
    if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_GAIN_MAP != 0 {
        let gainMapImage = avifImageCreateEmpty();
        if gainMapImage.is_null() {
            return Err(AVIF_RESULT_OUT_OF_MEMORY);
        }
        if cicpSet != 0 {
            (*gainMapImage).colorPrimaries = colorPrimaries;
            (*gainMapImage).transferCharacteristics = transferCharacteristics;
            (*gainMapImage).matrixCoefficients = matrixCoefficients;
            (*gainMapImage).yuvRange = yuvRange;
        }
        gainMap.0.image = gainMapImage;
    }
    // The image gets the ICC profile too.
    ptr::copy_nonoverlapping(&raw const gainMap.0, (*image).gainMap, 1);
    mem::forget(gainMap);
    Ok(Some(gainMapItem))
}
/// Gain map metadata that owns its ICC profile.
struct GainMap(avifGainMap);
impl Drop for GainMap {
    fn drop(&mut self) {
        // SAFETY: the profile belongs to the metadata.
        unsafe { avifRWDataFree(&mut self.0.altICC) };
    }
}
/// The value of a transform property if the flag for it is set.
fn transform<T>(image: &avifImage, flag: avifTransformFlags, value: T) -> Option<T> {
    (image.transformFlags & flag != 0).then_some(value)
}
unsafe fn avifDecoderCheckAlphaProperties(
    decoder: *mut avifDecoder,
    alphaProperties: *const Properties,
) -> avifResult {
    let image = &*(*decoder).image;
    let properties = &*alphaProperties;
    let clap = properties.clean_aperture();
    let irot = properties.rotation();
    let imir = properties.mirror();
    if clap.is_none() && irot.is_none() && imir.is_none() {
        return AVIF_RESULT_OK;
    }
    let message = if clap != transform(image, AVIF_TRANSFORM_CLAP, &image.clap) {
        c"Clean aperture property mismatch between alpha auxiliary image item and color item"
    } else if irot != transform(image, AVIF_TRANSFORM_IROT, &image.irot) {
        c"Rotation property mismatch between alpha auxiliary image item and color item"
    } else if imir != transform(image, AVIF_TRANSFORM_IMIR, &image.imir) {
        c"Mirroring property mismatch between alpha auxiliary image item and color item"
    } else {
        return AVIF_RESULT_OK;
    };
    avifDiagnosticsPrintf(&raw mut (*decoder).diag, message.as_ptr());
    AVIF_RESULT_NOT_IMPLEMENTED
}
unsafe fn avifDecoderCheckGainMapProperties(
    decoder: *mut avifDecoder,
    gainMapProperties: *const Properties,
) -> avifResult {
    let image = &*(*decoder).image;
    let properties = &*gainMapProperties;
    let message = if properties.pixel_aspect_ratio()
        != transform(image, AVIF_TRANSFORM_PASP, &image.pasp)
    {
        c"Pixel aspect ratio property mismatch between input items of tone-mapping derived image item"
    } else if properties.clean_aperture() != transform(image, AVIF_TRANSFORM_CLAP, &image.clap) {
        c"Clean aperture property mismatch between input items of tone-mapping derived image item"
    } else if properties.rotation() != transform(image, AVIF_TRANSFORM_IROT, &image.irot) {
        c"Rotation property mismatch between input items of tone-mapping derived image item"
    } else if properties.mirror() != transform(image, AVIF_TRANSFORM_IMIR, &image.imir) {
        c"Mirroring property mismatch between input items of tone-mapping derived image item"
    } else {
        return AVIF_RESULT_OK;
    };
    avifDiagnosticsPrintf(&raw mut (*decoder).diag, message.as_ptr());
    AVIF_RESULT_DECODE_GAIN_MAP_FAILED
}
unsafe fn avifDecoderGenerateImageTiles(
    decoder: *mut avifDecoder,
    meta: &mut Meta,
    item: usize,
    info: *mut avifTileInfo,
    itemCategory: avifItemCategory,
) -> Result<(), avifResult> {
    let previousTileCount: u32 = (*(*decoder).data).tiles.count;
    if let Some(cellCount) = (*info).grid.cell_count() {
        let mut isProgressive = true;
        for cell in meta.grid_cells(item, cellCount)? {
            let cell = &mut meta.items[cell];
            if cell.codec_type() == AVIF_CODEC_TYPE_UNKNOWN {
                return Err(AVIF_RESULT_INVALID_IMAGE_GRID);
            }
            avifDecoderGenerateImageTile(decoder, cell, itemCategory)?;
            isProgressive &= cell.is_progressive;
        }
        if itemCategory == AVIF_ITEM_COLOR && isProgressive {
            meta.items[item].is_progressive = true;
        }
    } else {
        let item = &mut meta.items[item];
        if item.size == 0 {
            return Err(AVIF_RESULT_MISSING_IMAGE_ITEM);
        }
        if item.codec_type() == AVIF_CODEC_TYPE_UNKNOWN {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        avifDecoderGenerateImageTile(decoder, item, itemCategory)?;
    }
    (*info).tileCount = (*(*decoder).data).tiles.count - previousTileCount;
    Ok(())
}
unsafe fn avifReadCodecConfigProperty(
    image: *mut avifImage,
    properties: *const Properties,
) -> avifResult {
    let Some(config) = (*properties).codec_configuration() else {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    };
    (*image).depth = items::depth(config);
    (*image).yuvFormat = if config.monochrome != 0 {
        AVIF_PIXEL_FORMAT_YUV400
    } else if config.chromaSubsamplingX != 0 && config.chromaSubsamplingY != 0 {
        AVIF_PIXEL_FORMAT_YUV420
    } else if config.chromaSubsamplingX != 0 {
        AVIF_PIXEL_FORMAT_YUV422
    } else {
        AVIF_PIXEL_FORMAT_YUV444
    };
    (*image).yuvChromaSamplePosition = config.chromaSamplePosition.into();
    AVIF_RESULT_OK
}
unsafe fn avifImagePushOpaqueProperties(
    image: *mut avifImage,
    properties: *const Properties,
) -> avifResult {
    for property in (*properties).opaque() {
        let result__: avifResult = avifImagePushProperty(
            image,
            property.box_type.as_ptr(),
            property.user_type.as_ptr(),
            property.content.as_ptr(),
            property.content.len(),
        );
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderReset")]
pub unsafe extern "C" fn avifDecoderReset(decoder: *mut avifDecoder) -> avifResult {
    status(avifDecoderResetImage(decoder))
}
/// Where the properties of the images are.
struct ImageProperties {
    color: PropertiesOf,
    alpha: Option<PropertiesOf>,
    gainMap: Option<PropertiesOf>,
}
unsafe fn avifDecoderResetImage(decoder: *mut avifDecoder) -> Result<(), avifResult> {
    let diag = &raw mut (*decoder).diag;
    avifDiagnosticsClearError(diag);
    let data = (*decoder).data;
    if data.is_null() {
        return Ok(());
    }
    for info in &mut (*data).tileInfos {
        info.grid = mem::zeroed();
    }
    avifDecoderDataClearTiles(data);
    (*data).sampleTransformNumInputImageItems = 0;
    (*data).sampleTransformExpression = Vec::new();
    (*data).sampleTransformDepth = 0;
    if !(*decoder).image.is_null() {
        avifImageDestroy((*decoder).image);
    }
    (*decoder).image = avifImageCreateEmpty();
    let image = (*decoder).image;
    if image.is_null() {
        return Err(AVIF_RESULT_OUT_OF_MEMORY);
    }
    (*decoder).progressiveState = AVIF_PROGRESSIVE_STATE_UNAVAILABLE;
    (*data).cicpSet = AVIF_FALSE;
    (*decoder).ioStats = mem::zeroed();
    if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_COLOR_AND_ALPHA
        == AVIF_IMAGE_CONTENT_ALPHA
    {
        diagnostics(diag).report("imageContentToDecode set to only alpha is not supported");
        return Err(AVIF_RESULT_NOT_IMPLEMENTED);
    }
    (*data).sourceTrack = None;
    (*data).source = match ((*decoder).requestedSource, &(*data).majorBrand) {
        (AVIF_DECODER_SOURCE_AUTO, b"avis") => AVIF_DECODER_SOURCE_TRACKS,
        (AVIF_DECODER_SOURCE_AUTO, b"avif") => AVIF_DECODER_SOURCE_PRIMARY_ITEM,
        (AVIF_DECODER_SOURCE_AUTO, _) if (*data).tracks.is_empty() => {
            AVIF_DECODER_SOURCE_PRIMARY_ITEM
        }
        (AVIF_DECODER_SOURCE_AUTO, _) => AVIF_DECODER_SOURCE_TRACKS,
        (source, _) => source,
    };
    let properties = if (*data).source == AVIF_DECODER_SOURCE_TRACKS {
        avifDecoderResetFromTracks(decoder)?
    } else {
        avifDecoderResetFromItems(decoder)?
    };

    let mut firstTileIndex: u32 = 0;
    for info in &mut (*data).tileInfos {
        info.firstTileIndex = firstTileIndex;
        firstTileIndex += info.tileCount;
    }
    for tileIndex in 0..(*data).tiles.count as usize {
        let input = (*(*data).tiles.tile.add(tileIndex)).input;
        for sampleIndex in 0..(*input).samples.count as usize {
            let size = (*(*input).samples.sample.add(sampleIndex)).size;
            if size == 0 {
                return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
            }
            let total = match (*input).itemCategory {
                AVIF_ITEM_COLOR => &mut (*decoder).ioStats.colorOBUSize,
                AVIF_ITEM_ALPHA => &mut (*decoder).ioStats.alphaOBUSize,
                _ => continue,
            };
            *total = total.wrapping_add(size);
        }
    }

    let colorProperties = (&*data).properties(properties.color)?;
    check(avifReadColorProperties(
        (*decoder).io,
        colorProperties,
        if (*decoder).ignoreICC != 0 {
            ptr::null_mut()
        } else {
            &mut (*image).icc
        },
        &mut (*image).colorPrimaries,
        &mut (*image).transferCharacteristics,
        &mut (*image).matrixCoefficients,
        &mut (*image).yuvRange,
        &raw mut (*data).cicpSet,
    ))?;
    if let Some(clli) = colorProperties.content_light_level() {
        (*image).clli = *clli;
    }
    if let Some(pasp) = colorProperties.pixel_aspect_ratio() {
        (*image).transformFlags |= AVIF_TRANSFORM_PASP;
        (*image).pasp = *pasp;
    }
    if let Some(clap) = colorProperties.clean_aperture() {
        (*image).transformFlags |= AVIF_TRANSFORM_CLAP;
        (*image).clap = *clap;
    }
    if let Some(irot) = colorProperties.rotation() {
        (*image).transformFlags |= AVIF_TRANSFORM_IROT;
        (*image).irot = *irot;
    }
    if let Some(imir) = colorProperties.mirror() {
        (*image).transformFlags |= AVIF_TRANSFORM_IMIR;
        (*image).imir = *imir;
    }
    if let Some(alpha) = properties.alpha {
        check(avifDecoderCheckAlphaProperties(
            decoder,
            (&*data).properties(alpha)?,
        ))?;
    }
    if let Some(gainMap) = properties.gainMap {
        check(avifDecoderCheckGainMapProperties(
            decoder,
            (&*data).properties(gainMap)?,
        ))?;
    }

    if (*data).cicpSet == 0 && (*data).tiles.count > 0 {
        avifDecoderReadSequenceHeader(decoder)?;
    }

    // Reading a sample may have changed the items, but not their properties.
    let colorProperties = (&*data).properties(properties.color)?;
    check(avifReadCodecConfigProperty(image, colorProperties))?;
    if !(&(*data).sampleTransformExpression).is_empty() {
        if (*data).sampleTransformDepth == 0 {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        (*image).depth = (*data).sampleTransformDepth;
    }
    check(avifImagePushOpaqueProperties(image, colorProperties))?;
    if let Some(gainMap) = properties.gainMap {
        check(avifImagePushOpaqueProperties(
            (*(*image).gainMap).image,
            (&*data).properties(gainMap)?,
        ))?;
    }
    Ok(())
}
/// Takes the color signaling of the image from the sequence header of the first tile. The
/// header is somewhere at the start of the first sample.
unsafe fn avifDecoderReadSequenceHeader(decoder: *mut avifDecoder) -> Result<(), avifResult> {
    const CHUNK_SIZE: usize = 64;
    const MAX_SIZE: usize = 4096;

    let data = (*decoder).data;
    let image = (*decoder).image;
    let tile = (*data).tiles.tile;
    let samples = &raw const (*(*tile).input).samples;
    if (*samples).count == 0 {
        return Ok(());
    }
    let sample = (*samples).sample;
    let mut size = 0;
    loop {
        size = (*sample).size.min(size + CHUNK_SIZE);
        check(avifDecoderPrepareSample(decoder, sample, size))?;
        if let Some(header) = parse_sequence_header((*sample).data.as_slice(), (*tile).codecType) {
            (*data).cicpSet = AVIF_TRUE;
            (*image).colorPrimaries = header.colorPrimaries;
            (*image).transferCharacteristics = header.transferCharacteristics;
            (*image).matrixCoefficients = header.matrixCoefficients;
            (*image).yuvRange = header.range;
            return Ok(());
        }
        if size == (*sample).size || size >= MAX_SIZE {
            return Ok(());
        }
    }
}
unsafe fn avifDecoderResetFromTracks(
    decoder: *mut avifDecoder,
) -> Result<ImageProperties, avifResult> {
    let data = (*decoder).data;
    let image = (*decoder).image;
    let diag = (*data).diag;
    let isColorTrack = |track: &Track| {
        track
            .usable_sample_table()
            .is_some_and(|table| table.codec().is_some())
            && !track.references.contains_kind(b"auxl")
    };
    let Some(colorIndex) = (&(*data).tracks).iter().position(isColorTrack) else {
        diagnostics(diag).report("Failed to find AV1 color track");
        return Err(AVIF_RESULT_NO_CONTENT);
    };
    let colorMeta = &mut (&mut (*data).tracks)[colorIndex].meta;
    avifDecoderFindMetadata(decoder, colorMeta, image, 0)?;

    // Nothing changes the tracks from here on.
    let tracks = &(*data).tracks;
    let colorTrack = &tracks[colorIndex];
    let (Some(colorTable), Some((colorCodecType, _))) = (
        &colorTrack.sample_table,
        colorTrack
            .sample_table
            .as_ref()
            .and_then(SampleTable::codec),
    ) else {
        return Err(AVIF_RESULT_INTERNAL_ERROR);
    };
    let alphaTrack = tracks.iter().enumerate().find_map(|(index, track)| {
        let table = track.usable_sample_table()?;
        let (codecType, properties) = table.codec()?;
        let mayBeAlpha = properties
            .auxiliary_type()
            .is_none_or(|value| value.is_alpha);
        (mayBeAlpha && track.references.contains(b"auxl", colorTrack.id))
            .then_some((index, track, table, codecType))
    });

    let createTile = |track: &Track, table: &SampleTable, codecType, category| {
        let tile = avifDecoderDataCreateTile(data, codecType, track.width, track.height, 0);
        if tile.is_null() {
            return Err(AVIF_RESULT_OUT_OF_MEMORY);
        }
        check(avifCodecDecodeInputFillFromSampleTable(
            (*tile).input,
            table,
            (*decoder).imageCountLimit,
            (*(*decoder).io).sizeHint,
            diag,
        ))?;
        (*(*tile).input).itemCategory = category;
        (*data).tileInfos[category as usize].tileCount = 1;
        Ok((*(*tile).input).samples.count)
    };
    let mut colorSampleCount = None;
    if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_COLOR != 0 {
        let count = createTile(colorTrack, colorTable, colorCodecType, AVIF_ITEM_COLOR)?;
        colorSampleCount = Some(count);
    }
    if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_ALPHA != 0 {
        if let Some((_, track, table, codecType)) = alphaTrack {
            createTile(track, table, codecType, AVIF_ITEM_ALPHA)?;
        }
    }

    (*data).sourceTrack = Some(colorIndex);
    (*decoder).imageIndex = -1;
    let imageCount = match colorSampleCount {
        Some(count) => count,
        None => colorTable.sample_count(&mut diagnostics(diag))?,
    };
    (*decoder).imageCount = i32::try_from(imageCount).map_err(|_| {
        diagnostics(diag).report("Total number of samples exceeds INT_MAX");
        AVIF_RESULT_BMFF_PARSE_FAILED
    })?;
    (*decoder).timescale = colorTrack.media_timescale.into();
    (*decoder).durationInTimescales = colorTrack.media_duration;
    (*decoder).duration = match colorTrack.media_timescale {
        0 => 0.0,
        timescale => colorTrack.media_duration as f64 / f64::from(timescale),
    };
    (*decoder).repetitionCount = colorTrack.repetition_count;
    (*decoder).imageTiming = mem::zeroed();
    (*image).width = colorTrack.width;
    (*image).height = colorTrack.height;
    (*decoder).alphaPresent = alphaTrack.is_some().into();
    (*image).alphaPremultiplied = alphaTrack
        .is_some_and(|(_, track, ..)| colorTrack.references.contains(b"prem", track.id))
        .into();
    Ok(ImageProperties {
        color: PropertiesOf::Track(colorIndex),
        alpha: alphaTrack.map(|(index, ..)| PropertiesOf::Track(index)),
        gainMap: None,
    })
}
unsafe fn avifDecoderResetFromItems(
    decoder: *mut avifDecoder,
) -> Result<ImageProperties, avifResult> {
    let data = (*decoder).data;
    let image = (*decoder).image;
    let diag = (*data).diag;
    let content = (*decoder).imageContentToDecode;
    // The functions below that also get the decoder do not use its metadata.
    let meta = &mut (*data).meta;
    let gridOf = |category: avifItemCategory| &raw mut (*data).tileInfos[category as usize].grid;

    if meta.primary_item_id == 0 {
        diagnostics(diag).report("Primary item not specified");
        return Err(AVIF_RESULT_MISSING_IMAGE_ITEM);
    }
    let Some(colorItem) = meta.color_item() else {
        diagnostics(diag).report("Primary item not found");
        return Err(AVIF_RESULT_MISSING_IMAGE_ITEM);
    };
    // The item of each category, for example a grid
    let mut mainItems = [None; AVIF_ITEM_CATEGORY_COUNT as usize];
    mainItems[AVIF_ITEM_COLOR as usize] = Some(colorItem);
    let colorGrid = &mut *gridOf(AVIF_ITEM_COLOR);
    avifDecoderItemReadAndParse(decoder, meta, colorItem, true, colorGrid)?;

    let alphaGrid = &mut *gridOf(AVIF_ITEM_ALPHA);
    let alphaItem = meta.alpha_item(colorItem, colorGrid)?;
    let isAlphaItemInInput = matches!(alphaItem, Some(AlphaItem::InFile(_)));
    let alphaItem = match alphaItem {
        None => None,
        Some(AlphaItem::InFile(item)) => Some(item),
        Some(AlphaItem::Synthetic(item)) => {
            *alphaGrid = *colorGrid;
            Some(item)
        }
    };
    mainItems[AVIF_ITEM_ALPHA as usize] = alphaItem;
    if let Some(item) = alphaItem {
        avifDecoderItemReadAndParse(decoder, meta, item, isAlphaItemInInput, alphaGrid)?;
    }

    // Without the brand, the file is not valid, but `avifParse` may not have seen all items.
    if (*data).hasCompatibleTmap {
        let gainMapItem = avifDecoderFindGainMapItem(decoder, meta, colorItem)?;
        if content & AVIF_IMAGE_CONTENT_GAIN_MAP != 0 {
            mainItems[AVIF_ITEM_GAIN_MAP as usize] = gainMapItem;
        }
    }
    let gainMapItem = mainItems[AVIF_ITEM_GAIN_MAP as usize];

    if content & AVIF_IMAGE_CONTENT_COLOR != 0
        && content & AVIF_IMAGE_CONTENT_SAMPLE_TRANSFORMS != 0
    {
        if let Some(item) = meta.sample_transform_item() {
            avifDecoderFindSampleTransformInputs(
                decoder,
                meta,
                item,
                &mut mainItems,
                isAlphaItemInInput,
            )?;
            let contents = avifDecoderItemRead(meta, item, (*decoder).io, 0, 0, diag)?;
            (*data).sampleTransformExpression = boxes::sample_transform(
                contents.as_slice(),
                (*data).sampleTransformNumInputImageItems.into(),
                &mut diagnostics(diag),
            )?;
            let depth = meta.check_sample_transform(item, &mut diagnostics(diag))?;
            (*data).sampleTransformDepth = depth.into();
        }
    }

    let colorId = meta.items[colorItem].id;
    avifDecoderFindMetadata(decoder, meta, image, colorId)?;

    // An image has the timing of a sequence with one second.
    (*decoder).imageIndex = -1;
    (*decoder).imageCount = 1;
    (*decoder).imageTiming.timescale = 1;
    (*decoder).imageTiming.pts = 0.0;
    (*decoder).imageTiming.ptsInTimescales = 0;
    (*decoder).imageTiming.duration = 1.0;
    (*decoder).imageTiming.durationInTimescales = 1;
    (*decoder).timescale = 1;
    (*decoder).duration = 1.0;
    (*decoder).durationInTimescales = 1;

    let Item { width, height, .. } = meta.items[colorItem];
    for (category, item) in (0..).zip(mainItems) {
        let Some(item) = item else {
            continue;
        };
        let isAlpha = avifIsAlpha(category) != 0;
        let mainItem = &mut meta.items[item];
        if isAlpha && (mainItem.width, mainItem.height) == (0, 0) {
            // `avifDecoderParse` has checked this.
            if (*decoder).strictFlags & AVIF_STRICT_ALPHA_ISPE_REQUIRED != 0 {
                return Err(AVIF_RESULT_INTERNAL_ERROR);
            }
            mainItem.width = width;
            mainItem.height = height;
        }
        let info = &raw mut (*data).tileInfos[category as usize];
        avifDecoderAdoptGridTileCodecTypeIfNeeded(meta, item, &(*info).grid, diag)?;
        // The items of the other categories are only there if the decoder needs them.
        if category == AVIF_ITEM_COLOR && content & AVIF_IMAGE_CONTENT_COLOR == 0
            || category == AVIF_ITEM_ALPHA && content & AVIF_IMAGE_CONTENT_ALPHA == 0
        {
            continue;
        }
        avifDecoderGenerateImageTiles(decoder, meta, item, info, category)?;
        let mut strictFlags = (*decoder).strictFlags;
        if isAlpha && !isAlphaItemInInput {
            // A grid that is not in the file has no property for the depth.
            strictFlags &= !AVIF_STRICT_PIXI_REQUIRED;
        }
        avifDecoderItemValidateProperties(meta, item, diag, strictFlags)?;
    }

    if meta.items[colorItem].is_progressive && (*data).tiles.count > 0 {
        (*decoder).progressiveState = AVIF_PROGRESSIVE_STATE_AVAILABLE;
        let sampleCount = (*(*(*data).tiles.tile).input).samples.count;
        if sampleCount > 1 {
            (*decoder).progressiveState = AVIF_PROGRESSIVE_STATE_ACTIVE;
            (*decoder).imageCount = sampleCount as i32;
        }
    }
    (*image).width = width;
    (*image).height = height;
    (*decoder).alphaPresent = alphaItem.is_some().into();
    (*image).alphaPremultiplied =
        avifIsPremultiplied(meta, &mainItems, AVIF_ITEM_COLOR, AVIF_ITEM_ALPHA).into();
    if let Some(item) = gainMapItem {
        let gainMap = (*image).gainMap;
        if gainMap.is_null() || (*gainMap).image.is_null() {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        let gainMapImage = (*gainMap).image;
        let item = &meta.items[item];
        (*gainMapImage).width = item.width;
        (*gainMapImage).height = item.height;
        check(avifReadCodecConfigProperty(gainMapImage, &item.properties))?;
    }
    Ok(ImageProperties {
        color: PropertiesOf::Item(colorItem),
        alpha: alphaItem.map(PropertiesOf::Item),
        gainMap: gainMapItem.map(PropertiesOf::Item),
    })
}
unsafe extern "C" fn avifDecoderPrepareTiles(
    decoder: *mut avifDecoder,
    nextImageIndex: u32,
    info: *const avifTileInfo,
) -> avifResult {
    let mut tileIndex: u32 = (*info).decodedTileCount;
    while tileIndex < (*info).tileCount {
        let tile: *mut avifTile = (*(*decoder).data)
            .tiles
            .tile
            .offset((*info).firstTileIndex.wrapping_add(tileIndex) as isize);
        if nextImageIndex >= (*(*tile).input).samples.count {
            return AVIF_RESULT_NO_IMAGES_REMAINING;
        }
        let sample: *mut avifDecodeSample = (*(*tile).input)
            .samples
            .sample
            .offset(nextImageIndex as isize);
        let prepareResult: avifResult = avifDecoderPrepareSample(decoder, sample, 0);
        if prepareResult != AVIF_RESULT_OK {
            return prepareResult;
        }
        tileIndex = tileIndex.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageLimitedToFullAlpha(image: *mut avifImage) -> avifResult {
    if (*image).imageOwnsAlphaPlane != 0 {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let alphaPlane: *const u8 = (*image).alphaPlane;
    let alphaRowBytes: u32 = (*image).alphaRowBytes;
    (*image).alphaPlane = core::ptr::null_mut();
    (*image).alphaRowBytes = 0;
    let allocationResult: avifResult = avifImageAllocatePlanes(image, AVIF_PLANES_A);
    if allocationResult != AVIF_RESULT_OK {
        return allocationResult;
    }
    if (*image).depth > 8 {
        let mut j: u32 = 0;
        while j < (*image).height {
            let srcRow: *const u8 =
                alphaPlane.add((j as usize).wrapping_mul(alphaRowBytes as usize));
            let dstRow: *mut u8 = (*image)
                .alphaPlane
                .add((j as usize).wrapping_mul((*image).alphaRowBytes as usize));
            let mut i: u32 = 0;
            while i < (*image).width {
                let srcAlpha: i32 =
                    *(srcRow.offset(i.wrapping_mul(2) as isize) as *const u16) as i32;
                let dstAlpha: i32 = avifLimitedToFullY((*image).depth, srcAlpha);
                *(dstRow.offset(i.wrapping_mul(2) as isize) as *mut u16) = dstAlpha as u16;
                i = i.wrapping_add(1);
            }
            j = j.wrapping_add(1);
        }
    } else {
        let mut j_0: u32 = 0;
        while j_0 < (*image).height {
            let srcRow_0: *const u8 =
                alphaPlane.add((j_0 as usize).wrapping_mul(alphaRowBytes as usize));
            let dstRow_0: *mut u8 = (*image)
                .alphaPlane
                .add((j_0 as usize).wrapping_mul((*image).alphaRowBytes as usize));
            let mut i_0: u32 = 0;
            while i_0 < (*image).width {
                let srcAlpha_0: i32 = *srcRow_0.offset(i_0 as isize) as i32;
                let dstAlpha_0: i32 = avifLimitedToFullY((*image).depth, srcAlpha_0);
                *dstRow_0.offset(i_0 as isize) = dstAlpha_0 as u8;
                i_0 = i_0.wrapping_add(1);
            }
            j_0 = j_0.wrapping_add(1);
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifGetErrorForItemCategory(itemCategory: avifItemCategory) -> avifResult {
    if itemCategory == AVIF_ITEM_GAIN_MAP {
        return AVIF_RESULT_DECODE_GAIN_MAP_FAILED;
    }
    if itemCategory >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR
        && itemCategory
            <= (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                - 1) as u32
    {
        return AVIF_RESULT_DECODE_SAMPLE_TRANSFORM_FAILED;
    }
    (if avifIsAlpha(itemCategory) != 0 {
        AVIF_RESULT_DECODE_ALPHA_FAILED as i32
    } else {
        AVIF_RESULT_DECODE_COLOR_FAILED as i32
    }) as avifResult
}
unsafe extern "C" fn avifDecoderDecodeTiles(
    decoder: *mut avifDecoder,
    nextImageIndex: u32,
    info: *mut avifTileInfo,
) -> avifResult {
    let oldDecodedTileCount: u32 = (*info).decodedTileCount;
    let mut tileIndex: u32 = oldDecodedTileCount;
    while tileIndex < (*info).tileCount {
        let tile: *mut avifTile = (*(*decoder).data)
            .tiles
            .tile
            .offset((*info).firstTileIndex.wrapping_add(tileIndex) as isize);
        let sample: *const avifDecodeSample = (*(*tile).input)
            .samples
            .sample
            .offset(nextImageIndex as isize);
        if (*sample).data.size < (*sample).size {
            if (*decoder).allowIncremental == 0 {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            return AVIF_RESULT_OK;
        }
        let mut isLimitedRangeAlpha: avifBool = AVIF_FALSE;
        (*(*tile).codec).maxThreads = (*decoder).maxThreads;
        (*(*tile).codec).imageSizeLimit = (*decoder).imageSizeLimit;
        (*(*tile).codec).imageDimensionLimit = (*decoder).imageDimensionLimit;
        if (*(*tile).codec)
            .getNextImage
            .expect("non-null function pointer")(
            (*tile).codec,
            sample,
            avifIsAlpha((*(*tile).input).itemCategory),
            &mut isLimitedRangeAlpha,
            (*tile).image,
        ) == 0
        {
            avifDiagnosticsPrintf(
                &raw mut (*decoder).diag,
                c"tile->codec->getNextImage() failed".as_ptr(),
            );
            return avifGetErrorForItemCategory((*(*tile).input).itemCategory);
        }
        if avifIsAlpha((*(*tile).input).itemCategory) != 0 && isLimitedRangeAlpha != 0 {
            let result: avifResult = avifImageLimitedToFullAlpha((*tile).image);
            if result != AVIF_RESULT_OK {
                avifDiagnosticsPrintf(
                    &raw mut (*decoder).diag,
                    c"avifImageLimitedToFullAlpha failed".as_ptr(),
                );
                return result;
            }
        }
        if (*tile).width != (*(*tile).image).width || (*tile).height != (*(*tile).image).height {
            if avifImageScaleWithLimit(
                (*tile).image,
                (*tile).width,
                (*tile).height,
                (*decoder).imageSizeLimit,
                (*decoder).imageDimensionLimit,
                &raw mut (*decoder).diag,
            ) != AVIF_RESULT_OK
            {
                return avifGetErrorForItemCategory((*(*tile).input).itemCategory);
            }
        }
        (*info).decodedTileCount = (*info).decodedTileCount.wrapping_add(1);
        let isGrid: avifBool = ((*info).grid.rows > 0 && (*info).grid.columns > 0) as i32;
        let mut stealPlanes: avifBool = (isGrid == 0) as i32;
        if (*(*decoder).data).hasSampleTransform() {
            stealPlanes = AVIF_FALSE;
        }
        if !((*(*tile).input).itemCategory >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR
            && (*(*tile).input).itemCategory
                <= (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                        - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                    - 1) as u32)
        {
            if stealPlanes == 0 {
                let mut dstImage: *mut avifImage = (*decoder).image;
                if (*(*tile).input).itemCategory == AVIF_ITEM_GAIN_MAP {
                    if !(!(*dstImage).gainMap.is_null()
                        && !((*(*dstImage).gainMap).image).is_null())
                    {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    dstImage = (*(*dstImage).gainMap).image as *mut avifImage;
                }
                if tileIndex == 0 {
                    let result__: avifResult = avifDecoderDataAllocateImagePlanes(
                        (*decoder).data,
                        info,
                        dstImage,
                        &mut (*(*decoder).data).cicpSet,
                    );
                    if result__ != AVIF_RESULT_OK {
                        return result__;
                    }
                }
                let result___0: avifResult = avifDecoderDataCopyTileToImage(
                    (*decoder).data as *mut avifDecoderData,
                    info,
                    dstImage,
                    tile,
                    tileIndex,
                );
                if result___0 != AVIF_RESULT_OK {
                    return result___0;
                }
            } else {
                if (*info).tileCount != 1 {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                if tileIndex != 0 {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                let src: *mut avifImage = (*tile).image;
                if (*(*tile).input).itemCategory == AVIF_ITEM_GAIN_MAP {
                    if !(!((*(*decoder).image).gainMap).is_null()
                        && !((*(*(*decoder).image).gainMap).image).is_null())
                    {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    (*(*(*(*decoder).image).gainMap).image).width = (*src).width;
                    (*(*(*(*decoder).image).gainMap).image).height = (*src).height;
                    (*(*(*(*decoder).image).gainMap).image).depth = (*src).depth;
                } else if (*(*decoder).image).width != (*src).width
                    || (*(*decoder).image).height != (*src).height
                    || (*(*decoder).image).depth != (*src).depth
                {
                    if avifIsAlpha((*(*tile).input).itemCategory) != 0 {
                        avifDiagnosticsPrintf(
                            &raw mut (*decoder).diag,
                            c"The color image item does not match the alpha image item in width, height, or bit depth".as_ptr(),
                        );
                        return AVIF_RESULT_DECODE_ALPHA_FAILED;
                    }
                    avifImageFreePlanes((*decoder).image, AVIF_PLANES_ALL);
                    (*(*decoder).image).width = (*src).width;
                    (*(*decoder).image).height = (*src).height;
                    (*(*decoder).image).depth = (*src).depth;
                }
                if avifIsAlpha((*(*tile).input).itemCategory) != 0 {
                    avifImageStealPlanes((*decoder).image, src, AVIF_PLANES_A);
                } else if (*(*tile).input).itemCategory == AVIF_ITEM_GAIN_MAP {
                    if !(!((*(*decoder).image).gainMap).is_null()
                        && !((*(*(*decoder).image).gainMap).image).is_null())
                    {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    avifImageStealPlanes(
                        (*(*(*decoder).image).gainMap).image as *mut avifImage,
                        src,
                        AVIF_PLANES_YUV,
                    );
                } else {
                    avifImageStealPlanes((*decoder).image, src, AVIF_PLANES_YUV);
                }
            }
        }
        tileIndex = tileIndex.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifDecoderDataFrameFullyDecoded(data: *const avifDecoderData) -> avifBool {
    let mut c: i32 = 0;
    while c < AVIF_ITEM_CATEGORY_COUNT as i32 {
        if (*data).tileInfos[c as usize].decodedTileCount != (*data).tileInfos[c as usize].tileCount
        {
            return AVIF_FALSE;
        }
        c += 1;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifDecoderApplySampleTransformForPlanesImpl(
    decoder: *const avifDecoder,
    planes: avifPlanesFlag,
    dstImage: *mut avifImage,
    reconstructedInputImages: *mut *mut avifImage,
) -> avifResult {
    if (*(*decoder).data).sampleTransformNumInputImageItems as i32 == 0 {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if (*(*decoder).data).sampleTransformNumInputImageItems as i32
        > 1 + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
            - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
    {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let mut inputImages: [*const avifImage; 3] = [core::ptr::null(); 3];
    let mut i: u32 = 0;
    while i < (*(*decoder).data).sampleTransformNumInputImageItems as u32 {
        let mut category: avifItemCategory =
            (*(*decoder).data).sampleTransformInputImageItems[i as usize];
        if category == AVIF_ITEM_COLOR {
            inputImages[i as usize] = (*decoder).image;
        } else {
            if !(category >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR
                && (category)
                    < (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32
                        + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                            - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32))
                        as u32)
            {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if planes == AVIF_PLANES_A {
                category = ::core::mem::transmute::<u32, avifItemCategory>(category.wrapping_add(
                    (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                        - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                        as u32,
                )) as avifItemCategory;
            }
            let info: *const avifTileInfo = (*(*decoder).data)
                .tileInfos
                .as_mut_ptr()
                .offset(category as isize);
            if info.is_null() {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            let firstTile: *const avifTile = (*(*decoder).data)
                .tiles
                .tile
                .offset((*info).firstTileIndex as isize);
            if !(!firstTile.is_null() && !(*firstTile).image.is_null()) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if (*info).tileCount == 1 {
                inputImages[i as usize] = (*firstTile).image;
            } else {
                let fresh0 = reconstructedInputImages.offset(i as isize);
                *fresh0 = avifImageCreateEmpty();
                if (*reconstructedInputImages.offset(i as isize)).is_null() {
                    return AVIF_RESULT_OUT_OF_MEMORY;
                }
                avifImageCopyNoAlloc(
                    *reconstructedInputImages.offset(i as isize),
                    (*firstTile).image,
                );
                (**reconstructedInputImages.offset(i as isize)).width = (*(*decoder).image).width;
                (**reconstructedInputImages.offset(i as isize)).height = (*(*decoder).image).height;
                let mut cicpSet: avifBool = AVIF_TRUE;
                let result__: avifResult = avifDecoderDataAllocateImagePlanes(
                    (*decoder).data,
                    info,
                    *reconstructedInputImages.offset(i as isize),
                    &mut cicpSet,
                ) as avifResult;
                if result__ != AVIF_RESULT_OK {
                    return result__;
                }
                let mut tileIndex: u32 = 0;
                while tileIndex < (*info).tileCount {
                    let tile: *const avifTile = firstTile.offset(tileIndex as isize);
                    let result___0: avifResult = avifDecoderDataCopyTileToImage(
                        (*decoder).data as *mut avifDecoderData,
                        info,
                        *reconstructedInputImages.offset(i as isize),
                        tile,
                        tileIndex,
                    ) as avifResult;
                    if result___0 != AVIF_RESULT_OK {
                        return result___0;
                    }
                    tileIndex = tileIndex.wrapping_add(1);
                }
                inputImages[i as usize] = *reconstructedInputImages.offset(i as isize);
            }
        }
        i = i.wrapping_add(1);
    }
    let tokens = &(*(*decoder).data).sampleTransformExpression;
    let numInputs = (*(*decoder).data).sampleTransformNumInputImageItems as usize;
    let mut inputs = [[None; 4]; 3];
    for (input, &image) in inputs[..numInputs].iter_mut().zip(&inputImages) {
        *input = (*image).input_planes(planes);
    }
    match sampletransform::apply(
        &(*dstImage).output_planes(planes),
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32,
        tokens,
        &inputs[..numInputs],
    ) {
        Ok(()) => AVIF_RESULT_OK,
        Err(error) => error,
    }
}
unsafe extern "C" fn avifDecoderApplySampleTransformForPlanes(
    decoder: *const avifDecoder,
    planes: avifPlanesFlag,
    dstImage: *mut avifImage,
) -> avifResult {
    let mut toDestroy: [*mut avifImage; 3] = [
        core::ptr::null_mut(),
        core::ptr::null_mut(),
        core::ptr::null_mut(),
    ];
    let result: avifResult = avifDecoderApplySampleTransformForPlanesImpl(
        decoder,
        planes,
        dstImage,
        toDestroy.as_mut_ptr(),
    );
    let mut i: u32 = 0;
    while i
        < (1 + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
            - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)) as u32
    {
        if !(toDestroy[i as usize]).is_null() {
            avifImageDestroy(toDestroy[i as usize]);
        }
        i = i.wrapping_add(1);
    }
    result
}
unsafe extern "C" fn avifDecoderApplySampleTransform(
    decoder: *const avifDecoder,
    dstImage: *mut avifImage,
) -> avifResult {
    if (*dstImage).depth != (*(*decoder).data).sampleTransformDepth {
        if (*dstImage).yuvPlanes[0].is_null() {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if (*dstImage).imageOwnsYUVPlanes == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let dstImageWithCorrectDepth: *mut avifImage = avifImageCreate(
            (*dstImage).width,
            (*dstImage).height,
            (*(*decoder).data).sampleTransformDepth,
            (*dstImage).yuvFormat,
        );
        if dstImageWithCorrectDepth.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        (*dstImageWithCorrectDepth).yuvRange = (*dstImage).yuvRange;
        let mut result: avifResult = avifImageAllocatePlanes(
            dstImageWithCorrectDepth,
            (if !(*dstImage).alphaPlane.is_null() {
                AVIF_PLANES_ALL as i32
            } else {
                AVIF_PLANES_YUV as i32
            }) as avifPlanesFlags,
        );
        if result == AVIF_RESULT_OK {
            result = avifDecoderApplySampleTransform(decoder, dstImageWithCorrectDepth);
            if result == AVIF_RESULT_OK {
                avifImageFreePlanes(dstImage, AVIF_PLANES_ALL);
                (*dstImage).depth = (*dstImageWithCorrectDepth).depth;
                avifImageStealPlanes(dstImage, dstImageWithCorrectDepth, AVIF_PLANES_ALL);
            }
        }
        avifImageDestroy(dstImageWithCorrectDepth);
        return result;
    }
    let result__: avifResult =
        avifDecoderApplySampleTransformForPlanes(decoder, AVIF_PLANES_YUV, dstImage);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    if (*(*decoder).data).tileInfos[AVIF_ITEM_ALPHA as i32 as usize].tileCount != 0 {
        let result___0: avifResult =
            avifDecoderApplySampleTransformForPlanes(decoder, AVIF_PLANES_A, dstImage);
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderNextImage")]
pub unsafe extern "C" fn avifDecoderNextImage(decoder: *mut avifDecoder) -> avifResult {
    avifDiagnosticsClearError(&raw mut (*decoder).diag);
    if (*decoder).data.is_null() || (*(*decoder).data).tiles.count == 0 {
        return AVIF_RESULT_NO_CONTENT;
    }
    if (*decoder).io.is_null() || (*(*decoder).io).read.is_none() {
        return AVIF_RESULT_IO_NOT_SET;
    }
    if avifDecoderDataFrameFullyDecoded((*decoder).data) != 0 {
        let mut c: i32 = 0;
        while c < AVIF_ITEM_CATEGORY_COUNT as i32 {
            (*(*decoder).data).tileInfos[c as usize].decodedTileCount = 0;
            c += 1;
        }
    }
    if (*(*decoder).data).tiles.count
        != (*(*decoder).data).tileInfos[(AVIF_ITEM_CATEGORY_COUNT as i32 - 1) as usize]
            .firstTileIndex
            .wrapping_add(
                (*(*decoder).data).tileInfos[(AVIF_ITEM_CATEGORY_COUNT as i32 - 1) as usize]
                    .tileCount,
            )
    {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let nextImageIndex: u32 = ((*decoder).imageIndex + 1) as u32;
    if (*((*(*decoder).data).tiles.tile)).codec.is_null() {
        let result__: avifResult = avifDecoderCreateCodecs(decoder);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
    }
    let mut prepareTileResult: [avifResult; 8] = [AVIF_RESULT_OK; 8];
    let mut c_0: i32 = 0;
    while c_0 < AVIF_ITEM_CATEGORY_COUNT as i32 {
        prepareTileResult[c_0 as usize] = avifDecoderPrepareTiles(
            decoder,
            nextImageIndex,
            (*(*decoder).data)
                .tileInfos
                .as_mut_ptr()
                .offset(c_0 as isize),
        );
        if (*decoder).allowIncremental == 0
            || prepareTileResult[c_0 as usize] != AVIF_RESULT_WAITING_ON_IO
        {
            let result___0: avifResult = prepareTileResult[c_0 as usize];
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
        }
        c_0 += 1;
    }
    let mut c_1: i32 = 0;
    while c_1 < AVIF_ITEM_CATEGORY_COUNT as i32 {
        let result___1: avifResult = avifDecoderDecodeTiles(
            decoder,
            nextImageIndex,
            (*(*decoder).data)
                .tileInfos
                .as_mut_ptr()
                .offset(c_1 as isize),
        ) as avifResult;
        if result___1 != AVIF_RESULT_OK {
            return result___1;
        }
        c_1 += 1;
    }
    if avifDecoderDataFrameFullyDecoded((*decoder).data) == 0 {
        if (*decoder).allowIncremental == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let mut firstNonOkResult: avifResult = AVIF_RESULT_OK;
        let mut c_2: i32 = 0;
        while c_2 < AVIF_ITEM_CATEGORY_COUNT as i32 {
            if !(prepareTileResult[c_2 as usize] == AVIF_RESULT_OK
                || prepareTileResult[c_2 as usize] == AVIF_RESULT_WAITING_ON_IO)
            {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if firstNonOkResult == AVIF_RESULT_OK {
                firstNonOkResult = prepareTileResult[c_2 as usize];
            }
            c_2 += 1;
        }
        if firstNonOkResult == AVIF_RESULT_OK {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        return AVIF_RESULT_WAITING_ON_IO;
    }
    let mut c_3: i32 = 0;
    while c_3 < AVIF_ITEM_CATEGORY_COUNT as i32 {
        if prepareTileResult[c_3 as usize] != AVIF_RESULT_OK {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        c_3 += 1;
    }
    if (*(*decoder).data).tileInfos[AVIF_ITEM_COLOR as i32 as usize].tileCount != 0
        && (*(*decoder).data).hasSampleTransform()
    {
        let result___2: avifResult = avifDecoderApplySampleTransform(decoder, (*decoder).image);
        if result___2 != AVIF_RESULT_OK {
            return result___2;
        }
    }
    (*decoder).imageIndex = nextImageIndex as i32;
    if (*(*decoder).data).source_sample_table().is_some() {
        let timingResult: avifResult = avifDecoderNthImageTiming(
            decoder,
            (*decoder).imageIndex as u32,
            &mut (*decoder).imageTiming,
        );
        if timingResult != AVIF_RESULT_OK {
            return timingResult;
        }
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDecoderNthImageTiming"
)]
pub unsafe extern "C" fn avifDecoderNthImageTiming(
    decoder: *const avifDecoder,
    frameIndex: u32,
    outTiming: *mut avifImageTiming,
) -> avifResult {
    if (*decoder).data.is_null() {
        return AVIF_RESULT_NO_CONTENT;
    }
    if frameIndex > i32::MAX as u32 || frameIndex as i32 >= (*decoder).imageCount {
        return AVIF_RESULT_NO_IMAGES_REMAINING;
    }
    let Some(sampleTable) = (*(*decoder).data).source_sample_table() else {
        *outTiming = (*decoder).imageTiming;
        return AVIF_RESULT_OK;
    };
    (*outTiming).timescale = (*decoder).timescale;
    (*outTiming).ptsInTimescales = 0;
    let mut imageIndex: u32 = 0;
    while imageIndex < frameIndex {
        (*outTiming).ptsInTimescales = (*outTiming)
            .ptsInTimescales
            .wrapping_add(sampleTable.image_delta(imageIndex) as u64);
        imageIndex = imageIndex.wrapping_add(1);
    }
    (*outTiming).durationInTimescales = sampleTable.image_delta(frameIndex) as u64;
    if (*outTiming).timescale > 0 {
        (*outTiming).pts = (*outTiming).ptsInTimescales as f64 / (*outTiming).timescale as f64;
        (*outTiming).duration =
            (*outTiming).durationInTimescales as f64 / (*outTiming).timescale as f64;
    } else {
        (*outTiming).pts = 0.0;
        (*outTiming).duration = 0.0;
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderNthImage")]
pub unsafe extern "C" fn avifDecoderNthImage(
    decoder: *mut avifDecoder,
    frameIndex: u32,
) -> avifResult {
    avifDiagnosticsClearError(&raw mut (*decoder).diag);
    if (*decoder).data.is_null() {
        return AVIF_RESULT_NO_CONTENT;
    }
    if frameIndex > i32::MAX as u32 || frameIndex as i32 >= (*decoder).imageCount {
        return AVIF_RESULT_NO_IMAGES_REMAINING;
    }
    let requestedIndex: i32 = frameIndex as i32;
    if requestedIndex == (*decoder).imageIndex + 1 {
        return avifDecoderNextImage(decoder);
    }
    if requestedIndex == (*decoder).imageIndex {
        if avifDecoderDataFrameFullyDecoded((*decoder).data) != 0 {
            return AVIF_RESULT_OK;
        }
    }
    let nearestKeyFrame: i32 = avifDecoderNearestKeyframe(decoder, frameIndex) as i32;
    if nearestKeyFrame > (*decoder).imageIndex + 1 || requestedIndex <= (*decoder).imageIndex {
        (*decoder).imageIndex = nearestKeyFrame - 1;
        avifDecoderDataResetCodec((*decoder).data as *mut avifDecoderData);
    }
    loop {
        let result: avifResult = avifDecoderNextImage(decoder);
        if result != AVIF_RESULT_OK {
            return result;
        }
        if requestedIndex == (*decoder).imageIndex {
            break;
        }
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderIsKeyframe")]
pub unsafe extern "C" fn avifDecoderIsKeyframe(
    decoder: *const avifDecoder,
    frameIndex: u32,
) -> avifBool {
    if (*decoder).data.is_null() || (*(*decoder).data).tiles.count == 0 {
        return AVIF_FALSE;
    }
    let mut i: u32 = 0;
    while i < (*(*decoder).data).tiles.count {
        let tile: *const avifTile = (*(*decoder).data).tiles.tile.offset(i as isize);
        if frameIndex >= (*(*tile).input).samples.count
            || (*(*(*tile).input).samples.sample.offset(frameIndex as isize)).sync == 0
        {
            return AVIF_FALSE;
        }
        i = i.wrapping_add(1);
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDecoderNearestKeyframe"
)]
pub unsafe extern "C" fn avifDecoderNearestKeyframe(
    decoder: *const avifDecoder,
    mut frameIndex: u32,
) -> u32 {
    if (*decoder).data.is_null() {
        return 0;
    }
    while frameIndex != 0 {
        if avifDecoderIsKeyframe(decoder, frameIndex) != 0 {
            break;
        }
        frameIndex = frameIndex.wrapping_sub(1);
    }
    frameIndex
}
unsafe extern "C" fn avifGetDecodedRowCount(
    decoder: *const avifDecoder,
    info: *const avifTileInfo,
    image: *const avifImage,
) -> u32 {
    if (*info).decodedTileCount == (*info).tileCount {
        return (*image).height;
    }
    if (*info).decodedTileCount == 0 {
        return 0;
    }
    if (*(*decoder).data).hasSampleTransform() {
        return 0;
    }
    if (*info).grid.rows > 0 && (*info).grid.columns > 0 {
        let tileHeight: u32 = (*(*(*decoder).data)
            .tiles
            .tile
            .offset((*info).firstTileIndex as isize))
        .height;
        if (*info)
            .decodedTileCount
            .wrapping_div((*info).grid.columns)
            .wrapping_mul(tileHeight)
            < (*image).height
        {
            (*info)
                .decodedTileCount
                .wrapping_div((*info).grid.columns)
                .wrapping_mul(tileHeight)
        } else {
            (*image).height
        }
    } else {
        (*image).height
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDecoderDecodedRowCount"
)]
pub unsafe extern "C" fn avifDecoderDecodedRowCount(decoder: *const avifDecoder) -> u32 {
    if (*(*decoder).data).tileInfos[AVIF_ITEM_COLOR as i32 as usize].tileCount == 0 {
        return 0;
    }
    let mut minRowCount: u32 = (*(*decoder).image).height;
    let mut c: i32 = 0;
    while c < AVIF_ITEM_CATEGORY_COUNT as i32 {
        if c == AVIF_ITEM_GAIN_MAP as i32 {
            let gainMap: *const avifImage = if !((*(*decoder).image).gainMap).is_null() {
                (*(*(*decoder).image).gainMap).image
            } else {
                core::ptr::null_mut()
            };
            if !gainMap.is_null()
                && (*gainMap).height != 0
                && (*(*decoder).data).tileInfos[AVIF_ITEM_GAIN_MAP as i32 as usize].tileCount != 0
            {
                let mut gainMapRowCount: u32 = avifGetDecodedRowCount(
                    decoder,
                    (*(*decoder).data)
                        .tileInfos
                        .as_mut_ptr()
                        .offset(AVIF_ITEM_GAIN_MAP as i32 as isize),
                    gainMap,
                );
                if (*gainMap).height != (*(*decoder).image).height {
                    let scaledGainMapRowCount: u32 = floorf(
                        gainMapRowCount as f32 / (*gainMap).height as f32
                            * (*(*decoder).image).height as f32,
                    ) as u32;
                    if lround(
                        scaledGainMapRowCount as f64 / (*(*decoder).image).height as f64
                            * (*(*(*(*decoder).image).gainMap).image).height as f64,
                    ) as u32
                        > gainMapRowCount
                    {
                        return 0;
                    }
                    gainMapRowCount = scaledGainMapRowCount;
                }
                minRowCount = if minRowCount < gainMapRowCount {
                    minRowCount
                } else {
                    gainMapRowCount
                };
            }
        } else {
            let rowCount: u32 = avifGetDecodedRowCount(
                decoder,
                (*(*decoder).data).tileInfos.as_mut_ptr().offset(c as isize),
                (*decoder).image,
            );
            minRowCount = if minRowCount < rowCount {
                minRowCount
            } else {
                rowCount
            };
        }
        c += 1;
    }
    minRowCount
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderRead")]
pub unsafe extern "C" fn avifDecoderRead(
    decoder: *mut avifDecoder,
    image: *mut avifImage,
) -> avifResult {
    let mut result: avifResult = avifDecoderParse(decoder);
    if result != AVIF_RESULT_OK {
        return result;
    }
    result = avifDecoderNextImage(decoder);
    if result != AVIF_RESULT_OK {
        return result;
    }
    avifImageCopy(image, (*decoder).image, AVIF_PLANES_ALL)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderReadMemory")]
pub unsafe extern "C" fn avifDecoderReadMemory(
    decoder: *mut avifDecoder,
    image: *mut avifImage,
    data: *const u8,
    size: usize,
) -> avifResult {
    avifDiagnosticsClearError(&raw mut (*decoder).diag);
    let result: avifResult = avifDecoderSetIOMemory(decoder, data, size);
    if result != AVIF_RESULT_OK {
        return result;
    }
    avifDecoderRead(decoder, image)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderReadFile")]
pub unsafe extern "C" fn avifDecoderReadFile(
    decoder: *mut avifDecoder,
    image: *mut avifImage,
    filename: *const core::ffi::c_char,
) -> avifResult {
    avifDiagnosticsClearError(&raw mut (*decoder).diag);
    let result: avifResult = avifDecoderSetIOFile(decoder, filename);
    if result != AVIF_RESULT_OK {
        return result;
    }
    avifDecoderRead(decoder, image)
}

#[cfg(test)]
mod tests {
    use super::*;

    static FILE: [u8; 6] = *b"012345";

    /// Gives a part of `FILE`.
    unsafe extern "C" fn read_file(
        _: *mut avifIO,
        _: u32,
        offset: u64,
        size: usize,
        out: *mut avifROData,
    ) -> avifResult {
        let bytes = &FILE[offset as usize..][..size];
        *out = avifROData {
            data: bytes.as_ptr(),
            size,
        };
        AVIF_RESULT_OK
    }

    #[test]
    fn bytes_of_an_item_stay_where_they_are_after_a_change_of_the_reader() {
        let mut item = Item::new(1);
        item.size = 4;
        item.extents.push(avifExtent { offset: 1, size: 4 });
        let mut meta = Meta::default();
        meta.items.push(item);
        let mut read = |persistent, offset, size| {
            let mut io = avifIO {
                destroy: None,
                read: Some(read_file),
                write: None,
                sizeHint: 0,
                persistent,
                data: ptr::null_mut(),
            };
            let data = unsafe {
                avifDecoderItemRead(&mut meta, 0, &mut io, offset, size, ptr::null_mut())
            };
            data.ok().unwrap()
        };
        let first = read(AVIF_FALSE, 0, 2);
        let second = read(AVIF_TRUE, 2, 0);
        // The second call did not free the bytes of the first one.
        assert_eq!(unsafe { first.as_slice() }, b"12");
        assert_eq!(unsafe { second.as_slice() }, b"34");
        assert_eq!(second.data, first.data.wrapping_add(2));
        assert_ne!(first.data, &raw const FILE[1]);
    }
}
