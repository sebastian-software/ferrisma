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
use crate::diag::{avifDiagnosticsClearError, avifDiagnosticsPrintf};
use crate::exif::avifGetExifTiffHeaderOffset;
use crate::gainmap::avifGainMapValidateMetadata;
use crate::io::{avifIOCreateFileReader, avifIOCreateMemoryReader, avifIODestroy};
use crate::mem::{avifAlloc, avifFree};
use crate::obu::avifSequenceHeaderParse;
use crate::rawdata::{avifRWDataFree, avifRWDataRealloc, avifRWDataSet};
use crate::reformat::avifLimitedToFullY;
use crate::sampletransform::{avifImageApplyExpression, avifSampleTransformExpressionIsValid};
use crate::scale::avifImageScaleWithLimit;
use crate::stream::{
    avifROStreamCurrent, avifROStreamHasBytesLeft, avifROStreamOffset, avifROStreamRead,
    avifROStreamReadAndEnforceVersion, avifROStreamReadBitsU16, avifROStreamReadBitsU32,
    avifROStreamReadBitsU8, avifROStreamReadBoxHeader, avifROStreamReadBoxHeaderPartial,
    avifROStreamReadString, avifROStreamReadU16, avifROStreamReadU32, avifROStreamReadU64,
    avifROStreamReadUX8, avifROStreamReadVersionAndFlags, avifROStreamRemainingBytes,
    avifROStreamSkip, avifROStreamStart,
};
use crate::types::*;
use crate::utils::{avifArrayCreate, avifArrayDestroy, avifArrayPop, avifArrayPush};
use libc::{isprint, memcmp, memcpy, memset, snprintf, strcmp};

extern "C" {
    fn floorf(_: f32) -> f32;
    fn lround(_: f64) -> core::ffi::c_long;
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifDecoderData {
    pub meta: *mut avifMeta,
    pub tracks: avifTrackArray,
    pub tiles: avifTileArray,
    pub tileInfos: [avifTileInfo; 8],
    pub source: avifDecoderSource,
    pub codec: *mut avifCodec,
    pub codecAlpha: *mut avifCodec,
    pub majorBrand: [u8; 4],
    pub compatibleBrands: avifBrandArray,
    pub diag: *mut avifDiagnostics,
    pub sourceSampleTable: *const avifSampleTable,
    pub cicpSet: avifBool,
    pub sampleTransformNumInputImageItems: u8,
    pub sampleTransformInputImageItems: [avifItemCategory; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTable {
    pub chunks: avifSampleTableChunkArray,
    pub sampleDescriptions: avifSampleDescriptionArray,
    pub sampleToChunks: avifSampleTableSampleToChunkArray,
    pub sampleSizes: avifSampleTableSampleSizeArray,
    pub timeToSamples: avifSampleTableTimeToSampleArray,
    pub syncSamples: avifSyncSampleArray,
    pub allSamplesSize: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSyncSampleArray {
    pub syncSample: *mut avifSyncSample,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSyncSample {
    pub sampleNumber: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTableTimeToSampleArray {
    pub timeToSample: *mut avifSampleTableTimeToSample,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTableTimeToSample {
    pub sampleCount: u32,
    pub sampleDelta: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTableSampleSizeArray {
    pub sampleSize: *mut avifSampleTableSampleSize,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTableSampleSize {
    pub size: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTableSampleToChunkArray {
    pub sampleToChunk: *mut avifSampleTableSampleToChunk,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTableSampleToChunk {
    pub firstChunk: u32,
    pub samplesPerChunk: u32,
    pub sampleDescriptionIndex: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleDescriptionArray {
    pub description: *mut avifSampleDescription,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleDescription {
    pub format: [u8; 4],
    pub properties: avifPropertyArray,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifPropertyArray {
    pub prop: *mut avifProperty,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifProperty {
    pub type_0: [u8; 4],
    pub isOpaque: avifBool,
    pub u: avifPropertyValue,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union avifPropertyValue {
    pub ispe: avifImageSpatialExtents,
    pub auxC: avifAuxiliaryType,
    pub colr: avifColourInformationBox,
    pub av1C: avifCodecConfigurationBox,
    pub pasp: avifPixelAspectRatioBox,
    pub clap: avifCleanApertureBox,
    pub irot: avifImageRotation,
    pub imir: avifImageMirror,
    pub pixi: avifPixelInformationProperty,
    pub a1op: avifOperatingPointSelectorProperty,
    pub lsel: avifLayerSelectorProperty,
    pub a1lx: avifAV1LayeredImageIndexingProperty,
    pub clli: avifContentLightLevelInformationBox,
    pub opaque: avifOpaqueProperty,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifOpaqueProperty {
    pub usertype: [u8; 16],
    pub boxPayload: avifRWData,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifAV1LayeredImageIndexingProperty {
    pub layerSize: [u32; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifLayerSelectorProperty {
    pub layerID: u16,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifOperatingPointSelectorProperty {
    pub opIndex: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifPixelInformationProperty {
    pub planeDepths: [u8; 4],
    pub planeCount: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifColourInformationBox {
    pub hasICC: avifBool,
    pub iccOffset: u64,
    pub iccSize: usize,
    pub hasNCLX: avifBool,
    pub colorPrimaries: avifColorPrimaries,
    pub transferCharacteristics: avifTransferCharacteristics,
    pub matrixCoefficients: avifMatrixCoefficients,
    pub range: avifRange,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifAuxiliaryType {
    pub auxType: [core::ffi::c_char; 64],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifImageSpatialExtents {
    pub width: u32,
    pub height: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTableChunkArray {
    pub chunk: *mut avifSampleTableChunk,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTableChunk {
    pub offset: u64,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifBrandArray {
    pub brand: *mut avifBrand,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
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
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifTrackArray {
    pub track: *mut avifTrack,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifTrack {
    pub id: u32,
    pub handlerType: [u8; 4],
    pub references: avifItemReferenceArray,
    pub mediaTimescale: u32,
    pub mediaDuration: u64,
    pub trackDuration: u64,
    pub segmentDuration: u64,
    pub isRepeating: avifBool,
    pub repetitionCount: i32,
    pub width: u32,
    pub height: u32,
    pub sampleTable: *mut avifSampleTable,
    pub meta: *mut avifMeta,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifMeta {
    pub items: avifDecoderItemArray,
    pub properties: avifPropertyArray,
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
pub struct avifDecoderItemArray {
    pub item: *mut *mut avifDecoderItem,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifDecoderItem {
    pub id: u32,
    pub meta: *mut avifMeta,
    pub type_0: [u8; 4],
    pub size: usize,
    pub idatStored: avifBool,
    pub width: u32,
    pub height: u32,
    pub contentType: avifContentType,
    pub properties: avifPropertyArray,
    pub extents: avifExtentArray,
    pub mergedExtents: avifRWData,
    pub ownsMergedExtents: avifBool,
    pub partialMergedExtents: avifBool,
    pub hasDimgFrom: avifBool,
    pub dimgInputs: avifItemIDArray,
    pub references: avifItemReferenceArray,
    pub hasUnsupportedEssentialProperty: avifBool,
    pub ipmaSeen: avifBool,
    pub progressive: avifBool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemReferenceArray {
    pub ref_0: *mut avifItemReference,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemReference {
    pub type_0: [u8; 4],
    pub toID: u32,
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
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifFileType {
    pub majorBrand: [u8; 4],
    pub minorVersion: [u8; 4],
    pub compatibleBrands: *const u8,
    pub compatibleBrandsCount: i32,
}
static mut VISUALSAMPLEENTRY_SIZE: usize = 78;
pub const MAX_IPMA_VERSION_AND_FLAGS_SEEN: i32 = 4;
unsafe extern "C" fn avifGetCodecType(fourcc: *const u8) -> avifCodecType {
    if memcmp(
        fourcc as *const core::ffi::c_void,
        c"av01".as_ptr() as *const core::ffi::c_void,
        4,
    ) == 0
    {
        return AVIF_CODEC_TYPE_AV1;
    }
    AVIF_CODEC_TYPE_UNKNOWN
}
unsafe extern "C" fn avifGetConfigurationPropertyName(
    codecType: avifCodecType,
) -> *const core::ffi::c_char {
    static mut kUnknown: [core::ffi::c_char; 5] =
        unsafe { ::core::mem::transmute::<[u8; 5], [core::ffi::c_char; 5]>(*b"****\0") };
    match codecType {
        1 => return c"av1C".as_ptr(),
        _ => core::ptr::addr_of!(kUnknown).cast::<core::ffi::c_char>(),
    }
}
pub const MAX_PIXI_PLANE_DEPTHS: i32 = 4;
unsafe extern "C" fn avifPropertyArrayFind(
    properties: *const avifPropertyArray,
    type_0: *const core::ffi::c_char,
) -> *const avifProperty {
    let mut propertyIndex: u32 = 0;
    while propertyIndex < (*properties).count {
        let prop: *const avifProperty = (*properties).prop.offset(propertyIndex as isize);
        if memcmp(
            (*prop).type_0.as_ptr() as *const core::ffi::c_void,
            type_0 as *const core::ffi::c_void,
            4,
        ) == 0
        {
            return prop;
        }
        propertyIndex = propertyIndex.wrapping_add(1);
    }
    core::ptr::null()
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
unsafe extern "C" fn avifAddReference(
    references: *mut avifItemReferenceArray,
    type_0: *const core::ffi::c_char,
    toID: u32,
) -> avifResult {
    let reference: *mut avifItemReference =
        avifArrayPush(references as *mut core::ffi::c_void) as *mut avifItemReference;
    if reference.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    memcpy(
        (*reference).type_0.as_mut_ptr() as *mut core::ffi::c_void,
        type_0 as *const core::ffi::c_void,
        4,
    );
    (*reference).toID = toID;
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifReferences(
    references: *const avifItemReferenceArray,
    type_0: *const core::ffi::c_char,
    toID: u32,
) -> avifBool {
    let mut i: u32 = 0;
    while i < (*references).count {
        let reference: *const avifItemReference = (*references).ref_0.offset(i as isize);
        if memcmp(
            (*reference).type_0.as_ptr() as *const core::ffi::c_void,
            type_0 as *const core::ffi::c_void,
            4,
        ) == 0
            && (*reference).toID == toID
        {
            return AVIF_TRUE;
        }
        i = i.wrapping_add(1);
    }
    AVIF_FALSE
}
unsafe extern "C" fn avifHasReference(
    references: *const avifItemReferenceArray,
    type_0: *const core::ffi::c_char,
) -> avifBool {
    let mut i: u32 = 0;
    while i < (*references).count {
        if memcmp(
            (*(*references).ref_0.offset(i as isize))
                .type_0
                .as_mut_ptr() as *const core::ffi::c_void,
            type_0 as *const core::ffi::c_void,
            4,
        ) == 0
        {
            return AVIF_TRUE;
        }
        i = i.wrapping_add(1);
    }
    AVIF_FALSE
}
unsafe extern "C" fn avifSampleTableCreate() -> *mut avifSampleTable {
    let sampleTable: *mut avifSampleTable =
        avifAlloc(size_of::<avifSampleTable>()) as *mut avifSampleTable;
    if sampleTable.is_null() {
        return core::ptr::null_mut();
    }
    memset(
        sampleTable as *mut core::ffi::c_void,
        0,
        size_of::<avifSampleTable>(),
    );
    if avifArrayCreate(
        &mut (*sampleTable).chunks as *mut avifSampleTableChunkArray as *mut core::ffi::c_void,
        size_of::<avifSampleTableChunk>() as u32,
        16,
    ) == 0
        || avifArrayCreate(
            &mut (*sampleTable).sampleDescriptions as *mut avifSampleDescriptionArray
                as *mut core::ffi::c_void,
            size_of::<avifSampleDescription>() as u32,
            2,
        ) == 0
        || avifArrayCreate(
            &mut (*sampleTable).sampleToChunks as *mut avifSampleTableSampleToChunkArray
                as *mut core::ffi::c_void,
            size_of::<avifSampleTableSampleToChunk>() as u32,
            16,
        ) == 0
        || avifArrayCreate(
            &mut (*sampleTable).sampleSizes as *mut avifSampleTableSampleSizeArray
                as *mut core::ffi::c_void,
            size_of::<avifSampleTableSampleSize>() as u32,
            16,
        ) == 0
        || avifArrayCreate(
            &mut (*sampleTable).timeToSamples as *mut avifSampleTableTimeToSampleArray
                as *mut core::ffi::c_void,
            size_of::<avifSampleTableTimeToSample>() as u32,
            16,
        ) == 0
        || avifArrayCreate(
            &mut (*sampleTable).syncSamples as *mut avifSyncSampleArray as *mut core::ffi::c_void,
            size_of::<avifSyncSample>() as u32,
            16,
        ) == 0
    {
        avifSampleTableDestroy(sampleTable);
        return core::ptr::null_mut();
    }
    sampleTable
}
unsafe extern "C" fn avifPropertyArrayDestroy(array: *mut avifPropertyArray) {
    let mut i: usize = 0;
    while i < (*array).count as usize {
        if (*(*array).prop.add(i)).isOpaque != 0 {
            avifRWDataFree(&mut (*(*array).prop.add(i)).u.opaque.boxPayload);
        }
        i = i.wrapping_add(1);
    }
    avifArrayDestroy(array as *mut core::ffi::c_void);
}
unsafe extern "C" fn avifSampleTableDestroy(sampleTable: *mut avifSampleTable) {
    avifArrayDestroy(
        &mut (*sampleTable).chunks as *mut avifSampleTableChunkArray as *mut core::ffi::c_void,
    );
    let mut i: u32 = 0;
    while i < (*sampleTable).sampleDescriptions.count {
        let description: *mut avifSampleDescription = (*sampleTable)
            .sampleDescriptions
            .description
            .offset(i as isize);
        avifPropertyArrayDestroy(&mut (*description).properties);
        i = i.wrapping_add(1);
    }
    avifArrayDestroy(
        &mut (*sampleTable).sampleDescriptions as *mut avifSampleDescriptionArray
            as *mut core::ffi::c_void,
    );
    avifArrayDestroy(
        &mut (*sampleTable).sampleToChunks as *mut avifSampleTableSampleToChunkArray
            as *mut core::ffi::c_void,
    );
    avifArrayDestroy(
        &mut (*sampleTable).sampleSizes as *mut avifSampleTableSampleSizeArray
            as *mut core::ffi::c_void,
    );
    avifArrayDestroy(
        &mut (*sampleTable).timeToSamples as *mut avifSampleTableTimeToSampleArray
            as *mut core::ffi::c_void,
    );
    avifArrayDestroy(
        &mut (*sampleTable).syncSamples as *mut avifSyncSampleArray as *mut core::ffi::c_void,
    );
    avifFree(sampleTable as *mut core::ffi::c_void);
}
unsafe extern "C" fn avifSampleTableGetImageDelta(
    sampleTable: *const avifSampleTable,
    imageIndex: u32,
) -> u32 {
    let mut maxSampleIndex: u32 = 0;
    let mut i: u32 = 0;
    while i < (*sampleTable).timeToSamples.count {
        let timeToSample: *const avifSampleTableTimeToSample =
            (*sampleTable).timeToSamples.timeToSample.offset(i as isize);
        maxSampleIndex = maxSampleIndex.wrapping_add((*timeToSample).sampleCount);
        if imageIndex < maxSampleIndex || i == (*sampleTable).timeToSamples.count.wrapping_sub(1) {
            return (*timeToSample).sampleDelta;
        }
        i = i.wrapping_add(1);
    }
    1
}
unsafe extern "C" fn avifSampleTableGetCodecType(
    sampleTable: *const avifSampleTable,
) -> avifCodecType {
    let mut i: u32 = 0;
    while i < (*sampleTable).sampleDescriptions.count {
        let codecType: avifCodecType = avifGetCodecType(
            (*(*sampleTable)
                .sampleDescriptions
                .description
                .offset(i as isize))
            .format
            .as_mut_ptr(),
        ) as avifCodecType;
        if codecType != AVIF_CODEC_TYPE_UNKNOWN {
            return codecType;
        }
        i = i.wrapping_add(1);
    }
    AVIF_CODEC_TYPE_UNKNOWN
}
unsafe extern "C" fn avifCodecConfigurationBoxGetDepth(
    av1C: *const avifCodecConfigurationBox,
) -> u32 {
    if (*av1C).twelveBit != 0 {
        return 12;
    } else if (*av1C).highBitdepth != 0 {
        return 10;
    }
    8
}
unsafe extern "C" fn avifSampleTableGetProperties(
    sampleTable: *const avifSampleTable,
    codecType: avifCodecType,
) -> *const avifPropertyArray {
    let mut i: u32 = 0;
    while i < (*sampleTable).sampleDescriptions.count {
        let description: *const avifSampleDescription = (*sampleTable)
            .sampleDescriptions
            .description
            .offset(i as isize);
        if avifGetCodecType((*description).format.as_ptr()) == codecType {
            return &(*description).properties;
        }
        i = i.wrapping_add(1);
    }
    core::ptr::null()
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
unsafe extern "C" fn avifGetSampleCountOfChunk(
    sampleToChunks: *const avifSampleTableSampleToChunkArray,
    chunkIndex: u32,
) -> u32 {
    let mut sampleCount: u32 = 0;
    let mut sampleToChunkIndex: i32 = (*sampleToChunks).count.wrapping_sub(1) as i32;
    while sampleToChunkIndex >= 0 {
        let sampleToChunk: *const avifSampleTableSampleToChunk = (*sampleToChunks)
            .sampleToChunk
            .offset(sampleToChunkIndex as isize);
        if (*sampleToChunk).firstChunk <= chunkIndex.wrapping_add(1) {
            sampleCount = (*sampleToChunk).samplesPerChunk;
            break;
        } else {
            sampleToChunkIndex -= 1;
        }
    }
    sampleCount
}
unsafe extern "C" fn avifCodecDecodeInputFillFromSampleTable(
    decodeInput: *mut avifCodecDecodeInput,
    sampleTable: *mut avifSampleTable,
    imageCountLimit: u32,
    sizeHint: u64,
    diag: *mut avifDiagnostics,
) -> avifResult {
    if imageCountLimit != 0 {
        let mut imageCountLeft: u32 = imageCountLimit;
        let mut chunkIndex: u32 = 0;
        while chunkIndex < (*sampleTable).chunks.count {
            let sampleCount: u32 =
                avifGetSampleCountOfChunk(&(*sampleTable).sampleToChunks, chunkIndex);
            if sampleCount == 0 {
                avifDiagnosticsPrintf(
                    diag,
                    c"Sample table contains a chunk with 0 samples".as_ptr(),
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if sampleCount > imageCountLeft {
                avifDiagnosticsPrintf(diag, c"Exceeded avifDecoder's imageCountLimit".as_ptr());
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            imageCountLeft = imageCountLeft.wrapping_sub(sampleCount);
            chunkIndex = chunkIndex.wrapping_add(1);
        }
    }
    let mut sampleSizeIndex: u32 = 0;
    let mut chunkIndex_0: u32 = 0;
    while chunkIndex_0 < (*sampleTable).chunks.count {
        let chunk: *mut avifSampleTableChunk =
            (*sampleTable).chunks.chunk.offset(chunkIndex_0 as isize);
        let sampleCount_0: u32 =
            avifGetSampleCountOfChunk(&(*sampleTable).sampleToChunks, chunkIndex_0);
        if sampleCount_0 == 0 {
            avifDiagnosticsPrintf(
                diag,
                c"Sample table contains a chunk with 0 samples".as_ptr(),
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let mut sampleOffset: u64 = (*chunk).offset;
        let mut sampleIndex: u32 = 0;
        while sampleIndex < sampleCount_0 {
            let mut sampleSize: u32 = (*sampleTable).allSamplesSize;
            if sampleSize == 0 {
                if sampleSizeIndex >= (*sampleTable).sampleSizes.count {
                    avifDiagnosticsPrintf(diag, c"Truncated sample table".as_ptr());
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                let sampleSizePtr: *mut avifSampleTableSampleSize = (*sampleTable)
                    .sampleSizes
                    .sampleSize
                    .offset(sampleSizeIndex as isize);
                sampleSize = (*sampleSizePtr).size;
            }
            let sample: *mut avifDecodeSample = avifArrayPush(
                &mut (*decodeInput).samples as *mut avifDecodeSampleArray as *mut core::ffi::c_void,
            ) as *mut avifDecodeSample;
            if sample.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            (*sample).offset = sampleOffset;
            (*sample).size = sampleSize as usize;
            (*sample).spatialID = AVIF_SPATIAL_ID_UNSET as u8;
            (*sample).sync = AVIF_FALSE;
            if sampleSize as u64 > u64::MAX.wrapping_sub(sampleOffset) {
                avifDiagnosticsPrintf(
                    diag,
                    c"Sample table contains an offset/size pair which overflows: [%llu / %u]"
                        .as_ptr(),
                    sampleOffset,
                    sampleSize,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if sizeHint != 0 && sampleOffset.wrapping_add(sampleSize as u64) > sizeHint {
                avifDiagnosticsPrintf(
                    diag,
                    c"Exceeded avifIO's sizeHint, possibly truncated data".as_ptr(),
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            sampleOffset = sampleOffset.wrapping_add(sampleSize as u64);
            sampleSizeIndex = sampleSizeIndex.wrapping_add(1);
            sampleIndex = sampleIndex.wrapping_add(1);
        }
        chunkIndex_0 = chunkIndex_0.wrapping_add(1);
    }
    let mut syncSampleIndex: u32 = 0;
    while syncSampleIndex < (*sampleTable).syncSamples.count {
        let frameIndex: u32 = (*(*sampleTable)
            .syncSamples
            .syncSample
            .offset(syncSampleIndex as isize))
        .sampleNumber
        .wrapping_sub(1);
        if frameIndex < (*decodeInput).samples.count {
            (*(*decodeInput).samples.sample.offset(frameIndex as isize)).sync = AVIF_TRUE;
        }
        syncSampleIndex = syncSampleIndex.wrapping_add(1);
    }
    if (*decodeInput).samples.count > 0 {
        (*((*decodeInput).samples.sample)).sync = AVIF_TRUE;
    }
    AVIF_RESULT_OK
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
    let a1lxProp: *const avifProperty =
        avifPropertyArrayFind(&(*item).properties, c"a1lx".as_ptr());
    if !a1lxProp.is_null() {
        let mut remainingSize: usize = (*item).size;
        let mut i: i32 = 0;
        while i < 3 {
            layerCount = layerCount.wrapping_add(1);
            let layerSize: usize = (*a1lxProp).u.a1lx.layerSize[i as usize] as usize;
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
            if (layerCount as i32 != 3) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            layerCount = layerCount.wrapping_add(1);
            layerSizes[3] = remainingSize;
        }
    }
    let lselProp: *const avifProperty =
        avifPropertyArrayFind(&(*item).properties, c"lsel".as_ptr());
    (*item).progressive = (!a1lxProp.is_null()
        && (lselProp.is_null() || (*lselProp).u.lsel.layerID as i32 == 0xffff))
        as i32 as avifBool;
    if !lselProp.is_null() && (*lselProp).u.lsel.layerID as i32 != 0xffff {
        (*decodeInput).allLayers = AVIF_TRUE;
        let mut sampleSize: usize = 0;
        if layerCount as i32 > 0 {
            if (*lselProp).u.lsel.layerID as i32 >= layerCount as i32 {
                avifDiagnosticsPrintf(
                    diag,
                    c"lsel property requests layer index [%u] which isn't present in a1lx property ([%u] layers)".as_ptr(),
                    (*lselProp).u.lsel.layerID as i32,
                    layerCount as i32,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let mut i_0: u8 = 0;
            while i_0 as i32 <= (*lselProp).u.lsel.layerID as i32 {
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
        if (((*lselProp).u.lsel.layerID as i32) >= 4) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        (*sample).spatialID = (*lselProp).u.lsel.layerID as u8;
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
unsafe extern "C" fn avifMetaCreate() -> *mut avifMeta {
    let meta: *mut avifMeta = avifAlloc(size_of::<avifMeta>()) as *mut avifMeta;
    if meta.is_null() {
        return core::ptr::null_mut();
    }
    memset(meta as *mut core::ffi::c_void, 0, size_of::<avifMeta>());
    if avifArrayCreate(
        &mut (*meta).items as *mut avifDecoderItemArray as *mut core::ffi::c_void,
        size_of::<*mut avifDecoderItem>() as u32,
        8,
    ) == 0
        || avifArrayCreate(
            &mut (*meta).properties as *mut avifPropertyArray as *mut core::ffi::c_void,
            size_of::<avifProperty>() as u32,
            16,
        ) == 0
        || avifArrayCreate(
            &mut (*meta).entityToGroups as *mut avifEntityToGroups as *mut core::ffi::c_void,
            size_of::<avifEntityToGroup>() as u32,
            1,
        ) == 0
    {
        avifMetaDestroy(meta);
        return core::ptr::null_mut();
    }
    meta
}
unsafe extern "C" fn avifMetaDestroy(meta: *mut avifMeta) {
    let mut i: u32 = 0;
    while i < (*meta).items.count {
        let item: *mut avifDecoderItem = *(*meta).items.item.offset(i as isize);
        avifPropertyArrayDestroy(&mut (*item).properties);
        avifArrayDestroy(&mut (*item).extents as *mut avifExtentArray as *mut core::ffi::c_void);
        avifArrayDestroy(
            &mut (*item).references as *mut avifItemReferenceArray as *mut core::ffi::c_void,
        );
        avifArrayDestroy(&mut (*item).dimgInputs as *mut avifItemIDArray as *mut core::ffi::c_void);
        if (*item).ownsMergedExtents != 0 {
            avifRWDataFree(&mut (*item).mergedExtents);
        }
        avifFree(item as *mut core::ffi::c_void);
        i = i.wrapping_add(1);
    }
    avifArrayDestroy(&mut (*meta).items as *mut avifDecoderItemArray as *mut core::ffi::c_void);
    avifPropertyArrayDestroy(&mut (*meta).properties);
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
    avifFree(meta as *mut core::ffi::c_void);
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
    if (itemID == 0) {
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
    memset(
        *item as *mut core::ffi::c_void,
        0,
        size_of::<avifDecoderItem>(),
    );
    *itemPtr = *item;
    if avifArrayCreate(
        &mut (**item).properties as *mut avifPropertyArray as *mut core::ffi::c_void,
        size_of::<avifProperty>() as u32,
        16,
    ) == 0
    {
        avifFree(*item as *mut core::ffi::c_void);
        *item = core::ptr::null_mut();
        avifArrayPop(&mut (*meta).items as *mut avifDecoderItemArray as *mut core::ffi::c_void);
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    if avifArrayCreate(
        &mut (**item).extents as *mut avifExtentArray as *mut core::ffi::c_void,
        size_of::<avifExtent>() as u32,
        1,
    ) == 0
    {
        avifPropertyArrayDestroy(&mut (**item).properties);
        avifFree(*item as *mut core::ffi::c_void);
        *item = core::ptr::null_mut();
        avifArrayPop(&mut (*meta).items as *mut avifDecoderItemArray as *mut core::ffi::c_void);
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    if avifArrayCreate(
        &mut (**item).references as *mut avifItemReferenceArray as *mut core::ffi::c_void,
        size_of::<avifItemReference>() as u32,
        1,
    ) == 0
    {
        avifArrayDestroy(&mut (**item).extents as *mut avifExtentArray as *mut core::ffi::c_void);
        avifPropertyArrayDestroy(&mut (**item).properties);
        avifFree(*item as *mut core::ffi::c_void);
        *item = core::ptr::null_mut();
        avifArrayPop(&mut (*meta).items as *mut avifDecoderItemArray as *mut core::ffi::c_void);
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    if avifArrayCreate(
        &mut (**item).dimgInputs as *mut avifItemIDArray as *mut core::ffi::c_void,
        size_of::<u32>() as u32,
        1,
    ) == 0
    {
        avifArrayDestroy(
            &mut (**item).references as *mut avifItemReferenceArray as *mut core::ffi::c_void,
        );
        avifArrayDestroy(&mut (**item).extents as *mut avifExtentArray as *mut core::ffi::c_void);
        avifPropertyArrayDestroy(&mut (**item).properties);
        avifFree(*item as *mut core::ffi::c_void);
        *item = core::ptr::null_mut();
        avifArrayPop(&mut (*meta).items as *mut avifDecoderItemArray as *mut core::ffi::c_void);
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (**item).id = itemID;
    (**item).meta = meta as *mut avifMeta;
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifDecoderDataCreate() -> *mut avifDecoderData {
    let data: *mut avifDecoderData =
        avifAlloc(size_of::<avifDecoderData>()) as *mut avifDecoderData;
    if data.is_null() {
        return core::ptr::null_mut();
    }
    memset(
        data as *mut core::ffi::c_void,
        0,
        size_of::<avifDecoderData>(),
    );
    (*data).meta = avifMetaCreate();
    if (*data).meta.is_null()
        || avifArrayCreate(
            &mut (*data).tracks as *mut avifTrackArray as *mut core::ffi::c_void,
            size_of::<avifTrack>() as u32,
            2,
        ) == 0
        || avifArrayCreate(
            &mut (*data).tiles as *mut avifTileArray as *mut core::ffi::c_void,
            size_of::<avifTile>() as u32,
            8,
        ) == 0
    {
        avifDecoderDataDestroy(data);
        return core::ptr::null_mut();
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
unsafe extern "C" fn avifDecoderDataCreateTrack(data: *mut avifDecoderData) -> *mut avifTrack {
    let track: *mut avifTrack =
        avifArrayPush(&mut (*data).tracks as *mut avifTrackArray as *mut core::ffi::c_void)
            as *mut avifTrack;
    if track.is_null() {
        return core::ptr::null_mut();
    }
    (*track).meta = avifMetaCreate() as *mut avifMeta;
    if (*track).meta.is_null() {
        avifArrayPop(&mut (*data).tracks as *mut avifTrackArray as *mut core::ffi::c_void);
        return core::ptr::null_mut();
    }
    if avifArrayCreate(
        &mut (*track).references as *mut avifItemReferenceArray as *mut core::ffi::c_void,
        size_of::<avifItemReference>() as u32,
        1,
    ) == 0
    {
        avifMetaDestroy((*track).meta as *mut avifMeta);
        avifArrayPop(&mut (*data).tracks as *mut avifTrackArray as *mut core::ffi::c_void);
        return core::ptr::null_mut();
    }
    track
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
unsafe extern "C" fn avifDecoderDataDestroy(data: *mut avifDecoderData) {
    if !(*data).meta.is_null() {
        avifMetaDestroy((*data).meta);
    }
    let mut i: u32 = 0;
    while i < (*data).tracks.count {
        let track: *mut avifTrack = (*data).tracks.track.offset(i as isize);
        if !(*track).sampleTable.is_null() {
            avifSampleTableDestroy((*track).sampleTable);
        }
        if !(*track).meta.is_null() {
            avifMetaDestroy((*track).meta as *mut avifMeta);
        }
        avifArrayDestroy(
            &mut (*track).references as *mut avifItemReferenceArray as *mut core::ffi::c_void,
        );
        i = i.wrapping_add(1);
    }
    avifArrayDestroy(&mut (*data).tracks as *mut avifTrackArray as *mut core::ffi::c_void);
    avifDecoderDataClearTiles(data);
    avifArrayDestroy(&mut (*data).tiles as *mut avifTileArray as *mut core::ffi::c_void);
    avifArrayDestroy(
        &mut (*data).compatibleBrands as *mut avifBrandArray as *mut core::ffi::c_void,
    );
    avifFree(data as *mut core::ffi::c_void);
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
    if ((*item).extents.count == 0) {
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
        match current_block_36 {
            1 => {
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
            _ => {}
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
unsafe extern "C" fn avifDecoderItemOperatingPoint(item: *const avifDecoderItem) -> u8 {
    let a1opProp: *const avifProperty =
        avifPropertyArrayFind(&(*item).properties, c"a1op".as_ptr());
    if !a1opProp.is_null() {
        return (*a1opProp).u.a1op.opIndex;
    }
    0
}
unsafe extern "C" fn avifDecoderItemValidateProperties(
    item: *const avifDecoderItem,
    configPropName: *const core::ffi::c_char,
    diag: *mut avifDiagnostics,
    strictFlags: avifStrictFlags,
) -> avifResult {
    let configProp: *const avifProperty =
        avifPropertyArrayFind(&(*item).properties, configPropName) as *const avifProperty;
    if configProp.is_null() {
        avifDiagnosticsPrintf(
            diag,
            c"Item ID %u of type '%.4s' is missing mandatory %s property".as_ptr(),
            (*item).id,
            (*item).type_0.as_ptr() as *const core::ffi::c_char,
            configPropName,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if memcmp(
        (*item).type_0.as_ptr() as *const core::ffi::c_void,
        c"grid".as_ptr() as *const core::ffi::c_void,
        4,
    ) == 0
    {
        let mut i: u32 = 0;
        while i < (*(*item).meta).items.count {
            let tile: *mut avifDecoderItem = *(*(*item).meta).items.item.offset(i as isize);
            if (avifIsDimgInput(item, (*tile).id, core::ptr::null_mut()) != 0) {
                let tileConfigProp: *const avifProperty =
                    avifPropertyArrayFind(&(*tile).properties, configPropName);
                if tileConfigProp.is_null() {
                    avifDiagnosticsPrintf(
                        diag,
                        c"Tile item ID %u of type '%.4s' is missing mandatory %s property".as_ptr(),
                        (*tile).id,
                        (*tile).type_0.as_mut_ptr() as *const core::ffi::c_char,
                        configPropName,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                if (*tileConfigProp).u.av1C.seqProfile as i32
                    != (*configProp).u.av1C.seqProfile as i32
                    || (*tileConfigProp).u.av1C.seqLevelIdx0 as i32
                        != (*configProp).u.av1C.seqLevelIdx0 as i32
                    || (*tileConfigProp).u.av1C.seqTier0 as i32
                        != (*configProp).u.av1C.seqTier0 as i32
                    || (*tileConfigProp).u.av1C.highBitdepth as i32
                        != (*configProp).u.av1C.highBitdepth as i32
                    || (*tileConfigProp).u.av1C.twelveBit as i32
                        != (*configProp).u.av1C.twelveBit as i32
                    || (*tileConfigProp).u.av1C.monochrome as i32
                        != (*configProp).u.av1C.monochrome as i32
                    || (*tileConfigProp).u.av1C.chromaSubsamplingX as i32
                        != (*configProp).u.av1C.chromaSubsamplingX as i32
                    || (*tileConfigProp).u.av1C.chromaSubsamplingY as i32
                        != (*configProp).u.av1C.chromaSubsamplingY as i32
                    || (*tileConfigProp).u.av1C.chromaSamplePosition as i32
                        != (*configProp).u.av1C.chromaSamplePosition as i32
                {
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
    let pixiProp: *const avifProperty =
        avifPropertyArrayFind(&(*item).properties, c"pixi".as_ptr());
    if pixiProp.is_null() && strictFlags & AVIF_STRICT_PIXI_REQUIRED != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] Item ID %u of type '%.4s' is missing mandatory pixi property".as_ptr(),
            (*item).id,
            (*item).type_0.as_ptr() as *const core::ffi::c_char,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if !pixiProp.is_null() {
        let configDepth: u32 = avifCodecConfigurationBoxGetDepth(&(*configProp).u.av1C);
        let mut i_0: u8 = 0;
        while (i_0 as i32) < (*pixiProp).u.pixi.planeCount as i32 {
            if (*pixiProp).u.pixi.planeDepths[i_0 as usize] as u32 != configDepth {
                avifDiagnosticsPrintf(
                    diag,
                    c"Item ID %u depth specified by pixi property [%u] does not match %s property depth [%u]".as_ptr(),
                    (*item).id,
                    (*pixiProp).u.pixi.planeDepths[i_0 as usize] as i32,
                    configPropName,
                    configDepth,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            i_0 = i_0.wrapping_add(1);
        }
    }
    if strictFlags & AVIF_STRICT_CLAP_VALID != 0 {
        let clapProp: *const avifProperty =
            avifPropertyArrayFind(&(*item).properties, c"clap".as_ptr());
        if !clapProp.is_null() {
            let ispeProp: *const avifProperty =
                avifPropertyArrayFind(&(*item).properties, c"ispe".as_ptr());
            if ispeProp.is_null() {
                avifDiagnosticsPrintf(
                    diag,
                    c"[Strict] Item ID %u is missing an ispe property, so its clap property cannot be validated".as_ptr(),
                    (*item).id,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let mut cropRect: avifCropRect = avifCropRect {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            };
            let imageW: u32 = (*ispeProp).u.ispe.width;
            let imageH: u32 = (*ispeProp).u.ispe.height;
            let validClap: avifBool = avifCropRectFromCleanApertureBox(
                &mut cropRect,
                &(*clapProp).u.clap,
                imageW,
                imageH,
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
            if (bytesToRead > offsetBuffer.size) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            (*item).mergedExtents.size = bytesToRead;
        } else {
            if (*item).ownsMergedExtents == 0 {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if (writeOffset >= (*item).mergedExtents.size) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if (bytesToRead > (*item).mergedExtents.size.wrapping_sub(writeOffset)) {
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
        let tileCodecType: avifCodecType = avifGetCodecType((*item).type_0.as_mut_ptr());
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
    if ((*gridItem).dimgInputs.count != numExpectedTiles) {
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
        if (itemIdx == 4294967295) {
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
        if (itemIdx >= (*(*gridItem).meta).items.count) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let item: *mut avifDecoderItem = *(*(*gridItem).meta).items.item.offset(itemIdx as isize);
        let tileCodecType: avifCodecType = avifGetCodecType((*item).type_0.as_mut_ptr());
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
                &mut (*decoder).diag as *mut avifDiagnostics,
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
                &mut (*decoder).diag as *mut avifDiagnostics,
                c"Grid image contains tile with an unsupported property marked as essential"
                    .as_ptr(),
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if firstTileItem.is_null() {
            firstTileItem = item;
            let codecType: avifCodecType = avifGetCodecType((*item).type_0.as_mut_ptr());
            let configPropName: *const core::ffi::c_char =
                avifGetConfigurationPropertyName(codecType);
            let srcProp: *const avifProperty =
                avifPropertyArrayFind(&(*item).properties, configPropName);
            if srcProp.is_null() {
                avifDiagnosticsPrintf(
                    &mut (*decoder).diag as *mut avifDiagnostics,
                    c"Grid image's first tile is missing an %s property".as_ptr(),
                    configPropName,
                );
                return AVIF_RESULT_INVALID_IMAGE_GRID;
            }
            let dstProp: *mut avifProperty = avifArrayPush(
                &mut (*gridItem).properties as *mut avifPropertyArray as *mut core::ffi::c_void,
            ) as *mut avifProperty;
            if dstProp.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            *dstProp = *srcProp;
        } else if memcmp(
            (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
            (*firstTileItem).type_0.as_mut_ptr() as *const core::ffi::c_void,
            4,
        ) != 0
        {
            avifDiagnosticsPrintf(
                &mut (*decoder).diag as *mut avifDiagnostics,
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
        if (itemIdx >= (*(*gridItem).meta).items.count) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let item: *mut avifDecoderItem = *(*(*gridItem).meta).items.item.offset(itemIdx as isize);
        let tileCodecType: avifCodecType = avifGetCodecType((*item).type_0.as_mut_ptr());
        if (tileCodecType == AVIF_CODEC_TYPE_UNKNOWN) {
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
            &mut (*decoder).diag,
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
        if ((*(*tile).image).yuvFormat != AVIF_PIXEL_FORMAT_NONE) {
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
            || (*(*tile).image).colorPrimaries as i32 != (*(*firstTile).image).colorPrimaries as i32
            || (*(*tile).image).transferCharacteristics as i32
                != (*(*firstTile).image).transferCharacteristics as i32
            || (*(*tile).image).matrixCoefficients as i32
                != (*(*firstTile).image).matrixCoefficients as i32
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
    if (avifImageSetViewRect(&mut dstView, dstImage, &srcViewRect) != AVIF_RESULT_OK) {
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
    if (avifImageSetViewRect(&mut dstTileView, &dstView, &dstTileViewRect) != AVIF_RESULT_OK) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if (avifImageSetViewRect(&mut srcTileView, (*tile).image, &srcTileViewRect) != AVIF_RESULT_OK) {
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
        if ((*item).size != 0) {
            if ((*item).hasUnsupportedEssentialProperty == 0) {
                if !(colorId > 0
                    && avifReferences(&(*item).references, c"cdsc".as_ptr(), colorId) == 0)
                {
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
                            &mut (*decoder).diag,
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
                            &mut (*decoder).diag,
                            c"Exif header".as_ptr(),
                        );
                        let mut exifTiffHeaderOffset: u32 = 0;
                        if avifROStreamReadU32(&mut exifBoxStream, &mut exifTiffHeaderOffset) == 0 {
                            return AVIF_RESULT_INVALID_EXIF_PAYLOAD;
                        }
                        let mut expectedExifTiffHeaderOffset: usize = 0;
                        let result__: avifResult = avifGetExifTiffHeaderOffset(
                            avifROStreamCurrent(&mut exifBoxStream),
                            avifROStreamRemainingBytes(&exifBoxStream),
                            &mut expectedExifTiffHeaderOffset,
                        );
                        if result__ != AVIF_RESULT_OK {
                            return result__;
                        }
                        if (exifTiffHeaderOffset as usize != expectedExifTiffHeaderOffset) {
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
                        && strcmp(
                            (*item).contentType.contentType.as_mut_ptr(),
                            AVIF_CONTENT_TYPE_XMP.as_ptr(),
                        ) == 0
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
                            &mut (*decoder).diag,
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
pub(crate) unsafe extern "C" fn isAlphaURN(urn: *const core::ffi::c_char) -> avifBool {
    (strcmp(urn, AVIF_URN_ALPHA0.as_ptr()) == 0 || strcmp(urn, AVIF_URN_ALPHA1.as_ptr()) == 0)
        as i32
}
unsafe extern "C" fn avifParseHandlerBox(
    raw: *const u8,
    rawLen: usize,
    handlerType: *mut u8,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[hdlr]".as_ptr());
    if avifROStreamReadAndEnforceVersion(&mut s, 0, core::ptr::null_mut()) == 0 {
        return AVIF_FALSE;
    }
    let mut predefined: u32 = 0;
    if avifROStreamReadU32(&mut s, &mut predefined) == 0 {
        return AVIF_FALSE;
    }
    if predefined != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[hdlr] contains a pre_defined value that is nonzero".as_ptr(),
        );
        return AVIF_FALSE;
    }
    if avifROStreamRead(&mut s, handlerType as *mut u8, 4) == 0 {
        return AVIF_FALSE;
    }
    let mut i: i32 = 0;
    while i < 3 {
        let mut reserved: u32 = 0;
        if avifROStreamReadU32(&mut s, &mut reserved) == 0 {
            return AVIF_FALSE;
        }
        i += 1;
    }
    if avifROStreamReadString(&mut s, core::ptr::null_mut(), 0) == 0 {
        return AVIF_FALSE;
    }
    AVIF_TRUE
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
unsafe extern "C" fn avifParseImageGridBox(
    grid: *mut avifImageGrid,
    raw: *const u8,
    rawLen: usize,
    imageSizeLimit: u32,
    imageDimensionLimit: u32,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[grid]".as_ptr());
    let mut version: u8 = 0;
    let mut flags: u8 = 0;
    if avifROStreamRead(&mut s, &mut version, 1) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if version as i32 != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[grid] has unsupported version [%u]".as_ptr(),
            version as i32,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut rowsMinusOne: u8 = 0;
    let mut columnsMinusOne: u8 = 0;
    if avifROStreamRead(&mut s, &mut flags, 1) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if avifROStreamRead(&mut s, &mut rowsMinusOne, 1) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if avifROStreamRead(&mut s, &mut columnsMinusOne, 1) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    (*grid).rows = (rowsMinusOne as u32).wrapping_add(1);
    (*grid).columns = (columnsMinusOne as u32).wrapping_add(1);
    let fieldLength: u32 = (((flags as i32 & 1) + 1) * 16) as u32;
    if fieldLength == 16 {
        let mut outputWidth16: u16 = 0;
        let mut outputHeight16: u16 = 0;
        if avifROStreamReadU16(&mut s, &mut outputWidth16) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if avifROStreamReadU16(&mut s, &mut outputHeight16) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        (*grid).outputWidth = outputWidth16 as u32;
        (*grid).outputHeight = outputHeight16 as u32;
    } else {
        if fieldLength != 32 {
            avifDiagnosticsPrintf(
                diag,
                c"Grid box contains illegal field length: [%u]".as_ptr(),
                fieldLength,
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if avifROStreamReadU32(&mut s, &mut (*grid).outputWidth) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if avifROStreamReadU32(&mut s, &mut (*grid).outputHeight) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    if (*grid).outputWidth == 0 || (*grid).outputHeight == 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Grid box contains illegal dimensions: [%u x %u]".as_ptr(),
            (*grid).outputWidth,
            (*grid).outputHeight,
        );
        return AVIF_RESULT_INVALID_IMAGE_GRID;
    }
    if avifDimensionsTooLarge(
        (*grid).outputWidth,
        (*grid).outputHeight,
        imageSizeLimit,
        imageDimensionLimit,
    ) != 0
    {
        avifDiagnosticsPrintf(
            diag,
            c"Grid box dimensions are too large: [%u x %u]".as_ptr(),
            (*grid).outputWidth,
            (*grid).outputHeight,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if avifROStreamRemainingBytes(&s) != 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseGainMapMetadata(
    gainMap: *mut avifGainMap,
    s: *mut avifROStream,
) -> avifBool {
    let mut isMultichannel: u32 = 0;
    if avifROStreamReadBitsU32(s, &mut isMultichannel, 1) == 0 {
        return AVIF_FALSE;
    }
    let channelCount: u8 = (if isMultichannel != 0 { 3 } else { 1 }) as u8;
    let mut useBaseColorSpace: u32 = 0;
    if avifROStreamReadBitsU32(s, &mut useBaseColorSpace, 1) == 0 {
        return AVIF_FALSE;
    }
    (*gainMap).useBaseColorSpace = (if useBaseColorSpace != 0 {
        AVIF_TRUE
    } else {
        AVIF_FALSE
    }) as avifBool;
    let mut reserved: u32 = 0;
    if avifROStreamReadBitsU32(s, &mut reserved, 6) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(s, &mut (*gainMap).baseHdrHeadroom.n) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(s, &mut (*gainMap).baseHdrHeadroom.d) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(s, &mut (*gainMap).alternateHdrHeadroom.n) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(s, &mut (*gainMap).alternateHdrHeadroom.d) == 0 {
        return AVIF_FALSE;
    }
    let mut c: i32 = 0;
    while c < channelCount as i32 {
        if avifROStreamReadU32(
            s,
            &mut (*(*gainMap).gainMapMin.as_mut_ptr().offset(c as isize)).n as *mut i32 as *mut u32,
        ) == 0
        {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(
            s,
            &mut (*(*gainMap).gainMapMin.as_mut_ptr().offset(c as isize)).d,
        ) == 0
        {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(
            s,
            &mut (*(*gainMap).gainMapMax.as_mut_ptr().offset(c as isize)).n as *mut i32 as *mut u32,
        ) == 0
        {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(
            s,
            &mut (*(*gainMap).gainMapMax.as_mut_ptr().offset(c as isize)).d,
        ) == 0
        {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(
            s,
            &mut (*(*gainMap).gainMapGamma.as_mut_ptr().offset(c as isize)).n,
        ) == 0
        {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(
            s,
            &mut (*(*gainMap).gainMapGamma.as_mut_ptr().offset(c as isize)).d,
        ) == 0
        {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(
            s,
            &mut (*(*gainMap).baseOffset.as_mut_ptr().offset(c as isize)).n as *mut i32 as *mut u32,
        ) == 0
        {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(
            s,
            &mut (*(*gainMap).baseOffset.as_mut_ptr().offset(c as isize)).d,
        ) == 0
        {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(
            s,
            &mut (*(*gainMap).alternateOffset.as_mut_ptr().offset(c as isize)).n as *mut i32
                as *mut u32,
        ) == 0
        {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(
            s,
            &mut (*(*gainMap).alternateOffset.as_mut_ptr().offset(c as isize)).d,
        ) == 0
        {
            return AVIF_FALSE;
        }
        c += 1;
    }
    let mut c_0: i32 = channelCount as i32;
    while c_0 < 3 {
        (*gainMap).gainMapMin[c_0 as usize] = (*gainMap).gainMapMin[0];
        (*gainMap).gainMapMax[c_0 as usize] = (*gainMap).gainMapMax[0];
        (*gainMap).gainMapGamma[c_0 as usize] = (*gainMap).gainMapGamma[0];
        (*gainMap).baseOffset[c_0 as usize] = (*gainMap).baseOffset[0];
        (*gainMap).alternateOffset[c_0 as usize] = (*gainMap).alternateOffset[0];
        c_0 += 1;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseToneMappedImageBox(
    gainMap: *mut avifGainMap,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[tmap]".as_ptr());
    let mut version: u8 = 0;
    if avifROStreamRead(&mut s, &mut version, 1) == 0 {
        return AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
    }
    if version as i32 != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[tmap] has unsupported version [%u]".as_ptr(),
            version as i32,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut minimumVersion: u16 = 0;
    if avifROStreamReadU16(&mut s, &mut minimumVersion) == 0 {
        return AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
    }
    let supportedMetadataVersion: u16 = 0;
    if minimumVersion as i32 > supportedMetadataVersion as i32 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[tmap] has unsupported minimum version [%u]".as_ptr(),
            minimumVersion as i32,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut writerVersion: u16 = 0;
    if avifROStreamReadU16(&mut s, &mut writerVersion) == 0 {
        return AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
    }
    if ((writerVersion as i32) < minimumVersion as i32) {
        return AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
    }
    if avifParseGainMapMetadata(gainMap, &mut s) == 0 {
        return AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
    }
    if writerVersion as i32 <= supportedMetadataVersion as i32 {
        if (avifROStreamRemainingBytes(&s) != 0) {
            return AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
        }
    }
    if avifGainMapValidateMetadata(gainMap, diag) != AVIF_RESULT_OK {
        return AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseSampleTransformTokens(
    s: *mut avifROStream,
    expression: *mut avifSampleTransformExpression,
) -> avifResult {
    let mut tokenCount: u8 = 0;
    if avifROStreamRead(s, &mut tokenCount, 1) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if (tokenCount as i32 == 0) {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if avifArrayCreate(
        expression as *mut core::ffi::c_void,
        size_of::<avifSampleTransformToken>() as u32,
        tokenCount as u32,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let mut t: u32 = 0;
    while t < tokenCount as u32 {
        let token: *mut avifSampleTransformToken =
            avifArrayPush(expression as *mut core::ffi::c_void) as *mut avifSampleTransformToken;
        if token.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let mut tokenValue: u8 = 0;
        if avifROStreamRead(s, &mut tokenValue, 1) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if tokenValue as i32 == AVIF_SAMPLE_TRANSFORM_CONSTANT as i32 {
            (*token).type_0 = AVIF_SAMPLE_TRANSFORM_CONSTANT;
            let mut constant: u32 = 0;
            if avifROStreamReadU32(s, &mut constant) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            (*token).constant = constant as i32;
        } else if tokenValue as i32 <= AVIF_SAMPLE_TRANSFORM_LAST_INPUT_IMAGE_ITEM_INDEX as i32 {
            if ((tokenValue as i32) < AVIF_SAMPLE_TRANSFORM_FIRST_INPUT_IMAGE_ITEM_INDEX as i32) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            (*token).type_0 = AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX;
            (*token).inputImageItemIndex = tokenValue;
        } else if tokenValue as i32 >= AVIF_SAMPLE_TRANSFORM_FIRST_UNARY_OPERATOR as i32
            && tokenValue as i32 <= AVIF_SAMPLE_TRANSFORM_LAST_UNARY_OPERATOR as i32
        {
            (*token).type_0 = tokenValue as avifSampleTransformTokenType;
        } else if tokenValue as i32 >= AVIF_SAMPLE_TRANSFORM_FIRST_BINARY_OPERATOR as i32
            && tokenValue as i32 <= AVIF_SAMPLE_TRANSFORM_LAST_BINARY_OPERATOR as i32
        {
            (*token).type_0 = tokenValue as avifSampleTransformTokenType;
        } else {
            (*token).type_0 = AVIF_SAMPLE_TRANSFORM_RESERVED;
        }
        t = t.wrapping_add(1);
    }
    if (avifROStreamRemainingBytes(s) != 0) {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseSampleTransformImageBox(
    raw: *const u8,
    rawLen: usize,
    numInputImageItems: u32,
    expression: *mut avifSampleTransformExpression,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[sato]".as_ptr());
    let mut version: u8 = 0;
    let mut reserved: u8 = 0;
    let mut bitDepth: u8 = 0;
    if avifROStreamReadBitsU8(&mut s, &mut version, 2) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if avifROStreamReadBitsU8(&mut s, &mut reserved, 4) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if avifROStreamReadBitsU8(&mut s, &mut bitDepth, 2) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if (version as i32 != 0) {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if (bitDepth as i32 != AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32 as i32) {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let result: avifResult = avifParseSampleTransformTokens(&mut s, expression);
    if result != AVIF_RESULT_OK {
        avifArrayDestroy(expression as *mut core::ffi::c_void);
        return result;
    }
    if avifSampleTransformExpressionIsValid(expression, numInputImageItems) == 0 {
        avifArrayDestroy(expression as *mut core::ffi::c_void);
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifDecoderItemCodecConfigOrFirstCellCodecConfig(
    item: *const avifDecoderItem,
) -> *const avifProperty {
    if memcmp(
        (*item).type_0.as_ptr() as *const core::ffi::c_void,
        c"grid".as_ptr() as *const core::ffi::c_void,
        4,
    ) == 0
    {
        let mut i: u32 = 0;
        while i < (*(*item).meta).items.count {
            let inputImageItem: *mut avifDecoderItem =
                *(*(*item).meta).items.item.offset(i as isize);
            if avifIsDimgInput(item, (*inputImageItem).id, core::ptr::null_mut()) != 0 {
                return avifPropertyArrayFind(
                    &(*inputImageItem).properties,
                    avifGetConfigurationPropertyName(avifGetCodecType(
                        (*inputImageItem).type_0.as_mut_ptr(),
                    )),
                );
            }
            i = i.wrapping_add(1);
        }
    }
    avifPropertyArrayFind(
        &(*item).properties,
        avifGetConfigurationPropertyName(avifGetCodecType((*item).type_0.as_ptr())),
    )
}
unsafe extern "C" fn avifDecoderSampleTransformItemValidateProperties(
    satoItem: *const avifDecoderItem,
    diag: *mut avifDiagnostics,
) -> avifResult {
    if (memcmp(
        (*satoItem).type_0.as_ptr() as *const core::ffi::c_void,
        c"sato".as_ptr() as *const core::ffi::c_void,
        4,
    ) != 0)
    {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let pixiProp: *const avifProperty =
        avifPropertyArrayFind(&(*satoItem).properties, c"pixi".as_ptr());
    if pixiProp.is_null() {
        avifDiagnosticsPrintf(
            diag,
            c"Item ID %u of type 'sato' is missing mandatory pixi property".as_ptr(),
            (*satoItem).id,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut i: u8 = 1;
    while (i as i32) < (*pixiProp).u.pixi.planeCount as i32 {
        if ((*pixiProp).u.pixi.planeDepths[i as usize] as i32
            != (*pixiProp).u.pixi.planeDepths[0] as i32)
        {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        i = i.wrapping_add(1);
    }
    if (((*pixiProp).u.pixi.planeCount as i32) < 1) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let depth: u8 = (*pixiProp).u.pixi.planeDepths[0];
    if depth as i32 != 8 && depth as i32 != 10 && depth as i32 != 12 && depth as i32 != 16 {
        avifDiagnosticsPrintf(
            diag,
            c"Item ID %u of type 'sato' with depth %u (specified by pixi property) is not supported".as_ptr(),
            (*satoItem).id,
            depth as i32,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let ispeProp: *const avifProperty =
        avifPropertyArrayFind(&(*satoItem).properties, c"ispe".as_ptr());
    if ispeProp.is_null() {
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
            let inputImageItemIspeProp: *const avifProperty =
                avifPropertyArrayFind(&(*inputImageItem).properties, c"ispe".as_ptr());
            if inputImageItemIspeProp.is_null() {
                avifDiagnosticsPrintf(
                    diag,
                    c"Item ID %u is missing mandatory ispe property".as_ptr(),
                    (*inputImageItem).id,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let inputImageItemCodecConfig: *const avifProperty =
                avifDecoderItemCodecConfigOrFirstCellCodecConfig(inputImageItem);
            if inputImageItemCodecConfig.is_null() {
                avifDiagnosticsPrintf(
                    diag,
                    c"Item ID %u of type '%.4s' is missing mandatory codec configuration property"
                        .as_ptr(),
                    (*inputImageItem).id,
                    (*inputImageItem).type_0.as_mut_ptr() as *const core::ffi::c_char,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let mut j: u32 = i_0.wrapping_add(1);
            while j < (*(*satoItem).meta).items.count {
                let otherInputImageItem: *mut avifDecoderItem =
                    *(*(*satoItem).meta).items.item.offset(j as isize);
                if (avifIsDimgInput(satoItem, (*otherInputImageItem).id, core::ptr::null_mut())
                    != 0)
                {
                    let otherInputImageItemIspeProp: *const avifProperty =
                        avifPropertyArrayFind(&(*otherInputImageItem).properties, c"ispe".as_ptr());
                    if otherInputImageItemIspeProp.is_null() {
                        avifDiagnosticsPrintf(
                            diag,
                            c"Item ID %u of type '%.4s' is missing mandatory ispe property"
                                .as_ptr(),
                            (*otherInputImageItem).id,
                            (*otherInputImageItem).type_0.as_mut_ptr() as *const core::ffi::c_char,
                        );
                        return AVIF_RESULT_BMFF_PARSE_FAILED;
                    }
                    if (*inputImageItemIspeProp).u.ispe.width
                        != (*otherInputImageItemIspeProp).u.ispe.width
                        || (*inputImageItemIspeProp).u.ispe.height
                            != (*otherInputImageItemIspeProp).u.ispe.height
                    {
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
                    let otherInputImageItemCodecConfig: *const avifProperty =
                        avifDecoderItemCodecConfigOrFirstCellCodecConfig(otherInputImageItem);
                    if otherInputImageItemCodecConfig.is_null() {
                        avifDiagnosticsPrintf(
                            diag,
                            c"Item ID %u of type '%.4s' is missing mandatory codec configuration property".as_ptr(),
                            (*otherInputImageItem).id,
                            (*otherInputImageItem).type_0.as_mut_ptr()
                                as *const core::ffi::c_char,
                        );
                        return AVIF_RESULT_BMFF_PARSE_FAILED;
                    }
                    if (*inputImageItemCodecConfig).u.av1C.monochrome as i32
                        != (*otherInputImageItemCodecConfig).u.av1C.monochrome as i32
                        || (*inputImageItemCodecConfig).u.av1C.chromaSubsamplingX as i32
                            != (*otherInputImageItemCodecConfig).u.av1C.chromaSubsamplingX as i32
                        || (*inputImageItemCodecConfig).u.av1C.chromaSubsamplingY as i32
                            != (*otherInputImageItemCodecConfig).u.av1C.chromaSubsamplingY as i32
                        || (*inputImageItemCodecConfig).u.av1C.chromaSamplePosition as i32
                            != (*otherInputImageItemCodecConfig)
                                .u
                                .av1C
                                .chromaSamplePosition as i32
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
    if !(avifPropertyArrayFind(&(*satoItem).properties, c"clap".as_ptr())).is_null() {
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
            let result___0: avifResult = avifParseImageGridBox(
                grid,
                readData.data,
                readData.size,
                (*decoder).imageSizeLimit,
                (*decoder).imageDimensionLimit,
                (*(*decoder).data).diag,
            );
            if result___0 != AVIF_RESULT_OK {
                return result___0;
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
            if (dimgItemCount != (*grid).rows.wrapping_mul((*grid).columns)) {
                return AVIF_RESULT_INVALID_IMAGE_GRID;
            }
        } else if !((*grid).rows > 0 && (*grid).columns > 0) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        *codecType = avifDecoderItemGetGridCodecType(item);
        if (*codecType == AVIF_CODEC_TYPE_UNKNOWN) {
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
    } else {
        *codecType = avifGetCodecType((*item).type_0.as_mut_ptr());
        if (*codecType == AVIF_CODEC_TYPE_UNKNOWN) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseImageSpatialExtentsProperty(
    prop: *mut avifProperty,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[ispe]".as_ptr());
    if avifROStreamReadAndEnforceVersion(&mut s, 0, core::ptr::null_mut()) == 0 {
        return AVIF_FALSE;
    }
    let ispe: *mut avifImageSpatialExtents = &mut (*prop).u.ispe;
    if avifROStreamReadU32(&mut s, &mut (*ispe).width) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(&mut s, &mut (*ispe).height) == 0 {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseAuxiliaryTypeProperty(
    prop: *mut avifProperty,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[auxC]".as_ptr());
    if avifROStreamReadAndEnforceVersion(&mut s, 0, core::ptr::null_mut()) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadString(&mut s, (*prop).u.auxC.auxType.as_mut_ptr(), 64) == 0 {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseColourInformationBox(
    prop: *mut avifProperty,
    rawOffset: u64,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[colr]".as_ptr());
    let colr: *mut avifColourInformationBox = &mut (*prop).u.colr;
    (*colr).hasICC = AVIF_FALSE;
    (*colr).hasNCLX = AVIF_FALSE;
    let mut colorType: [u8; 4] = [0; 4];
    if avifROStreamRead(&mut s, colorType.as_mut_ptr(), 4) == 0 {
        return AVIF_FALSE;
    }
    if memcmp(
        colorType.as_mut_ptr() as *const core::ffi::c_void,
        c"rICC".as_ptr() as *const core::ffi::c_void,
        4,
    ) == 0
        || memcmp(
            colorType.as_mut_ptr() as *const core::ffi::c_void,
            c"prof".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
    {
        (*colr).iccOffset = rawOffset.wrapping_add(avifROStreamOffset(&s) as u64);
        (*colr).iccSize = avifROStreamRemainingBytes(&s);
        if (*colr).iccSize == 0 {
            avifDiagnosticsPrintf(diag, c"Box[colr] contains empty ICC_profile".as_ptr());
            return AVIF_FALSE;
        }
        (*colr).hasICC = AVIF_TRUE;
    } else if memcmp(
        colorType.as_mut_ptr() as *const core::ffi::c_void,
        c"nclx".as_ptr() as *const core::ffi::c_void,
        4,
    ) == 0
    {
        if avifROStreamReadU16(&mut s, &mut (*colr).colorPrimaries) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU16(&mut s, &mut (*colr).transferCharacteristics) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU16(&mut s, &mut (*colr).matrixCoefficients) == 0 {
            return AVIF_FALSE;
        }
        let mut full_range_flag: u8 = 0;
        if avifROStreamReadBitsU8(&mut s, &mut full_range_flag, 1) == 0 {
            return AVIF_FALSE;
        }
        (*colr).range = (if full_range_flag as i32 != 0 {
            AVIF_RANGE_FULL as i32
        } else {
            AVIF_RANGE_LIMITED as i32
        }) as avifRange;
        let mut reserved: u8 = 0;
        if avifROStreamReadBitsU8(&mut s, &mut reserved, 7) == 0 {
            return AVIF_FALSE;
        }
        if reserved != 0 {
            avifDiagnosticsPrintf(
                diag,
                c"Box[colr] contains nonzero reserved bits [%u]".as_ptr(),
                reserved as i32,
            );
            return AVIF_FALSE;
        }
        (*colr).hasNCLX = AVIF_TRUE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseContentLightLevelInformation(
    s: *mut avifROStream,
    clli: *mut avifContentLightLevelInformationBox,
) -> avifResult {
    if avifROStreamReadBitsU16(s, &mut (*clli).maxCLL, 16) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if avifROStreamReadBitsU16(s, &mut (*clli).maxPALL, 16) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseContentLightLevelInformationBox(
    prop: *mut avifProperty,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[clli]".as_ptr());
    let result__: avifResult = avifParseContentLightLevelInformation(&mut s, &mut (*prop).u.clli);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseCodecConfiguration(
    s: *mut avifROStream,
    config: *mut avifCodecConfigurationBox,
    configPropName: *const core::ffi::c_char,
    diag: *mut avifDiagnostics,
) -> avifBool {
    let av1COffset: usize = avifROStreamOffset(s);
    let mut marker: u32 = 0;
    let mut version: u32 = 0;
    if avifROStreamReadBitsU32(s, &mut marker, 1) == 0 {
        return AVIF_FALSE;
    }
    if marker == 0 {
        avifDiagnosticsPrintf(
            diag,
            c"%.4s contains illegal marker: [%u]".as_ptr(),
            configPropName,
            marker,
        );
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU32(s, &mut version, 7) == 0 {
        return AVIF_FALSE;
    }
    if version != 1 {
        avifDiagnosticsPrintf(
            diag,
            c"%.4s contains illegal version: [%u]".as_ptr(),
            configPropName,
            version,
        );
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU8(s, &mut (*config).seqProfile, 3) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU8(s, &mut (*config).seqLevelIdx0, 5) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU8(s, &mut (*config).seqTier0, 1) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU8(s, &mut (*config).highBitdepth, 1) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU8(s, &mut (*config).twelveBit, 1) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU8(s, &mut (*config).monochrome, 1) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU8(s, &mut (*config).chromaSubsamplingX, 1) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU8(s, &mut (*config).chromaSubsamplingY, 1) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU8(s, &mut (*config).chromaSamplePosition, 2) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamSkip(s, 1) == 0 {
        return AVIF_FALSE;
    }
    if (avifROStreamOffset(s).wrapping_sub(av1COffset) != 4) {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseCodecConfigurationBoxProperty(
    prop: *mut avifProperty,
    raw: *const u8,
    rawLen: usize,
    configPropName: *const core::ffi::c_char,
    diag: *mut avifDiagnostics,
) -> avifBool {
    let mut diagContext: [core::ffi::c_char; 10] = [0; 10];
    snprintf(
        diagContext.as_mut_ptr(),
        size_of::<[core::ffi::c_char; 10]>(),
        c"Box[%.4s]".as_ptr(),
        configPropName,
    );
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
    avifROStreamStart(&mut s, &mut s_roData, diag, diagContext.as_mut_ptr());
    avifParseCodecConfiguration(&mut s, &mut (*prop).u.av1C, configPropName, diag)
}
unsafe extern "C" fn avifParsePixelAspectRatioBoxProperty(
    prop: *mut avifProperty,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[pasp]".as_ptr());
    let pasp: *mut avifPixelAspectRatioBox = &mut (*prop).u.pasp;
    if avifROStreamReadU32(&mut s, &mut (*pasp).hSpacing) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(&mut s, &mut (*pasp).vSpacing) == 0 {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseCleanApertureBoxProperty(
    prop: *mut avifProperty,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[clap]".as_ptr());
    let clap: *mut avifCleanApertureBox = &mut (*prop).u.clap;
    if avifROStreamReadU32(&mut s, &mut (*clap).widthN) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(&mut s, &mut (*clap).widthD) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(&mut s, &mut (*clap).heightN) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(&mut s, &mut (*clap).heightD) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(&mut s, &mut (*clap).horizOffN) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(&mut s, &mut (*clap).horizOffD) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(&mut s, &mut (*clap).vertOffN) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(&mut s, &mut (*clap).vertOffD) == 0 {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseImageRotationProperty(
    prop: *mut avifProperty,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[irot]".as_ptr());
    let irot: *mut avifImageRotation = &mut (*prop).u.irot;
    let mut reserved: u8 = 0;
    if avifROStreamReadBitsU8(&mut s, &mut reserved, 6) == 0 {
        return AVIF_FALSE;
    }
    if reserved != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[irot] contains nonzero reserved bits [%u]".as_ptr(),
            reserved as i32,
        );
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU8(&mut s, &mut (*irot).angle, 2) == 0 {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseImageMirrorProperty(
    prop: *mut avifProperty,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[imir]".as_ptr());
    let imir: *mut avifImageMirror = &mut (*prop).u.imir;
    let mut reserved: u8 = 0;
    if avifROStreamReadBitsU8(&mut s, &mut reserved, 7) == 0 {
        return AVIF_FALSE;
    }
    if reserved != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[imir] contains nonzero reserved bits [%u]".as_ptr(),
            reserved as i32,
        );
        return AVIF_FALSE;
    }
    if avifROStreamReadBitsU8(&mut s, &mut (*imir).axis, 1) == 0 {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParsePixelInformationProperty(
    prop: *mut avifProperty,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[pixi]".as_ptr());
    let mut flags: u32 = 0;
    if avifROStreamReadAndEnforceVersion(&mut s, 0, &mut flags) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let pixi: *mut avifPixelInformationProperty = &mut (*prop).u.pixi;
    if avifROStreamRead(&mut s, &mut (*pixi).planeCount, 1) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if ((*pixi).planeCount as i32) < 1 || (*pixi).planeCount as i32 > MAX_PIXI_PLANE_DEPTHS {
        avifDiagnosticsPrintf(
            diag,
            c"Box[pixi] contains unsupported plane count [%u]".as_ptr(),
            (*pixi).planeCount as i32,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut i: u8 = 0;
    while (i as i32) < (*pixi).planeCount as i32 {
        if avifROStreamRead(
            &mut s,
            (*pixi).planeDepths.as_mut_ptr().offset(i as isize),
            1,
        ) == 0
        {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if (*pixi).planeDepths[i as usize] as i32 == 0 {
            avifDiagnosticsPrintf(
                diag,
                c"Box[pixi] plane depth shall not be 0 for channel %u".as_ptr(),
                i as i32,
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if (*pixi).planeDepths[i as usize] as i32 > 16 {
            avifDiagnosticsPrintf(
                diag,
                c"Box[pixi] plane depth %d is not supported".as_ptr(),
                (*pixi).planeDepths[i as usize] as i32,
            );
            return AVIF_RESULT_NOT_IMPLEMENTED;
        }
        if (*pixi).planeDepths[i as usize] as i32 != (*pixi).planeDepths[0] as i32 {
            avifDiagnosticsPrintf(
                diag,
                c"Box[pixi] contains unsupported mismatched plane depths [%u != %u]".as_ptr(),
                (*pixi).planeDepths[i as usize] as i32,
                (*pixi).planeDepths[0] as i32,
            );
            return AVIF_RESULT_NOT_IMPLEMENTED;
        }
        i = i.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseOperatingPointSelectorProperty(
    prop: *mut avifProperty,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[a1op]".as_ptr());
    let a1op: *mut avifOperatingPointSelectorProperty = &mut (*prop).u.a1op;
    if avifROStreamRead(&mut s, &mut (*a1op).opIndex, 1) == 0 {
        return AVIF_FALSE;
    }
    if (*a1op).opIndex as i32 > 31 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[a1op] contains an unsupported operating point [%u]".as_ptr(),
            (*a1op).opIndex as i32,
        );
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseLayerSelectorProperty(
    prop: *mut avifProperty,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[lsel]".as_ptr());
    let lsel: *mut avifLayerSelectorProperty = &mut (*prop).u.lsel;
    if avifROStreamReadU16(&mut s, &mut (*lsel).layerID) == 0 {
        return AVIF_FALSE;
    }
    if (*lsel).layerID as i32 != 0xffff && (*lsel).layerID as i32 >= AVIF_MAX_AV1_LAYER_COUNT {
        avifDiagnosticsPrintf(
            diag,
            c"Box[lsel] contains an unsupported layer [%u]".as_ptr(),
            (*lsel).layerID as i32,
        );
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseAV1LayeredImageIndexingProperty(
    prop: *mut avifProperty,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[a1lx]".as_ptr());
    let a1lx: *mut avifAV1LayeredImageIndexingProperty = &mut (*prop).u.a1lx;
    let mut largeSize: u8 = 0;
    if avifROStreamRead(&mut s, &mut largeSize, 1) == 0 {
        return AVIF_FALSE;
    }
    if largeSize as i32 & 0xfe != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[a1lx] has bits set in the reserved section [%u]".as_ptr(),
            largeSize as i32,
        );
        return AVIF_FALSE;
    }
    let mut i: i32 = 0;
    while i < 3 {
        if largeSize != 0 {
            if avifROStreamReadU32(&mut s, (*a1lx).layerSize.as_mut_ptr().offset(i as isize)) == 0 {
                return AVIF_FALSE;
            }
        } else {
            let mut layerSize16: u16 = 0;
            if avifROStreamReadU16(&mut s, &mut layerSize16) == 0 {
                return AVIF_FALSE;
            }
            (*a1lx).layerSize[i as usize] = layerSize16 as u32;
        }
        i += 1;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseItemPropertyContainerBox(
    properties: *mut avifPropertyArray,
    rawOffset: u64,
    raw: *const u8,
    rawLen: usize,
    isTrack: avifBool,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[ipco]".as_ptr());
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
        let prop: *mut avifProperty =
            avifArrayPush(properties as *mut core::ffi::c_void) as *mut avifProperty;
        if prop.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        memcpy(
            (*prop).type_0.as_mut_ptr() as *mut core::ffi::c_void,
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            4,
        );
        (*prop).isOpaque = AVIF_FALSE;
        if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"ispe".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParseImageSpatialExtentsProperty(
                prop,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"auxC".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
            && isTrack == 0
            || memcmp(
                header.type_0.as_mut_ptr() as *const core::ffi::c_void,
                c"auxi".as_ptr() as *const core::ffi::c_void,
                4,
            ) == 0
                && isTrack != 0
        {
            if avifParseAuxiliaryTypeProperty(prop, avifROStreamCurrent(&mut s), header.size, diag)
                == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"colr".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParseColourInformationBox(
                prop,
                rawOffset.wrapping_add(avifROStreamOffset(&s) as u64),
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"av1C".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParseCodecConfigurationBoxProperty(
                prop,
                avifROStreamCurrent(&mut s),
                header.size,
                c"av1C".as_ptr(),
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"pasp".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParsePixelAspectRatioBoxProperty(
                prop,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"clap".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParseCleanApertureBoxProperty(
                prop,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"irot".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParseImageRotationProperty(prop, avifROStreamCurrent(&mut s), header.size, diag)
                == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"imir".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParseImageMirrorProperty(prop, avifROStreamCurrent(&mut s), header.size, diag)
                == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"pixi".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result__: avifResult = avifParsePixelInformationProperty(
                prop,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            );
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"a1op".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParseOperatingPointSelectorProperty(
                prop,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"lsel".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParseLayerSelectorProperty(prop, avifROStreamCurrent(&mut s), header.size, diag)
                == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"a1lx".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParseAV1LayeredImageIndexingProperty(
                prop,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"clli".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result___0: avifResult = avifParseContentLightLevelInformationBox(
                prop,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            );
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
        } else {
            (*prop).isOpaque = AVIF_TRUE;
            memset(
                &mut (*prop).u.opaque as *mut avifOpaqueProperty as *mut core::ffi::c_void,
                0,
                size_of::<avifOpaqueProperty>(),
            );
            memcpy(
                (*prop).u.opaque.usertype.as_mut_ptr() as *mut core::ffi::c_void,
                header.usertype.as_mut_ptr() as *const core::ffi::c_void,
                size_of::<[u8; 16]>(),
            );
            let result___1: avifResult = avifRWDataSet(
                &mut (*prop).u.opaque.boxPayload,
                avifROStreamCurrent(&mut s),
                header.size,
            );
            if result___1 != AVIF_RESULT_OK {
                return result___1;
            }
        }
        if avifROStreamSkip(&mut s, header.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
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
                if propertyIndex >= (*meta).properties.count {
                    avifDiagnosticsPrintf(
                        diag,
                        c"Box[ipma] for item ID [%u] contains an illegal property index [%u] (out of [%u] properties)".as_ptr(),
                        itemID,
                        propertyIndex,
                        (*meta).properties.count,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                let srcProp: *const avifProperty =
                    (*meta).properties.prop.offset(propertyIndex as isize);
                let supportedType: avifBool = ((*srcProp).isOpaque == 0) as i32;
                if supportedType != 0 {
                    if essential != 0 {
                        static mut nonessentialTypes: [*const core::ffi::c_char; 1] =
                            [c"a1lx".as_ptr()];
                        let nonessentialTypesCount: usize =
                            (size_of::<[*const core::ffi::c_char; 1]>())
                                .wrapping_div(size_of::<*const core::ffi::c_char>());
                        let mut i: usize = 0;
                        while i < nonessentialTypesCount {
                            if memcmp(
                                (*srcProp).type_0.as_ptr() as *const core::ffi::c_void,
                                nonessentialTypes[i] as *const core::ffi::c_void,
                                4,
                            ) == 0
                            {
                                avifDiagnosticsPrintf(
                                    diag,
                                    c"Item ID [%u] has a %s property association which must not be marked essential, but is".as_ptr(),
                                    itemID,
                                    nonessentialTypes[i],
                                );
                                return AVIF_RESULT_BMFF_PARSE_FAILED;
                            }
                            i = i.wrapping_add(1);
                        }
                    } else {
                        static mut essentialTypes: [*const core::ffi::c_char; 5] = [
                            c"a1op".as_ptr(),
                            c"lsel".as_ptr(),
                            c"clap".as_ptr(),
                            c"irot".as_ptr(),
                            c"imir".as_ptr(),
                        ];
                        let essentialTypesCount: usize =
                            (size_of::<[*const core::ffi::c_char; 5]>())
                                .wrapping_div(size_of::<*const core::ffi::c_char>());
                        let mut i_0: usize = 0;
                        while i_0 < essentialTypesCount {
                            if memcmp(
                                (*srcProp).type_0.as_ptr() as *const core::ffi::c_void,
                                essentialTypes[i_0] as *const core::ffi::c_void,
                                4,
                            ) == 0
                            {
                                avifDiagnosticsPrintf(
                                    diag,
                                    c"Item ID [%u] has a %s property association which must be marked essential, but is not".as_ptr(),
                                    itemID,
                                    essentialTypes[i_0],
                                );
                                return AVIF_RESULT_BMFF_PARSE_FAILED;
                            }
                            i_0 = i_0.wrapping_add(1);
                        }
                    }
                    let dstProp: *mut avifProperty = avifArrayPush(
                        &mut (*item).properties as *mut avifPropertyArray as *mut core::ffi::c_void,
                    ) as *mut avifProperty;
                    if dstProp.is_null() {
                        return AVIF_RESULT_OUT_OF_MEMORY;
                    }
                    *dstProp = *srcProp;
                } else {
                    if essential != 0 {
                        (*item).hasUnsupportedEssentialProperty = AVIF_TRUE;
                    }
                    let dstProp_0: *mut avifProperty = avifArrayPush(
                        &mut (*item).properties as *mut avifPropertyArray as *mut core::ffi::c_void,
                    ) as *mut avifProperty;
                    if dstProp_0.is_null() {
                        return AVIF_RESULT_OUT_OF_MEMORY;
                    }
                    (*dstProp_0).isOpaque = AVIF_TRUE;
                    memcpy(
                        (*dstProp_0).type_0.as_mut_ptr() as *mut core::ffi::c_void,
                        (*srcProp).type_0.as_ptr() as *const core::ffi::c_void,
                        size_of::<[u8; 4]>(),
                    );
                    memcpy(
                        (*dstProp_0).u.opaque.usertype.as_mut_ptr() as *mut core::ffi::c_void,
                        (*srcProp).u.opaque.usertype.as_ptr() as *const core::ffi::c_void,
                        size_of::<[u8; 16]>(),
                    );
                    let result___1: avifResult = avifRWDataSet(
                        &mut (*dstProp_0).u.opaque.boxPayload,
                        (*srcProp).u.opaque.boxPayload.data,
                        (*srcProp).u.opaque.boxPayload.size,
                    );
                    if result___1 != AVIF_RESULT_OK {
                        return result___1;
                    }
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
    let result__: avifResult = avifParseItemPropertyContainerBox(
        &mut (*meta).properties,
        rawOffset.wrapping_add(avifROStreamOffset(&s) as u64),
        avifROStreamCurrent(&mut s),
        ipcoHeader.size,
        0,
        diag,
    ) as avifResult;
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
        if (version as i32 != 3) {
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
                let result___2: avifResult = avifAddReference(
                    &mut (*item).references,
                    irefHeader.type_0.as_mut_ptr() as *const core::ffi::c_char,
                    toID,
                );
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
                let mut handlerType: [u8; 4] = [0; 4];
                if avifParseHandlerBox(
                    avifROStreamCurrent(&mut s),
                    header.size,
                    handlerType.as_mut_ptr(),
                    diag,
                ) == 0
                {
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                if memcmp(
                    handlerType.as_mut_ptr() as *const core::ffi::c_void,
                    c"pict".as_ptr() as *const core::ffi::c_void,
                    4,
                ) != 0
                {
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
unsafe extern "C" fn avifParseTrackHeaderBox(
    track: *mut avifTrack,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[tkhd]".as_ptr());
    let mut version: u8 = 0;
    if avifROStreamReadVersionAndFlags(&mut s, &mut version, core::ptr::null_mut()) == 0 {
        return AVIF_FALSE;
    }
    let mut ignored32: u32 = 0;
    let mut trackID: u32 = 0;
    let mut ignored64: u64 = 0;
    if version as i32 == 1 {
        if avifROStreamReadU64(&mut s, &mut ignored64) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU64(&mut s, &mut ignored64) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(&mut s, &mut trackID) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(&mut s, &mut ignored32) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU64(&mut s, &mut (*track).trackDuration) == 0 {
            return AVIF_FALSE;
        }
    } else if version as i32 == 0 {
        let mut trackDuration: u32 = 0;
        if avifROStreamReadU32(&mut s, &mut ignored32) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(&mut s, &mut ignored32) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(&mut s, &mut trackID) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(&mut s, &mut ignored32) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(&mut s, &mut trackDuration) == 0 {
            return AVIF_FALSE;
        }
        (*track).trackDuration = (if trackDuration == AVIF_INDEFINITE_DURATION32 {
            AVIF_INDEFINITE_DURATION64
        } else {
            trackDuration as u64
        });
    } else {
        avifDiagnosticsPrintf(
            diag,
            c"Box[tkhd] has an unsupported version [%u]".as_ptr(),
            version as i32,
        );
        return AVIF_FALSE;
    }
    (*track).id = trackID;
    if avifROStreamSkip(&mut s, 52) == 0 {
        return AVIF_FALSE;
    }
    let mut width: u32 = 0;
    let mut height: u32 = 0;
    if avifROStreamReadU32(&mut s, &mut width) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamReadU32(&mut s, &mut height) == 0 {
        return AVIF_FALSE;
    }
    (*track).width = width >> 16;
    (*track).height = height >> 16;
    AVIF_TRUE
}
unsafe extern "C" fn avifParseMediaHeaderBox(
    track: *mut avifTrack,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[mdhd]".as_ptr());
    let mut version: u8 = 0;
    if avifROStreamReadVersionAndFlags(&mut s, &mut version, core::ptr::null_mut()) == 0 {
        return AVIF_FALSE;
    }
    let mut ignored32: u32 = 0;
    let mut mediaTimescale: u32 = 0;
    let mut mediaDuration32: u32 = 0;
    let mut ignored64: u64 = 0;
    let mut mediaDuration64: u64 = 0;
    if version as i32 == 1 {
        if avifROStreamReadU64(&mut s, &mut ignored64) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU64(&mut s, &mut ignored64) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(&mut s, &mut mediaTimescale) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU64(&mut s, &mut mediaDuration64) == 0 {
            return AVIF_FALSE;
        }
        (*track).mediaDuration = mediaDuration64;
    } else if version as i32 == 0 {
        if avifROStreamReadU32(&mut s, &mut ignored32) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(&mut s, &mut ignored32) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(&mut s, &mut mediaTimescale) == 0 {
            return AVIF_FALSE;
        }
        if avifROStreamReadU32(&mut s, &mut mediaDuration32) == 0 {
            return AVIF_FALSE;
        }
        (*track).mediaDuration = mediaDuration32 as u64;
    } else {
        avifDiagnosticsPrintf(
            diag,
            c"Box[mdhd] has an unsupported version [%u]".as_ptr(),
            version as i32,
        );
        return AVIF_FALSE;
    }
    (*track).mediaTimescale = mediaTimescale;
    AVIF_TRUE
}
unsafe extern "C" fn avifParseChunkOffsetBox(
    sampleTable: *mut avifSampleTable,
    largeOffsets: avifBool,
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
    avifROStreamStart(
        &mut s,
        &mut s_roData,
        diag,
        if largeOffsets != 0 {
            c"Box[co64]".as_ptr()
        } else {
            c"Box[stco]".as_ptr()
        },
    );
    if avifROStreamReadAndEnforceVersion(&mut s, 0, core::ptr::null_mut()) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut entryCount: u32 = 0;
    if avifROStreamReadU32(&mut s, &mut entryCount) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut i: u32 = 0;
    while i < entryCount {
        let mut offset: u64 = 0;
        if largeOffsets != 0 {
            if avifROStreamReadU64(&mut s, &mut offset) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else {
            let mut offset32: u32 = 0;
            if avifROStreamReadU32(&mut s, &mut offset32) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            offset = offset32 as u64;
        }
        let chunk: *mut avifSampleTableChunk = avifArrayPush(
            &mut (*sampleTable).chunks as *mut avifSampleTableChunkArray as *mut core::ffi::c_void,
        ) as *mut avifSampleTableChunk;
        if chunk.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        (*chunk).offset = offset;
        i = i.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseSampleToChunkBox(
    sampleTable: *mut avifSampleTable,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[stsc]".as_ptr());
    if avifROStreamReadAndEnforceVersion(&mut s, 0, core::ptr::null_mut()) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut entryCount: u32 = 0;
    if avifROStreamReadU32(&mut s, &mut entryCount) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut prevFirstChunk: u32 = 0;
    let mut i: u32 = 0;
    while i < entryCount {
        let sampleToChunk: *mut avifSampleTableSampleToChunk = avifArrayPush(
            &mut (*sampleTable).sampleToChunks as *mut avifSampleTableSampleToChunkArray
                as *mut core::ffi::c_void,
        )
            as *mut avifSampleTableSampleToChunk;
        if sampleToChunk.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if avifROStreamReadU32(&mut s, &mut (*sampleToChunk).firstChunk) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if avifROStreamReadU32(&mut s, &mut (*sampleToChunk).samplesPerChunk) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if avifROStreamReadU32(&mut s, &mut (*sampleToChunk).sampleDescriptionIndex) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if i == 0 {
            if (*sampleToChunk).firstChunk != 1 {
                avifDiagnosticsPrintf(
                    diag,
                    c"Box[stsc] does not begin with chunk 1 [%u]".as_ptr(),
                    (*sampleToChunk).firstChunk,
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if (*sampleToChunk).firstChunk <= prevFirstChunk {
            avifDiagnosticsPrintf(
                diag,
                c"Box[stsc] chunks are not strictly increasing".as_ptr(),
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        prevFirstChunk = (*sampleToChunk).firstChunk;
        i = i.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseSampleSizeBox(
    sampleTable: *mut avifSampleTable,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[stsz]".as_ptr());
    if avifROStreamReadAndEnforceVersion(&mut s, 0, core::ptr::null_mut()) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut allSamplesSize: u32 = 0;
    let mut sampleCount: u32 = 0;
    if avifROStreamReadU32(&mut s, &mut allSamplesSize) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if avifROStreamReadU32(&mut s, &mut sampleCount) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if allSamplesSize > 0 {
        (*sampleTable).allSamplesSize = allSamplesSize;
    } else {
        let mut i: u32 = 0;
        while i < sampleCount {
            let sampleSize: *mut avifSampleTableSampleSize = avifArrayPush(
                &mut (*sampleTable).sampleSizes as *mut avifSampleTableSampleSizeArray
                    as *mut core::ffi::c_void,
            )
                as *mut avifSampleTableSampleSize;
            if sampleSize.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            if avifROStreamReadU32(&mut s, &mut (*sampleSize).size) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            i = i.wrapping_add(1);
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseSyncSampleBox(
    sampleTable: *mut avifSampleTable,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[stss]".as_ptr());
    if avifROStreamReadAndEnforceVersion(&mut s, 0, core::ptr::null_mut()) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut entryCount: u32 = 0;
    if avifROStreamReadU32(&mut s, &mut entryCount) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut i: u32 = 0;
    while i < entryCount {
        let mut sampleNumber: u32 = 0;
        if avifROStreamReadU32(&mut s, &mut sampleNumber) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let syncSample: *mut avifSyncSample = avifArrayPush(
            &mut (*sampleTable).syncSamples as *mut avifSyncSampleArray as *mut core::ffi::c_void,
        ) as *mut avifSyncSample;
        if syncSample.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        (*syncSample).sampleNumber = sampleNumber;
        i = i.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseTimeToSampleBox(
    sampleTable: *mut avifSampleTable,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[stts]".as_ptr());
    if avifROStreamReadAndEnforceVersion(&mut s, 0, core::ptr::null_mut()) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut entryCount: u32 = 0;
    if avifROStreamReadU32(&mut s, &mut entryCount) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut i: u32 = 0;
    while i < entryCount {
        let timeToSample: *mut avifSampleTableTimeToSample = avifArrayPush(
            &mut (*sampleTable).timeToSamples as *mut avifSampleTableTimeToSampleArray
                as *mut core::ffi::c_void,
        )
            as *mut avifSampleTableTimeToSample;
        if timeToSample.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if avifROStreamReadU32(&mut s, &mut (*timeToSample).sampleCount) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if avifROStreamReadU32(&mut s, &mut (*timeToSample).sampleDelta) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        i = i.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseSampleDescriptionBox(
    sampleTable: *mut avifSampleTable,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[stsd]".as_ptr());
    let mut version: u8 = 0;
    if avifROStreamReadVersionAndFlags(&mut s, &mut version, core::ptr::null_mut()) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if version as i32 != 0 && version as i32 != 1 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[stsd]: Expecting box version 0 or 1, got version %u".as_ptr(),
            version as i32,
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut entryCount: u32 = 0;
    if avifROStreamReadU32(&mut s, &mut entryCount) == 0 {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    let mut i: u32 = 0;
    while i < entryCount {
        let mut sampleEntryHeader: avifBoxHeader = avifBoxHeader {
            isSizeZeroBox: 0,
            size: 0,
            type_0: [0; 4],
            usertype: [0; 16],
        };
        if avifROStreamReadBoxHeader(&mut s, &mut sampleEntryHeader) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        let description: *mut avifSampleDescription = avifArrayPush(
            &mut (*sampleTable).sampleDescriptions as *mut avifSampleDescriptionArray
                as *mut core::ffi::c_void,
        ) as *mut avifSampleDescription;
        if description.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if avifArrayCreate(
            &mut (*description).properties as *mut avifPropertyArray as *mut core::ffi::c_void,
            size_of::<avifProperty>() as u32,
            16,
        ) == 0
        {
            avifArrayPop(
                &mut (*sampleTable).sampleDescriptions as *mut avifSampleDescriptionArray
                    as *mut core::ffi::c_void,
            );
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        memcpy(
            (*description).format.as_mut_ptr() as *mut core::ffi::c_void,
            sampleEntryHeader.type_0.as_mut_ptr() as *const core::ffi::c_void,
            size_of::<[u8; 4]>(),
        );
        let sampleEntryBytes: usize = sampleEntryHeader.size;
        if avifGetCodecType((*description).format.as_mut_ptr()) != AVIF_CODEC_TYPE_UNKNOWN {
            if sampleEntryBytes < VISUALSAMPLEENTRY_SIZE {
                avifDiagnosticsPrintf(
                    diag,
                    c"Not enough bytes to parse VisualSampleEntry".as_ptr(),
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let result__: avifResult = avifParseItemPropertyContainerBox(
                &mut (*description).properties,
                rawOffset
                    .wrapping_add(avifROStreamOffset(&s) as u64)
                    .wrapping_add(VISUALSAMPLEENTRY_SIZE as u64),
                avifROStreamCurrent(&mut s).add(VISUALSAMPLEENTRY_SIZE),
                sampleEntryBytes.wrapping_sub(VISUALSAMPLEENTRY_SIZE),
                1,
                diag,
            ) as avifResult;
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
        }
        if avifROStreamSkip(&mut s, sampleEntryBytes) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        i = i.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseSampleTableBox(
    track: *mut avifTrack,
    rawOffset: u64,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifResult {
    if !(*track).sampleTable.is_null() {
        avifDiagnosticsPrintf(
            diag,
            c"Duplicate Box[stbl] for a single track detected".as_ptr(),
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    (*track).sampleTable = avifSampleTableCreate();
    if (*track).sampleTable.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[stbl]".as_ptr());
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
        if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"stco".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result__: avifResult = avifParseChunkOffsetBox(
                (*track).sampleTable,
                0,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            );
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"co64".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result___0: avifResult = avifParseChunkOffsetBox(
                (*track).sampleTable,
                1,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            );
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"stsc".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result___1: avifResult = avifParseSampleToChunkBox(
                (*track).sampleTable,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            );
            if result___1 != AVIF_RESULT_OK {
                return result___1;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"stsz".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result___2: avifResult = avifParseSampleSizeBox(
                (*track).sampleTable,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            );
            if result___2 != AVIF_RESULT_OK {
                return result___2;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"stss".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result___3: avifResult = avifParseSyncSampleBox(
                (*track).sampleTable,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            );
            if result___3 != AVIF_RESULT_OK {
                return result___3;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"stts".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result___4: avifResult = avifParseTimeToSampleBox(
                (*track).sampleTable,
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            );
            if result___4 != AVIF_RESULT_OK {
                return result___4;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"stsd".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result___5: avifResult = avifParseSampleDescriptionBox(
                (*track).sampleTable,
                rawOffset.wrapping_add(avifROStreamOffset(&s) as u64),
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            ) as avifResult;
            if result___5 != AVIF_RESULT_OK {
                return result___5;
            }
        }
        if avifROStreamSkip(&mut s, header.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseMediaInformationBox(
    track: *mut avifTrack,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[minf]".as_ptr());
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
        if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"stbl".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result__: avifResult = avifParseSampleTableBox(
                track,
                rawOffset.wrapping_add(avifROStreamOffset(&s) as u64),
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            ) as avifResult;
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
        }
        if avifROStreamSkip(&mut s, header.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseMediaBox(
    track: *mut avifTrack,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[mdia]".as_ptr());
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
        if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"mdhd".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParseMediaHeaderBox(track, avifROStreamCurrent(&mut s), header.size, diag) == 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"minf".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result__: avifResult = avifParseMediaInformationBox(
                track,
                rawOffset.wrapping_add(avifROStreamOffset(&s) as u64),
                avifROStreamCurrent(&mut s),
                header.size,
                diag,
            ) as avifResult;
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"hdlr".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if avifParseHandlerBox(
                avifROStreamCurrent(&mut s),
                header.size,
                (*track).handlerType.as_mut_ptr(),
                diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        }
        if avifROStreamSkip(&mut s, header.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifTrackReferenceBox(
    track: *mut avifTrack,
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[tref]".as_ptr());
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
        if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"auxl".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
            || memcmp(
                header.type_0.as_mut_ptr() as *const core::ffi::c_void,
                c"prem".as_ptr() as *const core::ffi::c_void,
                4,
            ) == 0
        {
            if (header.size < size_of::<u32>()) {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let numTrackIDs: usize = header.size.wrapping_div(size_of::<u32>());
            let mut i: usize = 0;
            while i < numTrackIDs {
                let mut toID: u32 = 0;
                if avifROStreamReadU32(&mut s, &mut toID) == 0 {
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                if (toID != 0) {
                    let result__: avifResult = avifAddReference(
                        &mut (*track).references,
                        header.type_0.as_mut_ptr() as *const core::ffi::c_char,
                        toID,
                    );
                    if result__ != AVIF_RESULT_OK {
                        return result__;
                    }
                }
                i = i.wrapping_add(1);
            }
            if avifROStreamSkip(
                &mut s,
                header
                    .size
                    .wrapping_sub(numTrackIDs.wrapping_mul(size_of::<u32>())),
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
        } else if avifROStreamSkip(&mut s, header.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseEditListBox(
    track: *mut avifTrack,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[elst]".as_ptr());
    let mut version: u8 = 0;
    let mut flags: u32 = 0;
    if avifROStreamReadVersionAndFlags(&mut s, &mut version, &mut flags) == 0 {
        return AVIF_FALSE;
    }
    if flags & 1 == 0 {
        (*track).isRepeating = AVIF_FALSE;
        return AVIF_TRUE;
    }
    (*track).isRepeating = AVIF_TRUE;
    let mut entryCount: u32 = 0;
    if avifROStreamReadU32(&mut s, &mut entryCount) == 0 {
        return AVIF_FALSE;
    }
    if entryCount != 1 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[elst] contains an entry_count != 1 [%u]".as_ptr(),
            entryCount,
        );
        return AVIF_FALSE;
    }
    if version as i32 == 1 {
        if avifROStreamReadU64(&mut s, &mut (*track).segmentDuration) == 0 {
            return AVIF_FALSE;
        }
    } else if version as i32 == 0 {
        let mut segmentDuration: u32 = 0;
        if avifROStreamReadU32(&mut s, &mut segmentDuration) == 0 {
            return AVIF_FALSE;
        }
        (*track).segmentDuration = segmentDuration as u64;
    } else {
        avifDiagnosticsPrintf(
            diag,
            c"Box[elst] has an unsupported version [%u]".as_ptr(),
            version as i32,
        );
        return AVIF_FALSE;
    }
    if (*track).segmentDuration == 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[elst] Invalid value for segment_duration (0).".as_ptr(),
        );
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseEditBox(
    track: *mut avifTrack,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[edts]".as_ptr());
    let mut elstBoxSeen: avifBool = AVIF_FALSE;
    while avifROStreamHasBytesLeft(&s, 1) != 0 {
        let mut header: avifBoxHeader = avifBoxHeader {
            isSizeZeroBox: 0,
            size: 0,
            type_0: [0; 4],
            usertype: [0; 16],
        };
        if avifROStreamReadBoxHeader(&mut s, &mut header) == 0 {
            return AVIF_FALSE;
        }
        if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"elst".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if elstBoxSeen != 0 {
                avifDiagnosticsPrintf(diag, c"More than one [elst] Box was found.".as_ptr());
                return AVIF_FALSE;
            }
            if avifParseEditListBox(track, avifROStreamCurrent(&mut s), header.size, diag) == 0 {
                return AVIF_FALSE;
            }
            elstBoxSeen = AVIF_TRUE;
        }
        if avifROStreamSkip(&mut s, header.size) == 0 {
            return AVIF_FALSE;
        }
    }
    if elstBoxSeen == 0 {
        avifDiagnosticsPrintf(diag, c"Box[edts] contains no [elst] Box.".as_ptr());
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifParseTrackBox(
    data: *mut avifDecoderData,
    rawOffset: u64,
    raw: *const u8,
    rawLen: usize,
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
    avifROStreamStart(&mut s, &mut s_roData, (*data).diag, c"Box[trak]".as_ptr());
    let track: *mut avifTrack = avifDecoderDataCreateTrack(data);
    if track.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let mut edtsBoxSeen: avifBool = AVIF_FALSE;
    let mut tkhdSeen: avifBool = AVIF_FALSE;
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
        if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"tkhd".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if tkhdSeen != 0 {
                avifDiagnosticsPrintf(
                    (*data).diag,
                    c"Box[trak] contains a duplicate unique box of type 'tkhd'".as_ptr(),
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if avifParseTrackHeaderBox(
                track,
                avifROStreamCurrent(&mut s),
                header.size,
                (*data).diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            tkhdSeen = AVIF_TRUE;
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"meta".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result__: avifResult = avifParseMetaBox(
                (*track).meta as *mut avifMeta,
                rawOffset.wrapping_add(avifROStreamOffset(&s) as u64),
                avifROStreamCurrent(&mut s),
                header.size,
                (*data).diag,
            ) as avifResult;
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"mdia".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result___0: avifResult = avifParseMediaBox(
                track,
                rawOffset.wrapping_add(avifROStreamOffset(&s) as u64),
                avifROStreamCurrent(&mut s),
                header.size,
                (*data).diag,
            ) as avifResult;
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"tref".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result___1: avifResult = avifTrackReferenceBox(
                track,
                avifROStreamCurrent(&mut s),
                header.size,
                (*data).diag,
            );
            if result___1 != AVIF_RESULT_OK {
                return result___1;
            }
        } else if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"edts".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            if edtsBoxSeen != 0 {
                avifDiagnosticsPrintf(
                    (*data).diag,
                    c"Box[trak] contains a duplicate unique box of type 'edts'".as_ptr(),
                );
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if avifParseEditBox(
                track,
                avifROStreamCurrent(&mut s),
                header.size,
                (*data).diag,
            ) == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            edtsBoxSeen = AVIF_TRUE;
        }
        if avifROStreamSkip(&mut s, header.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    if tkhdSeen == 0 {
        avifDiagnosticsPrintf(
            (*data).diag,
            c"Box[trak] does not contain a mandatory [tkhd] box".as_ptr(),
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if edtsBoxSeen == 0 {
        (*track).repetitionCount = AVIF_REPETITION_COUNT_UNKNOWN;
    } else if (*track).isRepeating != 0 {
        if (*track).trackDuration == AVIF_INDEFINITE_DURATION64 {
            (*track).repetitionCount = AVIF_REPETITION_COUNT_INFINITE;
        } else {
            if ((*track).segmentDuration == 0) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if (*track).trackDuration == 0 {
                avifDiagnosticsPrintf((*data).diag, c"Invalid track duration 0.".as_ptr());
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            let repetitionCount: u64 = (*track)
                .trackDuration
                .wrapping_div((*track).segmentDuration)
                .wrapping_add(
                    ((*track)
                        .trackDuration
                        .wrapping_rem((*track).segmentDuration)
                        != 0) as i32 as u64,
                )
                .wrapping_sub(1);
            if repetitionCount > i32::MAX as u64 {
                (*track).repetitionCount = AVIF_REPETITION_COUNT_INFINITE;
            } else {
                (*track).repetitionCount = repetitionCount as i32;
            }
        }
    } else {
        (*track).repetitionCount = 0;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseMovieBox(
    data: *mut avifDecoderData,
    rawOffset: u64,
    raw: *const u8,
    rawLen: usize,
    imageSizeLimit: u32,
    imageDimensionLimit: u32,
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
    avifROStreamStart(&mut s, &mut s_roData, (*data).diag, c"Box[moov]".as_ptr());
    let mut hasTrak: avifBool = AVIF_FALSE;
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
        if memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"trak".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result__: avifResult = avifParseTrackBox(
                data,
                rawOffset.wrapping_add(avifROStreamOffset(&s) as u64),
                avifROStreamCurrent(&mut s),
                header.size,
            ) as avifResult;
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
            hasTrak = AVIF_TRUE;
            let track: *const avifTrack = (*data)
                .tracks
                .track
                .offset((*data).tracks.count.wrapping_sub(1) as isize);
            if memcmp(
                (*track).handlerType.as_ptr() as *const core::ffi::c_void,
                c"pict".as_ptr() as *const core::ffi::c_void,
                4,
            ) == 0
                || memcmp(
                    (*track).handlerType.as_ptr() as *const core::ffi::c_void,
                    c"vide".as_ptr() as *const core::ffi::c_void,
                    4,
                ) == 0
                || memcmp(
                    (*track).handlerType.as_ptr() as *const core::ffi::c_void,
                    c"auxv".as_ptr() as *const core::ffi::c_void,
                    4,
                ) == 0
            {
                if (*track).width == 0 || (*track).height == 0 {
                    avifDiagnosticsPrintf(
                        (*data).diag,
                        c"Track ID [%u] has an invalid size [%ux%u]".as_ptr(),
                        (*track).id,
                        (*track).width,
                        (*track).height,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                if avifDimensionsTooLarge(
                    (*track).width,
                    (*track).height,
                    imageSizeLimit,
                    imageDimensionLimit,
                ) != 0
                {
                    avifDiagnosticsPrintf(
                        (*data).diag,
                        c"Track ID [%u] dimensions are too large [%ux%u]".as_ptr(),
                        (*track).id,
                        (*track).width,
                        (*track).height,
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
            }
        }
        if avifROStreamSkip(&mut s, header.size) == 0 {
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
    }
    if hasTrak == 0 {
        avifDiagnosticsPrintf(
            (*data).diag,
            c"moov box does not contain any tracks".as_ptr(),
        );
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifParseFileTypeBox(
    ftyp: *mut avifFileType,
    raw: *const u8,
    rawLen: usize,
    diag: *mut avifDiagnostics,
) -> avifBool {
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
    avifROStreamStart(&mut s, &mut s_roData, diag, c"Box[ftyp]".as_ptr());
    if avifROStreamRead(&mut s, (*ftyp).majorBrand.as_mut_ptr(), 4) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamRead(&mut s, (*ftyp).minorVersion.as_mut_ptr(), 4) == 0 {
        return AVIF_FALSE;
    }
    let compatibleBrandsBytes: usize = avifROStreamRemainingBytes(&s);
    if compatibleBrandsBytes.wrapping_rem(4) != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Box[ftyp] contains a compatible brands section that isn't divisible by 4 [%zu]"
                .as_ptr(),
            compatibleBrandsBytes,
        );
        return AVIF_FALSE;
    }
    (*ftyp).compatibleBrands = avifROStreamCurrent(&mut s);
    if avifROStreamSkip(&mut s, compatibleBrandsBytes) == 0 {
        return AVIF_FALSE;
    }
    (*ftyp).compatibleBrandsCount = compatibleBrandsBytes as i32 / 4;
    AVIF_TRUE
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
    let mut ftyp: avifFileType = avifFileType {
        majorBrand: [0, 0, 0, 0],
        minorVersion: [0; 4],
        compatibleBrands: core::ptr::null(),
        compatibleBrandsCount: 0,
    };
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
            &mut (*decoder).diag,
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
            if avifParseFileTypeBox(&mut ftyp, boxContents.data, boxContents.size, (*data).diag)
                == 0
            {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            if avifFileTypeIsCompatible(&mut ftyp) == 0 {
                return AVIF_RESULT_INVALID_FTYP;
            }
            ftypSeen = AVIF_TRUE;
            memcpy(
                (*data).majorBrand.as_mut_ptr() as *mut core::ffi::c_void,
                ftyp.majorBrand.as_mut_ptr() as *const core::ffi::c_void,
                4,
            );
            if ftyp.compatibleBrandsCount > 0 {
                if avifArrayCreate(
                    &mut (*data).compatibleBrands as *mut avifBrandArray as *mut core::ffi::c_void,
                    size_of::<avifBrand>() as u32,
                    ftyp.compatibleBrandsCount as u32,
                ) == 0
                {
                    return AVIF_RESULT_OUT_OF_MEMORY;
                }
                memcpy(
                    (*data).compatibleBrands.brand as *mut core::ffi::c_void,
                    ftyp.compatibleBrands as *const core::ffi::c_void,
                    (size_of::<avifBrand>()).wrapping_mul(ftyp.compatibleBrandsCount as usize),
                );
                (*data).compatibleBrands.count = ftyp.compatibleBrandsCount as u32;
            }
            needsMeta = avifFileTypeHasBrand(&mut ftyp, c"avif".as_ptr());
            needsMoov = avifFileTypeHasBrand(&mut ftyp, c"avis".as_ptr());
            needsTmap = avifFileTypeHasBrand(&mut ftyp, c"tmap".as_ptr());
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
            let result___0: avifResult = avifParseMovieBox(
                data,
                boxOffset,
                boxContents.data,
                boxContents.size,
                (*decoder).imageSizeLimit,
                (*decoder).imageDimensionLimit,
            );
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
unsafe extern "C" fn avifFileTypeHasBrand(
    ftyp: *mut avifFileType,
    brand: *const core::ffi::c_char,
) -> avifBool {
    if memcmp(
        (*ftyp).majorBrand.as_mut_ptr() as *const core::ffi::c_void,
        brand as *const core::ffi::c_void,
        4,
    ) == 0
    {
        return AVIF_TRUE;
    }
    let mut compatibleBrandIndex: i32 = 0;
    while compatibleBrandIndex < (*ftyp).compatibleBrandsCount {
        let compatibleBrand: *const u8 = (*ftyp)
            .compatibleBrands
            .offset((4 * compatibleBrandIndex) as isize);
        if memcmp(
            compatibleBrand as *const core::ffi::c_void,
            brand as *const core::ffi::c_void,
            4,
        ) == 0
        {
            return AVIF_TRUE;
        }
        compatibleBrandIndex += 1;
    }
    AVIF_FALSE
}
unsafe extern "C" fn avifFileTypeIsCompatible(ftyp: *mut avifFileType) -> avifBool {
    (avifFileTypeHasBrand(ftyp, c"avif".as_ptr()) != 0
        || avifFileTypeHasBrand(ftyp, c"avis".as_ptr()) != 0) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifPeekCompatibleFileType"
)]
pub unsafe extern "C" fn avifPeekCompatibleFileType(input: *const avifROData) -> avifBool {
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
    s_roData.data = (*input).data;
    s_roData.size = (*input).size;
    avifROStreamStart(
        &mut s,
        &mut s_roData,
        core::ptr::null_mut(),
        core::ptr::null(),
    );
    let mut header: avifBoxHeader = avifBoxHeader {
        isSizeZeroBox: 0,
        size: 0,
        type_0: [0; 4],
        usertype: [0; 16],
    };
    if avifROStreamReadBoxHeaderPartial(&mut s, &mut header, AVIF_TRUE) == 0
        || memcmp(
            header.type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"ftyp".as_ptr() as *const core::ffi::c_void,
            4,
        ) != 0
    {
        return AVIF_FALSE;
    }
    if header.isSizeZeroBox != 0 {
        return AVIF_FALSE;
    }
    if avifROStreamHasBytesLeft(&s, header.size) == 0 {
        return AVIF_FALSE;
    }
    let mut ftyp: avifFileType = avifFileType {
        majorBrand: [0; 4],
        minorVersion: [0; 4],
        compatibleBrands: core::ptr::null(),
        compatibleBrandsCount: 0,
    };
    memset(
        &mut ftyp as *mut avifFileType as *mut core::ffi::c_void,
        0,
        size_of::<avifFileType>(),
    );
    let parsed: avifBool = avifParseFileTypeBox(
        &mut ftyp,
        avifROStreamCurrent(&mut s),
        header.size,
        core::ptr::null_mut(),
    );
    if parsed == 0 {
        return AVIF_FALSE;
    }
    avifFileTypeIsCompatible(&mut ftyp)
}
unsafe extern "C" fn avifBrandArrayHasBrand(
    brands: *mut avifBrandArray,
    brand: *const core::ffi::c_char,
) -> avifBool {
    let mut brandIndex: u32 = 0;
    while brandIndex < (*brands).count {
        if memcmp(
            (*(*brands).brand.offset(brandIndex as isize)).as_mut_ptr() as *const core::ffi::c_void,
            brand as *const core::ffi::c_void,
            4,
        ) == 0
        {
            return AVIF_TRUE;
        }
        brandIndex = brandIndex.wrapping_add(1);
    }
    AVIF_FALSE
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
    avifDiagnosticsClearError(&mut (*decoder).diag);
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
                &mut (*decoder).diag,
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
        || avifGetCodecType((*item).type_0.as_ptr()) == AVIF_CODEC_TYPE_UNKNOWN
            && memcmp(
                (*item).type_0.as_ptr() as *const core::ffi::c_void,
                c"grid".as_ptr() as *const core::ffi::c_void,
                4,
            ) != 0
        || avifHasReference(&(*item).references, c"thmb".as_ptr()) != 0) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderParse")]
pub unsafe extern "C" fn avifDecoderParse(decoder: *mut avifDecoder) -> avifResult {
    avifDiagnosticsClearError(&mut (*decoder).diag);
    if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_COLOR_AND_ALPHA
        == AVIF_IMAGE_CONTENT_ALPHA
    {
        avifDiagnosticsPrintf(
            &mut (*decoder).diag as *mut avifDiagnostics,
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
    (*(*decoder).data).diag = &mut (*decoder).diag;
    let result__: avifResult = avifParse(decoder);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let data: *mut avifDecoderData = (*decoder).data as *mut avifDecoderData;
    let mut itemIndex: u32 = 0;
    while itemIndex < (*(*data).meta).items.count {
        let item: *mut avifDecoderItem = *(*(*data).meta).items.item.offset(itemIndex as isize);
        if (avifDecoderItemShouldBeSkipped(item) == 0) {
            let ispeProp: *const avifProperty =
                avifPropertyArrayFind(&(*item).properties, c"ispe".as_ptr());
            if !ispeProp.is_null() {
                (*item).width = (*ispeProp).u.ispe.width;
                (*item).height = (*ispeProp).u.ispe.height;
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
                let auxCProp: *const avifProperty =
                    avifPropertyArrayFind(&(*item).properties, c"auxC".as_ptr());
                if !auxCProp.is_null() && isAlphaURN((*auxCProp).u.auxC.auxType.as_ptr()) != 0 {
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
            && c <= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                - 1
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
        if (*tile).operatingPoint as i32 != firstTileOperatingPoint as i32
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
            &mut (*decoder).diag,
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
                &mut (*decoder).diag,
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
                &mut (*decoder).diag,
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
                    &mut (*decoder).diag,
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
        if (avifDecoderItemShouldBeSkipped(item) == 0) {
            if (*item).id == (*meta).primaryItemID {
                return item;
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    core::ptr::null_mut()
}
pub(crate) unsafe extern "C" fn avifDecoderItemIsAlphaAux(
    item: *const avifDecoderItem,
    colorItemId: u32,
) -> avifBool {
    if avifReferences(&(*item).references, c"auxl".as_ptr(), colorItemId) == 0 {
        return AVIF_FALSE;
    }
    let auxCProp: *const avifProperty =
        avifPropertyArrayFind(&(*item).properties, c"auxC".as_ptr());
    (!auxCProp.is_null() && isAlphaURN((*auxCProp).u.auxC.auxType.as_ptr()) != 0) as i32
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
        if (avifDecoderItemShouldBeSkipped(item) == 0) {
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
    properties: *const avifPropertyArray,
    colorPrimaries: *mut avifColorPrimaries,
    transferCharacteristics: *mut avifTransferCharacteristics,
    matrixCoefficients: *mut avifMatrixCoefficients,
    yuvRange: *mut avifRange,
    cicpSet: *mut avifBool,
) -> avifResult {
    let mut colrNCLXSeen: avifBool = AVIF_FALSE;
    let mut propertyIndex: u32 = 0;
    while propertyIndex < (*properties).count {
        let prop: *mut avifProperty = (*properties).prop.offset(propertyIndex as isize);
        if memcmp(
            (*prop).type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"colr".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
            && (*prop).u.colr.hasNCLX != 0
        {
            if colrNCLXSeen != 0 {
                return AVIF_RESULT_BMFF_PARSE_FAILED;
            }
            colrNCLXSeen = AVIF_TRUE;
            if !cicpSet.is_null() {
                *cicpSet = AVIF_TRUE;
            }
            *colorPrimaries = (*prop).u.colr.colorPrimaries;
            *transferCharacteristics = (*prop).u.colr.transferCharacteristics;
            *matrixCoefficients = (*prop).u.colr.matrixCoefficients;
            *yuvRange = (*prop).u.colr.range;
        }
        propertyIndex = propertyIndex.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifReadColorProperties(
    io: *mut avifIO,
    properties: *const avifPropertyArray,
    icc: *mut avifRWData,
    colorPrimaries: *mut avifColorPrimaries,
    transferCharacteristics: *mut avifTransferCharacteristics,
    matrixCoefficients: *mut avifMatrixCoefficients,
    yuvRange: *mut avifRange,
    cicpSet: *mut avifBool,
) -> avifResult {
    let mut colrICCSeen: avifBool = AVIF_FALSE;
    let mut propertyIndex: u32 = 0;
    while propertyIndex < (*properties).count {
        let prop: *mut avifProperty = (*properties).prop.offset(propertyIndex as isize);
        if memcmp(
            (*prop).type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"colr".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
            && (*prop).u.colr.hasICC != 0
        {
            if colrICCSeen != 0 {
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
                    (*prop).u.colr.iccOffset,
                    (*prop).u.colr.iccSize,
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
            colrICCSeen = AVIF_TRUE;
        }
        propertyIndex = propertyIndex.wrapping_add(1);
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
            || avifHasReference(&(*item).references, c"thmb".as_ptr()) != 0)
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
                    if (avifIsDimgInput(item, (*otherItem).id, &mut otherDimgIdx) != 0) {
                        if otherDimgIdx < 2 {
                            if (dimgItemIDs[otherDimgIdx as usize] != 0) {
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
                if (dimgItemIDs[0] == (*colorItem).id) {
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
        if (memcmp(
            (*group).groupingType.as_mut_ptr() as *const core::ffi::c_void,
            c"altr".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0)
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
        avifParseToneMappedImageBox(&mut gainMapTmp, tmapData.data, tmapData.size, (*data).diag);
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
    let clliProp: *const avifProperty =
        avifPropertyArrayFind(&(*toneMappedImageItemTmp).properties, c"clli".as_ptr());
    if !clliProp.is_null() {
        gainMapTmp.altCLLI = (*clliProp).u.clli;
    }
    let pixiProp: *const avifProperty =
        avifPropertyArrayFind(&(*toneMappedImageItemTmp).properties, c"pixi".as_ptr());
    if !pixiProp.is_null() {
        gainMapTmp.altPlaneCount = (*pixiProp).u.pixi.planeCount as u32;
        gainMapTmp.altDepth = (*pixiProp).u.pixi.planeDepths[0] as u32;
    }
    let ispeProp: *const avifProperty =
        avifPropertyArrayFind(&(*toneMappedImageItemTmp).properties, c"ispe".as_ptr());
    if ispeProp.is_null() {
        avifDiagnosticsPrintf(
            (*data).diag,
            c"Box[tmap] missing mandatory ispe property".as_ptr(),
        );
        avifRWDataFree(&mut gainMapTmp.altICC);
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if (*ispeProp).u.ispe.width != (*colorItem).width
        || (*ispeProp).u.ispe.height != (*colorItem).height
    {
        avifDiagnosticsPrintf(
            (*data).diag,
            c"Box[tmap] ispe property width/height does not match base image".as_ptr(),
        );
        avifRWDataFree(&mut gainMapTmp.altICC);
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    if !(avifPropertyArrayFind(&(*toneMappedImageItemTmp).properties, c"pasp".as_ptr())).is_null()
        || !(avifPropertyArrayFind(&(*toneMappedImageItemTmp).properties, c"clap".as_ptr()))
            .is_null()
        || !(avifPropertyArrayFind(&(*toneMappedImageItemTmp).properties, c"irot".as_ptr()))
            .is_null()
        || !(avifPropertyArrayFind(&(*toneMappedImageItemTmp).properties, c"imir".as_ptr()))
            .is_null()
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
unsafe extern "C" fn avifDecoderCheckAlphaProperties(
    decoder: *mut avifDecoder,
    alphaProperties: *const avifPropertyArray,
) -> avifResult {
    let image: *const avifImage = (*decoder).image;
    let clapProp: *const avifProperty = avifPropertyArrayFind(alphaProperties, c"clap".as_ptr());
    let irotProp: *const avifProperty = avifPropertyArrayFind(alphaProperties, c"irot".as_ptr());
    let imirProp: *const avifProperty = avifPropertyArrayFind(alphaProperties, c"imir".as_ptr());
    if clapProp.is_null() && irotProp.is_null() && imirProp.is_null() {
        return AVIF_RESULT_OK;
    }
    if clapProp.is_null() as i32 != ((*image).transformFlags & AVIF_TRANSFORM_CLAP == 0) as i32
        || !clapProp.is_null()
            && ((*clapProp).u.clap.widthN != (*image).clap.widthN
                || (*clapProp).u.clap.widthD != (*image).clap.widthD
                || (*clapProp).u.clap.heightN != (*image).clap.heightN
                || (*clapProp).u.clap.heightD != (*image).clap.heightD
                || (*clapProp).u.clap.horizOffN != (*image).clap.horizOffN
                || (*clapProp).u.clap.horizOffD != (*image).clap.horizOffD
                || (*clapProp).u.clap.vertOffN != (*image).clap.vertOffN
                || (*clapProp).u.clap.vertOffD != (*image).clap.vertOffD)
    {
        avifDiagnosticsPrintf(
            &mut (*decoder).diag as *mut avifDiagnostics,
            c"Clean aperture property mismatch between alpha auxiliary image item and color item"
                .as_ptr(),
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if irotProp.is_null() as i32 != ((*image).transformFlags & AVIF_TRANSFORM_IROT == 0) as i32
        || !irotProp.is_null() && (*irotProp).u.irot.angle as i32 != (*image).irot.angle as i32
    {
        avifDiagnosticsPrintf(
            &mut (*decoder).diag as *mut avifDiagnostics,
            c"Rotation property mismatch between alpha auxiliary image item and color item"
                .as_ptr(),
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if imirProp.is_null() as i32 != ((*image).transformFlags & AVIF_TRANSFORM_IMIR == 0) as i32
        || !imirProp.is_null() && (*imirProp).u.imir.axis as i32 != (*image).imir.axis as i32
    {
        avifDiagnosticsPrintf(
            &mut (*decoder).diag as *mut avifDiagnostics,
            c"Mirroring property mismatch between alpha auxiliary image item and color item"
                .as_ptr(),
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifDecoderCheckGainMapProperties(
    decoder: *mut avifDecoder,
    gainMapProperties: *const avifPropertyArray,
) -> avifResult {
    let image: *const avifImage = (*decoder).image;
    let paspProp: *const avifProperty = avifPropertyArrayFind(gainMapProperties, c"pasp".as_ptr());
    if paspProp.is_null() as i32 != ((*image).transformFlags & AVIF_TRANSFORM_PASP == 0) as i32
        || !paspProp.is_null()
            && ((*paspProp).u.pasp.hSpacing != (*image).pasp.hSpacing
                || (*paspProp).u.pasp.vSpacing != (*image).pasp.vSpacing)
    {
        avifDiagnosticsPrintf(
            &mut (*decoder).diag as *mut avifDiagnostics,
            c"Pixel aspect ratio property mismatch between input items of tone-mapping derived image item".as_ptr(),
        );
        return AVIF_RESULT_DECODE_GAIN_MAP_FAILED;
    }
    let clapProp: *const avifProperty = avifPropertyArrayFind(gainMapProperties, c"clap".as_ptr());
    if clapProp.is_null() as i32 != ((*image).transformFlags & AVIF_TRANSFORM_CLAP == 0) as i32
        || !clapProp.is_null()
            && ((*clapProp).u.clap.widthN != (*image).clap.widthN
                || (*clapProp).u.clap.widthD != (*image).clap.widthD
                || (*clapProp).u.clap.heightN != (*image).clap.heightN
                || (*clapProp).u.clap.heightD != (*image).clap.heightD
                || (*clapProp).u.clap.horizOffN != (*image).clap.horizOffN
                || (*clapProp).u.clap.horizOffD != (*image).clap.horizOffD
                || (*clapProp).u.clap.vertOffN != (*image).clap.vertOffN
                || (*clapProp).u.clap.vertOffD != (*image).clap.vertOffD)
    {
        avifDiagnosticsPrintf(
            &mut (*decoder).diag as *mut avifDiagnostics,
            c"Clean aperture property mismatch between input items of tone-mapping derived image item".as_ptr(),
        );
        return AVIF_RESULT_DECODE_GAIN_MAP_FAILED;
    }
    let irotProp: *const avifProperty = avifPropertyArrayFind(gainMapProperties, c"irot".as_ptr());
    if irotProp.is_null() as i32 != ((*image).transformFlags & AVIF_TRANSFORM_IROT == 0) as i32
        || !irotProp.is_null() && (*irotProp).u.irot.angle as i32 != (*image).irot.angle as i32
    {
        avifDiagnosticsPrintf(
            &mut (*decoder).diag as *mut avifDiagnostics,
            c"Rotation property mismatch between input items of tone-mapping derived image item"
                .as_ptr(),
        );
        return AVIF_RESULT_DECODE_GAIN_MAP_FAILED;
    }
    let imirProp: *const avifProperty = avifPropertyArrayFind(gainMapProperties, c"imir".as_ptr());
    if imirProp.is_null() as i32 != ((*image).transformFlags & AVIF_TRANSFORM_IMIR == 0) as i32
        || !imirProp.is_null() && (*imirProp).u.imir.axis as i32 != (*image).imir.axis as i32
    {
        avifDiagnosticsPrintf(
            &mut (*decoder).diag as *mut avifDiagnostics,
            c"Mirroring property mismatch between input items of tone-mapping derived image item"
                .as_ptr(),
        );
        return AVIF_RESULT_DECODE_GAIN_MAP_FAILED;
    }
    AVIF_RESULT_OK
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
            && avifHasReference(&(*item).references, c"thmb".as_ptr()) == 0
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
        if ((*item).size == 0) {
            return AVIF_RESULT_MISSING_IMAGE_ITEM;
        }
        let codecType: avifCodecType = avifGetCodecType((*item).type_0.as_mut_ptr());
        if (codecType == AVIF_CODEC_TYPE_UNKNOWN) {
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
            &mut (*decoder).diag,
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
unsafe extern "C" fn avifReadCodecConfigProperty(
    image: *mut avifImage,
    properties: *const avifPropertyArray,
    codecType: avifCodecType,
) -> avifResult {
    let configProp: *const avifProperty =
        avifPropertyArrayFind(properties, avifGetConfigurationPropertyName(codecType));
    if !configProp.is_null() {
        (*image).depth = avifCodecConfigurationBoxGetDepth(&(*configProp).u.av1C);
        if (*configProp).u.av1C.monochrome != 0 {
            (*image).yuvFormat = AVIF_PIXEL_FORMAT_YUV400;
        } else if (*configProp).u.av1C.chromaSubsamplingX as i32 != 0
            && (*configProp).u.av1C.chromaSubsamplingY as i32 != 0
        {
            (*image).yuvFormat = AVIF_PIXEL_FORMAT_YUV420;
        } else if (*configProp).u.av1C.chromaSubsamplingX != 0 {
            (*image).yuvFormat = AVIF_PIXEL_FORMAT_YUV422;
        } else {
            (*image).yuvFormat = AVIF_PIXEL_FORMAT_YUV444;
        }
        (*image).yuvChromaSamplePosition =
            (*configProp).u.av1C.chromaSamplePosition as avifChromaSamplePosition;
    } else {
        return AVIF_RESULT_BMFF_PARSE_FAILED;
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderReset")]
pub unsafe extern "C" fn avifDecoderReset(decoder: *mut avifDecoder) -> avifResult {
    avifDiagnosticsClearError(&mut (*decoder).diag);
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
            &mut (*decoder).diag as *mut avifDiagnostics,
            c"imageContentToDecode set to only alpha is not supported".as_ptr(),
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    (*data).sourceSampleTable = core::ptr::null();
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
        } else if (*data).tracks.count > 0 {
            (*data).source = AVIF_DECODER_SOURCE_TRACKS;
        } else {
            (*data).source = AVIF_DECODER_SOURCE_PRIMARY_ITEM;
        }
    } else {
        (*data).source = (*decoder).requestedSource;
    }
    let mut colorCodecType: avifCodecType = AVIF_CODEC_TYPE_UNKNOWN;
    let mut colorProperties: *const avifPropertyArray = core::ptr::null();
    let mut alphaProperties: *const avifPropertyArray = core::ptr::null();
    let mut gainMapProperties: *const avifPropertyArray = core::ptr::null();
    if (*data).source == AVIF_DECODER_SOURCE_TRACKS {
        let mut colorTrack: *mut avifTrack = core::ptr::null_mut();
        let mut alphaTrack: *mut avifTrack = core::ptr::null_mut();
        let mut colorTrackIndex: u32 = 0;
        while colorTrackIndex < (*data).tracks.count {
            let track: *mut avifTrack = (*data).tracks.track.offset(colorTrackIndex as isize);
            if !(*track).sampleTable.is_null() {
                if ((*track).id != 0) {
                    if ((*(*track).sampleTable).chunks.count != 0) {
                        colorCodecType = avifSampleTableGetCodecType((*track).sampleTable);
                        if (colorCodecType != AVIF_CODEC_TYPE_UNKNOWN) {
                            if (avifHasReference(&(*track).references, c"auxl".as_ptr()) == 0) {
                                break;
                            }
                        }
                    }
                }
            }
            colorTrackIndex = colorTrackIndex.wrapping_add(1);
        }
        if colorTrackIndex == (*data).tracks.count {
            avifDiagnosticsPrintf(
                &mut (*decoder).diag as *mut avifDiagnostics,
                c"Failed to find AV1 color track".as_ptr(),
            );
            return AVIF_RESULT_NO_CONTENT;
        }
        colorTrack = (*data).tracks.track.offset(colorTrackIndex as isize);
        colorProperties = avifSampleTableGetProperties((*colorTrack).sampleTable, colorCodecType);
        if colorProperties.is_null() {
            avifDiagnosticsPrintf(
                &mut (*decoder).diag as *mut avifDiagnostics,
                c"Failed to find AV1 color track's color properties".as_ptr(),
            );
            return AVIF_RESULT_BMFF_PARSE_FAILED;
        }
        if !(*colorTrack).meta.is_null() {
            let findResult: avifResult = avifDecoderFindMetadata(
                decoder,
                (*colorTrack).meta as *mut avifMeta,
                (*decoder).image,
                0,
            );
            if findResult != AVIF_RESULT_OK {
                return findResult;
            }
        }
        let mut alphaTrackIndex: u32 = 0;
        let mut alphaCodecType: avifCodecType = AVIF_CODEC_TYPE_UNKNOWN;
        while alphaTrackIndex < (*data).tracks.count {
            let track_0: *mut avifTrack = (*data).tracks.track.offset(alphaTrackIndex as isize);
            if !(*track_0).sampleTable.is_null() {
                if ((*track_0).id != 0) {
                    if ((*(*track_0).sampleTable).chunks.count != 0) {
                        alphaCodecType = avifSampleTableGetCodecType((*track_0).sampleTable);
                        if (alphaCodecType != AVIF_CODEC_TYPE_UNKNOWN) {
                            let properties: *const avifPropertyArray = avifSampleTableGetProperties(
                                (*track_0).sampleTable,
                                alphaCodecType,
                            );
                            let auxiProp: *const avifProperty = if !properties.is_null() {
                                avifPropertyArrayFind(properties, c"auxi".as_ptr())
                            } else {
                                core::ptr::null()
                            };
                            if !(!auxiProp.is_null()
                                && isAlphaURN((*auxiProp).u.auxC.auxType.as_ptr()) == 0)
                            {
                                if avifReferences(
                                    &(*track_0).references,
                                    c"auxl".as_ptr(),
                                    (*colorTrack).id,
                                ) != 0
                                {
                                    alphaProperties = properties;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            alphaTrackIndex = alphaTrackIndex.wrapping_add(1);
        }
        if alphaTrackIndex != (*data).tracks.count {
            alphaTrack = (*data).tracks.track.offset(alphaTrackIndex as isize);
        }
        let operatingPoint: u8 = 0;
        let mut colorTile: *mut avifTile = core::ptr::null_mut();
        if (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_COLOR != 0 {
            colorTile = avifDecoderDataCreateTile(
                data,
                colorCodecType,
                (*colorTrack).width,
                (*colorTrack).height,
                operatingPoint,
            );
            if colorTile.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            let result__: avifResult = avifCodecDecodeInputFillFromSampleTable(
                (*colorTile).input,
                (*colorTrack).sampleTable,
                (*decoder).imageCountLimit,
                (*(*decoder).io).sizeHint,
                (*data).diag,
            );
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
            (*data).tileInfos[AVIF_ITEM_COLOR as i32 as usize].tileCount = 1;
        }
        if !alphaTrack.is_null() && (*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_ALPHA != 0
        {
            let alphaTile: *mut avifTile = avifDecoderDataCreateTile(
                data,
                alphaCodecType,
                (*alphaTrack).width,
                (*alphaTrack).height,
                operatingPoint,
            );
            if alphaTile.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            let result___0: avifResult = avifCodecDecodeInputFillFromSampleTable(
                (*alphaTile).input,
                (*alphaTrack).sampleTable,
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
        (*data).sourceSampleTable = (*colorTrack).sampleTable;
        (*decoder).imageIndex = -(1);
        let mut imageCount: u32 = 0;
        if !colorTile.is_null() {
            imageCount = (*(*colorTile).input).samples.count;
        } else {
            imageCount = 0;
            let mut chunkIndex: u32 = 0;
            while chunkIndex < (*(*colorTrack).sampleTable).chunks.count {
                let sampleCount: u32 = avifGetSampleCountOfChunk(
                    &(*(*colorTrack).sampleTable).sampleToChunks,
                    chunkIndex,
                );
                if sampleCount == 0 {
                    avifDiagnosticsPrintf(
                        (*data).diag,
                        c"Sample table contains a chunk with 0 samples".as_ptr(),
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                if imageCount > u32::MAX.wrapping_sub(sampleCount) {
                    avifDiagnosticsPrintf(
                        (*data).diag,
                        c"Total number of samples exceeds UINT32_MAX".as_ptr(),
                    );
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                imageCount = imageCount.wrapping_add(sampleCount);
                chunkIndex = chunkIndex.wrapping_add(1);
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
        (*decoder).timescale = (*colorTrack).mediaTimescale as u64;
        (*decoder).durationInTimescales = (*colorTrack).mediaDuration;
        if (*colorTrack).mediaTimescale != 0 {
            (*decoder).duration =
                (*decoder).durationInTimescales as f64 / (*colorTrack).mediaTimescale as f64;
        } else {
            (*decoder).duration = 0.0;
        }
        (*decoder).repetitionCount = (*colorTrack).repetitionCount;
        memset(
            &mut (*decoder).imageTiming as *mut avifImageTiming as *mut core::ffi::c_void,
            0,
            size_of::<avifImageTiming>(),
        );
        (*(*decoder).image).width = (*colorTrack).width;
        (*(*decoder).image).height = (*colorTrack).height;
        (*decoder).alphaPresent = !alphaTrack.is_null() as i32 as avifBool;
        (*(*decoder).image).alphaPremultiplied = ((*decoder).alphaPresent != 0
            && avifReferences(
                &(*colorTrack).references,
                c"prem".as_ptr(),
                (*alphaTrack).id,
            ) != 0) as i32 as avifBool;
    } else {
        if (*(*data).meta).primaryItemID == 0 {
            avifDiagnosticsPrintf(
                &mut (*decoder).diag as *mut avifDiagnostics,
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
            avifDiagnosticsPrintf(
                &mut (*decoder).diag as *mut avifDiagnostics,
                c"Primary item not found".as_ptr(),
            );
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
        colorProperties = &mut (**mainItems
            .as_mut_ptr()
            .offset(AVIF_ITEM_COLOR as i32 as isize))
        .properties;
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
        if avifBrandArrayHasBrand(&mut (*data).compatibleBrands, c"tmap".as_ptr()) != 0 {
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
            if ((*data).sampleTransformNumInputImageItems as i32 != 0) {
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
            if ((*data).sampleTransformNumInputImageItems as i32
                > 1 + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32))
            {
                return AVIF_RESULT_NOT_IMPLEMENTED;
            }
            let mut numExtraInputImageItems: u32 = 0;
            let mut i_0: u32 = 0;
            while i_0 < (*(*data).meta).items.count {
                let inputImageItem_0: *mut avifDecoderItem =
                    *(*(*data).meta).items.item.offset(i_0 as isize);
                let mut inputDimgIdx: u32 = 0;
                if (avifIsDimgInput(
                    sampleTransformItem,
                    (*inputImageItem_0).id,
                    &mut inputDimgIdx,
                ) != 0)
                {
                    if avifDecoderItemShouldBeSkipped(inputImageItem_0) != 0 {
                        avifDiagnosticsPrintf(
                            (*data).diag,
                            c"Box[sato] input item %u is not a supported image type".as_ptr(),
                            (*inputImageItem_0).id,
                        );
                        return AVIF_RESULT_DECODE_SAMPLE_TRANSFORM_FAILED;
                    }
                    if (inputDimgIdx
                        >= (1
                            + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                                - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32))
                            as u32)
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
                            if (*category != AVIF_ITEM_COLOR) {
                                return AVIF_RESULT_NOT_IMPLEMENTED;
                            }
                            foundItem = AVIF_TRUE;
                            break;
                        } else {
                            c_1 += 1;
                        }
                    }
                    if (foundItem == 0) {
                        if (numExtraInputImageItems
                            >= (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                                - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                                as u32)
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
                        if ((*decoder).imageContentToDecode & AVIF_IMAGE_CONTENT_ALPHA != 0) {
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
                            if (mainItems[alphaCategory as usize].is_null() as i32
                                != mainItems[AVIF_ITEM_ALPHA as i32 as usize].is_null() as i32)
                            {
                                return AVIF_RESULT_NOT_IMPLEMENTED;
                            }
                            if !(mainItems[alphaCategory as usize]).is_null() {
                                if (isAlphaInputImageItemInInput != isAlphaItemInInput) {
                                    return AVIF_RESULT_NOT_IMPLEMENTED;
                                }
                                if (avifReferences(
                                    &(**mainItems.as_mut_ptr().offset(*category as isize))
                                        .references,
                                    c"prem".as_ptr(),
                                    (*mainItems[alphaCategory as usize]).id,
                                ) != avifReferences(
                                    &(**mainItems
                                        .as_mut_ptr()
                                        .offset(AVIF_ITEM_COLOR as i32 as isize))
                                    .references,
                                    c"prem".as_ptr(),
                                    (*mainItems[AVIF_ITEM_ALPHA as i32 as usize]).id,
                                )) {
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
                satoData.data,
                satoData.size,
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
            let pixiProp: *const avifProperty =
                avifPropertyArrayFind(&(*sampleTransformItem).properties, c"pixi".as_ptr());
            if pixiProp.is_null() {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            (*(*data).meta).sampleTransformDepth = (*pixiProp).u.pixi.planeDepths[0] as u32;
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
                if (c_2 == AVIF_ITEM_SAMPLE_TRANSFORM as i32) {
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
                    if (c_2 != AVIF_ITEM_GAIN_MAP as i32) {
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
                            &mut (*decoder).diag,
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
            && avifReferences(
                &(**mainItems
                    .as_mut_ptr()
                    .offset(AVIF_ITEM_COLOR as i32 as isize))
                .references,
                c"prem".as_ptr(),
                (*mainItems[AVIF_ITEM_ALPHA as i32 as usize]).id,
            ) != 0) as i32 as avifBool;
        if !(mainItems[AVIF_ITEM_ALPHA as i32 as usize]).is_null() {
            alphaProperties = &mut (**mainItems
                .as_mut_ptr()
                .offset(AVIF_ITEM_ALPHA as i32 as isize))
            .properties;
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
                codecType[AVIF_ITEM_GAIN_MAP as i32 as usize],
            ) as avifResult;
            if result___15 != AVIF_RESULT_OK {
                return result___15;
            }
            gainMapProperties = &mut (**mainItems
                .as_mut_ptr()
                .offset(AVIF_ITEM_GAIN_MAP as i32 as isize))
            .properties;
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
    let clliProp: *const avifProperty = avifPropertyArrayFind(colorProperties, c"clli".as_ptr());
    if !clliProp.is_null() {
        (*(*decoder).image).clli = (*clliProp).u.clli;
    }
    let paspProp: *const avifProperty = avifPropertyArrayFind(colorProperties, c"pasp".as_ptr());
    if !paspProp.is_null() {
        (*(*decoder).image).transformFlags |= AVIF_TRANSFORM_PASP;
        (*(*decoder).image).pasp = (*paspProp).u.pasp;
    }
    let clapProp: *const avifProperty = avifPropertyArrayFind(colorProperties, c"clap".as_ptr());
    if !clapProp.is_null() {
        (*(*decoder).image).transformFlags |= AVIF_TRANSFORM_CLAP;
        (*(*decoder).image).clap = (*clapProp).u.clap;
    }
    let irotProp: *const avifProperty = avifPropertyArrayFind(colorProperties, c"irot".as_ptr());
    if !irotProp.is_null() {
        (*(*decoder).image).transformFlags |= AVIF_TRANSFORM_IROT;
        (*(*decoder).image).irot = (*irotProp).u.irot;
    }
    let imirProp: *const avifProperty = avifPropertyArrayFind(colorProperties, c"imir".as_ptr());
    if !imirProp.is_null() {
        (*(*decoder).image).transformFlags |= AVIF_TRANSFORM_IMIR;
        (*(*decoder).image).imir = (*imirProp).u.imir;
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
            static mut searchSampleChunkIncrement: usize = 64;
            static mut searchSampleSizeMax: usize = 4096;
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
                let mut sequenceHeader: avifSequenceHeader = avifSequenceHeader {
                    reduced_still_picture_header: 0,
                    maxWidth: 0,
                    maxHeight: 0,
                    bitDepth: 0,
                    yuvFormat: AVIF_PIXEL_FORMAT_NONE,
                    chromaSamplePosition: AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN,
                    colorPrimaries: 0,
                    transferCharacteristics: 0,
                    matrixCoefficients: 0,
                    range: AVIF_RANGE_LIMITED,
                    av1C: avifCodecConfigurationBox {
                        seqProfile: 0,
                        seqLevelIdx0: 0,
                        seqTier0: 0,
                        highBitdepth: 0,
                        twelveBit: 0,
                        monochrome: 0,
                        chromaSubsamplingX: 0,
                        chromaSubsamplingY: 0,
                        chromaSamplePosition: 0,
                    },
                };
                if avifSequenceHeaderParse(
                    &mut sequenceHeader,
                    &(*sample_0).data,
                    (*firstTile).codecType,
                ) != 0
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
    let result___19: avifResult =
        avifReadCodecConfigProperty((*decoder).image, colorProperties, colorCodecType);
    if result___19 != AVIF_RESULT_OK {
        return result___19;
    }
    if (*(*(*decoder).data).meta).sampleTransformExpression.count > 0 {
        if ((*(*(*decoder).data).meta).sampleTransformDepth == 0) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        (*(*decoder).image).depth = (*(*(*decoder).data).meta).sampleTransformDepth;
    }
    let mut i_1: usize = 0;
    while i_1 < (*colorProperties).count as usize {
        let property: *const avifProperty = (*colorProperties).prop.add(i_1);
        if (*property).isOpaque != 0 {
            let result___20: avifResult = avifImagePushProperty(
                (*decoder).image,
                (*property).type_0.as_ptr(),
                (*property).u.opaque.usertype.as_ptr(),
                (*property).u.opaque.boxPayload.data,
                (*property).u.opaque.boxPayload.size,
            );
            if result___20 != AVIF_RESULT_OK {
                return result___20;
            }
        }
        i_1 = i_1.wrapping_add(1);
    }
    if !gainMapProperties.is_null() {
        let mut i_2: usize = 0;
        while i_2 < (*gainMapProperties).count as usize {
            let property_0: *const avifProperty = (*gainMapProperties).prop.add(i_2);
            if (*property_0).isOpaque != 0 {
                let result___21: avifResult = avifImagePushProperty(
                    (*(*(*decoder).image).gainMap).image as *mut avifImage,
                    (*property_0).type_0.as_ptr(),
                    (*property_0).u.opaque.usertype.as_ptr(),
                    (*property_0).u.opaque.boxPayload.data,
                    (*property_0).u.opaque.boxPayload.size,
                );
                if result___21 != AVIF_RESULT_OK {
                    return result___21;
                }
            }
            i_2 = i_2.wrapping_add(1);
        }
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
    ((if avifIsAlpha(itemCategory) != 0 {
        AVIF_RESULT_DECODE_ALPHA_FAILED as i32
    } else {
        AVIF_RESULT_DECODE_COLOR_FAILED as i32
    }) as avifResult)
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
                &mut (*decoder).diag as *mut avifDiagnostics,
                c"tile->codec->getNextImage() failed".as_ptr(),
            );
            return avifGetErrorForItemCategory((*(*tile).input).itemCategory);
        }
        if avifIsAlpha((*(*tile).input).itemCategory) != 0 && isLimitedRangeAlpha != 0 {
            let result: avifResult = avifImageLimitedToFullAlpha((*tile).image);
            if result != AVIF_RESULT_OK {
                avifDiagnosticsPrintf(
                    &mut (*decoder).diag as *mut avifDiagnostics,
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
                &mut (*decoder).diag,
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
                if ((*info).tileCount != 1) {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                if (tileIndex != 0) {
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
                            &mut (*decoder).diag as *mut avifDiagnostics,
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
    if ((*(*decoder).data).sampleTransformNumInputImageItems as i32 == 0) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if ((*(*decoder).data).sampleTransformNumInputImageItems as i32
        > 1 + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
            - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32))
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
    let result___1: avifResult = avifImageApplyExpression(
        dstImage,
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32,
        &(*(*(*decoder).data).meta).sampleTransformExpression,
        (*(*decoder).data).sampleTransformNumInputImageItems,
        inputImages.as_mut_ptr(),
        planes,
    );
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    AVIF_RESULT_OK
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
    avifDiagnosticsClearError(&mut (*decoder).diag);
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
    if ((*(*decoder).data).tiles.count
        != (*(*decoder).data).tileInfos[(AVIF_ITEM_CATEGORY_COUNT as i32 - 1) as usize]
            .firstTileIndex
            .wrapping_add(
                (*(*decoder).data).tileInfos[(AVIF_ITEM_CATEGORY_COUNT as i32 - 1) as usize]
                    .tileCount,
            ))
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
        if (firstNonOkResult == AVIF_RESULT_OK) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        return AVIF_RESULT_WAITING_ON_IO;
    }
    let mut c_3: i32 = 0;
    while c_3 < AVIF_ITEM_CATEGORY_COUNT as i32 {
        if (prepareTileResult[c_3 as usize] != AVIF_RESULT_OK) {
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
    if !((*(*decoder).data).sourceSampleTable).is_null() {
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
    if (*(*decoder).data).sourceSampleTable.is_null() {
        *outTiming = (*decoder).imageTiming;
        return AVIF_RESULT_OK;
    }
    (*outTiming).timescale = (*decoder).timescale;
    (*outTiming).ptsInTimescales = 0;
    let mut imageIndex: u32 = 0;
    while imageIndex < frameIndex {
        (*outTiming).ptsInTimescales =
            (*outTiming)
                .ptsInTimescales
                .wrapping_add(avifSampleTableGetImageDelta(
                    (*(*decoder).data).sourceSampleTable,
                    imageIndex,
                ) as u64);
        imageIndex = imageIndex.wrapping_add(1);
    }
    (*outTiming).durationInTimescales =
        avifSampleTableGetImageDelta((*(*decoder).data).sourceSampleTable, frameIndex) as u64;
    if (*outTiming).timescale > 0 {
        (*outTiming).pts = (*outTiming).ptsInTimescales as f64 / (*outTiming).timescale as f64;
        (*outTiming).duration =
            (*outTiming).durationInTimescales as f64 / (*outTiming).timescale as f64;
    } else {
        (*outTiming).pts = 0.0f64;
        (*outTiming).duration = 0.0f64;
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderNthImage")]
pub unsafe extern "C" fn avifDecoderNthImage(
    decoder: *mut avifDecoder,
    frameIndex: u32,
) -> avifResult {
    avifDiagnosticsClearError(&mut (*decoder).diag);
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
        return if (*info)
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
        };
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
                    if (lround(
                        scaledGainMapRowCount as f64 / (*(*decoder).image).height as f64
                            * (*(*(*(*decoder).image).gainMap).image).height as f64,
                    ) as u32
                        > gainMapRowCount)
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
    avifDiagnosticsClearError(&mut (*decoder).diag);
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
    avifDiagnosticsClearError(&mut (*decoder).diag);
    let result: avifResult = avifDecoderSetIOFile(decoder, filename);
    if result != AVIF_RESULT_OK {
        return result;
    }
    avifDecoderRead(decoder, image)
}
