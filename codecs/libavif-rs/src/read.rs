// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::avif::{
    avifAreGridDimensionsValid, avifCodecCreate, avifCodecDestroy, avifCodecName,
    avifCodecTypeFromChoice, avifCropRectFromCleanApertureBox, avifDimensionsTooLarge,
    avifGainMapCreate, avifGainMapSetDefaults, avifImageAllocatePlanes, avifImageCopy,
    avifImageCopyNoAlloc, avifImageCopySamples, avifImageCreate, avifImageCreateEmpty,
    avifImageDestroy, avifImageFreePlanes, avifImagePushProperty, avifImageSetDefaults,
    avifImageSetMetadataXMP, avifImageSetViewRect, avifImageStealPlanes, avifIsAlpha,
};
use crate::boxes::{
    self, codec_type, ColourInformation, LayerSizes, Properties, Property, References,
    SpatialExtents,
};
use crate::c_api::{
    avifDiagnosticsClearError, avifDiagnosticsPrintf, diagnostics, lend_diagnostics, status,
};
use crate::c_api::{
    avifROStreamCurrent, avifROStreamHasBytesLeft, avifROStreamOffset, avifROStreamRead,
    avifROStreamReadAndEnforceVersion, avifROStreamReadBitsU32, avifROStreamReadBitsU8,
    avifROStreamReadBoxHeader, avifROStreamReadBoxHeaderPartial, avifROStreamReadString,
    avifROStreamReadU16, avifROStreamReadU32, avifROStreamReadUX8, avifROStreamReadVersionAndFlags,
    avifROStreamRemainingBytes, avifROStreamSkip, avifROStreamStart,
};
use crate::diag::Diagnostics;
use crate::exif::tiff_header_offset;
use crate::gainmap::avifGainMapValidateMetadata;
use crate::io::{avifIOCreateFileReader, avifIOCreateMemoryReader, avifIODestroy};
use crate::mem::{avifAlloc, avifFree};
use crate::obu::parse_sequence_header;
use crate::rawdata::{avifRWDataFree, avifRWDataRealloc, avifRWDataSet, slice_from_raw};
use crate::reformat::avifLimitedToFullY;
use crate::sampletransform;
use crate::scale::avifImageScaleWithLimit;
use crate::tracks::{self, SampleTable, Track};
use crate::types::*;
use crate::utils::{avifArrayCreate, avifArrayDestroy, avifArrayPop, avifArrayPush};
use core::ffi::CStr;
use core::mem;
use core::ptr::{self, NonNull};
use libc::{isprint, memcmp, memcpy, memset};

extern "C" {
    fn floorf(_: f32) -> f32;
    fn lround(_: f64) -> core::ffi::c_long;
}
pub(crate) struct avifDecoderData {
    pub meta: *mut avifMeta,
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
}
impl avifDecoderData {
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
pub(crate) struct avifMeta {
    pub items: avifDecoderItemArray,
    pub properties: Properties,
    pub idat: avifRWData,
    pub idatID: u32,
    pub primaryItemID: u32,
    pub entityToGroups: avifEntityToGroups,
    pub sampleTransformExpression: avifSampleTransformExpression,
    pub sampleTransformDepth: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEntityToGroups {
    pub groups: *mut avifEntityToGroup,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEntityToGroup {
    pub groupingType: [u8; 4],
    pub groupID: u32,
    pub entityIDs: avifCodecEntityIDs,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodecEntityIDs {
    pub ids: *mut u32,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub(crate) struct avifDecoderItemArray {
    pub item: *mut *mut avifDecoderItem,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
pub(crate) struct avifDecoderItem {
    pub id: u32,
    pub meta: *mut avifMeta,
    pub type_0: [u8; 4],
    pub size: usize,
    pub idatStored: avifBool,
    pub width: u32,
    pub height: u32,
    pub contentType: avifContentType,
    pub properties: Properties,
    pub extents: avifExtentArray,
    pub mergedExtents: avifRWData,
    pub ownsMergedExtents: avifBool,
    pub partialMergedExtents: avifBool,
    pub hasDimgFrom: avifBool,
    pub dimgInputs: avifItemIDArray,
    pub references: References,
    pub hasUnsupportedEssentialProperty: avifBool,
    pub ipmaSeen: avifBool,
    pub progressive: avifBool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemIDArray {
    pub id: *mut u32,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifExtentArray {
    pub extent: *mut avifExtent,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifContentType {
    pub contentType: [core::ffi::c_char; 64],
}
pub type avifUniqueBoxFlag = u32;
pub const AVIF_UNIQUE_GRPL: avifUniqueBoxFlag = 6;
pub const AVIF_UNIQUE_IREF: avifUniqueBoxFlag = 5;
pub const AVIF_UNIQUE_IINF: avifUniqueBoxFlag = 4;
pub const AVIF_UNIQUE_IPRP: avifUniqueBoxFlag = 3;
pub const AVIF_UNIQUE_IDAT: avifUniqueBoxFlag = 2;
pub const AVIF_UNIQUE_PITM: avifUniqueBoxFlag = 1;
pub const AVIF_UNIQUE_ILOC: avifUniqueBoxFlag = 0;
pub const MAX_IPMA_VERSION_AND_FLAGS_SEEN: i32 = 4;
unsafe extern "C" fn avifGetConfigurationPropertyName(
    codecType: avifCodecType,
) -> *const core::ffi::c_char {
    match codecType {
        1 => c"av1C".as_ptr(),
        _ => c"****".as_ptr(),
    }
}
unsafe extern "C" fn avifIsDimgInput(
    derivedItem: *const avifDecoderItem,
    inputItemID: u32,
    dimgIdx: *mut u32,
) -> avifBool {
    let mut i: u32 = 0;
    while i < (*derivedItem).dimgInputs.count {
        if *(*derivedItem).dimgInputs.id.offset(i as isize) == inputItemID {
            if !dimgIdx.is_null() {
                *dimgIdx = i;
            }
            return AVIF_TRUE;
        }
        i = i.wrapping_add(1);
    }
    AVIF_FALSE
}
unsafe extern "C" fn avifAddDimgInput(
    derivedItem: *mut avifDecoderItem,
    inputItem: *mut avifDecoderItem,
) -> avifResult {
    let dimgInput: *mut u32 = avifArrayPush(
        &mut (*derivedItem).dimgInputs as *mut avifItemIDArray as *mut core::ffi::c_void,
    ) as *mut u32;
    if dimgInput.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    *dimgInput = (*inputItem).id;
    AVIF_RESULT_OK
}
fn avifCodecConfigurationBoxGetDepth(av1C: &avifCodecConfigurationBox) -> u32 {
    if av1C.twelveBit != 0 {
        return 12;
    } else if av1C.highBitdepth != 0 {
        return 10;
    }
    8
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
unsafe extern "C" fn avifCodecDecodeInputFillFromDecoderItem(
    decodeInput: *mut avifCodecDecodeInput,
    item: *mut avifDecoderItem,
    allowProgressive: avifBool,
    imageCountLimit: u32,
    sizeHint: u64,
    diag: *mut avifDiagnostics,
) -> avifResult {
    if sizeHint != 0 && (*item).size as u64 > sizeHint {
        avifDiagnosticsPrintf(
            diag,
            c"Exceeded avifIO's sizeHint, possibly truncated data".as_ptr(),
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut layerCount: u8 = 0;
    let mut layerSizes: [usize; 4] = [0, 0, 0, 0];
    let a1lx = (*item).properties.layer_sizes().copied();
    if let Some(LayerSizes(sizes)) = a1lx {
        let mut remainingSize: usize = (*item).size;
        let mut i: i32 = 0;
        while i < 3 {
            layerCount = layerCount.wrapping_add(1);
            let layerSize: usize = sizes[i as usize] as usize;
            if layerSize != 0 {
                if layerSize >= remainingSize {
                    avifDiagnosticsPrintf(
                        diag,
                        c"a1lx layer index [%d] does not fit in item size".as_ptr(),
                        i,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                layerSizes[i as usize] = layerSize;
                remainingSize = remainingSize.wrapping_sub(layerSize);
                i += 1;
            } else {
                layerSizes[i as usize] = remainingSize;
                remainingSize = 0;
                break;
            }
        }
        if remainingSize > 0 {
            if layerCount as i32 != 3 {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            layerCount = layerCount.wrapping_add(1);
            layerSizes[3] = remainingSize;
        }
    }
    let selectedLayer = (*item)
        .properties
        .layer_selector()
        .and_then(|selector| selector.0);
    (*item).progressive = (a1lx.is_some() && selectedLayer.is_none()).into();
    if let Some(layerID) = selectedLayer {
        (*decodeInput).allLayers = AVIF_TRUE;
        let mut sampleSize: usize = 0;
        if layerCount as i32 > 0 {
            if layerID >= layerCount {
                avifDiagnosticsPrintf(
                    diag,
                    c"lsel property requests layer index [%u] which isn't present in a1lx property ([%u] layers)".as_ptr(),
                    layerID as i32,
                    layerCount as i32,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let mut i_0: u8 = 0;
            while i_0 <= layerID {
                sampleSize = sampleSize.wrapping_add(layerSizes[i_0 as usize]);
                i_0 = i_0.wrapping_add(1);
            }
        } else {
            sampleSize = (*item).size;
        }
        let sample: *mut avifDecodeSample = avifArrayPush(
            &mut (*decodeInput).samples as *mut avifDecodeSampleArray as *mut core::ffi::c_void,
        ) as *mut avifDecodeSample;
        if sample.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        (*sample).itemID = (*item).id;
        (*sample).offset = 0;
        (*sample).size = sampleSize;
        (*sample).spatialID = layerID;
        (*sample).sync = AVIF_TRUE;
    } else if allowProgressive != 0 && (*item).progressive != 0 {
        if imageCountLimit != 0 && layerCount as u32 > imageCountLimit {
            avifDiagnosticsPrintf(
                diag,
                c"Exceeded avifDecoder's imageCountLimit (progressive)".as_ptr(),
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        (*decodeInput).allLayers = AVIF_TRUE;
        let mut offset: usize = 0;
        let mut i_1: i32 = 0;
        while i_1 < layerCount as i32 {
            let sample_0: *mut avifDecodeSample = avifArrayPush(
                &mut (*decodeInput).samples as *mut avifDecodeSampleArray as *mut core::ffi::c_void,
            ) as *mut avifDecodeSample;
            if sample_0.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            (*sample_0).itemID = (*item).id;
            (*sample_0).offset = offset as u64;
            (*sample_0).size = layerSizes[i_1 as usize];
            (*sample_0).spatialID = AVIF_SPATIAL_ID_UNSET as u8;
            (*sample_0).sync = (i_1 == 0) as i32 as avifBool;
            offset = offset.wrapping_add(layerSizes[i_1 as usize]);
            i_1 += 1;
        }
    } else {
        let sample_1: *mut avifDecodeSample = avifArrayPush(
            &mut (*decodeInput).samples as *mut avifDecodeSampleArray as *mut core::ffi::c_void,
        ) as *mut avifDecodeSample;
        if sample_1.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        (*sample_1).itemID = (*item).id;
        (*sample_1).offset = 0;
        (*sample_1).size = (*item).size;
        (*sample_1).spatialID = AVIF_SPATIAL_ID_UNSET as u8;
        (*sample_1).sync = AVIF_TRUE;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn uniqueBoxSeen(
    uniqueBoxFlags: *mut u32,
    whichFlag: avifUniqueBoxFlag,
    parentBoxType: *const core::ffi::c_char,
    boxType: *const core::ffi::c_char,
    diagnostics: *mut avifDiagnostics,
) -> avifBool {
    let flag: u32 = ((1) << whichFlag) as u32;
    if *uniqueBoxFlags & flag != 0 {
        avifDiagnosticsPrintf(
            diagnostics,
            c"Box[%s] contains a duplicate unique box of type '%s'".as_ptr(),
            parentBoxType,
            boxType,
        );
        return AVIF_FALSE;
    }
    *uniqueBoxFlags |= flag;
    AVIF_TRUE
}
unsafe fn avifMetaCreate() -> *mut avifMeta {
    let meta = avifAlloc(size_of::<avifMeta>()).cast::<avifMeta>();
    if meta.is_null() {
        return ptr::null_mut();
    }
    meta.write(avifMeta {
        items: mem::zeroed(),
        properties: Properties::default(),
        idat: mem::zeroed(),
        idatID: 0,
        primaryItemID: 0,
        entityToGroups: mem::zeroed(),
        sampleTransformExpression: mem::zeroed(),
        sampleTransformDepth: 0,
    });
    if avifArrayCreate(
        ptr::from_mut(&mut (*meta).items).cast(),
        size_of::<*mut avifDecoderItem>() as u32,
        8,
    ) == 0
        || avifArrayCreate(
            ptr::from_mut(&mut (*meta).entityToGroups).cast(),
            size_of::<avifEntityToGroup>() as u32,
            1,
        ) == 0
    {
        avifMetaDestroy(meta);
        return ptr::null_mut();
    }
    meta
}
unsafe extern "C" fn avifMetaDestroy(meta: *mut avifMeta) {
    let mut i: u32 = 0;
    while i < (*meta).items.count {
        let item: *mut avifDecoderItem = *(*meta).items.item.offset(i as isize);
        avifArrayDestroy(&mut (*item).extents as *mut avifExtentArray as *mut core::ffi::c_void);
        avifArrayDestroy(&mut (*item).dimgInputs as *mut avifItemIDArray as *mut core::ffi::c_void);
        if (*item).ownsMergedExtents != 0 {
            avifRWDataFree(&mut (*item).mergedExtents);
        }
        item.drop_in_place();
        avifFree(item as *mut core::ffi::c_void);
        i = i.wrapping_add(1);
    }
    avifArrayDestroy(&mut (*meta).items as *mut avifDecoderItemArray as *mut core::ffi::c_void);
    avifRWDataFree(&mut (*meta).idat);
    avifArrayDestroy(
        &mut (*meta).sampleTransformExpression as *mut avifSampleTransformExpression
            as *mut core::ffi::c_void,
    );
    let mut i_0: u32 = 0;
    while i_0 < (*meta).entityToGroups.count {
        avifArrayDestroy(
            &mut (*(*meta).entityToGroups.groups.offset(i_0 as isize)).entityIDs
                as *mut avifCodecEntityIDs as *mut core::ffi::c_void,
        );
        i_0 = i_0.wrapping_add(1);
    }
    avifArrayDestroy(
        &mut (*meta).entityToGroups as *mut avifEntityToGroups as *mut core::ffi::c_void,
    );
    meta.drop_in_place();
    avifFree(meta as *mut core::ffi::c_void);
}
/// Owns the metadata of a track.
pub(crate) struct TrackMeta(NonNull<avifMeta>);
impl TrackMeta {
    pub fn new() -> Result<Self, avifResult> {
        // SAFETY: the function has no requirements.
        NonNull::new(unsafe { avifMetaCreate() })
            .map(Self)
            .ok_or(AVIF_RESULT_OUT_OF_MEMORY)
    }
    /// Reads the content of a `meta` box. `offset` is its position in the file.
    pub fn parse(
        &mut self,
        offset: u64,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        lend_diagnostics(diag, |diag| {
            // SAFETY: the metadata belongs to `self`, and the content is a slice.
            let result = unsafe {
                avifParseMetaBox(
                    self.0.as_ptr(),
                    offset,
                    content.as_ptr(),
                    content.len(),
                    diag,
                )
            };
            match result {
                AVIF_RESULT_OK => Ok(()),
                error => Err(error),
            }
        })
    }
    fn as_ptr(&self) -> *mut avifMeta {
        self.0.as_ptr()
    }
}
impl Drop for TrackMeta {
    fn drop(&mut self) {
        // SAFETY: the metadata comes from `avifMetaCreate`, and nothing uses it any more.
        unsafe { avifMetaDestroy(self.0.as_ptr()) };
    }
}
unsafe extern "C" fn avifCheckItemID(
    boxFourcc: *const core::ffi::c_char,
    itemID: u32,
    diag: *mut avifDiagnostics,
) -> avifResult {
    if itemID == 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[%.4s] has an invalid item ID [%u]".as_ptr(),
            boxFourcc,
            itemID,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifMetaFindOrCreateItem(
    meta: *mut avifMeta,
    itemID: u32,
    item: *mut *mut avifDecoderItem,
) -> avifResult {
    *item = core::ptr::null_mut();
    if itemID == 0 {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let mut i: u32 = 0;
    while i < (*meta).items.count {
        if (**(*meta).items.item.offset(i as isize)).id == itemID {
            *item = *(*meta).items.item.offset(i as isize);
            return AVIF_RESULT_OK;
        }
        i = i.wrapping_add(1);
    }
    let itemPtr: *mut *mut avifDecoderItem =
        avifArrayPush(&mut (*meta).items as *mut avifDecoderItemArray as *mut core::ffi::c_void)
            as *mut *mut avifDecoderItem;
    if itemPtr.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    *item = avifAlloc(size_of::<avifDecoderItem>()) as *mut avifDecoderItem;
    if (*item).is_null() {
        avifArrayPop(&mut (*meta).items as *mut avifDecoderItemArray as *mut core::ffi::c_void);
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*item).write(avifDecoderItem {
        id: itemID,
        meta,
        type_0: [0; 4],
        size: 0,
        idatStored: AVIF_FALSE,
        width: 0,
        height: 0,
        contentType: avifContentType {
            contentType: [0; 64],
        },
        properties: Properties::default(),
        extents: mem::zeroed(),
        mergedExtents: mem::zeroed(),
        ownsMergedExtents: AVIF_FALSE,
        partialMergedExtents: AVIF_FALSE,
        hasDimgFrom: AVIF_FALSE,
        dimgInputs: mem::zeroed(),
        references: References::default(),
        hasUnsupportedEssentialProperty: AVIF_FALSE,
        ipmaSeen: AVIF_FALSE,
        progressive: AVIF_FALSE,
    });
    if avifArrayCreate(
        ptr::from_mut(&mut (**item).extents).cast(),
        size_of::<avifExtent>() as u32,
        1,
    ) == 0
        || avifArrayCreate(
            ptr::from_mut(&mut (**item).dimgInputs).cast(),
            size_of::<u32>() as u32,
            1,
        ) == 0
    {
        avifArrayDestroy(ptr::from_mut(&mut (**item).extents).cast());
        (*item).drop_in_place();
        avifFree(*item as *mut core::ffi::c_void);
        *item = ptr::null_mut();
        avifArrayPop(&mut (*meta).items as *mut avifDecoderItemArray as *mut core::ffi::c_void);
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    *itemPtr = *item;
    AVIF_RESULT_OK
}
unsafe fn avifDecoderDataCreate() -> *mut avifDecoderData {
    let data = avifAlloc(size_of::<avifDecoderData>()).cast::<avifDecoderData>();
    if data.is_null() {
        return ptr::null_mut();
    }
    data.write(avifDecoderData {
        meta: avifMetaCreate(),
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
    });
    if (*data).meta.is_null()
        || avifArrayCreate(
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
    if !(*data).meta.is_null() {
        avifMetaDestroy((*data).meta);
    }
    avifDecoderDataClearTiles(data);
    avifArrayDestroy(ptr::from_mut(&mut (*data).tiles).cast());
    data.drop_in_place();
    avifFree(data.cast());
}
unsafe extern "C" fn avifDecoderItemMaxExtent(
    item: *const avifDecoderItem,
    sample: *const avifDecodeSample,
    outExtent: *mut avifExtent,
) -> avifResult {
    if (*item).extents.count == 0 {
        return AVIF_RESULT_TRUNCATED_DATA;
    }
    if (*item).idatStored != 0 {
        if (*(*item).meta).idat.size > 0 {
            memset(
                outExtent as *mut core::ffi::c_void,
                0,
                size_of::<avifExtent>(),
            );
            return AVIF_RESULT_OK;
        }
        return AVIF_RESULT_NO_CONTENT;
    }
    if (*sample).size == 0 {
        return AVIF_RESULT_TRUNCATED_DATA;
    }
    let mut remainingOffset: u64 = (*sample).offset;
    let mut remainingBytes: usize = (*sample).size;
    if (*item).extents.count == 0 {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let mut minOffset: u64 = u64::MAX;
    let mut maxOffset: u64 = 0;
    let mut current_block_36: u64;
    let mut extentIter: u32 = 0;
    while extentIter < (*item).extents.count {
        let extent: *mut avifExtent = (*item).extents.extent.offset(extentIter as isize);
        let mut startOffset: u64 = (*extent).offset;
        let mut extentSize: usize = (*extent).size;
        if remainingOffset != 0 {
            if remainingOffset >= extentSize as u64 {
                remainingOffset = remainingOffset.wrapping_sub(extentSize as u64);
                current_block_36 = 0;
            } else {
                if remainingOffset > u64::MAX.wrapping_sub(startOffset) {
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                startOffset = startOffset.wrapping_add(remainingOffset);
                extentSize = extentSize.wrapping_sub(remainingOffset as usize);
                remainingOffset = 0;
                current_block_36 = 1;
            }
        } else {
            current_block_36 = 1;
        }
        if current_block_36 == 1 {
            let usedExtentSize: usize = if extentSize < remainingBytes {
                extentSize
            } else {
                remainingBytes
            };
            if usedExtentSize as u64 > u64::MAX.wrapping_sub(startOffset) {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let endOffset: u64 = startOffset.wrapping_add(usedExtentSize as u64);
            if minOffset > startOffset {
                minOffset = startOffset;
            }
            if maxOffset < endOffset {
                maxOffset = endOffset;
            }
            remainingBytes = remainingBytes.wrapping_sub(usedExtentSize);
            if remainingBytes == 0 {
                break;
            }
        }
        extentIter = extentIter.wrapping_add(1);
    }
    if remainingBytes != 0 {
        return AVIF_RESULT_TRUNCATED_DATA;
    }
    (*outExtent).offset = minOffset;
    let extentLength: u64 = maxOffset.wrapping_sub(minOffset);
    (*outExtent).size = extentLength as usize;
    AVIF_RESULT_OK
}
unsafe fn avifDecoderItemOperatingPoint(item: *const avifDecoderItem) -> u8 {
    (*item)
        .properties
        .operating_point()
        .map_or(0, |operatingPoint| operatingPoint.0)
}
unsafe extern "C" fn avifDecoderItemValidateProperties(
    item: *const avifDecoderItem,
    configPropName: *const core::ffi::c_char,
    diag: *mut avifDiagnostics,
    strictFlags: avifStrictFlags,
) -> avifResult {
    let properties = &(*item).properties;
    let Some(config) = properties.codec_configuration() else {
        avifDiagnosticsPrintf(
            diag,
            c"Item ID %u of type '%.4s' is missing mandatory %s property".as_ptr(),
            (*item).id,
            (*item).type_0.as_ptr() as *const core::ffi::c_char,
            configPropName,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    };
    if memcmp(
        (*item).type_0.as_ptr() as *const core::ffi::c_void,
        c"grid".as_ptr() as *const core::ffi::c_void,
        4,
    ) == 0
    {
        let mut i: u32 = 0;
        while i < (*(*item).meta).items.count {
            let tile: *mut avifDecoderItem = *(*(*item).meta).items.item.offset(i as isize);
            if avifIsDimgInput(item, (*tile).id, core::ptr::null_mut()) != 0 {
                let Some(tileConfig) = (*tile).properties.codec_configuration() else {
                    avifDiagnosticsPrintf(
                        diag,
                        c"Tile item ID %u of type '%.4s' is missing mandatory %s property".as_ptr(),
                        (*tile).id,
                        (*tile).type_0.as_mut_ptr() as *const core::ffi::c_char,
                        configPropName,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                };
                if tileConfig != config {
                    avifDiagnosticsPrintf(
                        diag,
                        c"The fields of the %s property of tile item ID %u of type '%.4s' differs from other tiles".as_ptr(),
                        configPropName,
                        (*tile).id,
                        (*tile).type_0.as_mut_ptr() as *const core::ffi::c_char,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
            }
            i = i.wrapping_add(1);
        }
    }
    let pixi = properties.pixel_information();
    if pixi.is_none() && strictFlags & AVIF_STRICT_PIXI_REQUIRED != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] Item ID %u of type '%.4s' is missing mandatory pixi property".as_ptr(),
            (*item).id,
            (*item).type_0.as_ptr() as *const core::ffi::c_char,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if let Some(pixi) = pixi {
        let configDepth: u32 = avifCodecConfigurationBoxGetDepth(config);
        if u32::from(pixi.depth) != configDepth {
            avifDiagnosticsPrintf(
                diag,
                c"Item ID %u depth specified by pixi property [%u] does not match %s property depth [%u]".as_ptr(),
                (*item).id,
                pixi.depth as i32,
                configPropName,
                configDepth,
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    if strictFlags & AVIF_STRICT_CLAP_VALID != 0 {
        if let Some(clap) = properties.clean_aperture() {
            let Some(ispe) = properties.spatial_extents() else {
                avifDiagnosticsPrintf(
                    diag,
                    c"[Strict] Item ID %u is missing an ispe property, so its clap property cannot be validated".as_ptr(),
                    (*item).id,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            };
            let mut cropRect: avifCropRect = avifCropRect {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            };
            let validClap: avifBool = avifCropRectFromCleanApertureBox(
                &mut cropRect,
                clap,
                ispe.width,
                ispe.height,
                diag,
            );
            if validClap == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifDecoderItemRead(
    item: *mut avifDecoderItem,
    io: *mut avifIO,
    outData: *mut avifROData,
    offset: usize,
    partialByteCount: usize,
    diag: *mut avifDiagnostics,
) -> avifResult {
    if !(*item).mergedExtents.data.is_null() && (*item).partialMergedExtents == 0 {
        if offset >= (*item).mergedExtents.size {
            avifDiagnosticsPrintf(
                diag,
                c"Item ID %u read has overflowing offset".as_ptr(),
                (*item).id,
            );
            return AVIF_RESULT_TRUNCATED_DATA;
        }
        (*outData).data = (*item).mergedExtents.data.add(offset);
        (*outData).size = (*item).mergedExtents.size.wrapping_sub(offset);
        return AVIF_RESULT_OK;
    }
    if (*item).extents.count == 0 {
        avifDiagnosticsPrintf(diag, c"Item ID %u has zero extents".as_ptr(), (*item).id);
        return AVIF_RESULT_TRUNCATED_DATA;
    }
    let mut idatBuffer: *const avifRWData = core::ptr::null();
    if (*item).idatStored != 0 {
        if (*(*item).meta).idat.size > 0 {
            idatBuffer = &mut (*(*item).meta).idat;
        } else {
            avifDiagnosticsPrintf(
                diag,
                c"Item ID %u is stored in an idat, but no associated idat box was found".as_ptr(),
                (*item).id,
            );
            return AVIF_RESULT_NO_CONTENT;
        }
    }
    if (*io).sizeHint > 0 && (*item).size as u64 > (*io).sizeHint {
        avifDiagnosticsPrintf(
            diag,
            c"Item ID %u reported size failed size hint sanity check. Truncated data?".as_ptr(),
            (*item).id,
        );
        return AVIF_RESULT_TRUNCATED_DATA;
    }
    if offset >= (*item).size {
        avifDiagnosticsPrintf(
            diag,
            c"Item ID %u read has overflowing offset".as_ptr(),
            (*item).id,
        );
        return AVIF_RESULT_TRUNCATED_DATA;
    }
    let maxOutputSize: usize = (*item).size.wrapping_sub(offset);
    let readOutputSize: usize = if partialByteCount != 0 && partialByteCount < maxOutputSize {
        partialByteCount
    } else {
        maxOutputSize
    };
    let totalBytesToRead: usize = offset.wrapping_add(readOutputSize);
    let singlePersistentBuffer: avifBool =
        ((*item).extents.count == 1 && (!idatBuffer.is_null() || (*io).persistent != 0)) as i32;
    if singlePersistentBuffer == 0 {
        let result__: avifResult = avifRWDataRealloc(&mut (*item).mergedExtents, (*item).size);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        (*item).ownsMergedExtents = AVIF_TRUE;
    }
    (*item).partialMergedExtents = AVIF_TRUE;
    let mut writeOffset: usize = 0;
    let mut remainingBytes: usize = totalBytesToRead;
    let mut extentIter: u32 = 0;
    while extentIter < (*item).extents.count {
        let extent: *mut avifExtent = (*item).extents.extent.offset(extentIter as isize);
        let mut bytesToRead: usize = (*extent).size;
        if bytesToRead > remainingBytes {
            bytesToRead = remainingBytes;
        }
        let mut offsetBuffer: avifROData = avifROData {
            data: core::ptr::null(),
            size: 0,
        };
        if !idatBuffer.is_null() {
            if (*extent).offset > (*idatBuffer).size as u64 {
                avifDiagnosticsPrintf(
                    diag,
                    c"Item ID %u has impossible extent offset in idat buffer".as_ptr(),
                    (*item).id,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let extentOffset: usize = (*extent).offset as usize;
            if (*extent).size > (*idatBuffer).size.wrapping_sub(extentOffset) {
                avifDiagnosticsPrintf(
                    diag,
                    c"Item ID %u has impossible extent size in idat buffer".as_ptr(),
                    (*item).id,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            offsetBuffer.data = (*idatBuffer).data.add(extentOffset);
            offsetBuffer.size = (*idatBuffer).size.wrapping_sub(extentOffset);
        } else {
            if (*io).sizeHint > 0 && (*extent).offset > (*io).sizeHint {
                avifDiagnosticsPrintf(
                    diag,
                    c"Item ID %u extent offset failed size hint sanity check. Truncated data?"
                        .as_ptr(),
                    (*item).id,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let readResult: avifResult = (*io).read.expect("non-null function pointer")(
                io as *mut avifIO,
                0,
                (*extent).offset,
                bytesToRead,
                &mut offsetBuffer,
            );
            if readResult != AVIF_RESULT_OK {
                return readResult;
            }
            if bytesToRead != offsetBuffer.size {
                avifDiagnosticsPrintf(
                    diag,
                    c"Item ID %u tried to read %zu bytes, but only received %zu bytes".as_ptr(),
                    (*item).id,
                    bytesToRead,
                    offsetBuffer.size,
                );
                return AVIF_RESULT_TRUNCATED_DATA;
            }
        }
        if singlePersistentBuffer != 0 {
            (*item).mergedExtents.data = offsetBuffer.data as *mut u8;
            if bytesToRead > offsetBuffer.size {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            (*item).mergedExtents.size = bytesToRead;
        } else {
            if (*item).ownsMergedExtents == 0 {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if writeOffset >= (*item).mergedExtents.size {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if bytesToRead > (*item).mergedExtents.size.wrapping_sub(writeOffset) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            memcpy(
                (*item).mergedExtents.data.add(writeOffset) as *mut core::ffi::c_void,
                offsetBuffer.data as *const core::ffi::c_void,
                bytesToRead,
            );
            writeOffset = writeOffset.wrapping_add(bytesToRead);
        }
        remainingBytes = remainingBytes.wrapping_sub(bytesToRead);
        if remainingBytes == 0 {
            break;
        }
        extentIter = extentIter.wrapping_add(1);
    }
    if remainingBytes != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Item ID %u has %zu unexpected trailing bytes".as_ptr(),
            (*item).id,
            remainingBytes,
        );
        return AVIF_RESULT_TRUNCATED_DATA;
    }
    (*outData).data = (*item).mergedExtents.data.add(offset);
    (*outData).size = readOutputSize;
    (*item).partialMergedExtents = ((*item).size != totalBytesToRead) as i32 as avifBool;
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifDecoderItemGetGridCodecType(
    gridItem: *const avifDecoderItem,
) -> avifCodecType {
    let mut i: u32 = 0;
    while i < (*(*gridItem).meta).items.count {
        let item: *mut avifDecoderItem = *(*(*gridItem).meta).items.item.offset(i as isize);
        let tileCodecType: avifCodecType = codec_type(&(*item).type_0);
        if avifIsDimgInput(gridItem, (*item).id, core::ptr::null_mut()) != 0
            && tileCodecType != AVIF_CODEC_TYPE_UNKNOWN
        {
            return tileCodecType;
        }
        i = i.wrapping_add(1);
    }
    AVIF_CODEC_TYPE_UNKNOWN
}
unsafe extern "C" fn avifFillDimgIdxToItemIdxArray(
    dimgIdxToItemIdx: *mut u32,
    numExpectedTiles: u32,
    gridItem: *const avifDecoderItem,
) -> avifResult {
    if (*gridItem).dimgInputs.count != numExpectedTiles {
        return AVIF_RESULT_INVALID_IMAGE_GRID;
    }
    let mut dimgIdx: u32 = 0;
    while dimgIdx < numExpectedTiles {
        let inputItemID: u32 = *(*gridItem).dimgInputs.id.offset(dimgIdx as isize);
        let mut itemIdx: u32 = u32::MAX;
        let mut i: u32 = 0;
        while i < (*(*gridItem).meta).items.count {
            if (**(*(*gridItem).meta).items.item.offset(i as isize)).id == inputItemID {
                itemIdx = i;
                break;
            } else {
                i = i.wrapping_add(1);
            }
        }
        if itemIdx == 4294967295 {
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        *dimgIdxToItemIdx.offset(dimgIdx as isize) = itemIdx;
        dimgIdx = dimgIdx.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifDecoderAdoptGridTileCodecType(
    decoder: *mut avifDecoder,
    gridItem: *mut avifDecoderItem,
    dimgIdxToItemIdx: *const u32,
    numTiles: u32,
) -> avifResult {
    let mut firstTileItem: *mut avifDecoderItem = core::ptr::null_mut();
    let mut dimgIdx: u32 = 0;
    while dimgIdx < numTiles {
        let itemIdx: u32 = *dimgIdxToItemIdx.offset(dimgIdx as isize);
        if itemIdx >= (*(*gridItem).meta).items.count {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let item: *mut avifDecoderItem = *(*(*gridItem).meta).items.item.offset(itemIdx as isize);
        let tileCodecType: avifCodecType = codec_type(&(*item).type_0);
        if tileCodecType == AVIF_CODEC_TYPE_UNKNOWN {
            let mut type_0: [core::ffi::c_char; 4] = [0; 4];
            let mut j: i32 = 0;
            while j < 4 {
                if isprint((*item).type_0[j as usize] as i32) != 0 {
                    type_0[j as usize] = (*item).type_0[j as usize] as core::ffi::c_char;
                } else {
                    type_0[j as usize] = '.' as i32 as core::ffi::c_char;
                }
                j += 1;
            }
            avifDiagnosticsPrintf(
                &raw mut (*decoder).diag,
                c"Tile item ID %u has an unknown item type '%.4s' (%02x%02x%02x%02x)".as_ptr(),
                (*item).id,
                type_0.as_mut_ptr(),
                (*item).type_0[0] as i32,
                (*item).type_0[1] as i32,
                (*item).type_0[2] as i32,
                (*item).type_0[3] as i32,
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if (*item).hasUnsupportedEssentialProperty != 0 {
            avifDiagnosticsPrintf(
                &raw mut (*decoder).diag,
                c"Grid image contains tile with an unsupported property marked as essential"
                    .as_ptr(),
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if firstTileItem.is_null() {
            firstTileItem = item;
            let codecType: avifCodecType = codec_type(&(*item).type_0);
            let configPropName: *const core::ffi::c_char =
                avifGetConfigurationPropertyName(codecType);
            let Some(config) = (*item).properties.codec_configuration().copied() else {
                avifDiagnosticsPrintf(
                    &raw mut (*decoder).diag,
                    c"Grid image's first tile is missing an %s property".as_ptr(),
                    configPropName,
                );
                return AVIF_RESULT_INVALID_IMAGE_GRID;
            };
            if let Err(result) = (*gridItem)
                .properties
                .push(Property::CodecConfiguration(config))
            {
                return result;
            }
        } else if memcmp(
            (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
            (*firstTileItem).type_0.as_mut_ptr() as *const core::ffi::c_void,
            4,
        ) != 0
        {
            avifDiagnosticsPrintf(
                &raw mut (*decoder).diag,
                c"Tile item ID %u of type '%.4s' differs from other tile type '%.4s'".as_ptr(),
                (*item).id,
                (*item).type_0.as_mut_ptr() as *const core::ffi::c_char,
                (*firstTileItem).type_0.as_mut_ptr() as *const core::ffi::c_char,
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        dimgIdx = dimgIdx.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifDecoderAdoptGridTileCodecTypeIfNeeded(
    decoder: *mut avifDecoder,
    item: *mut avifDecoderItem,
    info: *const avifTileInfo,
) -> avifResult {
    if (*info).grid.rows > 0 && (*info).grid.columns > 0 {
        let numTiles: u32 = (*info).grid.rows.wrapping_mul((*info).grid.columns);
        let dimgIdxToItemIdx: *mut u32 =
            avifAlloc((numTiles as usize).wrapping_mul(size_of::<u32>())) as *mut u32;
        if dimgIdxToItemIdx.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let mut result: avifResult =
            avifFillDimgIdxToItemIdxArray(dimgIdxToItemIdx, numTiles, item);
        if result == AVIF_RESULT_OK {
            result = avifDecoderAdoptGridTileCodecType(decoder, item, dimgIdxToItemIdx, numTiles);
        }
        avifFree(dimgIdxToItemIdx as *mut core::ffi::c_void);
        let result__: avifResult = result;
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifDecoderGenerateImageGridTiles(
    decoder: *mut avifDecoder,
    gridItem: *mut avifDecoderItem,
    itemCategory: avifItemCategory,
    dimgIdxToItemIdx: *const u32,
    numTiles: u32,
) -> avifResult {
    let mut progressive: avifBool = AVIF_TRUE;
    let mut dimgIdx: u32 = 0;
    while dimgIdx < numTiles {
        let itemIdx: u32 = *dimgIdxToItemIdx.offset(dimgIdx as isize);
        if itemIdx >= (*(*gridItem).meta).items.count {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let item: *mut avifDecoderItem = *(*(*gridItem).meta).items.item.offset(itemIdx as isize);
        let tileCodecType: avifCodecType = codec_type(&(*item).type_0);
        if tileCodecType == AVIF_CODEC_TYPE_UNKNOWN {
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        let tile: *const avifTile = avifDecoderDataCreateTile(
            (*decoder).data as *mut avifDecoderData,
            tileCodecType,
            (*item).width,
            (*item).height,
            avifDecoderItemOperatingPoint(item),
        );
        if tile.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let result__: avifResult = avifCodecDecodeInputFillFromDecoderItem(
            (*tile).input,
            item,
            (*decoder).allowProgressive,
            (*decoder).imageCountLimit,
            (*(*decoder).io).sizeHint,
            &raw mut (*decoder).diag,
        );
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        (*(*tile).input).itemCategory = itemCategory;
        if (*item).progressive == 0 {
            progressive = AVIF_FALSE;
        }
        dimgIdx = dimgIdx.wrapping_add(1);
    }
    if itemCategory == AVIF_ITEM_COLOR && progressive != 0 {
        (*gridItem).progressive = AVIF_TRUE;
    }
    AVIF_RESULT_OK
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
unsafe extern "C" fn avifDecoderFindMetadata(
    decoder: *mut avifDecoder,
    meta: *mut avifMeta,
    image: *mut avifImage,
    colorId: u32,
) -> avifResult {
    if (*decoder).ignoreExif != 0 && (*decoder).ignoreXMP != 0 {
        return AVIF_RESULT_OK;
    }
    let mut itemIndex: u32 = 0;
    while itemIndex < (*meta).items.count {
        let item: *mut avifDecoderItem = *(*meta).items.item.offset(itemIndex as isize);
        if (*item).size != 0 {
            if (*item).hasUnsupportedEssentialProperty == 0 {
                if !(colorId > 0 && !(*item).references.contains(b"cdsc", colorId)) {
                    if (*decoder).ignoreExif == 0
                        && memcmp(
                            (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
                            c"Exif".as_ptr() as *const core::ffi::c_void,
                            4,
                        ) == 0
                    {
                        let mut exifContents: avifROData = avifROData {
                            data: core::ptr::null(),
                            size: 0,
                        };
                        let readResult: avifResult = avifDecoderItemRead(
                            item,
                            (*decoder).io,
                            &mut exifContents,
                            0,
                            0,
                            &raw mut (*decoder).diag,
                        );
                        if readResult != AVIF_RESULT_OK {
                            return readResult;
                        }
                        let mut exifBoxStream: avifROStream = avifROStream {
                            raw: core::ptr::null_mut(),
                            offset: 0,
                            numUsedBitsInPartialByte: 0,
                            diag: core::ptr::null_mut(),
                            diagContext: core::ptr::null(),
                        };
                        let mut exifBoxStream_roData: avifROData = avifROData {
                            data: core::ptr::null(),
                            size: 0,
                        };
                        exifBoxStream_roData.data = exifContents.data;
                        exifBoxStream_roData.size = exifContents.size;
                        avifROStreamStart(
                            &mut exifBoxStream,
                            &mut exifBoxStream_roData,
                            &raw mut (*decoder).diag,
                            c"Exif header".as_ptr(),
                        );
                        let mut exifTiffHeaderOffset: u32 = 0;
                        if avifROStreamReadU32(&mut exifBoxStream, &mut exifTiffHeaderOffset) == 0 {
                            return AVIF_RESULT_INVALID_EXIF_PAYLOAD;
                        }
                        let exifPayload = slice_from_raw(
                            avifROStreamCurrent(&mut exifBoxStream),
                            avifROStreamRemainingBytes(&exifBoxStream),
                        );
                        if tiff_header_offset(exifPayload) != Ok(exifTiffHeaderOffset as usize) {
                            return AVIF_RESULT_INVALID_EXIF_PAYLOAD;
                        }
                        let result___0: avifResult = avifRWDataSet(
                            &mut (*image).exif,
                            avifROStreamCurrent(&mut exifBoxStream),
                            avifROStreamRemainingBytes(&exifBoxStream),
                        );
                        if result___0 != AVIF_RESULT_OK {
                            return result___0;
                        }
                    } else if (*decoder).ignoreXMP == 0
                        && memcmp(
                            (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
                            c"mime".as_ptr() as *const core::ffi::c_void,
                            4,
                        ) == 0
                        && CStr::from_ptr((*item).contentType.contentType.as_ptr())
                            == AVIF_CONTENT_TYPE_XMP
                    {
                        let mut xmpContents: avifROData = avifROData {
                            data: core::ptr::null(),
                            size: 0,
                        };
                        let readResult_0: avifResult = avifDecoderItemRead(
                            item,
                            (*decoder).io,
                            &mut xmpContents,
                            0,
                            0,
                            &raw mut (*decoder).diag,
                        );
                        if readResult_0 != AVIF_RESULT_OK {
                            return readResult_0;
                        }
                        let result___1: avifResult =
                            avifImageSetMetadataXMP(image, xmpContents.data, xmpContents.size);
                        if result___1 != AVIF_RESULT_OK {
                            return result___1;
                        }
                    }
                }
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseItemLocationBox(
    meta: *mut avifMeta,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut s: avifROStream = avifROStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
        diag: core::ptr::null_mut(),
        diagContext: core::ptr::null(),
    };
    let mut s_roData: avifROData = avifROData {
        data: core::ptr::null(),
        size: 0,
    };
    s_roData.data = raw;
    s_roData.size = rawLen;
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[iloc]".as_ptr());
    let mut version: u8 = 0;
    if avifROStreamReadVersionAndFlags(&mut s, &mut version, core::ptr::null_mut()) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if version as i32 > 2 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[iloc] has an unsupported version [%u]".as_ptr(),
            version as i32,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut offsetSize: u8 = 0;
    let mut lengthSize: u8 = 0;
    let mut baseOffsetSize: u8 = 0;
    let mut indexSize: u8 = 0;
    let mut reserved: u32 = 0;
    if avifROStreamReadBitsU8(&mut s, &mut offsetSize, 4) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if avifROStreamReadBitsU8(&mut s, &mut lengthSize, 4) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if avifROStreamReadBitsU8(&mut s, &mut baseOffsetSize, 4) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if version as i32 == 1 || version as i32 == 2 {
        if avifROStreamReadBitsU8(&mut s, &mut indexSize, 4) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    } else if avifROStreamReadBitsU32(&mut s, &mut reserved, 4) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if offsetSize as i32 != 0 && offsetSize as i32 != 4 && offsetSize as i32 != 8
        || lengthSize as i32 != 0 && lengthSize as i32 != 4 && lengthSize as i32 != 8
        || baseOffsetSize as i32 != 0 && baseOffsetSize as i32 != 4 && baseOffsetSize as i32 != 8
        || indexSize as i32 != 0 && indexSize as i32 != 4 && indexSize as i32 != 8
    {
        avifDiagnosticsPrintf(diag, c"Box[iloc] has an invalid size".as_ptr());
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut tmp16: u16 = 0;
    let mut itemCount: u32 = 0;
    if (version as i32) < 2 {
        if avifROStreamReadU16(&mut s, &mut tmp16) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        itemCount = tmp16 as u32;
    } else if avifROStreamReadU32(&mut s, &mut itemCount) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut i: u32 = 0;
    while i < itemCount {
        let mut itemID: u32 = 0;
        if (version as i32) < 2 {
            if avifROStreamReadU16(&mut s, &mut tmp16) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            itemID = tmp16 as u32;
        } else if avifROStreamReadU32(&mut s, &mut itemID) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let result__: avifResult = avifCheckItemID(c"iloc".as_ptr(), itemID, diag);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        let mut item: *mut avifDecoderItem = core::ptr::null_mut();
        let result___0: avifResult = avifMetaFindOrCreateItem(meta, itemID, &mut item);
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
        if (*item).extents.count > 0 {
            avifDiagnosticsPrintf(
                diag,
                c"Item ID [%u] contains duplicate sets of extents".as_ptr(),
                itemID,
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if version as i32 == 1 || version as i32 == 2 {
            if avifROStreamReadBitsU32(&mut s, &mut reserved, 12) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if reserved != 0 {
                avifDiagnosticsPrintf(
                    diag,
                    c"Box[iloc] has a non null reserved field [%u]".as_ptr(),
                    reserved,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let mut constructionMethod: u8 = 0;
            if avifROStreamReadBitsU8(&mut s, &mut constructionMethod, 4) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if constructionMethod as i32 != 0 && constructionMethod as i32 != 1 {
                avifDiagnosticsPrintf(
                    diag,
                    c"Box[iloc] has an unsupported construction method [%u]".as_ptr(),
                    constructionMethod as i32,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if constructionMethod as i32 == 1 {
                (*item).idatStored = AVIF_TRUE;
            }
        }
        let mut dataReferenceIndex: u16 = 0;
        if avifROStreamReadU16(&mut s, &mut dataReferenceIndex) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let mut baseOffset: u64 = 0;
        if avifROStreamReadUX8(&mut s, &mut baseOffset, baseOffsetSize as u64) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let mut extentCount: u16 = 0;
        if avifROStreamReadU16(&mut s, &mut extentCount) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let mut extentIter: i32 = 0;
        while extentIter < extentCount as i32 {
            if (version as i32 == 1 || version as i32 == 2) && indexSize as i32 > 0 {
                let mut itemReferenceIndex: u64 = 0;
                if avifROStreamReadUX8(&mut s, &mut itemReferenceIndex, indexSize as u64) == 0 {
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
            }
            let mut extentOffset: u64 = 0;
            if avifROStreamReadUX8(&mut s, &mut extentOffset, offsetSize as u64) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let mut extentLength: u64 = 0;
            if avifROStreamReadUX8(&mut s, &mut extentLength, lengthSize as u64) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let extent: *mut avifExtent = avifArrayPush(
                &mut (*item).extents as *mut avifExtentArray as *mut core::ffi::c_void,
            ) as *mut avifExtent;
            if extent.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            if extentOffset > u64::MAX.wrapping_sub(baseOffset) {
                avifDiagnosticsPrintf(
                    diag,
                    c"Item ID [%u] contains an extent offset which overflows: [base: %llu offset:%llu]".as_ptr(),
                    itemID,
                    baseOffset,
                    extentOffset,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let offset: u64 = baseOffset.wrapping_add(extentOffset);
            (*extent).offset = offset;
            (*extent).size = extentLength as usize;
            if (*extent).size > usize::MAX.wrapping_sub((*item).size) {
                avifDiagnosticsPrintf(
                    diag,
                    c"Item ID [%u] contains an extent length which overflows the item size: [%zu, %zu]".as_ptr(),
                    itemID,
                    (*extent).size,
                    (*item).size,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            (*item).size = (*item).size.wrapping_add((*extent).size);
            extentIter += 1;
        }
        i = i.wrapping_add(1);
    }
    AVIF_RESULT_OK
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
unsafe fn avifParseSampleTransformImageBox(
    content: &[u8],
    numInputImageItems: u32,
    expression: *mut avifSampleTransformExpression,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let input_count = numInputImageItems as usize;
    let tokens = match boxes::sample_transform(content, input_count, &mut diagnostics(diag)) {
        Ok(tokens) => tokens,
        Err(result) => return result,
    };
    if avifArrayCreate(
        expression as *mut core::ffi::c_void,
        size_of::<avifSampleTransformToken>() as u32,
        tokens.len() as u32,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*expression)
        .tokens
        .copy_from_nonoverlapping(tokens.as_ptr(), tokens.len());
    (*expression).count = tokens.len() as u32;
    AVIF_RESULT_OK
}
unsafe fn avifDecoderItemCodecConfigOrFirstCellCodecConfig<'a>(
    item: *const avifDecoderItem,
) -> Option<&'a avifCodecConfigurationBox> {
    if &(*item).type_0 == b"grid" {
        let mut i: u32 = 0;
        while i < (*(*item).meta).items.count {
            let inputImageItem: *mut avifDecoderItem =
                *(*(*item).meta).items.item.offset(i as isize);
            if avifIsDimgInput(item, (*inputImageItem).id, core::ptr::null_mut()) != 0 {
                if codec_type(&(*inputImageItem).type_0) == AVIF_CODEC_TYPE_UNKNOWN {
                    return None;
                }
                return (*inputImageItem).properties.codec_configuration();
            }
            i = i.wrapping_add(1);
        }
    }
    (*item).properties.codec_configuration()
}
unsafe extern "C" fn avifDecoderSampleTransformItemValidateProperties(
    satoItem: *const avifDecoderItem,
    diag: *mut avifDiagnostics,
) -> avifResult {
    if memcmp(
        (*satoItem).type_0.as_ptr() as *const core::ffi::c_void,
        c"sato".as_ptr() as *const core::ffi::c_void,
        4,
    ) != 0
    {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let properties = &(*satoItem).properties;
    let Some(pixi) = properties.pixel_information() else {
        avifDiagnosticsPrintf(
            diag,
            c"Item ID %u of type 'sato' is missing mandatory pixi property".as_ptr(),
            (*satoItem).id,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    };
    if !matches!(pixi.depth, 8 | 10 | 12 | 16) {
        avifDiagnosticsPrintf(
            diag,
            c"Item ID %u of type 'sato' with depth %u (specified by pixi property) is not supported".as_ptr(),
            (*satoItem).id,
            pixi.depth as i32,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if properties.spatial_extents().is_none() {
        avifDiagnosticsPrintf(
            diag,
            c"Item ID %u of type 'sato' is missing mandatory ispe property".as_ptr(),
            (*satoItem).id,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut i_0: u32 = 0;
    while i_0 < (*(*satoItem).meta).items.count {
        let inputImageItem: *mut avifDecoderItem =
            *(*(*satoItem).meta).items.item.offset(i_0 as isize);
        if avifIsDimgInput(satoItem, (*inputImageItem).id, core::ptr::null_mut()) == 0 {
            i_0 = i_0.wrapping_add(1);
        } else {
            let Some(ispe) = (*inputImageItem).properties.spatial_extents() else {
                avifDiagnosticsPrintf(
                    diag,
                    c"Item ID %u is missing mandatory ispe property".as_ptr(),
                    (*inputImageItem).id,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            };
            let Some(config) = avifDecoderItemCodecConfigOrFirstCellCodecConfig(inputImageItem)
            else {
                avifDiagnosticsPrintf(
                    diag,
                    c"Item ID %u of type '%.4s' is missing mandatory codec configuration property"
                        .as_ptr(),
                    (*inputImageItem).id,
                    (*inputImageItem).type_0.as_mut_ptr() as *const core::ffi::c_char,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            };
            let mut j: u32 = i_0.wrapping_add(1);
            while j < (*(*satoItem).meta).items.count {
                let otherInputImageItem: *mut avifDecoderItem =
                    *(*(*satoItem).meta).items.item.offset(j as isize);
                if avifIsDimgInput(satoItem, (*otherInputImageItem).id, core::ptr::null_mut()) != 0
                {
                    let Some(otherIspe) = (*otherInputImageItem).properties.spatial_extents()
                    else {
                        avifDiagnosticsPrintf(
                            diag,
                            c"Item ID %u of type '%.4s' is missing mandatory ispe property"
                                .as_ptr(),
                            (*otherInputImageItem).id,
                            (*otherInputImageItem).type_0.as_mut_ptr() as *const core::ffi::c_char,
                        );
                        return AVIF_RESULT_BMFF_PARSE_FAILED;
                    };
                    if ispe != otherIspe {
                        avifDiagnosticsPrintf(
                            diag,
                            c"The fields of the ispe property of item ID %u of type '%.4s' differs from item ID %u".as_ptr(),
                            (*inputImageItem).id,
                            (*inputImageItem).type_0.as_mut_ptr()
                                as *const core::ffi::c_char,
                            (*otherInputImageItem).id,
                        );
                        return AVIF_RESULT_BMFF_PARSE_FAILED;
                    }
                    let Some(otherConfig) =
                        avifDecoderItemCodecConfigOrFirstCellCodecConfig(otherInputImageItem)
                    else {
                        avifDiagnosticsPrintf(
                            diag,
                            c"Item ID %u of type '%.4s' is missing mandatory codec configuration property".as_ptr(),
                            (*otherInputImageItem).id,
                            (*otherInputImageItem).type_0.as_mut_ptr()
                                as *const core::ffi::c_char,
                        );
                        return AVIF_RESULT_BMFF_PARSE_FAILED;
                    };
                    if config.monochrome != otherConfig.monochrome
                        || config.chromaSubsamplingX != otherConfig.chromaSubsamplingX
                        || config.chromaSubsamplingY != otherConfig.chromaSubsamplingY
                        || config.chromaSamplePosition != otherConfig.chromaSamplePosition
                    {
                        avifDiagnosticsPrintf(
                            diag,
                            c"The plane count or subsampling in the codec configuration property of item ID %u of type '%.4s' differs from item ID %u".as_ptr(),
                            (*inputImageItem).id,
                            (*inputImageItem).type_0.as_mut_ptr()
                                as *const core::ffi::c_char,
                            (*otherInputImageItem).id,
                        );
                        return AVIF_RESULT_BMFF_PARSE_FAILED;
                    }
                }
                j = j.wrapping_add(1);
            }
            break;
        }
    }
    if properties.clean_aperture().is_some() {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifDecoderItemReadAndParse(
    decoder: *const avifDecoder,
    item: *mut avifDecoderItem,
    isItemInInput: avifBool,
    grid: *mut avifImageGrid,
    codecType: *mut avifCodecType,
) -> avifResult {
    if memcmp(
        (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
        c"grid".as_ptr() as *const core::ffi::c_void,
        4,
    ) == 0
    {
        if isItemInInput != 0 {
            let mut readData: avifROData = avifROData {
                data: core::ptr::null(),
                size: 0,
            };
            let result__: avifResult = avifDecoderItemRead(
                item,
                (*decoder).io,
                &mut readData,
                0,
                0,
                (*(*decoder).data).diag,
            );
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
            match boxes::image_grid(
                readData.as_slice(),
                (*decoder).imageSizeLimit,
                (*decoder).imageDimensionLimit,
                &mut diagnostics((*(*decoder).data).diag),
            ) {
                Ok(parsed) => *grid = parsed,
                Err(result) => return result,
            }
            let mut dimgItemCount: u32 = 0;
            let mut i: u32 = 0;
            while i < (*(*item).meta).items.count {
                if avifIsDimgInput(
                    item,
                    (**(*(*item).meta).items.item.offset(i as isize)).id,
                    core::ptr::null_mut(),
                ) != 0
                {
                    dimgItemCount = dimgItemCount.wrapping_add(1);
                }
                i = i.wrapping_add(1);
            }
            if dimgItemCount != (*grid).rows.wrapping_mul((*grid).columns) {
                return AVIF_RESULT_INVALID_IMAGE_GRID;
            }
        } else if !((*grid).rows > 0 && (*grid).columns > 0) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        *codecType = avifDecoderItemGetGridCodecType(item);
        if *codecType == AVIF_CODEC_TYPE_UNKNOWN {
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
    } else {
        *codecType = codec_type(&(*item).type_0);
        if *codecType == AVIF_CODEC_TYPE_UNKNOWN {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseItemPropertyAssociation(
    meta: *mut avifMeta,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
    outVersionAndFlags: *mut u32,
) -> avifResult {
    let mut s: avifROStream = avifROStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
        diag: core::ptr::null_mut(),
        diagContext: core::ptr::null(),
    };
    let mut s_roData: avifROData = avifROData {
        data: core::ptr::null(),
        size: 0,
    };
    s_roData.data = raw;
    s_roData.size = rawLen;
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[ipma]".as_ptr());
    let mut version: u8 = 0;
    let mut flags: u32 = 0;
    if avifROStreamReadVersionAndFlags(&mut s, &mut version, &mut flags) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let propertyIndexIsU15: avifBool = (flags & 0x1 != 0) as i32;
    *outVersionAndFlags = (version as u32) << 24 | flags;
    let mut entryCount: u32 = 0;
    if avifROStreamReadU32(&mut s, &mut entryCount) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut prevItemID: u32 = 0;
    let mut entryIndex: u32 = 0;
    while entryIndex < entryCount {
        let mut itemID: u32 = 0;
        if (version as i32) < 1 {
            let mut tmp: u16 = 0;
            if avifROStreamReadU16(&mut s, &mut tmp) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            itemID = tmp as u32;
        } else if avifROStreamReadU32(&mut s, &mut itemID) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let result__: avifResult = avifCheckItemID(c"ipma".as_ptr(), itemID, diag);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        if itemID <= prevItemID {
            avifDiagnosticsPrintf(
                diag,
                c"Box[ipma] item IDs are not ordered by increasing ID".as_ptr(),
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        prevItemID = itemID;
        let mut item: *mut avifDecoderItem = core::ptr::null_mut();
        let result___0: avifResult = avifMetaFindOrCreateItem(meta, itemID, &mut item);
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
        if (*item).ipmaSeen != 0 {
            avifDiagnosticsPrintf(
                diag,
                c"Duplicate Box[ipma] for item ID [%u]".as_ptr(),
                itemID,
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        (*item).ipmaSeen = AVIF_TRUE;
        let mut associationCount: u8 = 0;
        if avifROStreamRead(&mut s, &mut associationCount, 1) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let mut associationIndex: u8 = 0;
        while (associationIndex as i32) < associationCount as i32 {
            let mut essential: u8 = 0;
            if avifROStreamReadBitsU8(&mut s, &mut essential, 1) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let mut propertyIndex: u32 = 0;
            if avifROStreamReadBitsU32(
                &mut s,
                &mut propertyIndex,
                (if propertyIndexIsU15 != 0 { 15 } else { 7 }) as usize,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if propertyIndex == 0 {
                if essential != 0 {
                    avifDiagnosticsPrintf(
                        diag,
                        c"Box[ipma] for item ID [%u] contains an illegal essential property index 0".as_ptr(),
                        itemID,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
            } else {
                propertyIndex = propertyIndex.wrapping_sub(1);
                let properties = &(*meta).properties.0;
                let Some(property) = properties.get(propertyIndex as usize) else {
                    avifDiagnosticsPrintf(
                        diag,
                        c"Box[ipma] for item ID [%u] contains an illegal property index [%u] (out of [%u] properties)".as_ptr(),
                        itemID,
                        propertyIndex,
                        properties.len() as u32,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                };
                match property {
                    Property::Opaque(_) if essential != 0 => {
                        (*item).hasUnsupportedEssentialProperty = AVIF_TRUE;
                    }
                    Property::LayerSizes(_) if essential != 0 => {
                        avifDiagnosticsPrintf(
                            diag,
                            c"Item ID [%u] has a a1lx property association which must not be marked essential, but is".as_ptr(),
                            itemID,
                        );
                        return AVIF_RESULT_BMFF_PARSE_FAILED;
                    }
                    _ => {}
                }
                let essentialType = match property {
                    Property::OperatingPoint(_) => Some(c"a1op"),
                    Property::LayerSelector(_) => Some(c"lsel"),
                    Property::CleanAperture(_) => Some(c"clap"),
                    Property::Rotation(_) => Some(c"irot"),
                    Property::Mirror(_) => Some(c"imir"),
                    _ => None,
                };
                if let Some(essentialType) = essentialType.filter(|_| essential == 0) {
                    avifDiagnosticsPrintf(
                        diag,
                        c"Item ID [%u] has a %s property association which must be marked essential, but is not".as_ptr(),
                        itemID,
                        essentialType.as_ptr(),
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                let copy = property.try_clone();
                if let Err(result) = copy.and_then(|copy| (*item).properties.push(copy)) {
                    return result;
                }
            }
            associationIndex = associationIndex.wrapping_add(1);
        }
        entryIndex = entryIndex.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParsePrimaryItemBox(
    meta: *mut avifMeta,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
    if (*meta).primaryItemID > 0 {
        avifDiagnosticsPrintf(diag, c"Multiple boxes of unique Box[pitm] found".as_ptr());
        return AVIF_FALSE;
    }
    let mut s: avifROStream = avifROStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
        diag: core::ptr::null_mut(),
        diagContext: core::ptr::null(),
    };
    let mut s_roData: avifROData = avifROData {
        data: core::ptr::null(),
        size: 0,
    };
    s_roData.data = raw;
    s_roData.size = rawLen;
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[pitm]".as_ptr());
    let mut version: u8 = 0;
    if avifROStreamReadVersionAndFlags(&mut s, &mut version, core::ptr::null_mut()) == 0 {
        return AVIF_FALSE;
    }
    if version as i32 == 0 {
        let mut tmp16: u16 = 0;
        if avifROStreamReadU16(&mut s, &mut tmp16) == 0 {
            return AVIF_FALSE;
        }
        (*meta).primaryItemID = tmp16 as u32;
    } else if avifROStreamReadU32(&mut s, &mut (*meta).primaryItemID) == 0 {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseItemDataBox(
    meta: *mut avifMeta,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
    if (*meta).idat.size > 0 {
        avifDiagnosticsPrintf(diag, c"Meta box contains multiple idat boxes".as_ptr());
        return AVIF_FALSE;
    }
    if rawLen == 0 {
        avifDiagnosticsPrintf(diag, c"idat box has a length of 0".as_ptr());
        return AVIF_FALSE;
    }
    if avifRWDataSet(&mut (*meta).idat, raw, rawLen) != AVIF_RESULT_OK {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseItemPropertiesBox(
    meta: *mut avifMeta,
    rawOffset: u64,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut s: avifROStream = avifROStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
        diag: core::ptr::null_mut(),
        diagContext: core::ptr::null(),
    };
    let mut s_roData: avifROData = avifROData {
        data: core::ptr::null(),
        size: 0,
    };
    s_roData.data = raw;
    s_roData.size = rawLen;
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[iprp]".as_ptr());
    let mut ipcoHeader: avifBoxHeader = avifBoxHeader {
        isSizeZeroBox: 0,
        size: 0,
        type_0: [0; 4],
        usertype: [0; 16],
    };
    if avifROStreamReadBoxHeader(&mut s, &mut ipcoHeader) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if memcmp(
        ipcoHeader.type_0.as_mut_ptr() as *const core::ffi::c_void,
        c"ipco".as_ptr() as *const core::ffi::c_void,
        4,
    ) != 0
    {
        avifDiagnosticsPrintf(
            diag,
            c"Failed to find Box[ipco] as the first box in Box[iprp]".as_ptr(),
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let result__: avifResult = status((*meta).properties.parse(
        rawOffset.wrapping_add(avifROStreamOffset(&s) as u64),
        slice_from_raw(avifROStreamCurrent(&mut s), ipcoHeader.size),
        false,
        &mut diagnostics(diag),
    ));
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    if avifROStreamSkip(&mut s, ipcoHeader.size) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut versionAndFlagsSeen: [u32; 4] = [0; 4];
    let mut versionAndFlagsSeenCount: u32 = 0;
    while avifROStreamHasBytesLeft(&s, 1) != 0 {
        let mut ipmaHeader: avifBoxHeader = avifBoxHeader {
            isSizeZeroBox: 0,
            size: 0,
            type_0: [0; 4],
            usertype: [0; 16],
        };
        if avifROStreamReadBoxHeader(&mut s, &mut ipmaHeader) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if memcmp(
            ipmaHeader.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"ipma".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let mut versionAndFlags: u32 = 0;
            let result___0: avifResult = avifParseItemPropertyAssociation(
                meta,
                avifROStreamCurrent(&mut s),
                ipmaHeader.size,
                diag,
                &mut versionAndFlags,
            );
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
            let mut i: u32 = 0;
            while i < versionAndFlagsSeenCount {
                if versionAndFlagsSeen[i as usize] == versionAndFlags {
                    avifDiagnosticsPrintf(
                        diag,
                        c"Multiple Box[ipma] with a given pair of values of version and flags. See BMFF (ISO/IEC 14496-12:2022) 8.11.14.1".as_ptr(),
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                i = i.wrapping_add(1);
            }
            if versionAndFlagsSeenCount == MAX_IPMA_VERSION_AND_FLAGS_SEEN as u32 {
                avifDiagnosticsPrintf(
                    diag,
                    c"Exceeded possible count of unique ipma version and flags tuples".as_ptr(),
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            versionAndFlagsSeen[versionAndFlagsSeenCount as usize] = versionAndFlags;
            versionAndFlagsSeenCount = versionAndFlagsSeenCount.wrapping_add(1);
        } else {
            avifDiagnosticsPrintf(
                diag,
                c"Box[iprp] contains a box that isn't type 'ipma'".as_ptr(),
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if avifROStreamSkip(&mut s, ipmaHeader.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseItemInfoEntry(
    meta: *mut avifMeta,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut s: avifROStream = avifROStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
        diag: core::ptr::null_mut(),
        diagContext: core::ptr::null(),
    };
    let mut s_roData: avifROData = avifROData {
        data: core::ptr::null(),
        size: 0,
    };
    s_roData.data = raw;
    s_roData.size = rawLen;
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[infe]".as_ptr());
    let mut version: u8 = 0;
    let mut flags: u32 = 0;
    if avifROStreamReadVersionAndFlags(&mut s, &mut version, &mut flags) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if version as i32 != 2 && version as i32 != 3 {
        avifDiagnosticsPrintf(
            s.diag,
            c"%s: Expecting box version 2 or 3, got version %u".as_ptr(),
            s.diagContext,
            version as i32,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut itemID: u32 = 0;
    if version as i32 == 2 {
        let mut tmp: u16 = 0;
        if avifROStreamReadU16(&mut s, &mut tmp) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        itemID = tmp as u32;
    } else {
        if version as i32 != 3 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifROStreamReadU32(&mut s, &mut itemID) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    let result__: avifResult = avifCheckItemID(c"infe".as_ptr(), itemID, diag);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let mut itemProtectionIndex: u16 = 0;
    if avifROStreamReadU16(&mut s, &mut itemProtectionIndex) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut itemType: [u8; 4] = [0; 4];
    if avifROStreamRead(&mut s, itemType.as_mut_ptr(), 4) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if avifROStreamReadString(&mut s, core::ptr::null_mut(), 0) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut contentType: avifContentType = avifContentType {
        contentType: [0; 64],
    };
    if memcmp(
        itemType.as_mut_ptr() as *const core::ffi::c_void,
        c"mime".as_ptr() as *const core::ffi::c_void,
        4,
    ) == 0
    {
        if avifROStreamReadString(&mut s, contentType.contentType.as_mut_ptr(), 64) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    } else {
        memset(
            &mut contentType as *mut avifContentType as *mut core::ffi::c_void,
            0,
            size_of::<avifContentType>(),
        );
    }
    let mut item: *mut avifDecoderItem = core::ptr::null_mut();
    let result___0: avifResult = avifMetaFindOrCreateItem(meta, itemID, &mut item);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    memcpy(
        (*item).type_0.as_mut_ptr() as *mut core::ffi::c_void,
        itemType.as_mut_ptr() as *const core::ffi::c_void,
        size_of::<[u8; 4]>(),
    );
    (*item).contentType = contentType;
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseItemInfoBox(
    meta: *mut avifMeta,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut s: avifROStream = avifROStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
        diag: core::ptr::null_mut(),
        diagContext: core::ptr::null(),
    };
    let mut s_roData: avifROData = avifROData {
        data: core::ptr::null(),
        size: 0,
    };
    s_roData.data = raw;
    s_roData.size = rawLen;
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[iinf]".as_ptr());
    let mut version: u8 = 0;
    if avifROStreamReadVersionAndFlags(&mut s, &mut version, core::ptr::null_mut()) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut entryCount: u32 = 0;
    if version as i32 == 0 {
        let mut tmp: u16 = 0;
        if avifROStreamReadU16(&mut s, &mut tmp) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        entryCount = tmp as u32;
    } else if version as i32 == 1 {
        if avifROStreamReadU32(&mut s, &mut entryCount) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    } else {
        avifDiagnosticsPrintf(
            diag,
            c"Box[iinf] has an unsupported version %u".as_ptr(),
            version as i32,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut entryIndex: u32 = 0;
    while entryIndex < entryCount {
        let mut infeHeader: avifBoxHeader = avifBoxHeader {
            isSizeZeroBox: 0,
            size: 0,
            type_0: [0; 4],
            usertype: [0; 16],
        };
        if avifROStreamReadBoxHeader(&mut s, &mut infeHeader) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if memcmp(
            infeHeader.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"infe".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result__: avifResult =
                avifParseItemInfoEntry(meta, avifROStreamCurrent(&mut s), infeHeader.size, diag);
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
        } else {
            avifDiagnosticsPrintf(
                diag,
                c"Box[iinf] contains a box that isn't type 'infe'".as_ptr(),
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if avifROStreamSkip(&mut s, infeHeader.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        entryIndex = entryIndex.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseItemReferenceBox(
    meta: *mut avifMeta,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut s: avifROStream = avifROStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
        diag: core::ptr::null_mut(),
        diagContext: core::ptr::null(),
    };
    let mut s_roData: avifROData = avifROData {
        data: core::ptr::null(),
        size: 0,
    };
    s_roData.data = raw;
    s_roData.size = rawLen;
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[iref]".as_ptr());
    let mut version: u8 = 0;
    if avifROStreamReadVersionAndFlags(&mut s, &mut version, core::ptr::null_mut()) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if version as i32 > 1 {
        return AVIF_RESULT_OK;
    }
    while avifROStreamHasBytesLeft(&s, 1) != 0 {
        let mut irefHeader: avifBoxHeader = avifBoxHeader {
            isSizeZeroBox: 0,
            size: 0,
            type_0: [0; 4],
            usertype: [0; 16],
        };
        if avifROStreamReadBoxHeader(&mut s, &mut irefHeader) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let mut refStream: avifROStream = avifROStream {
            raw: core::ptr::null_mut(),
            offset: 0,
            numUsedBitsInPartialByte: 0,
            diag: core::ptr::null_mut(),
            diagContext: core::ptr::null(),
        };
        let mut refStream_roData: avifROData = avifROData {
            data: core::ptr::null(),
            size: 0,
        };
        refStream_roData.data = avifROStreamCurrent(&mut s);
        refStream_roData.size = irefHeader.size;
        avifROStreamStart(
            &mut refStream,
            &mut refStream_roData,
            diag,
            c"Box[iref] SingleItemTypeReference".as_ptr(),
        );
        let mut fromID: u32 = 0;
        if version as i32 == 0 {
            let mut tmp: u16 = 0;
            if avifROStreamReadU16(&mut refStream, &mut tmp) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            fromID = tmp as u32;
        } else if avifROStreamReadU32(&mut refStream, &mut fromID) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let result__: avifResult = avifCheckItemID(c"iref".as_ptr(), fromID, diag);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        let mut item: *mut avifDecoderItem = core::ptr::null_mut();
        let result___0: avifResult = avifMetaFindOrCreateItem(meta, fromID, &mut item);
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
        if memcmp(
            irefHeader.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"dimg".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if (*item).hasDimgFrom != 0 {
                avifDiagnosticsPrintf(
                    diag,
                    c"Box[iinf] contains duplicate boxes of type 'dimg' with the same from_item_ID value %u".as_ptr(),
                    fromID,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            (*item).hasDimgFrom = AVIF_TRUE;
        }
        let mut referenceCount: u16 = 0;
        if avifROStreamReadU16(&mut refStream, &mut referenceCount) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let mut refIndex: u16 = 0;
        while (refIndex as i32) < referenceCount as i32 {
            let mut toID: u32 = 0;
            if version as i32 == 0 {
                let mut tmp_0: u16 = 0;
                if avifROStreamReadU16(&mut refStream, &mut tmp_0) == 0 {
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                toID = tmp_0 as u32;
            } else if avifROStreamReadU32(&mut refStream, &mut toID) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let result___1: avifResult = avifCheckItemID(c"iref".as_ptr(), toID, diag);
            if result___1 != AVIF_RESULT_OK {
                return result___1;
            }
            if memcmp(
                irefHeader.type_0.as_mut_ptr() as *const core::ffi::c_void,
                c"thmb".as_ptr() as *const core::ffi::c_void,
                4,
            ) == 0
                || memcmp(
                    irefHeader.type_0.as_mut_ptr() as *const core::ffi::c_void,
                    c"auxl".as_ptr() as *const core::ffi::c_void,
                    4,
                ) == 0
                || memcmp(
                    irefHeader.type_0.as_mut_ptr() as *const core::ffi::c_void,
                    c"cdsc".as_ptr() as *const core::ffi::c_void,
                    4,
                ) == 0
                || memcmp(
                    irefHeader.type_0.as_mut_ptr() as *const core::ffi::c_void,
                    c"prem".as_ptr() as *const core::ffi::c_void,
                    4,
                ) == 0
            {
                let result___2: avifResult =
                    status((*item).references.push(irefHeader.type_0, toID));
                if result___2 != AVIF_RESULT_OK {
                    return result___2;
                }
            } else if memcmp(
                irefHeader.type_0.as_mut_ptr() as *const core::ffi::c_void,
                c"dimg".as_ptr() as *const core::ffi::c_void,
                4,
            ) == 0
            {
                let mut dimgInput: *mut avifDecoderItem = core::ptr::null_mut();
                let result___3: avifResult = avifMetaFindOrCreateItem(meta, toID, &mut dimgInput);
                if result___3 != AVIF_RESULT_OK {
                    return result___3;
                }
                if avifIsDimgInput(item, toID, core::ptr::null_mut()) != 0 {
                    return AVIF_RESULT_INVALID_IMAGE_GRID;
                }
                let result___4: avifResult = avifAddDimgInput(item, dimgInput);
                if result___4 != AVIF_RESULT_OK {
                    return result___4;
                }
            }
            refIndex = refIndex.wrapping_add(1);
        }
        if avifROStreamSkip(&mut s, irefHeader.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseGroupsListBox(
    meta: *mut avifMeta,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut s: avifROStream = avifROStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
        diag: core::ptr::null_mut(),
        diagContext: core::ptr::null(),
    };
    let mut s_roData: avifROData = avifROData {
        data: core::ptr::null(),
        size: 0,
    };
    s_roData.data = raw;
    s_roData.size = rawLen;
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[grpl]".as_ptr());
    while avifROStreamHasBytesLeft(&s, 1) != 0 {
        let mut groupHeader: avifBoxHeader = avifBoxHeader {
            isSizeZeroBox: 0,
            size: 0,
            type_0: [0; 4],
            usertype: [0; 16],
        };
        if avifROStreamReadBoxHeader(&mut s, &mut groupHeader) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let mut groupStream: avifROStream = avifROStream {
            raw: core::ptr::null_mut(),
            offset: 0,
            numUsedBitsInPartialByte: 0,
            diag: core::ptr::null_mut(),
            diagContext: core::ptr::null(),
        };
        let mut groupStream_roData: avifROData = avifROData {
            data: core::ptr::null(),
            size: 0,
        };
        groupStream_roData.data = avifROStreamCurrent(&mut s);
        groupStream_roData.size = groupHeader.size;
        avifROStreamStart(
            &mut groupStream,
            &mut groupStream_roData,
            diag,
            c"Box[grpl] EntityToGroup".as_ptr(),
        );
        if avifROStreamReadVersionAndFlags(
            &mut groupStream,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        ) == 0
        {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let group: *mut avifEntityToGroup = avifArrayPush(
            &mut (*meta).entityToGroups as *mut avifEntityToGroups as *mut core::ffi::c_void,
        ) as *mut avifEntityToGroup;
        if group.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if avifArrayCreate(
            &mut (*group).entityIDs as *mut avifCodecEntityIDs as *mut core::ffi::c_void,
            size_of::<u32>() as u32,
            2,
        ) == 0
        {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        memcpy(
            (*group).groupingType.as_mut_ptr() as *mut core::ffi::c_void,
            groupHeader.type_0.as_mut_ptr() as *const core::ffi::c_void,
            4,
        );
        if avifROStreamReadU32(&mut groupStream, &mut (*group).groupID) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let mut numEntitiesInGroup: u32 = 0;
        if avifROStreamReadU32(&mut groupStream, &mut numEntitiesInGroup) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let mut i: u32 = 0;
        while i < numEntitiesInGroup {
            let entityId: *mut u32 = avifArrayPush(
                &mut (*group).entityIDs as *mut avifCodecEntityIDs as *mut core::ffi::c_void,
            ) as *mut u32;
            if entityId.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            if avifROStreamReadU32(&mut groupStream, entityId) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            i = i.wrapping_add(1);
        }
        if avifROStreamSkip(&mut s, groupHeader.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseMetaBox(
    meta: *mut avifMeta,
    rawOffset: u64,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut s: avifROStream = avifROStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
        diag: core::ptr::null_mut(),
        diagContext: core::ptr::null(),
    };
    let mut s_roData: avifROData = avifROData {
        data: core::ptr::null(),
        size: 0,
    };
    s_roData.data = raw;
    s_roData.size = rawLen;
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[meta]".as_ptr());
    let mut flags: u32 = 0;
    if avifROStreamReadAndEnforceVersion(&mut s, 0, &mut flags) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    (*meta).idatID = (*meta).idatID.wrapping_add(1);
    let mut firstBox: avifBool = AVIF_TRUE;
    let mut uniqueBoxFlags: u32 = 0;
    while avifROStreamHasBytesLeft(&s, 1) != 0 {
        let mut header: avifBoxHeader = avifBoxHeader {
            isSizeZeroBox: 0,
            size: 0,
            type_0: [0; 4],
            usertype: [0; 16],
        };
        if avifROStreamReadBoxHeader(&mut s, &mut header) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if firstBox != 0 {
            if memcmp(
                header.type_0.as_mut_ptr() as *const core::ffi::c_void,
                c"hdlr".as_ptr() as *const core::ffi::c_void,
                4,
            ) == 0
            {
                let content = slice_from_raw(avifROStreamCurrent(&mut s), header.size);
                let handler_type = match boxes::handler(content, &mut diagnostics(diag)) {
                    Ok(handler_type) => handler_type,
                    Err(result) => return result,
                };
                if &handler_type != b"pict" {
                    avifDiagnosticsPrintf(diag, c"Box[hdlr] handler_type is not 'pict'".as_ptr());
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                firstBox = AVIF_FALSE;
            } else {
                avifDiagnosticsPrintf(
                    diag,
                    c"Box[meta] does not have a Box[hdlr] as its first child box".as_ptr(),
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"hdlr".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            avifDiagnosticsPrintf(
                diag,
                c"Box[meta] contains a duplicate unique box of type 'hdlr'".as_ptr(),
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"iloc".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if uniqueBoxSeen(
                &mut uniqueBoxFlags,
                AVIF_UNIQUE_ILOC,
                c"meta".as_ptr(),
                c"iloc".as_ptr(),
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let result__: avifResult =
                avifParseItemLocationBox(meta, avifROStreamCurrent(&mut s), header.size, diag);
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"pitm".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if uniqueBoxSeen(
                &mut uniqueBoxFlags,
                AVIF_UNIQUE_PITM,
                c"meta".as_ptr(),
                c"pitm".as_ptr(),
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if avifParsePrimaryItemBox(meta, avifROStreamCurrent(&mut s), header.size, diag) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"idat".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if uniqueBoxSeen(
                &mut uniqueBoxFlags,
                AVIF_UNIQUE_IDAT,
                c"meta".as_ptr(),
                c"idat".as_ptr(),
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if avifParseItemDataBox(meta, avifROStreamCurrent(&mut s), header.size, diag) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"iprp".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if uniqueBoxSeen(
                &mut uniqueBoxFlags,
                AVIF_UNIQUE_IPRP,
                c"meta".as_ptr(),
                c"iprp".as_ptr(),
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let result___0: avifResult = avifParseItemPropertiesBox(
                meta,
                rawOffset.wrapping_add(avifROStreamOffset(&s) as u64),
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            ) as avifResult;
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"iinf".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if uniqueBoxSeen(
                &mut uniqueBoxFlags,
                AVIF_UNIQUE_IINF,
                c"meta".as_ptr(),
                c"iinf".as_ptr(),
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let result___1: avifResult =
                avifParseItemInfoBox(meta, avifROStreamCurrent(&mut s), header.size, diag);
            if result___1 != AVIF_RESULT_OK {
                return result___1;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"iref".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if uniqueBoxSeen(
                &mut uniqueBoxFlags,
                AVIF_UNIQUE_IREF,
                c"meta".as_ptr(),
                c"iref".as_ptr(),
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let result___2: avifResult =
                avifParseItemReferenceBox(meta, avifROStreamCurrent(&mut s), header.size, diag);
            if result___2 != AVIF_RESULT_OK {
                return result___2;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"grpl".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if uniqueBoxSeen(
                &mut uniqueBoxFlags,
                AVIF_UNIQUE_GRPL,
                c"meta".as_ptr(),
                c"grpl".as_ptr(),
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let result___3: avifResult =
                avifParseGroupsListBox(meta, avifROStreamCurrent(&mut s), header.size, diag);
            if result___3 != AVIF_RESULT_OK {
                return result___3;
            }
        }
        if avifROStreamSkip(&mut s, header.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    if firstBox != 0 {
        avifDiagnosticsPrintf(diag, c"Box[meta] has no child boxes".as_ptr());
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    AVIF_RESULT_OK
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
            let result__: avifResult = avifParseMetaBox(
                (*data).meta,
                boxOffset,
                boxContents.data,
                boxContents.size,
                (*data).diag,
            );
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
            metaSeen = AVIF_TRUE;
            let mut itemIndex: u32 = 0;
            while itemIndex < (*(*data).meta).items.count {
                if memcmp(
                    (**(*(*data).meta).items.item.offset(itemIndex as isize))
                        .type_0
                        .as_mut_ptr() as *const core::ffi::c_void,
                    c"tmap".as_ptr() as *const core::ffi::c_void,
                    4,
                ) == 0
                {
                    tmapSeen = AVIF_TRUE;
                    break;
                } else {
                    itemIndex = itemIndex.wrapping_add(1);
                }
            }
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
                let mut item: *mut avifDecoderItem = core::ptr::null_mut();
                let result__: avifResult =
                    avifMetaFindOrCreateItem((*(*decoder).data).meta, (*sample).itemID, &mut item);
                if result__ != AVIF_RESULT_OK {
                    return result__;
                }
                let maxExtentResult: avifResult =
                    avifDecoderItemMaxExtent(item, sample, &mut sampleExtent);
                if maxExtentResult != AVIF_RESULT_OK {
                    return maxExtentResult;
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
pub(crate) unsafe extern "C" fn avifDecoderPrepareSample(
    decoder: *mut avifDecoder,
    sample: *mut avifDecodeSample,
    partialByteCount: usize,
) -> avifResult {
    if (*sample).data.size == 0 || (*sample).partialData != 0 {
        let mut bytesToRead: usize = (*sample).size;
        if partialByteCount != 0 && bytesToRead > partialByteCount {
            bytesToRead = partialByteCount;
        }
        if (*sample).itemID != 0 {
            let mut item: *mut avifDecoderItem = core::ptr::null_mut();
            let result__: avifResult =
                avifMetaFindOrCreateItem((*(*decoder).data).meta, (*sample).itemID, &mut item);
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
            let mut itemContents: avifROData = avifROData {
                data: core::ptr::null(),
                size: 0,
            };
            let offset: usize = (*sample).offset as usize;
            let readResult: avifResult = avifDecoderItemRead(
                item,
                (*decoder).io,
                &mut itemContents,
                offset,
                bytesToRead,
                &raw mut (*decoder).diag,
            );
            if readResult != AVIF_RESULT_OK {
                return readResult;
            }
            (*sample).data = itemContents;
            (*sample).ownsData = AVIF_FALSE;
            (*sample).partialData = (*item).partialMergedExtents;
        } else {
            let mut sampleContents: avifROData = avifROData {
                data: core::ptr::null(),
                size: 0,
            };
            if (*(*decoder).io).sizeHint > 0 && (*sample).offset > (*(*decoder).io).sizeHint {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let readResult_0: avifResult =
                (*(*decoder).io).read.expect("non-null function pointer")(
                    (*decoder).io as *mut avifIO,
                    0,
                    (*sample).offset,
                    bytesToRead,
                    &mut sampleContents,
                );
            if readResult_0 != AVIF_RESULT_OK {
                return readResult_0;
            }
            if sampleContents.size != bytesToRead {
                return AVIF_RESULT_TRUNCATED_DATA;
            }
            (*sample).ownsData = ((*(*decoder).io).persistent == 0) as i32 as avifBool;
            (*sample).partialData = (bytesToRead != (*sample).size) as i32 as avifBool;
            if (*(*decoder).io).persistent != 0 {
                (*sample).data = sampleContents;
            } else {
                let result___0: avifResult = avifRWDataSet(
                    &mut (*sample).data as *mut avifROData as *mut avifRWData,
                    sampleContents.data,
                    sampleContents.size,
                );
                if result___0 != AVIF_RESULT_OK {
                    return result___0;
                }
            }
        }
    }
    AVIF_RESULT_OK
}
pub(crate) unsafe extern "C" fn avifDecoderItemShouldBeSkipped(
    item: *const avifDecoderItem,
) -> avifBool {
    ((*item).size == 0
        || (*item).hasUnsupportedEssentialProperty != 0
        || codec_type(&(*item).type_0) == AVIF_CODEC_TYPE_UNKNOWN
            && memcmp(
                (*item).type_0.as_ptr() as *const core::ffi::c_void,
                c"grid".as_ptr() as *const core::ffi::c_void,
                4,
            ) != 0
        || (*item).references.contains_kind(b"thmb")) as i32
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
    let data: *mut avifDecoderData = (*decoder).data as *mut avifDecoderData;
    let mut itemIndex: u32 = 0;
    while itemIndex < (*(*data).meta).items.count {
        let item: *mut avifDecoderItem = *(*(*data).meta).items.item.offset(itemIndex as isize);
        if avifDecoderItemShouldBeSkipped(item) == 0 {
            if let Some(&SpatialExtents { width, height }) = (*item).properties.spatial_extents() {
                (*item).width = width;
                (*item).height = height;
                if (*item).width == 0 || (*item).height == 0 {
                    avifDiagnosticsPrintf(
                        (*data).diag,
                        c"Item ID [%u] has an invalid size [%ux%u]".as_ptr(),
                        (*item).id,
                        (*item).width,
                        (*item).height,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                if avifDimensionsTooLarge(
                    (*item).width,
                    (*item).height,
                    (*decoder).imageSizeLimit,
                    (*decoder).imageDimensionLimit,
                ) != 0
                {
                    avifDiagnosticsPrintf(
                        (*data).diag,
                        c"Item ID [%u] dimensions are too large [%ux%u]".as_ptr(),
                        (*item).id,
                        (*item).width,
                        (*item).height,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
            } else {
                if (*item).properties.is_alpha() {
                    if (*decoder).strictFlags & AVIF_STRICT_ALPHA_ISPE_REQUIRED != 0 {
                        avifDiagnosticsPrintf(
                            (*data).diag,
                            c"[Strict] Alpha auxiliary image item ID [%u] is missing a mandatory ispe property".as_ptr(),
                            (*item).id,
                        );
                        return AVIF_RESULT_BMFF_PARSE_FAILED;
                    }
                } else {
                    avifDiagnosticsPrintf(
                        (*data).diag,
                        c"Item ID [%u] is missing a mandatory ispe property".as_ptr(),
                        (*item).id,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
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
            avifGetConfigurationPropertyName((*tile).codecType),
        );
        return AVIF_RESULT_NO_CODEC_AVAILABLE;
    } else if choice != AVIF_CODEC_CHOICE_AUTO && codecTypeFromChoice != (*tile).codecType {
        avifDiagnosticsPrintf(
            diag,
            c"Tile type is %s but incompatible %s codec was explicitly set as decoding implementation".as_ptr(),
            avifGetConfigurationPropertyName((*tile).codecType),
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
pub(crate) unsafe extern "C" fn avifMetaFindColorItem(meta: *mut avifMeta) -> *mut avifDecoderItem {
    let mut itemIndex: u32 = 0;
    while itemIndex < (*meta).items.count {
        let item: *mut avifDecoderItem = *(*meta).items.item.offset(itemIndex as isize);
        if avifDecoderItemShouldBeSkipped(item) == 0 {
            if (*item).id == (*meta).primaryItemID {
                return item;
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    core::ptr::null_mut()
}
pub(crate) unsafe fn avifDecoderItemIsAlphaAux(
    item: *const avifDecoderItem,
    colorItemId: u32,
) -> avifBool {
    let item = &*item;
    (item.references.contains(b"auxl", colorItemId) && item.properties.is_alpha()).into()
}
unsafe extern "C" fn avifMetaFindAlphaItem(
    meta: *mut avifMeta,
    colorItem: *const avifDecoderItem,
    colorInfo: *const avifTileInfo,
    alphaItem: *mut *mut avifDecoderItem,
    alphaInfo: *mut avifTileInfo,
    isAlphaItemInInput: *mut avifBool,
) -> avifResult {
    let mut itemIndex: u32 = 0;
    while itemIndex < (*meta).items.count {
        let item: *mut avifDecoderItem = *(*meta).items.item.offset(itemIndex as isize);
        if avifDecoderItemShouldBeSkipped(item) == 0 {
            if avifDecoderItemIsAlphaAux(item, (*colorItem).id) != 0 {
                *alphaItem = item;
                *isAlphaItemInInput = AVIF_TRUE;
                return AVIF_RESULT_OK;
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    if memcmp(
        (*colorItem).type_0.as_ptr() as *const core::ffi::c_void,
        c"grid".as_ptr() as *const core::ffi::c_void,
        4,
    ) != 0
    {
        *alphaItem = core::ptr::null_mut();
        *isAlphaItemInInput = AVIF_FALSE;
        return AVIF_RESULT_OK;
    }
    let tileCount: u32 = (*colorInfo)
        .grid
        .rows
        .wrapping_mul((*colorInfo).grid.columns);
    if tileCount == 0 {
        *alphaItem = core::ptr::null_mut();
        *isAlphaItemInInput = AVIF_FALSE;
        return AVIF_RESULT_OK;
    }
    let dimgIdxToAlphaItemIdx: *mut u32 =
        avifAlloc((tileCount as usize).wrapping_mul(size_of::<u32>())) as *mut u32;
    if dimgIdxToAlphaItemIdx.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let itemIndexNotSet: u32 = u32::MAX;
    let mut dimgIdx: u32 = 0;
    while dimgIdx < tileCount {
        *dimgIdxToAlphaItemIdx.offset(dimgIdx as isize) = itemIndexNotSet;
        dimgIdx = dimgIdx.wrapping_add(1);
    }
    let mut alphaItemCount: u32 = 0;
    let mut i: u32 = 0;
    while i < (*meta).items.count {
        let item_0: *const avifDecoderItem = *(*meta).items.item.offset(i as isize);
        let mut colorTileIdx: u32 = 0;
        if avifIsDimgInput(colorItem, (*item_0).id, &mut colorTileIdx) != 0 {
            let mut seenAlphaForCurrentItem: avifBool = AVIF_FALSE;
            let mut j: u32 = 0;
            while j < (*meta).items.count {
                let auxlItem: *mut avifDecoderItem = *(*meta).items.item.offset(j as isize);
                if avifDecoderItemIsAlphaAux(auxlItem, (*item_0).id) != 0 {
                    if seenAlphaForCurrentItem != 0
                        || colorTileIdx >= tileCount
                        || *dimgIdxToAlphaItemIdx.offset(colorTileIdx as isize) != itemIndexNotSet
                    {
                        avifFree(dimgIdxToAlphaItemIdx as *mut core::ffi::c_void);
                        return AVIF_RESULT_INVALID_IMAGE_GRID;
                    }
                    *dimgIdxToAlphaItemIdx.offset(colorTileIdx as isize) = j;
                    alphaItemCount = alphaItemCount.wrapping_add(1);
                    seenAlphaForCurrentItem = AVIF_TRUE;
                }
                j = j.wrapping_add(1);
            }
            if seenAlphaForCurrentItem == 0 {
                avifFree(dimgIdxToAlphaItemIdx as *mut core::ffi::c_void);
                *alphaItem = core::ptr::null_mut();
                *isAlphaItemInInput = AVIF_FALSE;
                return AVIF_RESULT_OK;
            }
        }
        i = i.wrapping_add(1);
    }
    if alphaItemCount != tileCount {
        avifFree(dimgIdxToAlphaItemIdx as *mut core::ffi::c_void);
        return AVIF_RESULT_INVALID_IMAGE_GRID;
    }
    let mut result: avifResult = AVIF_RESULT_OK;
    if (*meta).items.count >= u32::MAX.wrapping_sub(1) {
        result = AVIF_RESULT_DECODE_ALPHA_FAILED;
    } else {
        let mut newItemID: u32 = 0;
        let mut isUsed: avifBool = 0;
        loop {
            newItemID = newItemID.wrapping_add(1);
            isUsed = AVIF_FALSE;
            let mut i_0: u32 = 0;
            while i_0 < (*meta).items.count {
                if (**(*meta).items.item.offset(i_0 as isize)).id == newItemID {
                    isUsed = AVIF_TRUE;
                    break;
                } else {
                    i_0 = i_0.wrapping_add(1);
                }
            }
            if !(isUsed != 0 && newItemID != 0) {
                break;
            }
        }
        result = avifMetaFindOrCreateItem(meta, newItemID, alphaItem);
    }
    if result != AVIF_RESULT_OK {
        avifFree(dimgIdxToAlphaItemIdx as *mut core::ffi::c_void);
        return result;
    }
    memcpy(
        (**alphaItem).type_0.as_mut_ptr() as *mut core::ffi::c_void,
        c"grid".as_ptr() as *const core::ffi::c_void,
        4,
    );
    (**alphaItem).width = (*colorItem).width;
    (**alphaItem).height = (*colorItem).height;
    let mut dimgIdx_0: u32 = 0;
    while dimgIdx_0 < tileCount {
        if *dimgIdxToAlphaItemIdx.offset(dimgIdx_0 as isize) >= (*meta).items.count {
            avifFree(dimgIdxToAlphaItemIdx as *mut core::ffi::c_void);
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let alphaTileItem: *mut avifDecoderItem = *(*meta)
            .items
            .item
            .offset(*dimgIdxToAlphaItemIdx.offset(dimgIdx_0 as isize) as isize);
        let addResult: avifResult = avifAddDimgInput(*alphaItem, alphaTileItem);
        if addResult != AVIF_RESULT_OK {
            avifFree(dimgIdxToAlphaItemIdx as *mut core::ffi::c_void);
            return addResult;
        }
        dimgIdx_0 = dimgIdx_0.wrapping_add(1);
    }
    avifFree(dimgIdxToAlphaItemIdx as *mut core::ffi::c_void);
    *isAlphaItemInInput = AVIF_FALSE;
    (*alphaInfo).grid = (*colorInfo).grid;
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
unsafe extern "C" fn avifDecoderDataFindToneMappedImageItem(
    data: *const avifDecoderData,
    colorItem: *const avifDecoderItem,
    toneMappedImageItem: *mut *mut avifDecoderItem,
    gainMapItemID: *mut u32,
) -> avifResult {
    let mut itemIndex: u32 = 0;
    while itemIndex < (*(*data).meta).items.count {
        let item: *mut avifDecoderItem = *(*(*data).meta).items.item.offset(itemIndex as isize);
        if !((*item).size == 0
            || (*item).hasUnsupportedEssentialProperty != 0
            || (*item).references.contains_kind(b"thmb"))
        {
            if memcmp(
                (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
                c"tmap".as_ptr() as *const core::ffi::c_void,
                4,
            ) == 0
            {
                let mut dimgItemIDs: [u32; 2] = [0, 0];
                let mut numDimgItemIDs: u32 = 0;
                let mut otherItemIndex: u32 = 0;
                while otherItemIndex < (*(*data).meta).items.count {
                    let otherItem: *mut avifDecoderItem =
                        *(*(*data).meta).items.item.offset(otherItemIndex as isize);
                    let mut otherDimgIdx: u32 = 0;
                    if avifIsDimgInput(item, (*otherItem).id, &mut otherDimgIdx) != 0 {
                        if otherDimgIdx < 2 {
                            if dimgItemIDs[otherDimgIdx as usize] != 0 {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            dimgItemIDs[otherDimgIdx as usize] = (*otherItem).id;
                        }
                        numDimgItemIDs = numDimgItemIDs.wrapping_add(1);
                    }
                    otherItemIndex = otherItemIndex.wrapping_add(1);
                }
                if numDimgItemIDs != 2 || dimgItemIDs[0] == 0 || dimgItemIDs[1] == 0 {
                    avifDiagnosticsPrintf(
                        (*data).diag,
                        c"box[dimg] for 'tmap' item %d must have exactly 2 entries with distinct ids".as_ptr(),
                        (*item).id,
                    );
                    return AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
                }
                if dimgItemIDs[0] == (*colorItem).id {
                    *toneMappedImageItem = item;
                    *gainMapItemID = dimgItemIDs[1];
                    return AVIF_RESULT_OK;
                }
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    *toneMappedImageItem = core::ptr::null_mut();
    *gainMapItemID = 0;
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifIsPreferredAlternativeTo(
    data: *const avifDecoderData,
    id1: u32,
    id2: u32,
) -> avifBool {
    let mut i: u32 = 0;
    while i < (*(*data).meta).entityToGroups.count {
        let group: *mut avifEntityToGroup =
            (*(*data).meta).entityToGroups.groups.offset(i as isize);
        if memcmp(
            (*group).groupingType.as_mut_ptr() as *const core::ffi::c_void,
            c"altr".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let mut id1Found: avifBool = AVIF_FALSE;
            let mut j: u32 = 0;
            while j < (*group).entityIDs.count {
                if *(*group).entityIDs.ids.offset(j as isize) == id1 {
                    id1Found = AVIF_TRUE;
                } else if *(*group).entityIDs.ids.offset(j as isize) == id2 {
                    return id1Found;
                }
                j = j.wrapping_add(1);
            }
        }
        i = i.wrapping_add(1);
    }
    AVIF_FALSE
}
unsafe extern "C" fn avifDecoderFindGainMapItem(
    decoder: *const avifDecoder,
    colorItem: *const avifDecoderItem,
    gainMapItem: *mut *mut avifDecoderItem,
    gainMapCodecType: *mut avifCodecType,
) -> avifResult {
    *gainMapItem = core::ptr::null_mut();
    *gainMapCodecType = AVIF_CODEC_TYPE_UNKNOWN;
    let data: *mut avifDecoderData = (*decoder).data as *mut avifDecoderData;
    let mut gainMapItemID: u32 = 0;
    let mut toneMappedImageItemTmp: *mut avifDecoderItem = core::ptr::null_mut();
    let result__: avifResult = avifDecoderDataFindToneMappedImageItem(
        data,
        colorItem,
        &mut toneMappedImageItemTmp,
        &mut gainMapItemID,
    );
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    if toneMappedImageItemTmp.is_null() || gainMapItemID == 0 {
        return AVIF_RESULT_OK;
    }
    if avifIsPreferredAlternativeTo(data, (*toneMappedImageItemTmp).id, (*colorItem).id) == 0 {
        return AVIF_RESULT_OK;
    }
    let mut tmapData: avifROData = avifROData {
        data: core::ptr::null(),
        size: 0,
    };
    let result___0: avifResult = avifDecoderItemRead(
        toneMappedImageItemTmp,
        (*decoder).io,
        &mut tmapData,
        0,
        0,
        (*data).diag,
    );
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let mut gainMapTmp: avifGainMap = avifGainMap {
        image: core::ptr::null_mut(),
        gainMapMin: [avifSignedFraction { n: 0, d: 0 }; 3],
        gainMapMax: [avifSignedFraction { n: 0, d: 0 }; 3],
        gainMapGamma: [avifUnsignedFraction { n: 0, d: 0 }; 3],
        baseOffset: [avifSignedFraction { n: 0, d: 0 }; 3],
        alternateOffset: [avifSignedFraction { n: 0, d: 0 }; 3],
        baseHdrHeadroom: avifUnsignedFraction { n: 0, d: 0 },
        alternateHdrHeadroom: avifUnsignedFraction { n: 0, d: 0 },
        useBaseColorSpace: 0,
        altICC: avifRWData {
            data: core::ptr::null_mut(),
            size: 0,
        },
        altColorPrimaries: 0,
        altTransferCharacteristics: 0,
        altMatrixCoefficients: 0,
        altYUVRange: AVIF_RANGE_LIMITED,
        altDepth: 0,
        altPlaneCount: 0,
        altCLLI: avifContentLightLevelInformationBox {
            maxCLL: 0,
            maxPALL: 0,
        },
    };
    avifGainMapSetDefaults(&mut gainMapTmp);
    let mut result: avifResult =
        avifParseToneMappedImageBox(&mut gainMapTmp, tmapData.as_slice(), (*data).diag);
    if result == AVIF_RESULT_NOT_IMPLEMENTED {
        return AVIF_RESULT_OK;
    }
    let result___1: avifResult = result;
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    let mut gainMapItemTmp: *mut avifDecoderItem = core::ptr::null_mut();
    let result___2: avifResult =
        avifMetaFindOrCreateItem((*data).meta, gainMapItemID, &mut gainMapItemTmp);
    if result___2 != AVIF_RESULT_OK {
        return result___2;
    }
    if avifDecoderItemShouldBeSkipped(gainMapItemTmp) != 0 {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut gainMapCodecTypeTmp: avifCodecType = AVIF_CODEC_TYPE_UNKNOWN;
    result = avifDecoderItemReadAndParse(
        decoder,
        gainMapItemTmp,
        AVIF_TRUE,
        &mut (*(*data)
            .tileInfos
            .as_mut_ptr()
            .offset(AVIF_ITEM_GAIN_MAP as i32 as isize))
        .grid,
        &mut gainMapCodecTypeTmp,
    );
    if result == AVIF_RESULT_NOT_IMPLEMENTED {
        return AVIF_RESULT_OK;
    }
    let result___3: avifResult = result;
    if result___3 != AVIF_RESULT_OK {
        return result___3;
    }
    result = avifReadColorProperties(
        (*decoder).io,
        &(*toneMappedImageItemTmp).properties,
        if (*decoder).ignoreICC != 0 {
            core::ptr::null_mut()
        } else {
            &mut gainMapTmp.altICC
        },
        &mut gainMapTmp.altColorPrimaries,
        &mut gainMapTmp.altTransferCharacteristics,
        &mut gainMapTmp.altMatrixCoefficients,
        &mut gainMapTmp.altYUVRange,
        core::ptr::null_mut(),
    );
    if result != AVIF_RESULT_OK {
        avifRWDataFree(&mut gainMapTmp.altICC);
        return result;
    }
    let properties = &(*toneMappedImageItemTmp).properties;
    if let Some(clli) = properties.content_light_level() {
        gainMapTmp.altCLLI = *clli;
    }
    if let Some(pixi) = properties.pixel_information() {
        gainMapTmp.altPlaneCount = pixi.plane_count.into();
        gainMapTmp.altDepth = pixi.depth.into();
    }
    let Some(ispe) = properties.spatial_extents() else {
        avifDiagnosticsPrintf(
            (*data).diag,
            c"Box[tmap] missing mandatory ispe property".as_ptr(),
        );
        avifRWDataFree(&mut gainMapTmp.altICC);
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    };
    if ispe.width != (*colorItem).width || ispe.height != (*colorItem).height {
        avifDiagnosticsPrintf(
            (*data).diag,
            c"Box[tmap] ispe property width/height does not match base image".as_ptr(),
        );
        avifRWDataFree(&mut gainMapTmp.altICC);
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if properties.pixel_aspect_ratio().is_some()
        || properties.clean_aperture().is_some()
        || properties.rotation().is_some()
        || properties.mirror().is_some()
    {
        avifDiagnosticsPrintf(
            (*data).diag,
            c"Box[tmap] 'pasp', 'clap', 'irot' and 'imir' properties must be associated with base and gain map items instead of 'tmap'".as_ptr(),
        );
        avifRWDataFree(&mut gainMapTmp.altICC);
        return AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
    }
    let mut colorPrimaries: avifColorPrimaries = AVIF_COLOR_PRIMARIES_UNSPECIFIED;
    let mut transferCharacteristics: avifTransferCharacteristics =
        AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED;
    let mut matrixCoefficients: avifMatrixCoefficients = AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED;
    let mut yuvRange: avifRange = AVIF_RANGE_FULL;
    let mut cicpSet: avifBool = AVIF_FALSE;
    result = avifReadColorNclxProperty(
        &(*gainMapItemTmp).properties,
        &mut colorPrimaries,
        &mut transferCharacteristics,
        &mut matrixCoefficients,
        &mut yuvRange,
        &mut cicpSet,
    );
    if result != AVIF_RESULT_OK {
        avifRWDataFree(&mut gainMapTmp.altICC);
        return result;
    }
    (*(*decoder).image).gainMap = avifGainMapCreate();
    if (*(*decoder).image).gainMap.is_null() {
        avifRWDataFree(&mut gainMapTmp.altICC);
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_GAIN_MAP != 0 {
        let image: *mut avifImage = avifImageCreateEmpty();
        if image.is_null() {
            avifRWDataFree(&mut gainMapTmp.altICC);
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if cicpSet != 0 {
            (*image).colorPrimaries = colorPrimaries;
            (*image).transferCharacteristics = transferCharacteristics;
            (*image).matrixCoefficients = matrixCoefficients;
            (*image).yuvRange = yuvRange;
        }
        gainMapTmp.image = image as *mut avifImage;
    }
    *(*(*decoder).image).gainMap = gainMapTmp;
    *gainMapItem = gainMapItemTmp;
    *gainMapCodecType = gainMapCodecTypeTmp;
    AVIF_RESULT_OK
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
unsafe extern "C" fn avifDecoderDataFindSampleTransformImageItem(
    data: *mut avifDecoderData,
) -> *mut avifDecoderItem {
    let mut itemIndex: u32 = 0;
    while itemIndex < (*(*data).meta).items.count {
        let item: *mut avifDecoderItem = *(*(*data).meta).items.item.offset(itemIndex as isize);
        if memcmp(
            (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"sato".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
            && (*item).id != (*(*data).meta).primaryItemID
            && (*item).size != 0
            && (*item).hasUnsupportedEssentialProperty == 0
            && !(*item).references.contains_kind(b"thmb")
            && avifIsPreferredAlternativeTo(data, (*item).id, (*(*data).meta).primaryItemID) != 0
        {
            return item;
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    core::ptr::null_mut()
}
unsafe extern "C" fn avifDecoderGenerateImageTiles(
    decoder: *mut avifDecoder,
    info: *mut avifTileInfo,
    item: *mut avifDecoderItem,
    itemCategory: avifItemCategory,
) -> avifResult {
    let previousTileCount: u32 = (*(*decoder).data).tiles.count;
    if (*info).grid.rows > 0 && (*info).grid.columns > 0 {
        let numTiles: u32 = (*info).grid.rows.wrapping_mul((*info).grid.columns);
        let dimgIdxToItemIdx: *mut u32 =
            avifAlloc((numTiles as usize).wrapping_mul(size_of::<u32>())) as *mut u32;
        if dimgIdxToItemIdx.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let mut result: avifResult =
            avifFillDimgIdxToItemIdxArray(dimgIdxToItemIdx, numTiles, item);
        if result == AVIF_RESULT_OK {
            result = avifDecoderGenerateImageGridTiles(
                decoder,
                item,
                itemCategory,
                dimgIdxToItemIdx,
                numTiles,
            );
        }
        avifFree(dimgIdxToItemIdx as *mut core::ffi::c_void);
        let result__: avifResult = result;
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
    } else {
        if (*item).size == 0 {
            return AVIF_RESULT_MISSING_IMAGE_ITEM;
        }
        let codecType: avifCodecType = codec_type(&(*item).type_0);
        if codecType == AVIF_CODEC_TYPE_UNKNOWN {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let tile: *mut avifTile = avifDecoderDataCreateTile(
            (*decoder).data as *mut avifDecoderData,
            codecType,
            (*item).width,
            (*item).height,
            avifDecoderItemOperatingPoint(item),
        );
        if tile.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let result___0: avifResult = avifCodecDecodeInputFillFromDecoderItem(
            (*tile).input,
            item,
            (*decoder).allowProgressive,
            (*decoder).imageCountLimit,
            (*(*decoder).io).sizeHint,
            &raw mut (*decoder).diag,
        );
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
        (*(*tile).input).itemCategory = itemCategory;
    }
    (*info).tileCount = (*(*decoder).data)
        .tiles
        .count
        .wrapping_sub(previousTileCount);
    AVIF_RESULT_OK
}
unsafe fn avifReadCodecConfigProperty(
    image: *mut avifImage,
    properties: *const Properties,
) -> avifResult {
    let Some(config) = (*properties).codec_configuration() else {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    };
    (*image).depth = avifCodecConfigurationBoxGetDepth(config);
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
    avifDiagnosticsClearError(&raw mut (*decoder).diag);
    let data: *mut avifDecoderData = (*decoder).data as *mut avifDecoderData;
    if data.is_null() {
        return AVIF_RESULT_OK;
    }
    let mut c: i32 = 0;
    while c < AVIF_ITEM_CATEGORY_COUNT as i32 {
        memset(
            &mut (*(*data).tileInfos.as_mut_ptr().offset(c as isize)).grid as *mut avifImageGrid
                as *mut core::ffi::c_void,
            0,
            size_of::<avifImageGrid>(),
        );
        c += 1;
    }
    avifDecoderDataClearTiles(data);
    (*data).sampleTransformNumInputImageItems = 0;
    avifArrayDestroy(
        &mut (*(*data).meta).sampleTransformExpression as *mut avifSampleTransformExpression
            as *mut core::ffi::c_void,
    );
    (*(*data).meta).sampleTransformDepth = 0;
    if !(*decoder).image.is_null() {
        avifImageDestroy((*decoder).image);
    }
    (*decoder).image = avifImageCreateEmpty();
    if (*decoder).image.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*decoder).progressiveState = AVIF_PROGRESSIVE_STATE_UNAVAILABLE;
    (*data).cicpSet = AVIF_FALSE;
    memset(
        &mut (*decoder).ioStats as *mut avifIOStats as *mut core::ffi::c_void,
        0,
        size_of::<avifIOStats>(),
    );
    if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_COLOR_AND_ALPHA
        == AVIF_IMAGE_CONTENT_ALPHA
    {
        avifDiagnosticsPrintf(
            &raw mut (*decoder).diag,
            c"imageContentToDecode set to only alpha is not supported".as_ptr(),
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    (*data).sourceTrack = None;
    if (*decoder).requestedSource == AVIF_DECODER_SOURCE_AUTO {
        if memcmp(
            (*data).majorBrand.as_mut_ptr() as *const core::ffi::c_void,
            c"avis".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            (*data).source = AVIF_DECODER_SOURCE_TRACKS;
        } else if memcmp(
            (*data).majorBrand.as_mut_ptr() as *const core::ffi::c_void,
            c"avif".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            (*data).source = AVIF_DECODER_SOURCE_PRIMARY_ITEM;
        } else if !(*data).tracks.is_empty() {
            (*data).source = AVIF_DECODER_SOURCE_TRACKS;
        } else {
            (*data).source = AVIF_DECODER_SOURCE_PRIMARY_ITEM;
        }
    } else {
        (*data).source = (*decoder).requestedSource;
    }
    let mut colorCodecType: avifCodecType = AVIF_CODEC_TYPE_UNKNOWN;
    let mut colorProperties: *const Properties = core::ptr::null();
    let mut alphaProperties: *const Properties = core::ptr::null();
    let mut gainMapProperties: *const Properties = core::ptr::null();
    if (*data).source == AVIF_DECODER_SOURCE_TRACKS {
        // Nothing changes the tracks after `avifParse`.
        let tracks = &(*data).tracks;
        let colorTrack = tracks.iter().enumerate().find_map(|(index, track)| {
            let table = track.usable_sample_table()?;
            let (codec, properties) = table.codec()?;
            (!track.references.contains_kind(b"auxl"))
                .then_some((index, track, table, codec, properties))
        });
        let Some((colorTrackIndex, colorTrack, colorTable, codec, properties)) = colorTrack else {
            avifDiagnosticsPrintf(
                &raw mut (*decoder).diag,
                c"Failed to find AV1 color track".as_ptr(),
            );
            return AVIF_RESULT_NO_CONTENT;
        };
        colorCodecType = codec;
        colorProperties = properties;
        let findResult: avifResult =
            avifDecoderFindMetadata(decoder, colorTrack.meta.as_ptr(), (*decoder).image, 0);
        if findResult != AVIF_RESULT_OK {
            return findResult;
        }
        let alphaTrack = tracks.iter().find_map(|track| {
            let table = track.usable_sample_table()?;
            let (codec, properties) = table.codec()?;
            let mayBeAlpha = properties
                .auxiliary_type()
                .is_none_or(|value| value.is_alpha);
            (mayBeAlpha && track.references.contains(b"auxl", colorTrack.id))
                .then_some((track, table, codec, properties))
        });
        if let Some((_, _, _, properties)) = alphaTrack {
            alphaProperties = properties;
        }
        let operatingPoint: u8 = 0;
        let mut colorTile: *mut avifTile = core::ptr::null_mut();
        if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_COLOR != 0 {
            colorTile = avifDecoderDataCreateTile(
                data,
                colorCodecType,
                colorTrack.width,
                colorTrack.height,
                operatingPoint,
            );
            if colorTile.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            let result__: avifResult = avifCodecDecodeInputFillFromSampleTable(
                (*colorTile).input,
                colorTable,
                (*decoder).imageCountLimit,
                (*(*decoder).io).sizeHint,
                (*data).diag,
            );
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
            (*data).tileInfos[AVIF_ITEM_COLOR as i32 as usize].tileCount = 1;
        }
        if let Some((alphaTrack, alphaTable, alphaCodecType, _)) =
            alphaTrack.filter(|_| (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_ALPHA != 0)
        {
            let alphaTile: *mut avifTile = avifDecoderDataCreateTile(
                data,
                alphaCodecType,
                alphaTrack.width,
                alphaTrack.height,
                operatingPoint,
            );
            if alphaTile.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            let result___0: avifResult = avifCodecDecodeInputFillFromSampleTable(
                (*alphaTile).input,
                alphaTable,
                (*decoder).imageCountLimit,
                (*(*decoder).io).sizeHint,
                (*data).diag,
            );
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
            (*(*alphaTile).input).itemCategory = AVIF_ITEM_ALPHA;
            (*data).tileInfos[AVIF_ITEM_ALPHA as i32 as usize].tileCount = 1;
        }
        (*data).sourceTrack = Some(colorTrackIndex);
        (*decoder).imageIndex = -(1);
        let mut imageCount: u32 = 0;
        if !colorTile.is_null() {
            imageCount = (*(*colorTile).input).samples.count;
        } else {
            match colorTable.sample_count(&mut diagnostics((*data).diag)) {
                Ok(sampleCount) => imageCount = sampleCount,
                Err(result) => return result,
            }
        }
        if imageCount > i32::MAX as u32 {
            avifDiagnosticsPrintf(
                (*data).diag,
                c"Total number of samples exceeds INT_MAX".as_ptr(),
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        (*decoder).imageCount = imageCount as i32;
        (*decoder).timescale = colorTrack.media_timescale as u64;
        (*decoder).durationInTimescales = colorTrack.media_duration;
        if colorTrack.media_timescale != 0 {
            (*decoder).duration =
                (*decoder).durationInTimescales as f64 / colorTrack.media_timescale as f64;
        } else {
            (*decoder).duration = 0.0;
        }
        (*decoder).repetitionCount = colorTrack.repetition_count;
        memset(
            &mut (*decoder).imageTiming as *mut avifImageTiming as *mut core::ffi::c_void,
            0,
            size_of::<avifImageTiming>(),
        );
        (*(*decoder).image).width = colorTrack.width;
        (*(*decoder).image).height = colorTrack.height;
        (*decoder).alphaPresent = alphaTrack.is_some().into();
        (*(*decoder).image).alphaPremultiplied = alphaTrack
            .is_some_and(|(track, ..)| colorTrack.references.contains(b"prem", track.id))
            .into();
    } else {
        if (*(*data).meta).primaryItemID == 0 {
            avifDiagnosticsPrintf(
                &raw mut (*decoder).diag,
                c"Primary item not specified".as_ptr(),
            );
            return AVIF_RESULT_MISSING_IMAGE_ITEM;
        }
        let mut mainItems: [*mut avifDecoderItem; 8] = [core::ptr::null_mut(); 8];
        let mut codecType: [avifCodecType; 8] = [AVIF_CODEC_TYPE_UNKNOWN; 8];
        let mut c_0: i32 = 0;
        while c_0 < AVIF_ITEM_CATEGORY_COUNT as i32 {
            mainItems[c_0 as usize] = core::ptr::null_mut();
            codecType[c_0 as usize] = AVIF_CODEC_TYPE_UNKNOWN;
            c_0 += 1;
        }
        mainItems[AVIF_ITEM_COLOR as i32 as usize] = avifMetaFindColorItem((*data).meta);
        if mainItems[AVIF_ITEM_COLOR as i32 as usize].is_null() {
            avifDiagnosticsPrintf(&raw mut (*decoder).diag, c"Primary item not found".as_ptr());
            return AVIF_RESULT_MISSING_IMAGE_ITEM;
        }
        let result___1: avifResult = avifDecoderItemReadAndParse(
            decoder,
            mainItems[AVIF_ITEM_COLOR as i32 as usize],
            1,
            &mut (*(*data)
                .tileInfos
                .as_mut_ptr()
                .offset(AVIF_ITEM_COLOR as i32 as isize))
            .grid,
            codecType
                .as_mut_ptr()
                .offset(AVIF_ITEM_COLOR as i32 as isize),
        ) as avifResult;
        if result___1 != AVIF_RESULT_OK {
            return result___1;
        }
        colorProperties = &raw const (*mainItems[AVIF_ITEM_COLOR as usize]).properties;
        colorCodecType = codecType[AVIF_ITEM_COLOR as i32 as usize];
        let mut isAlphaItemInInput: avifBool = 0;
        let result___2: avifResult = avifMetaFindAlphaItem(
            (*data).meta,
            mainItems[AVIF_ITEM_COLOR as i32 as usize],
            (*data)
                .tileInfos
                .as_mut_ptr()
                .offset(AVIF_ITEM_COLOR as i32 as isize),
            mainItems
                .as_mut_ptr()
                .offset(AVIF_ITEM_ALPHA as i32 as isize),
            (*data)
                .tileInfos
                .as_mut_ptr()
                .offset(AVIF_ITEM_ALPHA as i32 as isize),
            &mut isAlphaItemInInput,
        ) as avifResult;
        if result___2 != AVIF_RESULT_OK {
            return result___2;
        }
        if !(mainItems[AVIF_ITEM_ALPHA as i32 as usize]).is_null() {
            let result___3: avifResult = avifDecoderItemReadAndParse(
                decoder,
                mainItems[AVIF_ITEM_ALPHA as i32 as usize],
                isAlphaItemInInput,
                &mut (*(*data)
                    .tileInfos
                    .as_mut_ptr()
                    .offset(AVIF_ITEM_ALPHA as i32 as isize))
                .grid,
                codecType
                    .as_mut_ptr()
                    .offset(AVIF_ITEM_ALPHA as i32 as isize),
            ) as avifResult;
            if result___3 != AVIF_RESULT_OK {
                return result___3;
            }
        }
        if (*data).hasCompatibleTmap {
            let mut gainMapItem: *mut avifDecoderItem = core::ptr::null_mut();
            let mut gainMapCodecType: avifCodecType = AVIF_CODEC_TYPE_UNKNOWN;
            let result___4: avifResult = avifDecoderFindGainMapItem(
                decoder,
                mainItems[AVIF_ITEM_COLOR as i32 as usize],
                &mut gainMapItem,
                &mut gainMapCodecType,
            ) as avifResult;
            if result___4 != AVIF_RESULT_OK {
                return result___4;
            }
            if !gainMapItem.is_null()
                && (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_GAIN_MAP != 0
            {
                mainItems[AVIF_ITEM_GAIN_MAP as i32 as usize] = gainMapItem;
                codecType[AVIF_ITEM_GAIN_MAP as i32 as usize] = gainMapCodecType;
            }
        }
        let sampleTransformItem: *mut avifDecoderItem =
            avifDecoderDataFindSampleTransformImageItem(data) as *mut avifDecoderItem;
        if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_COLOR != 0
            && (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_SAMPLE_TRANSFORMS != 0
            && !sampleTransformItem.is_null()
        {
            if (*data).sampleTransformNumInputImageItems as i32 != 0 {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            let mut i: u32 = 0;
            while i < (*(*data).meta).items.count {
                let inputImageItem: *mut avifDecoderItem =
                    *(*(*data).meta).items.item.offset(i as isize);
                if avifIsDimgInput(
                    sampleTransformItem,
                    (*inputImageItem).id,
                    core::ptr::null_mut(),
                ) != 0
                {
                    (*data).sampleTransformNumInputImageItems =
                        (*data).sampleTransformNumInputImageItems.wrapping_add(1);
                }
                i = i.wrapping_add(1);
            }
            if (*data).sampleTransformNumInputImageItems as i32 == 0 {
                avifDiagnosticsPrintf(
                    (*data).diag,
                    c"Box[sato] item %u has no input image items".as_ptr(),
                    (*sampleTransformItem).id,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if (*data).sampleTransformNumInputImageItems as i32 > 32 {
                avifDiagnosticsPrintf(
                    (*data).diag,
                    c"Box[sato] too many input items, format allows up to 32, got %d".as_ptr(),
                    (*data).sampleTransformNumInputImageItems as i32,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if (*data).sampleTransformNumInputImageItems as i32
                > 1 + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
            {
                return AVIF_RESULT_NOT_IMPLEMENTED;
            }
            let mut numExtraInputImageItems: u32 = 0;
            let mut i_0: u32 = 0;
            while i_0 < (*(*data).meta).items.count {
                let inputImageItem_0: *mut avifDecoderItem =
                    *(*(*data).meta).items.item.offset(i_0 as isize);
                let mut inputDimgIdx: u32 = 0;
                if avifIsDimgInput(
                    sampleTransformItem,
                    (*inputImageItem_0).id,
                    &mut inputDimgIdx,
                ) != 0
                {
                    if avifDecoderItemShouldBeSkipped(inputImageItem_0) != 0 {
                        avifDiagnosticsPrintf(
                            (*data).diag,
                            c"Box[sato] input item %u is not a supported image type".as_ptr(),
                            (*inputImageItem_0).id,
                        );
                        return AVIF_RESULT_DECODE_SAMPLE_TRANSFORM_FAILED;
                    }
                    if inputDimgIdx
                        >= (1
                            + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                                - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32))
                            as u32
                    {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    let category: *mut avifItemCategory = (*data)
                        .sampleTransformInputImageItems
                        .as_mut_ptr()
                        .offset(inputDimgIdx as isize);
                    let mut foundItem: avifBool = AVIF_FALSE;
                    let mut c_1: i32 = AVIF_ITEM_COLOR as i32;
                    while c_1 < AVIF_ITEM_CATEGORY_COUNT as i32 {
                        if !(mainItems[c_1 as usize]).is_null()
                            && (*inputImageItem_0).id == (*mainItems[c_1 as usize]).id
                        {
                            *category = c_1 as avifItemCategory;
                            if *category != AVIF_ITEM_COLOR {
                                return AVIF_RESULT_NOT_IMPLEMENTED;
                            }
                            foundItem = AVIF_TRUE;
                            break;
                        } else {
                            c_1 += 1;
                        }
                    }
                    if foundItem == 0 {
                        if numExtraInputImageItems
                            >= (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                                - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                                as u32
                        {
                            return AVIF_RESULT_NOT_IMPLEMENTED;
                        }
                        *category = AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR
                            .wrapping_add(numExtraInputImageItems);
                        let alphaCategory: avifItemCategory =
                            AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA
                                .wrapping_add(numExtraInputImageItems);
                        mainItems[*category as usize] = inputImageItem_0;
                        numExtraInputImageItems = numExtraInputImageItems.wrapping_add(1);
                        let result___5: avifResult = avifDecoderItemReadAndParse(
                            decoder,
                            inputImageItem_0,
                            1,
                            &mut (*(*data).tileInfos.as_mut_ptr().offset(*category as isize)).grid,
                            codecType.as_mut_ptr().offset(*category as isize),
                        ) as avifResult;
                        if result___5 != AVIF_RESULT_OK {
                            return result___5;
                        }
                        if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_ALPHA != 0 {
                            let mut isAlphaInputImageItemInInput: avifBool = AVIF_FALSE;
                            let result___6: avifResult = avifMetaFindAlphaItem(
                                (*data).meta,
                                mainItems[*category as usize],
                                (*data).tileInfos.as_mut_ptr().offset(*category as isize),
                                mainItems.as_mut_ptr().offset(alphaCategory as isize),
                                (*data)
                                    .tileInfos
                                    .as_mut_ptr()
                                    .offset(alphaCategory as isize),
                                &mut isAlphaInputImageItemInInput,
                            )
                                as avifResult;
                            if result___6 != AVIF_RESULT_OK {
                                return result___6;
                            }
                            if mainItems[alphaCategory as usize].is_null()
                                != mainItems[AVIF_ITEM_ALPHA as i32 as usize].is_null()
                            {
                                return AVIF_RESULT_NOT_IMPLEMENTED;
                            }
                            if !(mainItems[alphaCategory as usize]).is_null() {
                                if isAlphaInputImageItemInInput != isAlphaItemInInput {
                                    return AVIF_RESULT_NOT_IMPLEMENTED;
                                }
                                let isPremultiplied = |color, alpha| {
                                    let color: *mut avifDecoderItem = mainItems[color as usize];
                                    let alpha: *mut avifDecoderItem = mainItems[alpha as usize];
                                    (*color).references.contains(b"prem", (*alpha).id)
                                };
                                if isPremultiplied(*category, alphaCategory)
                                    != isPremultiplied(AVIF_ITEM_COLOR, AVIF_ITEM_ALPHA)
                                {
                                    return AVIF_RESULT_NOT_IMPLEMENTED;
                                }
                                let result___7: avifResult = avifDecoderItemReadAndParse(
                                    decoder,
                                    mainItems[alphaCategory as usize],
                                    isAlphaInputImageItemInInput,
                                    &mut (*(*data)
                                        .tileInfos
                                        .as_mut_ptr()
                                        .offset(alphaCategory as isize))
                                    .grid,
                                    codecType.as_mut_ptr().offset(alphaCategory as isize),
                                )
                                    as avifResult;
                                if result___7 != AVIF_RESULT_OK {
                                    return result___7;
                                }
                            }
                        }
                    }
                }
                i_0 = i_0.wrapping_add(1);
            }
            if !((*(*data).meta).sampleTransformExpression.tokens).is_null() {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            let mut satoData: avifROData = avifROData {
                data: core::ptr::null(),
                size: 0,
            };
            let result___8: avifResult = avifDecoderItemRead(
                sampleTransformItem,
                (*decoder).io,
                &mut satoData,
                0,
                0,
                (*data).diag,
            );
            if result___8 != AVIF_RESULT_OK {
                return result___8;
            }
            let result___9: avifResult = avifParseSampleTransformImageBox(
                satoData.as_slice(),
                (*data).sampleTransformNumInputImageItems as u32,
                &mut (*(*data).meta).sampleTransformExpression,
                (*data).diag,
            ) as avifResult;
            if result___9 != AVIF_RESULT_OK {
                return result___9;
            }
            let result___10: avifResult =
                avifDecoderSampleTransformItemValidateProperties(sampleTransformItem, (*data).diag);
            if result___10 != AVIF_RESULT_OK {
                return result___10;
            }
            let Some(pixi) = (*sampleTransformItem).properties.pixel_information() else {
                return AVIF_RESULT_INTERNAL_ERROR;
            };
            (*(*data).meta).sampleTransformDepth = pixi.depth.into();
        }
        let result___11: avifResult = avifDecoderFindMetadata(
            decoder,
            (*data).meta,
            (*decoder).image,
            (*mainItems[AVIF_ITEM_COLOR as i32 as usize]).id,
        ) as avifResult;
        if result___11 != AVIF_RESULT_OK {
            return result___11;
        }
        (*decoder).imageIndex = -(1);
        (*decoder).imageCount = 1;
        (*decoder).imageTiming.timescale = 1;
        (*decoder).imageTiming.pts = 0.0;
        (*decoder).imageTiming.ptsInTimescales = 0;
        (*decoder).imageTiming.duration = 1.0;
        (*decoder).imageTiming.durationInTimescales = 1;
        (*decoder).timescale = 1;
        (*decoder).duration = 1.0;
        (*decoder).durationInTimescales = 1;
        let mut current_block_380: u64;
        let mut c_2: i32 = AVIF_ITEM_COLOR as i32;
        while c_2 < AVIF_ITEM_CATEGORY_COUNT as i32 {
            if !(mainItems[c_2 as usize]).is_null() {
                if c_2 == AVIF_ITEM_SAMPLE_TRANSFORM as i32 {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                if avifIsAlpha(c_2 as avifItemCategory) != 0
                    && (*mainItems[c_2 as usize]).width == 0
                    && (*mainItems[c_2 as usize]).height == 0
                {
                    if (*decoder).strictFlags & AVIF_STRICT_ALPHA_ISPE_REQUIRED != 0 {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    (*mainItems[c_2 as usize]).width =
                        (*mainItems[AVIF_ITEM_COLOR as i32 as usize]).width;
                    (*mainItems[c_2 as usize]).height =
                        (*mainItems[AVIF_ITEM_COLOR as i32 as usize]).height;
                }
                let result___12: avifResult = avifDecoderAdoptGridTileCodecTypeIfNeeded(
                    decoder,
                    mainItems[c_2 as usize],
                    (*data).tileInfos.as_mut_ptr().offset(c_2 as isize),
                ) as avifResult;
                if result___12 != AVIF_RESULT_OK {
                    return result___12;
                }
                if c_2 == AVIF_ITEM_COLOR as i32 {
                    if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_COLOR == 0 {
                        current_block_380 = 2;
                    } else {
                        current_block_380 = 3;
                    }
                } else if c_2 == AVIF_ITEM_ALPHA as i32 {
                    if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_ALPHA == 0 {
                        current_block_380 = 2;
                    } else {
                        current_block_380 = 3;
                    }
                } else if c_2 == AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32
                    || c_2 == AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_1_COLOR as i32
                {
                    if !((*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_COLOR != 0
                        && (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_SAMPLE_TRANSFORMS
                            != 0)
                    {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    current_block_380 = 3;
                } else if c_2 == AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    || c_2 == AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_1_ALPHA as i32
                {
                    if !((*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_ALPHA != 0
                        && (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_SAMPLE_TRANSFORMS
                            != 0)
                    {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    current_block_380 = 3;
                } else {
                    if c_2 != AVIF_ITEM_GAIN_MAP as i32 {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_GAIN_MAP == 0 {
                        current_block_380 = 2;
                    } else {
                        current_block_380 = 3;
                    }
                }
                match current_block_380 {
                    2 => {}
                    _ => {
                        let result___13: avifResult = avifDecoderGenerateImageTiles(
                            decoder,
                            (*data).tileInfos.as_mut_ptr().offset(c_2 as isize),
                            mainItems[c_2 as usize],
                            c_2 as avifItemCategory,
                        ) as avifResult;
                        if result___13 != AVIF_RESULT_OK {
                            return result___13;
                        }
                        let mut strictFlags: avifStrictFlags = (*decoder).strictFlags;
                        if avifIsAlpha(c_2 as avifItemCategory) != 0 && isAlphaItemInInput == 0 {
                            strictFlags &= !(AVIF_STRICT_PIXI_REQUIRED);
                        }
                        let result___14: avifResult = avifDecoderItemValidateProperties(
                            mainItems[c_2 as usize],
                            avifGetConfigurationPropertyName(codecType[c_2 as usize]),
                            &raw mut (*decoder).diag,
                            strictFlags,
                        ) as avifResult;
                        if result___14 != AVIF_RESULT_OK {
                            return result___14;
                        }
                    }
                }
            }
            c_2 += 1;
        }
        if (*mainItems[AVIF_ITEM_COLOR as i32 as usize]).progressive != 0 {
            (*decoder).progressiveState = AVIF_PROGRESSIVE_STATE_AVAILABLE;
            let colorTile_0: *const avifTile = &mut *((*data).tiles.tile) as *mut avifTile;
            if (*(*colorTile_0).input).samples.count > 1 {
                (*decoder).progressiveState = AVIF_PROGRESSIVE_STATE_ACTIVE;
                (*decoder).imageCount = (*(*colorTile_0).input).samples.count as i32;
            }
        }
        (*(*decoder).image).width = (*mainItems[AVIF_ITEM_COLOR as i32 as usize]).width;
        (*(*decoder).image).height = (*mainItems[AVIF_ITEM_COLOR as i32 as usize]).height;
        (*decoder).alphaPresent =
            !mainItems[AVIF_ITEM_ALPHA as i32 as usize].is_null() as i32 as avifBool;
        (*(*decoder).image).alphaPremultiplied = ((*decoder).alphaPresent != 0
            && (*mainItems[AVIF_ITEM_COLOR as i32 as usize])
                .references
                .contains(b"prem", (*mainItems[AVIF_ITEM_ALPHA as i32 as usize]).id))
            as i32 as avifBool;
        if !(mainItems[AVIF_ITEM_ALPHA as i32 as usize]).is_null() {
            alphaProperties = &raw const (*mainItems[AVIF_ITEM_ALPHA as usize]).properties;
        }
        if !(mainItems[AVIF_ITEM_GAIN_MAP as i32 as usize]).is_null() {
            if !(!((*(*decoder).image).gainMap).is_null()
                && !((*(*(*decoder).image).gainMap).image).is_null())
            {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            (*(*(*(*decoder).image).gainMap).image).width =
                (*mainItems[AVIF_ITEM_GAIN_MAP as i32 as usize]).width;
            (*(*(*(*decoder).image).gainMap).image).height =
                (*mainItems[AVIF_ITEM_GAIN_MAP as i32 as usize]).height;
            let result___15: avifResult = avifReadCodecConfigProperty(
                (*(*(*decoder).image).gainMap).image as *mut avifImage,
                &(**mainItems
                    .as_mut_ptr()
                    .offset(AVIF_ITEM_GAIN_MAP as i32 as isize))
                .properties,
            ) as avifResult;
            if result___15 != AVIF_RESULT_OK {
                return result___15;
            }
            gainMapProperties = &raw const (*mainItems[AVIF_ITEM_GAIN_MAP as usize]).properties;
        }
    }
    let mut firstTileIndex: u32 = 0;
    let mut c_3: i32 = 0;
    while c_3 < AVIF_ITEM_CATEGORY_COUNT as i32 {
        (*data).tileInfos[c_3 as usize].firstTileIndex = firstTileIndex;
        firstTileIndex = firstTileIndex.wrapping_add((*data).tileInfos[c_3 as usize].tileCount);
        c_3 += 1;
    }
    let mut tileIndex: u32 = 0;
    while tileIndex < (*data).tiles.count {
        let tile: *mut avifTile = (*data).tiles.tile.offset(tileIndex as isize);
        let mut sampleIndex: u32 = 0;
        while sampleIndex < (*(*tile).input).samples.count {
            let sample: *mut avifDecodeSample =
                (*(*tile).input).samples.sample.offset(sampleIndex as isize);
            if (*sample).size == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if (*(*tile).input).itemCategory == AVIF_ITEM_COLOR {
                (*decoder).ioStats.colorOBUSize =
                    (*decoder).ioStats.colorOBUSize.wrapping_add((*sample).size);
            } else if (*(*tile).input).itemCategory == AVIF_ITEM_ALPHA {
                (*decoder).ioStats.alphaOBUSize =
                    (*decoder).ioStats.alphaOBUSize.wrapping_add((*sample).size);
            }
            sampleIndex = sampleIndex.wrapping_add(1);
        }
        tileIndex = tileIndex.wrapping_add(1);
    }
    let result___16: avifResult = avifReadColorProperties(
        (*decoder).io,
        colorProperties,
        if (*decoder).ignoreICC != 0 {
            core::ptr::null_mut()
        } else {
            &mut (*(*decoder).image).icc
        },
        &mut (*(*decoder).image).colorPrimaries,
        &mut (*(*decoder).image).transferCharacteristics,
        &mut (*(*decoder).image).matrixCoefficients,
        &mut (*(*decoder).image).yuvRange,
        &mut (*data).cicpSet,
    ) as avifResult;
    if result___16 != AVIF_RESULT_OK {
        return result___16;
    }
    {
        let image = &mut *(*decoder).image;
        let properties = &*colorProperties;
        if let Some(clli) = properties.content_light_level() {
            image.clli = *clli;
        }
        if let Some(pasp) = properties.pixel_aspect_ratio() {
            image.transformFlags |= AVIF_TRANSFORM_PASP;
            image.pasp = *pasp;
        }
        if let Some(clap) = properties.clean_aperture() {
            image.transformFlags |= AVIF_TRANSFORM_CLAP;
            image.clap = *clap;
        }
        if let Some(irot) = properties.rotation() {
            image.transformFlags |= AVIF_TRANSFORM_IROT;
            image.irot = *irot;
        }
        if let Some(imir) = properties.mirror() {
            image.transformFlags |= AVIF_TRANSFORM_IMIR;
            image.imir = *imir;
        }
    }
    if !alphaProperties.is_null() {
        let result___17: avifResult = avifDecoderCheckAlphaProperties(decoder, alphaProperties);
        if result___17 != AVIF_RESULT_OK {
            return result___17;
        }
    }
    if !gainMapProperties.is_null() {
        let result___18: avifResult = avifDecoderCheckGainMapProperties(decoder, gainMapProperties);
        if result___18 != AVIF_RESULT_OK {
            return result___18;
        }
    }
    if (*data).cicpSet == 0 && (*data).tiles.count > 0 {
        let firstTile: *mut avifTile = &mut *((*data).tiles.tile) as *mut avifTile;
        if (*(*firstTile).input).samples.count > 0 {
            let sample_0: *mut avifDecodeSample =
                &mut *((*(*firstTile).input).samples.sample) as *mut avifDecodeSample;
            const searchSampleChunkIncrement: usize = 64;
            const searchSampleSizeMax: usize = 4096;
            let mut searchSampleSize: usize = 0;
            loop {
                searchSampleSize = searchSampleSize.wrapping_add(searchSampleChunkIncrement);
                if searchSampleSize > (*sample_0).size {
                    searchSampleSize = (*sample_0).size;
                }
                let prepareResult: avifResult =
                    avifDecoderPrepareSample(decoder, sample_0, searchSampleSize);
                if prepareResult != AVIF_RESULT_OK {
                    return prepareResult;
                }
                if let Some(sequenceHeader) =
                    parse_sequence_header((*sample_0).data.as_slice(), (*firstTile).codecType)
                {
                    (*data).cicpSet = AVIF_TRUE;
                    (*(*decoder).image).colorPrimaries = sequenceHeader.colorPrimaries;
                    (*(*decoder).image).transferCharacteristics =
                        sequenceHeader.transferCharacteristics;
                    (*(*decoder).image).matrixCoefficients = sequenceHeader.matrixCoefficients;
                    (*(*decoder).image).yuvRange = sequenceHeader.range;
                    break;
                } else if !(searchSampleSize != (*sample_0).size
                    && searchSampleSize < searchSampleSizeMax)
                {
                    break;
                }
            }
        }
    }
    let result___19: avifResult = avifReadCodecConfigProperty((*decoder).image, colorProperties);
    if result___19 != AVIF_RESULT_OK {
        return result___19;
    }
    if (*(*(*decoder).data).meta).sampleTransformExpression.count > 0 {
        if (*(*(*decoder).data).meta).sampleTransformDepth == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        (*(*decoder).image).depth = (*(*(*decoder).data).meta).sampleTransformDepth;
    }
    let result___20: avifResult = avifImagePushOpaqueProperties((*decoder).image, colorProperties);
    if result___20 != AVIF_RESULT_OK {
        return result___20;
    }
    if !gainMapProperties.is_null() {
        let gainMapImage = (*(*(*decoder).image).gainMap).image;
        return avifImagePushOpaqueProperties(gainMapImage, gainMapProperties);
    }
    AVIF_RESULT_OK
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
        if (*(*(*decoder).data).meta).sampleTransformExpression.count > 0 {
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
    let expression = &(*(*(*decoder).data).meta).sampleTransformExpression;
    let tokens = slice_from_raw(expression.tokens, expression.count as usize);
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
    if (*dstImage).depth != (*(*(*decoder).data).meta).sampleTransformDepth {
        if (*dstImage).yuvPlanes[0].is_null() {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if (*dstImage).imageOwnsYUVPlanes == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let dstImageWithCorrectDepth: *mut avifImage = avifImageCreate(
            (*dstImage).width,
            (*dstImage).height,
            (*(*(*decoder).data).meta).sampleTransformDepth,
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
        && (*(*(*decoder).data).meta).sampleTransformExpression.count > 0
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
    if (*(*(*decoder).data).meta).sampleTransformExpression.count > 0 {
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
